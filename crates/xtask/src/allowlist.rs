//! The `allowlist` and `miri` guardrails: reviewed `dyn` and `unsafe` uses
//! (contracts/allowlist-format.md, research R5, R11).

use std::fs;
use std::path::Path;

use quote::ToTokens;
use serde::Deserialize;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

use crate::report::{Finding, Outcome};
use crate::workspace::{SourceFile, read_workspace};

/// A reviewed trait-object use (data-model.md `Allowlist.[[dyn]]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynEntry {
    /// The file, relative to the repository root, with `/` separators.
    pub path: String,
    /// The trait-object type as written; compared with whitespace removed.
    pub trait_object: String,
    /// Why the trait object is needed.
    pub reason: String,
    /// The plan that approved it.
    pub plan: String,
}

/// A reviewed `unsafe` module (data-model.md `Allowlist.[[unsafe]]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsafeEntry {
    /// The package name.
    pub crate_name: String,
    /// The module path inside the crate, e.g. `ffi` or `ffi::sys`.
    pub module: String,
    /// Why `unsafe` is needed.
    pub reason: String,
    /// The plan that approved it.
    pub plan: String,
}

/// The parsed `allowlist.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Allowlist {
    /// The `[[dyn]]` entries, in file order.
    pub dyn_entries: Vec<DynEntry>,
    /// The `[[unsafe]]` entries, in file order.
    pub unsafe_entries: Vec<UnsafeEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAllowlist {
    #[serde(rename = "dyn", default)]
    dyn_entries: Vec<RawEntry>,
    #[serde(rename = "unsafe", default)]
    unsafe_entries: Vec<RawEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    path: Option<String>,
    trait_object: Option<String>,
    #[serde(rename = "crate")]
    crate_name: Option<String>,
    module: Option<String>,
    reason: Option<String>,
    plan: Option<String>,
}

const FILE: &str = "allowlist.toml";

/// Parses `allowlist.toml` text. `root` is the repository root, against which each `plan` must
/// name an existing file.
///
/// # Errors
///
/// Findings for invalid TOML or unknown fields (naming the parse error), and for each entry with
/// a missing or empty field, a `path` that is not relative with `/` separators, or a `plan` that
/// does not exist (naming the entry).
pub fn parse_allowlist(text: &str, root: &Path) -> Result<Allowlist, Vec<Finding>> {
    let raw: RawAllowlist = toml::from_str(text).map_err(|error| {
        vec![Finding::new(
            "allowlist: invalid file",
            FILE,
            error.to_string(),
        )]
    })?;
    let mut findings = Vec::new();
    let dyn_entries = raw
        .dyn_entries
        .into_iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let mut check = EntryCheck::new("dyn", index, root, &mut findings);
            let path = check.field("path", entry.path);
            let trait_object = check.field("trait_object", entry.trait_object);
            let reason = check.field("reason", entry.reason);
            let plan = check.plan(entry.plan);
            check.absent("crate", entry.crate_name.as_ref());
            check.absent("module", entry.module.as_ref());
            check.relative_path(path.as_deref());
            match (path, trait_object, reason, plan) {
                (Some(path), Some(trait_object), Some(reason), Some(plan)) => Some(DynEntry {
                    path,
                    trait_object,
                    reason,
                    plan,
                }),
                _ => None,
            }
        })
        .collect();
    let unsafe_entries = raw
        .unsafe_entries
        .into_iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let mut check = EntryCheck::new("unsafe", index, root, &mut findings);
            let crate_name = check.field("crate", entry.crate_name);
            let module = check.field("module", entry.module);
            let reason = check.field("reason", entry.reason);
            let plan = check.plan(entry.plan);
            check.absent("path", entry.path.as_ref());
            check.absent("trait_object", entry.trait_object.as_ref());
            match (crate_name, module, reason, plan) {
                (Some(crate_name), Some(module), Some(reason), Some(plan)) => Some(UnsafeEntry {
                    crate_name,
                    module,
                    reason,
                    plan,
                }),
                _ => None,
            }
        })
        .collect();
    if findings.is_empty() {
        Ok(Allowlist {
            dyn_entries,
            unsafe_entries,
        })
    } else {
        Err(findings)
    }
}

/// Validates one entry's fields, recording a finding for each problem.
struct EntryCheck<'a> {
    location: String,
    root: &'a Path,
    findings: &'a mut Vec<Finding>,
}

