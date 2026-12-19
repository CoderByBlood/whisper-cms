//! The `source-rules` guardrail: no test modules in `src/`, no target-specific code in the core,
//! no coverage exclusions (research R5), and no way from the request path to a model.

use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

use crate::allowlist::parse_source;
use crate::report::{Finding, Outcome};
use crate::request_path::{
    read_request_path, request_path_source_findings, unmatched_request_path_names,
};
use crate::workspace::{ConfigFile, SourceFile, is_workflow, read_workspace};

const CORE_CRATES: [&str; 2] = ["domain", "application"];
const TARGET_IDENTS: [&str; 2] = ["unix", "windows"];
/// Crates whose error types are untyped catch-alls (research R11 of feature 03).
const UNTYPED_ERROR_CRATES: [&str; 3] = ["anyhow", "eyre", "color_eyre"];
/// Macros that write to standard output or standard error directly.
const PRINT_MACROS: [&str; 5] = ["print", "println", "eprint", "eprintln", "dbg"];

/// A `cfg` predicate or coverage attribute found in a source file.
enum Use {
    /// A `cfg`, `cfg_attr`, or `cfg!` predicate and the identifiers it uses.
    Cfg {
        line: usize,
        form: &'static str,
        idents: Vec<String>,
    },
    /// A `coverage` or `no_coverage` attribute, directly or through `cfg_attr`.
    Coverage { line: usize },
    /// An untyped catch-all error: a path into `anyhow`-like crates or `Box<dyn … Error …>`.
    UntypedError { line: usize, what: String },
    /// A macro that prints to standard output or standard error.
    Print { line: usize, name: String },
}

#[derive(Default)]
struct Uses(Vec<Use>);

impl<'ast> Visit<'ast> for Uses {
    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        let line = attr.span().start().line;
        let path = attr.path();
        let tokens = match &attr.meta {
            syn::Meta::List(list) => list.tokens.clone(),
            _ => TokenStream::new(),
        };
        if path.is_ident("cfg") {
            self.0.push(Use::Cfg {
                line,
                form: "cfg",
                idents: idents(tokens),
            });
        } else if path.is_ident("cfg_attr") {
            let (predicate, attributes) = split_at_comma(tokens);
            self.0.push(Use::Cfg {
                line,
                form: "cfg_attr",
                idents: idents(predicate),
            });
            if idents(attributes).iter().any(|i| is_coverage(i)) {
                self.0.push(Use::Coverage { line });
            }
        } else if path
            .get_ident()
            .is_some_and(|i| is_coverage(&i.to_string()))
        {
            self.0.push(Use::Coverage { line });
        }
        visit::visit_attribute(self, attr);
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        if let syn::UseTree::Path(path) = &item.tree {
            self.untyped(path.ident.span().start().line, &path.ident.to_string());
        }
        visit::visit_item_use(self, item);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        for first in path.segments.iter().take(1) {
            self.untyped(first.ident.span().start().line, &first.ident.to_string());
        }
        visit::visit_path(self, path);
    }

    fn visit_type_path(&mut self, ty: &'ast syn::TypePath) {
        if is_boxed_error(ty) {
            self.0.push(Use::UntypedError {
                line: ty.span().start().line,
                what: "Box<dyn Error>".into(),
            });
        }
        visit::visit_type_path(self, ty);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if let Some(last) = mac.path.segments.last()
            && PRINT_MACROS.iter().any(|name| last.ident == name)
        {
            self.0.push(Use::Print {
                line: last.ident.span().start().line,
                name: last.ident.to_string(),
            });
        }
        if mac.path.is_ident("cfg") {
            self.0.push(Use::Cfg {
                line: mac.path.span().start().line,
                form: "cfg!",
                idents: idents(mac.tokens.clone()),
            });
        }
        visit::visit_macro(self, mac);
    }
}

