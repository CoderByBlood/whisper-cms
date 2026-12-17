//! The `source-rules` guardrail: no test modules in `src/`, no target-specific code in the core,
//! and no coverage exclusions (research R5).

use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

use crate::allowlist::parse_source;
use crate::report::{Finding, Outcome};
use crate::workspace::{ConfigFile, SourceFile, is_workflow, read_workspace};

const CORE_CRATES: [&str; 2] = ["domain", "application"];
const TARGET_IDENTS: [&str; 2] = ["unix", "windows"];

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

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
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
    match read_workspace(root) {
        Ok(files) => {
            Outcome::from_findings(source_rule_findings(&files.sources, &files.config_files))
        }
        Err(findings) => Outcome::from_findings(findings),
    }
}
