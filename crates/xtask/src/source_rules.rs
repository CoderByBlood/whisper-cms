//! The `source-rules` guardrail: no test modules in `src/`, no target-specific code in the core, nothing
//! there that changes behind a shared reference, no coverage exclusions (research R5), no way from the request path to a model, and an
//! `AssemblyScript` SDK whose every export is documented and reached by its fixture plugins
//! (specs/024-extension-sdk research R17), and that both SDKs repeat what the host decides as it is.

use std::fs;
use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

use crate::allowlist::parse_source;
use crate::report::{Finding, Outcome};
use crate::request_path::{
    read_request_path, request_path_source_findings, unmatched_request_path_names,
};
use crate::workspace::{ConfigFile, SourceFile, is_workflow, read_error, read_workspace};

const CORE_CRATES: [&str; 2] = ["domain", "application"];
const TARGET_IDENTS: [&str; 2] = ["unix", "windows"];
/// Crates whose error types are untyped catch-alls (research R11 of feature 03).
const UNTYPED_ERROR_CRATES: [&str; 3] = ["anyhow", "eyre", "color_eyre"];
/// Types whose values change behind a shared reference. Those that are filled once, and are the same from then
/// on, such as `OnceLock`, are not among them. Every `Atomic…` is one too.
const SHARED_STATE: [&str; 7] = [
    "Mutex",
    "RwLock",
    "ReentrantLock",
    "Condvar",
    "RefCell",
    "Cell",
    "UnsafeCell",
];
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
    /// Something that can change behind a shared reference.
    SharedState { line: usize, what: String },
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

    fn visit_ident(&mut self, ident: &'ast syn::Ident) {
        let name = ident.to_string();
        if SHARED_STATE.contains(&name.as_str()) || is_atomic(&name) {
            self.shared(ident, name);
        }
    }

    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        if matches!(item.mutability, syn::StaticMutability::Mut(_)) {
            self.shared(&item.ident, "static mut".to_owned());
        }
        visit::visit_item_static(self, item);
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
        if let Some(last) = mac.path.segments.last()
            && last.ident == "thread_local"
        {
            self.shared(&last.ident, "thread_local!".to_owned());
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
    /// Records `what`, named at `ident`, which can change behind a shared reference.
    fn shared(&mut self, ident: &syn::Ident, what: String) {
        let line = ident.span().start().line;
        self.0.push(Use::SharedState { line, what });
    }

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

/// Whether `name` is one of the standard library's atomic types.
fn is_atomic(name: &str) -> bool {
    let rest = name.strip_prefix("Atomic");
    rest.is_some_and(|rest| rest.starts_with(['U', 'I']) || matches!(rest, "" | "Bool" | "Ptr"))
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
                             errors with `thiserror` (see docs/contributing/observability.md)"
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
                             docs/contributing/observability.md)"
                        ),
                    )
                })
                .into_iter()
                .collect(),
            Use::SharedState { line, what } => (in_core && in_src)
                .then(|| {
                    Finding::new(
                        "source-rules: shared state in the core",
                        at(line),
                        format!(
                            "`{what}` changes behind a shared reference, which domain and application \
                             may not do (Principle XV); let an adapter keep it, behind a port such as \
                             `application::shared::Shared`"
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

/// Where the `AssemblyScript` SDK's sources are.
const ASSEMBLYSCRIPT_SDK: &str = "sdk/assemblyscript/assembly";
/// Where its fixture plugins are, each with its sources in `assembly/`.
const ASSEMBLYSCRIPT_FIXTURES: &str = "crates/whisper/tests/fixtures/sdk/assemblyscript";
/// The file whose exports are what plugins use.
const ASSEMBLYSCRIPT_INDEX: &str = "index.ts";
/// The other files whose exports are what plugins use, but for those that the entry calls.
const ASSEMBLYSCRIPT_USED: [&str; 4] = ["endpoint.ts", "service.ts", "setting.ts", "sitemap.ts"];
/// Where what endpoints may answer is decided, and the two that repeat it for plugins.
const ENDPOINT_ANSWERS: [&str; 3] = [
    "crates/domain/src/endpoint/answer.rs",
    "crates/sdk/src/answer.rs",
    "sdk/assemblyscript/assembly/endpoint.ts",
];
/// Where calls to services are decided, and the two that repeat it for plugins.
const SERVICE_CALLS: [&str; 3] = [
    "crates/domain/src/service/call.rs",
    "crates/sdk/src/service.rs",
    "sdk/assemblyscript/assembly/service.ts",
];
/// Where the failures of calls to services are decided.
const SERVICE_FAILURES: &str = "crates/domain/src/service/outcome.rs";
/// Where the types of settings are decided, but for colours, which only settings have, and where they are, and
/// the one that repeats the names of all.
const SETTING_TYPES: [&str; 3] = [
    "crates/domain/src/content/field.rs",
    "crates/domain/src/setting/kind.rs",
    "crates/sdk/src/setting.rs",
];
/// Where what reading a setting gives besides its value is decided, and the two that repeat it for plugins.
const SETTING_RESULTS: [&str; 3] = [
    "crates/adapter-sandbox/src",
    "crates/sdk/src/setting.rs",
    "sdk/assemblyscript/assembly/setting.ts",
];
/// The file whose exports only the entry uses that the build generates, so every build reaches them.
const ASSEMBLYSCRIPT_ENTRY: &str = "entry.ts";
/// The words that can come before the name in a declaration that is exported.
const DECLARATIONS: [&str; 7] = [
    "declare ",
    "const ",
    "let ",
    "function ",
    "class ",
    "enum ",
    "namespace ",
];

/// What no coverage tool measures in the `AssemblyScript` SDK, checked instead (research R17).
/// Every export in `sdk` (its sources), and every value of an enumeration that is exported, has a
/// documentation comment, `/** … */`, above it and its decorators. Every name that plugins can use is named
/// in one of `fixtures` (the sources of its fixture plugins, with those that the build writes), as a whole
/// word: the exports of `index.ts`, `endpoint.ts`, `service.ts`, `setting.ts`, and `sitemap.ts`, and the members of the namespaces of every source. So is every method of a class that is exported, but not those that the SDK itself
/// calls, such as the one that writes a value for the host, nor those that only the generated entry calls.
#[must_use]
pub fn assemblyscript_findings(sdk: &[ConfigFile], fixtures: &[ConfigFile]) -> Vec<Finding> {
    sdk.iter()
        .flat_map(|file| {
            let lines: Vec<&str> = file.text.lines().collect();
            let name = file.path.rsplit('/').next();
            let used = name.is_some_and(|name| ASSEMBLYSCRIPT_USED.contains(&name));
            let index = used || name == Some(ASSEMBLYSCRIPT_INDEX);
            let entry = name == Some(ASSEMBLYSCRIPT_ENTRY);
            let at = |line: usize| format!("{}:{}", file.path, line + 1);
            let methods = methods(&lines);
            let undocumented = lines
                .iter()
                .enumerate()
                .filter(|(_, line)| declared(line).is_some())
                .map(|(number, _)| number)
                .chain(methods.iter().map(|(number, _)| *number))
                .chain(values(&lines))
                .filter(|number| !documented(&lines, *number))
                .map(|number| {
                    Finding::new(
                        "source-rules: undocumented AssemblyScript export",
                        at(number),
                        "every export of the AssemblyScript SDK has a documentation comment, \
                         `/** … */` (specs/024-extension-sdk research R17)",
                    )
                })
                .collect::<Vec<_>>();
            let called = |name: &str| {
                let call = format!(".{name}(");
                sdk.iter().any(|source| source.text.contains(&call))
            };
            let methods = methods.into_iter().filter(|(_, name)| !entry && !called(name));
            let entry_calls = |name: &str| {
                let call = format!("{name}(");
                sdk.iter().any(|source| {
                    source.path.ends_with(ASSEMBLYSCRIPT_ENTRY) && source.text.contains(&call)
                })
            };
            let unnamed = usable(&lines, index)
                .into_iter()
                .filter(|(_, name)| !used || !entry_calls(name))
                .chain(methods.map(|(number, name)| (number, name.to_owned())))
                .filter(|(_, name)| !fixtures.iter().any(|fixture| names(&fixture.text, name)))
                .map(|(number, name)| {
                    Finding::new(
                        "source-rules: AssemblyScript export in no fixture",
                        at(number),
                        format!(
                            "`{name}` is named in no fixture plugin under {ASSEMBLYSCRIPT_FIXTURES}; \
                             use it in one, so that the tests reach it (specs/024-extension-sdk \
                             research R17)"
                        ),
                    )
                })
                .collect::<Vec<_>>();
            undocumented.into_iter().chain(unnamed)
        })
        .collect()
}

/// The first words of a part of a source, and its end.
type Between = (&'static str, &'static str);

/// Where what endpoints may answer is written, from its first words to its end, in `domain` and in the
/// Rust SDK, and in the `AssemblyScript` SDK if that has it: the host checks the rest for plugins.
const ENDPOINT_LISTS: [(&str, [Option<Between>; 3]); 5] = [
    (
        "types",
        [
            Some(("fn as_str", "\n    }")),
            Some(("fn as_str", "\n    }")),
            Some(("const TYPES", "];")),
        ],
    ),
    (
        "headers",
        [
            Some(("const NAMES", "];")),
            Some(("impl EndpointHeader", "\n}")),
            Some(("const HEADERS", "];")),
        ],
    ),
    (
        "statuses",
        [
            Some(("const STATUSES", "];")),
            Some(("const STATUSES", "];")),
            None,
        ],
    ),
    (
        "statuses of redirects",
        [
            Some(("const REDIRECTS", "];")),
            Some(("const REDIRECTS", "];")),
            None,
        ],
    ),
    (
        "largest content",
        [
            Some(("const CONTENT", ";")),
            Some(("const CONTENT", ";")),
            None,
        ],
    ),
];

/// Whether both SDKs know the same types, headers, statuses, and largest content of endpoints as the host,
/// whose `domain` checks them (specs/027-plugin-endpoints SC-009). `files` are the sources in the order of
/// `domain`, the Rust SDK, and the `AssemblyScript` SDK. What is no longer found is a finding too.
#[must_use]
pub fn endpoint_findings(files: [&str; 3]) -> Vec<Finding> {
    let [domain, ..] = files;
    // The one status without content stands alone in `domain`.
    let empty = part(domain, "const EMPTY", ";").map_or_default(items);
    ENDPOINT_LISTS
        .iter()
        .flat_map(|(what, places)| {
            let lists: Vec<_> = places
                .iter()
                .zip(files)
                .zip(ENDPOINT_ANSWERS)
                .filter_map(|((place, text), path)| {
                    let (start, end) = (*place)?;
                    let mut list = part(text, start, end).map_or_default(items);
                    if *what == "statuses" && path == ENDPOINT_ANSWERS[0] {
                        list.extend(empty.iter().cloned());
                    }
                    list.sort();
                    Some((path, list))
                })
                .collect();
            let what = format!("the {what} of endpoints");
            differing(&what, lists, "specs/027-plugin-endpoints SC-009")
        })
        .collect()
}

/// A finding for each of `lists`, by the paths of their files, that is empty or is not the first, which is
/// the host's. `rule` says why they are the same.
fn differing(what: &str, lists: Vec<(&str, Vec<String>)>, rule: &str) -> Vec<Finding> {
    let (host, known) = lists.first().cloned().unwrap_or_default();
    let differ = |(_, list): &(&str, Vec<String>)| list.is_empty() || *list != known;
    let finding = |(path, _): (&str, Vec<String>)| {
        Finding::new(
            "source-rules: an SDK that differs from the host",
            path,
            format!(
                "{what} are not found here, or are not those of `{host}`; change both SDKs with the \
                 host ({rule})"
            ),
        )
    };
    lists.into_iter().filter(differ).map(finding).collect()
}

/// What is the same for calls to services in `domain` and in both SDKs: for each file, the first words of
/// the part that has it, of the list in that part, and of what follows the list.
const SERVICE_LISTS: [(&str, [[&str; 3]; 3]); 4] = [
    (
        "methods",
        [
            ["impl ServiceMethod", "fn as_str", "\n    }"],
            ["impl ServiceRequest", "const METHODS", ";\n"],
            ["class ServiceRequest", "static get(", "header("],
        ],
    ),
    (
        "refusals",
        [
            ["impl CallRefusal", "fn as_str", "\n    }"],
            ["impl CallRefusal", "fn name(", "\n    }"],
            ["const REFUSALS", "=", "];"],
        ],
    ),
    (
        "numbers of refusals",
        [
            ["impl CallRefusal", "fn code", "\n    }"],
            ["impl CallRefusal", "fn number", "\n    }"],
            ["enum CallRefusal", "{", "\n}"],
        ],
    ),
    (
        "failures",
        [
            ["impl CallFailure", "fn as_str", "\n    }"],
            ["impl CallFailure", "fn name(", "\n    }"],
            ["const FAILURES", "=", "];"],
        ],
    ),
];

/// Whether both SDKs know the same methods, refusals, and failures of calls to services as the host, in the
/// same order (specs/028-outbound-network SC-009). The SDKs have no limits of their own: the host checks
/// them. `files` are the sources in the order of `domain`, the Rust SDK, and the `AssemblyScript` SDK. What
/// is no longer found is a finding too.
#[must_use]
pub fn service_findings(files: [&str; 3]) -> Vec<Finding> {
    // What an SDK says of no refusal, and of what a later host may add.
    let is_own = |item: &String| matches!(&**item, "none" | "other");
    SERVICE_LISTS
        .iter()
        .flat_map(|(what, places)| {
            let lists = places.iter().zip(files).zip(SERVICE_CALLS);
            let lists = lists.map(|(([within, start, end], text), path)| {
                let after = text.split_once(within).map_or("", |(_, after)| after);
                let found = part(after, start, end).unwrap_or_default();
                let mut list = if *what == "numbers of refusals" {
                    negative(found)
                } else {
                    items(found)
                };
                list.retain(|item| !is_own(item));
                (path, list)
            });
            let what = format!("the {what} of calls to services");
            differing(&what, lists.collect(), "specs/028-outbound-network SC-009")
        })
        .collect()
}

/// Whether the Rust SDK has the types of settings that the host has, and both SDKs read the same results as it
/// gives (specs/029-extension-configuration SC-009). The build judges the rules and limits of settings with
/// the host's own code, and writes the classes of the `AssemblyScript` SDK from the host's types, so the SDKs
/// repeat neither. `types` are the sources of [`SETTING_TYPES`], and `results` those of [`SETTING_RESULTS`].
/// What is no longer found is a finding too.
#[must_use]
pub fn setting_findings(types: [&str; 3], results: [&str; 3]) -> Vec<Finding> {
    let rule = "specs/029-extension-configuration SC-009";
    let [fields, own, sdk] = types;
    let within = |text, first: &str| part(text, first, "\n}").unwrap_or_default().to_owned();
    let names = |text: &str| part(text, "fn as_str", "\n    }").map_or_default(items);
    let mut host = names(&within(fields, "impl FieldType {"));
    host.extend(names(&within(own, "impl SettingType {")));
    // The one type of fields that settings do not have.
    host.retain(|name| name != "reference");
    host.sort();
    let mut known: Vec<_> = within(sdk, "pub mod types {")
        .lines()
        .filter_map(|line| line.trim().strip_prefix("pub type "))
        .filter_map(|line| line.split_once(' ').map(|(name, _)| name.to_owned()))
        .collect();
    known.sort();
    let [_, path, rust] = SETTING_TYPES;
    let types = differing(
        "the types of settings",
        vec![(path, host), (rust, known)],
        rule,
    );
    let number = |text: &str, name: &str| {
        part(text, &format!("const {name}: i32 ="), ";").map(str::to_owned)
    };
    let results = SETTING_RESULTS.iter().zip(results).zip([
        ["NOT_GRANTED", "NO_VALUE"],
        ["DENIED", "NONE"],
        ["DENIED", "NONE"],
    ]);
    let results = results.map(|((path, text), names)| {
        let found: Option<Vec<_>> = names.iter().map(|name| number(text, name)).collect();
        (*path, found.unwrap_or_default())
    });
    let results = differing("the results of reading settings", results.collect(), rule);
    types.into_iter().chain(results).collect()
}

/// The negative numbers in `part`.
fn negative(part: &str) -> Vec<String> {
    part.split(|c: char| c != '-' && !c.is_ascii_digit())
        .filter(|word| word.parse::<i32>().is_ok_and(|number| number < 0))
        .map(str::to_owned)
        .collect()
}

/// What `text` has between its first `start` and the `end` after that.
fn part<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let (_, after) = text.split_once(start)?;
    after.split_once(end).map(|(part, _)| part)
}

/// The texts in quotes in `part`, or else the numbers and signs after its `=`.
fn items(part: &str) -> Vec<String> {
    let quoted: Vec<String> = part
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    if quoted.is_empty() {
        let value = part.split_once('=').map_or("", |(_, value)| value);
        value
            .split([',', '[', ' ', '\n'])
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect()
    } else {
        quoted
    }
}

/// The name that `line` exports, if it is a declaration that is exported, and not a list.
fn declared(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix("export ")?;
    if rest.starts_with('{') {
        return None;
    }
    let rest = rest.strip_prefix("declare ").unwrap_or(rest);
    let rest = DECLARATIONS
        .iter()
        .find_map(|word| rest.strip_prefix(word))
        .unwrap_or(rest);
    let end = rest.find(|c: char| !is_identifier(c)).unwrap_or(rest.len());
    Some(&rest[..end])
}

/// The lines of the values of the exported enumerations in `lines`, which are formatted as classes are.
fn values(lines: &[&str]) -> Vec<usize> {
    let mut exported = false;
    let mut found = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        if !line.starts_with([' ', '}']) && !line.is_empty() {
            exported = line.starts_with("export enum ");
        }
        let value = line.strip_prefix("  ").filter(|_| exported);
        found.extend(
            value
                .filter(|value| value.starts_with(is_identifier))
                .map(|_| number),
        );
    }
    found
}

/// The methods of the exported classes in `lines` that others may call, each with its line. The
/// formatting of the SDK has a class at the start of a line, and its members two spaces in.
fn methods<'a>(lines: &[&'a str]) -> Vec<(usize, &'a str)> {
    let mut exported = false;
    let mut found = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        if !line.starts_with([' ', '}']) && !line.is_empty() {
            exported = line.starts_with("export class ");
        }
        let member = line.strip_prefix("  ").filter(|_| exported);
        let member = member.map(|member| member.strip_prefix("static ").unwrap_or(member));
        found.extend(member.and_then(method).map(|name| (number, name)));
    }
    found
}