impl Uses {
    /// Records an untyped error when `ident`, the first segment of a path, names an
    /// `anyhow`-like crate.
    fn untyped(&mut self, line: usize, ident: &str) {
        if UNTYPED_ERROR_CRATES.contains(&ident) {
            self.0.push(Use::UntypedError {
                line,
                what: ident.to_owned(),
            });
        }
    }
}

/// Whether `ty` is `Box<dyn …>` with a trait bound whose path ends in `Error`.
fn is_boxed_error(ty: &syn::TypePath) -> bool {
    ty.path.segments.last().is_some_and(|last| {
        last.ident == "Box"
            && matches!(&last.arguments, syn::PathArguments::AngleBracketed(args)
                if args.args.iter().any(is_error_object))
    })
}

/// Whether `arg` is a trait object with a bound whose path ends in `Error`.
fn is_error_object(arg: &syn::GenericArgument) -> bool {
    matches!(arg, syn::GenericArgument::Type(syn::Type::TraitObject(object))
        if object.bounds.iter().any(|bound| matches!(bound,
            syn::TypeParamBound::Trait(t)
                if t.path.segments.last().is_some_and(|s| s.ident == "Error"))))
}

fn is_coverage(ident: &str) -> bool {
    ident == "coverage" || ident == "no_coverage"
}

/// Every identifier in `tokens`, at any depth.
fn idents(tokens: TokenStream) -> Vec<String> {
    tokens
        .into_iter()
        .flat_map(|tree| match tree {
            TokenTree::Ident(ident) => vec![ident.to_string()],
            TokenTree::Group(group) => idents(group.stream()),
            TokenTree::Punct(_) | TokenTree::Literal(_) => Vec::new(),
        })
        .collect()
}

/// Splits `cfg_attr`'s arguments into the predicate and the attributes after the first
/// top-level comma.
fn split_at_comma(tokens: TokenStream) -> (TokenStream, TokenStream) {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    let comma = trees
        .iter()
        .position(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ','))
        .unwrap_or(trees.len());
    let (predicate, rest) = trees.split_at(comma);
    (
        predicate.iter().cloned().collect(),
        rest.iter().skip(1).cloned().collect(),
    )
}

fn is_target_specific(ident: &str) -> bool {
    ident.starts_with("target_") || TARGET_IDENTS.contains(&ident)
}

/// `cfg(test)` in `src/`, target-specific `cfg` in the core, and coverage exclusions in sources
/// and configuration files.
#[must_use]
pub fn source_rule_findings(sources: &[SourceFile], config_files: &[ConfigFile]) -> Vec<Finding> {
    sources
        .iter()
        .flat_map(source_findings)
        .chain(config_files.iter().flat_map(config_findings))
        .collect()
}

fn source_findings(source: &SourceFile) -> Vec<Finding> {
    let file = match parse_source(source, "source-rules: unparsable file") {
        Ok(file) => file,
        Err(finding) => return vec![finding],
    };
    let mut uses = Uses::default();
    uses.visit_file(&file);
    let in_src = source
        .path_in_crate()
        .is_some_and(|path| path.starts_with("src/"));
    let in_core = source
        .crate_name()
        .is_some_and(|name| CORE_CRATES.contains(&name));
    let library = source.is_library_code();
    let at = |line: &usize| format!("{}:{line}", source.path);
    uses.0
        .iter()
        .flat_map(|found| match found {
            Use::Coverage { line } => vec![Finding::new(
                "source-rules: coverage exclusion",
                at(line),
                "coverage may not be switched off (Principle XVII); cover the code with a \
                 contract test, or remove it",
            )],
            Use::UntypedError { line, what } => library
                .then(|| {
                    Finding::new(
                        "source-rules: untyped-error",
                        at(line),
                        format!(
                            "`{what}` is an untyped catch-all error; library crates define typed \
                             errors with `thiserror` (see docs/observability.md)"
                        ),
                    )
                })
                .into_iter()
                .collect(),
            Use::Print { line, name } => library
                .then(|| {
                    Finding::new(
                        "source-rules: direct-print",
                        at(line),
                        format!(
                            "`{name}!` prints directly; library code reports through `tracing` \
                             and returned errors, and only binaries print (see \
                             docs/observability.md)"
                        ),
                    )
                })
                .into_iter()
                .collect(),
            Use::Cfg { line, form, idents } => {
                let test = (in_src && idents.iter().any(|i| i == "test")).then(|| {
                    Finding::new(
                        "source-rules: test code in src/",
                        at(line),
                        format!(
                            "`{form}` uses `test`; tests belong in the crate's tests/ directory \
                             or in doctests (Principle XVI)"
                        ),
                    )
                });
                let target = idents
                    .iter()
                    .find(|i| in_core && is_target_specific(i))
                    .map(|ident| {
                        Finding::new(
                            "source-rules: target-specific code in the core",
                            at(line),
                            format!(
                                "`{form}` uses `{ident}`; domain and application must build the \
                                 same on every platform (Principle XVIII); move this to an adapter"
                            ),
                        )
                    });
                test.into_iter().chain(target).collect()
            }
        })
        .collect()
}