impl<'a> EntryCheck<'a> {
    fn new(table: &str, index: usize, root: &'a Path, findings: &'a mut Vec<Finding>) -> Self {
        Self {
            location: format!("{FILE} [[{table}]] entry {}", index + 1),
            root,
            findings,
        }
    }

    fn report(&mut self, message: String) {
        self.findings.push(Finding::new(
            "allowlist: invalid entry",
            self.location.clone(),
            message,
        ));
    }

    fn field(&mut self, name: &str, value: Option<String>) -> Option<String> {
        let value = value.filter(|v| !v.trim().is_empty());
        if value.is_none() {
            self.report(format!("`{name}` is missing or empty"));
        }
        value
    }

    fn absent(&mut self, name: &str, value: Option<&String>) {
        if value.is_some() {
            self.report(format!("`{name}` does not belong in this kind of entry"));
        }
    }

    fn plan(&mut self, value: Option<String>) -> Option<String> {
        let plan = self.field("plan", value)?;
        if self.root.join(&plan).is_file() {
            Some(plan)
        } else {
            self.report(format!("`plan` names `{plan}`, which does not exist"));
            None
        }
    }

    fn relative_path(&mut self, path: Option<&str>) {
        if let Some(path) = path.filter(|p| p.starts_with('/') || p.contains('\\')) {
            self.report(format!(
                "`path` is `{path}`; use a path relative to the repository root with `/` separators"
            ));
        }
    }
}