/// The name of the method that `member` begins, if it is one that others may call.
fn method(member: &str) -> Option<&str> {
    member
        .split_once(['(', '<'])
        .map(|(name, _)| name)
        .filter(|name| {
            !name.is_empty() && *name != "constructor" && name.chars().all(is_identifier)
        })
}

/// Whether the declaration on line `number` of `lines` has a documentation comment above it and its
/// decorators.
fn documented(lines: &[&str], number: usize) -> bool {
    let mut above = lines
        .iter()
        .take(number)
        .rev()
        .map(|line| line.trim())
        .skip_while(|line| line.starts_with('@') || line.starts_with("// @ts-ignore"));
    above
        .next()
        .filter(|end| end.ends_with("*/"))
        .and_then(|end| {
            std::iter::once(end)
                .chain(above)
                .find(|line| line.contains("/*"))
        })
        .is_some_and(|start| start.starts_with("/**"))
}

/// The names that plugins can use in a source, each with its line: in `index.ts`, its exports, and
/// in every source, the members of its namespaces, which are indented.
fn usable(lines: &[&str], index: bool) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut listing = false;
    for (number, line) in lines.iter().enumerate() {
        let indented = line.starts_with(char::is_whitespace);
        if listing || (index && line.starts_with("export {")) {
            let list = line.strip_prefix("export {").unwrap_or(line);
            let list = list.split('}').next().unwrap_or_default();
            found.extend(
                list.split(',')
                    .filter_map(|item| item.split_whitespace().last())
                    .map(|name| (number, name.to_owned())),
            );
            listing = !line.contains('}');
        } else if let Some(name) = declared(line).filter(|_| index || indented) {
            found.push((number, name.to_owned()));
        }
    }
    found
}