fn config_findings(config: &ConfigFile) -> Vec<Finding> {
    let pins = if is_workflow(&config.path) {
        pinned_action_findings(config)
    } else {
        Vec::new()
    };
    config
        .text
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains("ignore-filename-regex"))
        .map(|(index, _)| {
            Finding::new(
                "source-rules: coverage exclusion",
                format!("{}:{}", config.path, index + 1),
                "`ignore-filename-regex` excludes files from coverage (Principle XVII); remove it",
            )
        })
        .chain(pins)
        .collect()
}

/// Every `uses:` of a workflow or action that is not pinned to a full commit (research R3).
fn pinned_action_findings(config: &ConfigFile) -> Vec<Finding> {
    config
        .text
        .lines()
        .enumerate()
        .filter_map(|(index, line)| uses_value(line).map(|value| (index, value)))
        .filter(|(_, value)| !is_pinned(value))
        .map(|(index, value)| {
            Finding::new(
                "source-rules: pinned-action",
                format!("{}:{}", config.path, index + 1),
                format!(
                    "`uses: {value}` is not pinned to a commit; use the action's full 40-character \
                     commit hash, with the version in a comment"
                ),
            )
        })
        .collect()
}

/// The value of a `uses:` key on `line`, without quotes or a trailing comment.
fn uses_value(line: &str) -> Option<&str> {
    let key = line.trim_start();
    let key = key.strip_prefix("- ").map_or(key, str::trim_start);
    let value = key.strip_prefix("uses:")?;
    let value = value.split(" #").next().unwrap_or_default().trim();
    Some(value.trim_matches(|c| c == '"' || c == '\''))
}

/// Local actions, Docker images, and `owner/repo[/path]@<40 hex>` references are pinned.
fn is_pinned(value: &str) -> bool {
    value.starts_with("./")
        || value.starts_with("docker://")
        || value.rsplit_once('@').is_some_and(|(_, reference)| {
            reference.len() == 40 && reference.chars().all(|c| c.is_ascii_hexdigit())
        })
}

/// The `source-rules` guardrail.
pub(crate) fn guardrail(root: &Path) -> Outcome {
    let read = read_request_path(root).and_then(|path| Ok((path, read_workspace(root)?)));
    match read {
        Ok(((path, is_own), files)) => {
            let unmatched = if is_own {
                unmatched_request_path_names(&files.sources, &path)
            } else {
                Vec::new()
            };
            Outcome::from_findings(
                source_rule_findings(&files.sources, &files.config_files)
                    .into_iter()
                    .chain(request_path_source_findings(&files.sources, &path))
                    .chain(unmatched)
                    .collect(),
            )
        }
        Err(findings) => Outcome::from_findings(findings),
    }
}