/// A `dyn` or `unsafe` use found in a source file.
struct Uses {
    dyns: Vec<(usize, String)>,
    unsafes: Vec<(usize, &'static str)>,
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_type_trait_object(&mut self, node: &'ast syn::TypeTraitObject) {
        self.dyns
            .push((node.span().start().line, node.to_token_stream().to_string()));
        visit::visit_type_trait_object(self, node);
    }

    fn visit_expr_unsafe(&mut self, node: &'ast syn::ExprUnsafe) {
        self.unsafes
            .push((node.unsafe_token.span.start().line, "unsafe block"));
        visit::visit_expr_unsafe(self, node);
    }

    fn visit_signature(&mut self, node: &'ast syn::Signature) {
        if let syn::Safety::Unsafe(token) = &node.safety {
            self.unsafes
                .push((token.span.start().line, "unsafe function"));
        }
        visit::visit_signature(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if let Some(token) = &node.unsafety {
            self.unsafes.push((token.span.start().line, "unsafe impl"));
        }
        visit::visit_item_impl(self, node);
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        if let Some(token) = &node.unsafety {
            self.unsafes.push((token.span.start().line, "unsafe trait"));
        }
        visit::visit_item_trait(self, node);
    }

    fn visit_item_foreign_mod(&mut self, node: &'ast syn::ItemForeignMod) {
        self.unsafes
            .push((node.abi.extern_token.span.start().line, "extern block"));
        visit::visit_item_foreign_mod(self, node);
    }
}

/// Parses `source`, or returns the finding that says why it does not parse.
pub(crate) fn parse_source(source: &SourceFile, rule: &str) -> Result<syn::File, Finding> {
    syn::parse_file(&source.text).map_err(|error| {
        Finding::new(
            rule,
            format!("{}:{}", source.path, error.span().start().line),
            format!("the file does not parse: {error}"),
        )
    })
}

fn normalize(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

impl UnsafeEntry {
    fn covers(&self, source: &SourceFile) -> bool {
        let module = self.module.replace("::", "/");
        source.crate_name() == Some(self.crate_name.as_str())
            && source.path_in_crate().is_some_and(|path| {
                path == format!("src/{module}.rs") || path.starts_with(&format!("src/{module}/"))
            })
    }
}

/// Unlisted `dyn` and `unsafe` uses and stale entries, given the parsed sources of the workspace.
#[must_use]
pub fn allowlist_findings(sources: &[SourceFile], allowlist: &Allowlist) -> Vec<Finding> {
    let (parsed, unparsable): (Vec<_>, Vec<_>) = sources
        .iter()
        .map(|source| {
            parse_source(source, "allowlist: unparsable file").map(|file| {
                let mut uses = Uses {
                    dyns: Vec::new(),
                    unsafes: Vec::new(),
                };
                uses.visit_file(&file);
                (source, uses)
            })
        })
        .partition(Result::is_ok);
    let parsed: Vec<(&SourceFile, Uses)> = parsed.into_iter().flatten().collect();
    let dyn_matches = |entry: &DynEntry, source: &SourceFile, text: &str| {
        entry.path == source.path && normalize(&entry.trait_object) == normalize(text)
    };

    let unlisted_dyn =
        parsed.iter().flat_map(|(source, uses)| {
            uses.dyns
            .iter()
            .filter(|(_, text)| !allowlist.dyn_entries.iter().any(|e| dyn_matches(e, source, text)))
            .map(|(line, text)| {
                Finding::new(
                    "allowlist: unlisted dyn",
                    format!("{}:{line}", source.path),
                    format!(
                        "`{text}` is not in allowlist.toml; use generics (Principle II), or add a \
                         reviewed [[dyn]] entry"
                    ),
                )
            })
        });
    let unlisted_unsafe = parsed
        .iter()
        .filter(|(source, _)| !allowlist.unsafe_entries.iter().any(|e| e.covers(source)))
        .flat_map(|(source, uses)| {
            uses.unsafes.iter().map(|(line, kind)| {
                Finding::new(
                    "allowlist: unlisted unsafe",
                    format!("{}:{line}", source.path),
                    format!(
                        "{kind} outside every [[unsafe]] module in allowlist.toml; remove it \
                         (Principle XIV), or add a reviewed [[unsafe]] entry"
                    ),
                )
            })
        });
    let stale_dyn = allowlist
        .dyn_entries
        .iter()
        .filter(|entry| {
            !parsed.iter().any(|(source, uses)| {
                uses.dyns
                    .iter()
                    .any(|(_, text)| dyn_matches(entry, source, text))
            })
        })
        .map(|e| {
            stale(&format!(
                "[[dyn]] path = \"{}\", trait_object = \"{}\"",
                e.path, e.trait_object
            ))
        });
    let stale_unsafe = allowlist
        .unsafe_entries
        .iter()
        .filter(|entry| {
            !parsed
                .iter()
                .any(|(source, uses)| !uses.unsafes.is_empty() && entry.covers(source))
        })
        .map(|e| {
            stale(&format!(
                "[[unsafe]] crate = \"{}\", module = \"{}\"",
                e.crate_name, e.module
            ))
        });
    unparsable
        .into_iter()
        .filter_map(Result::err)
        .chain(unlisted_dyn)
        .chain(unlisted_unsafe)
        .chain(stale_dyn)
        .chain(stale_unsafe)
        .collect()
}

fn stale(entry: &str) -> Finding {
    Finding::new(
        "allowlist: stale entry",
        format!("{FILE} {entry}"),
        "the entry matches no use in the workspace; remove it",
    )
}

/// Reads and parses `allowlist.toml` at `root`.
fn read_allowlist(root: &Path) -> Result<Allowlist, Vec<Finding>> {
    let text = fs::read_to_string(root.join(FILE)).map_err(|error| {
        vec![Finding::new(
            "allowlist: missing file",
            FILE,
            format!("could not be read: {error}; the repository root must have one"),
        )]
    })?;
    parse_allowlist(&text, root)
}

/// The `allowlist` guardrail.
pub(crate) fn guardrail(root: &Path) -> Outcome {
    let findings = read_allowlist(root).and_then(|allowlist| {
        read_workspace(root).map(|files| allowlist_findings(&files.sources, &allowlist))
    });
    Outcome::from_findings(findings.unwrap_or_else(|findings| findings))
}

/// The `miri` guardrail: not applicable until `allowlist.toml` has an `[[unsafe]]` entry, then
/// failed until a Miri run is implemented (research R11).
pub(crate) fn miri(root: &Path) -> Outcome {
    match read_allowlist(root) {
        Err(findings) => Outcome::from_findings(findings),
        Ok(allowlist) if allowlist.unsafe_entries.is_empty() => {
            Outcome::NotApplicable("no [[unsafe]] entries in allowlist.toml".to_owned())
        }
        Ok(_) => Outcome::failed(Finding::new(
            "miri: not implemented",
            FILE,
            "allowlist.toml has [[unsafe]] entries, but the Miri run is not implemented yet; the \
             feature that adds unsafe code must add it (research R11)",
        )),
    }
}