/// Whether `text` has `name` as a whole word.
fn names(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text.get(..at).and_then(|text| text.chars().next_back());
        let after = text
            .get(at + name.len()..)
            .and_then(|text| text.chars().next());
        !before.is_some_and(is_identifier) && !after.is_some_and(is_identifier)
    })
}

fn is_identifier(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The TypeScript sources in `folder` under `root`, in the order of their names; none when there is
/// no such folder.
fn typescript(root: &Path, folder: &str) -> Vec<Result<ConfigFile, Finding>> {
    let mut paths: Vec<_> = fs::read_dir(root.join(folder))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ts"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let relative = format!("{folder}/{name}");
            fs::read_to_string(&path)
                .map(|text| ConfigFile::new(relative.clone(), text))
                .map_err(|error| read_error(&relative, &error))
        })
        .collect()
}

/// The findings of [`assemblyscript_findings`] for the workspace at `root`, or why its sources
/// cannot be read.
fn assemblyscript_guardrail(root: &Path) -> Vec<Finding> {
    let mut folders: Vec<String> = fs::read_dir(root.join(ASSEMBLYSCRIPT_FIXTURES))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != "node_modules")
        .map(|name| format!("{ASSEMBLYSCRIPT_FIXTURES}/{name}/assembly"))
        .collect();
    folders.sort();
    let sdk = typescript(root, ASSEMBLYSCRIPT_SDK);
    let fixtures = folders.iter().flat_map(|folder| typescript(root, folder));
    let (read, unreadable): (Vec<_>, Vec<_>) = sdk.into_iter().partition(Result::is_ok);
    let (fixtures, unreadable_fixtures): (Vec<_>, Vec<_>) = fixtures.partition(Result::is_ok);
    let errors: Vec<Finding> = unreadable
        .into_iter()
        .chain(unreadable_fixtures)
        .filter_map(Result::err)
        .collect();
    if errors.is_empty() {
        let sdk: Vec<ConfigFile> = read.into_iter().flatten().collect();
        let fixtures: Vec<ConfigFile> = fixtures.into_iter().flatten().collect();
        let mut findings = assemblyscript_findings(&sdk, &fixtures);
        let own = ENDPOINT_ANSWERS.map(|path| fs::read_to_string(root.join(path)));
        // Only a workspace whose host has endpoints is one whose SDKs need them.
        if own.first().is_some_and(Result::is_ok) {
            let own = own.map(Result::unwrap_or_default);
            findings.extend(endpoint_findings(own.each_ref().map(String::as_str)));
        }
        let own = SERVICE_CALLS.map(|path| fs::read_to_string(root.join(path)));
        if own.first().is_some_and(Result::is_ok) {
            let [mut host, rust, assemblyscript] = own.map(Result::unwrap_or_default);
            host += &fs::read_to_string(root.join(SERVICE_FAILURES)).unwrap_or_default();
            findings.extend(service_findings([&host, &rust, &assemblyscript]));
        }
        findings.extend(settings_guardrail(root));
        findings
    } else {
        errors
    }
}

/// The findings of [`setting_findings`] for the workspace at `root`, if its host has settings.
fn settings_guardrail(root: &Path) -> Vec<Finding> {
    let read = |path: &str| fs::read_to_string(root.join(path));
    let types = SETTING_TYPES.map(read);
    if types.get(1).is_none_or(Result::is_err) {
        return Vec::new();
    }
    let types = types.map(Result::unwrap_or_default);
    let results = SETTING_RESULTS.map(|path| {
        // The host has them in two files: of every capability, and of settings alone.
        let files = [
            path.to_owned(),
            format!("{path}/host.rs"),
            format!("{path}/settings.rs"),
        ];
        files.map(|path| read(&path).unwrap_or_default()).concat()
    });
    setting_findings(
        types.each_ref().map(String::as_str),
        results.each_ref().map(String::as_str),
    )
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
                    .chain(assemblyscript_guardrail(root))
                    .collect(),
            )
        }
        Err(findings) => Outcome::from_findings(findings),
    }
}
