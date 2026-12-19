//! What keeps the request path free of models (Principle VI; specs/018-server-runtime research
//! R13): the rules of `request-path.toml`, checked on the graph of crates and on the graph of
//! modules.
//!
//! The graph of modules follows names: imports, full paths, renamed and glob imports, and paths
//! inside macros. Where a name could mean two things, both are followed.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use serde::Deserialize;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

use crate::allowlist::parse_source;
use crate::report::Finding;
use crate::workspace::SourceFile;

/// The request path shipped with `xtask` (`crates/xtask/request-path.toml`).
pub const REQUEST_PATH: &str = include_str!("../request-path.toml");

/// Where a workspace holds [`REQUEST_PATH`].
const FILE: &str = "crates/xtask/request-path.toml";
const GRAPH_RULE: &str = "dependency-graph: request path";
const SOURCE_RULE: &str = "source-rules: request path";

/// What answers requests, and the names of what it must never reach.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestPath {
    /// The workspace crates that a request runs through.
    pub crates: BTreeSet<String>,
    /// The modules and crates where a request's code starts, as Rust paths.
    pub roots: BTreeSet<String>,
    /// The modules of the model gateway, as Rust paths.
    pub gateway_modules: BTreeSet<String>,
    /// The crates of the model gateway.
    pub gateway_crates: BTreeSet<String>,
}

/// Parses `request-path.toml`.
///
/// # Errors
///
/// A finding for invalid TOML, or an unknown or missing key.
pub fn parse_request_path(text: &str) -> Result<RequestPath, Vec<Finding>> {
    toml::from_str(text).map_err(|error| {
        vec![Finding::new(
            "request path",
            "request-path.toml",
            error.to_string(),
        )]
    })
}

/// The request path of the workspace at `root`, or the shipped one if the workspace has no such
/// file, and whether it has.
pub(crate) fn read_request_path(root: &Path) -> Result<(RequestPath, bool), Vec<Finding>> {
    let own = fs::read_to_string(root.join(FILE)).ok();
    parse_request_path(own.as_deref().unwrap_or(REQUEST_PATH)).map(|path| (path, own.is_some()))
}

/// The finding for the way `way`, through crates, from the request path to a model.
pub(crate) fn crate_finding(way: &[&str]) -> Finding {
    Finding::new(
        GRAPH_RULE,
        way.join(" -> "),
        "code that answers visitors' requests must not reach a model (Principle VI); call models \
         only from administration and background work",
    )
}

/// Every way from a root of the request path to a module of the model gateway: one finding for each
/// gateway module and root.
#[must_use]
pub fn request_path_source_findings(sources: &[SourceFile], path: &RequestPath) -> Vec<Finding> {
    let graph = ModuleGraph::read(sources, &path.gateway_modules);
    path.roots
        .iter()
        .flat_map(|root| graph.ways(root, &path.gateway_modules))
        .collect()
}

/// The crates and roots of `path` that the workspace does not have, so that renaming one does not
/// switch the rule off.
#[must_use]
pub fn unmatched_request_path_names(sources: &[SourceFile], path: &RequestPath) -> Vec<Finding> {
    let graph = ModuleGraph::read(sources, &BTreeSet::new());
    let crates = path.crates.iter().filter(|name| {
        !sources
            .iter()
            .any(|source| source.crate_name() == Some(name.as_str()))
    });
    let roots = path
        .roots
        .iter()
        .filter(|root| !graph.modules.contains(*root));
    crates
        .chain(roots)
        .map(|name| {
            Finding::new(
                SOURCE_RULE,
                format!("{FILE}: {name}"),
                "the workspace has no such crate or module; name what took its place",
            )
        })
        .collect()
}

/// A path written in a module.
struct Reference {
    line: usize,
    segments: Vec<String>,
    import: Option<Import>,
}

/// What a path of a `use` brings into its module.
enum Import {
    Name(String),
    Everything,
}

/// The modules declared in one file, and the paths written in each.
struct Collector {
    current: String,
    modules: BTreeSet<String>,
    found: Vec<(String, Reference)>,
}

impl Collector {
    fn add(&mut self, line: usize, segments: Vec<String>, import: Option<Import>) {
        self.found.push((
            self.current.clone(),
            Reference {
                line,
                segments,
                import,
            },
        ));
    }

    /// Adds every path of a `use`, with the segments before `tree` in `prefix`.
    fn add_use(&mut self, prefix: &[String], tree: &syn::UseTree) {
        let with = |ident: &syn::Ident| {
            // `self` at the end of a group names the module before it.
            let last = (prefix.is_empty() || ident != "self").then(|| ident.to_string());
            prefix.iter().cloned().chain(last).collect::<Vec<_>>()
        };
        match tree {
            syn::UseTree::Path(path) => self.add_use(&with(&path.ident), &path.tree),
            syn::UseTree::Group(group) => {
                for tree in &group.items {
                    self.add_use(prefix, tree);
                }
            }
            syn::UseTree::Name(name) => {
                let segments = with(&name.ident);
                let import = segments.last().cloned().map(Import::Name);
                self.add(name.ident.span().start().line, segments, import);
            }
            syn::UseTree::Rename(rename) => self.add(
                rename.ident.span().start().line,
                with(&rename.ident),
                Some(Import::Name(rename.rename.to_string())),
            ),
            syn::UseTree::Glob(glob) => self.add(
                glob.star_token.span().start().line,
                prefix.to_vec(),
                Some(Import::Everything),
            ),
        }
    }

    /// Adds every `a::b` in the tokens of a macro.
    fn add_tokens(&mut self, tokens: TokenStream) {
        let mut segments: Vec<String> = Vec::new();
        let mut line = 0;
        let mut colons = 0;
        for tree in tokens {
            match tree {
                TokenTree::Ident(ident) => {
                    if colons != 2 {
                        self.add(line, std::mem::take(&mut segments), None);
                        line = ident.span().start().line;
                    }
                    segments.push(ident.to_string());
                    colons = 0;
                }
                TokenTree::Punct(punct) if punct.as_char() == ':' => colons += 1,
                TokenTree::Group(group) => {
                    self.add_tokens(group.stream());
                    colons = 0;
                }
                TokenTree::Punct(_) | TokenTree::Literal(_) => colons = 0,
            }
        }
        self.add(line, segments, None);
    }
}

impl<'ast> Visit<'ast> for Collector {
    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        let inner = format!("{}::{}", self.current, item.ident);
        let outer = std::mem::replace(&mut self.current, inner.clone());
        self.modules.insert(inner);
        visit::visit_item_mod(self, item);
        self.current = outer;
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.add_use(&[], &item.tree);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let segments: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
        let line = path
            .segments
            .iter()
            .map(|s| s.ident.span().start().line)
            .min()
            .unwrap_or_default();
        self.add(line, segments, None);
        visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.add_tokens(mac.tokens.clone());
        visit::visit_macro(self, mac);
    }
}

/// Names brought into each module by its imports: a name or a glob (an empty name), and the module
/// it leads to.
type Imports = BTreeMap<String, BTreeSet<(String, String)>>;

/// The modules of the workspace, named `crate_name::module`, and what each one names.
struct ModuleGraph {
    modules: BTreeSet<String>,
    /// For each module, the modules it names, and where.
    edges: BTreeMap<String, BTreeMap<String, String>>,
}

impl ModuleGraph {
    /// Reads the library code of `sources`; `known` are modules that exist even if no file says so.
    /// A file that does not parse is skipped, as the other source rules report it.
    fn read(sources: &[SourceFile], known: &BTreeSet<String>) -> Self {
        let files: Vec<(&SourceFile, Collector)> = sources
            .iter()
            .filter_map(|source| {
                let module = module_of(source)?;
                let file = parse_source(source, SOURCE_RULE).ok()?;
                let mut collector = Collector {
                    current: module.clone(),
                    modules: BTreeSet::from([module]),
                    found: Vec::new(),
                };
                collector.visit_file(&file);
                Some((source, collector))
            })
            .collect();
        let modules: BTreeSet<String> = files
            .iter()
            .flat_map(|(_, collector)| collector.modules.iter())
            .chain(known)
            // A crate is a module too, whether or not its first file was read.
            .flat_map(|module| [module.as_str(), module.split("::").next().unwrap_or(module)])
            .map(str::to_owned)
            .collect();
        // An import can go through a name that another one brings in, so names are looked up again
        // with the first result.
        let first = imports(&files, &modules, &Imports::new());
        let imports = imports(&files, &modules, &first);
        let mut edges: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (source, collector) in &files {
            for (from, reference) in &collector.found {
                for to in resolve(from, &reference.segments, &modules, &imports) {
                    edges
                        .entry(from.clone())
                        .or_default()
                        .entry(to)
                        .or_insert_with(|| format!("{}:{}", source.path, reference.line));
                }
            }
        }
        Self { modules, edges }
    }

    /// The shortest way from `root`, or a module below it, to each of `targets`.
    fn ways(&self, root: &str, targets: &BTreeSet<String>) -> Vec<Finding> {
        let mut ways: BTreeMap<&String, Vec<&str>> = BTreeMap::new();
        let mut queue: VecDeque<&String> = VecDeque::new();
        for start in self.modules.iter().filter(|module| is_in(module, root)) {
            ways.insert(start, vec![start]);
            queue.push_back(start);
        }
        let mut found = Vec::new();
        while let Some(module) = queue.pop_front() {
            for (next, place) in self.edges.get(module).into_iter().flatten() {
                if ways.contains_key(next) {
                    continue;
                }
                let way: Vec<&str> = ways
                    .get(module)
                    .into_iter()
                    .flatten()
                    .copied()
                    .chain([next.as_str()])
                    .collect();
                if targets.iter().any(|target| is_in(next, target)) {
                    found.push(Finding::new(
                        SOURCE_RULE,
                        place,
                        format!(
                            "the request path reaches the model gateway: {} (Principle VI); answer \
                             requests without a model",
                            way.join(" -> ")
                        ),
                    ));
                }
                ways.insert(next, way);
                queue.push_back(next);
            }
        }
        found
    }
}

/// Whether `module` is `root` or below it.
fn is_in(module: &str, root: &str) -> bool {
    module
        .strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

/// The module a library file holds: `crates/adapter-http/src/a/b.rs` is `adapter_http::a::b`.
fn module_of(source: &SourceFile) -> Option<String> {
    let name = source
        .crate_name()
        .filter(|_| source.is_library_code())?
        .replace('-', "_");
    source
        .path_in_crate()
        .and_then(|path| path.strip_prefix("src/"))
        .and_then(|path| path.strip_suffix(".rs"))
        .map(|inside| inside.strip_suffix("/mod").unwrap_or(inside))
        .map(|inside| {
            if inside == "lib" {
                name
            } else {
                format!("{name}::{}", inside.replace('/', "::"))
            }
        })
}

fn imports(
    files: &[(&SourceFile, Collector)],
    modules: &BTreeSet<String>,
    known: &Imports,
) -> Imports {
    let mut imports = Imports::new();
    for (from, reference) in files.iter().flat_map(|(_, collector)| &collector.found) {
        let name = match &reference.import {
            Some(Import::Name(name)) => name.clone(),
            Some(Import::Everything) => String::new(),
            None => continue,
        };
        for to in resolve(from, &reference.segments, modules, known) {
            imports
                .entry(from.clone())
                .or_default()
                .insert((name.clone(), to));
        }
    }
    imports
}

/// Every module that `segments`, written in the module `from`, can lead to: the deepest module each
/// reading of its first segment gives.
fn resolve(
    from: &str,
    segments: &[String],
    modules: &BTreeSet<String>,
    imports: &Imports,
) -> BTreeSet<String> {
    let Some((first, rest)) = segments.split_first() else {
        return BTreeSet::new();
    };
    let parent = |module: &str| {
        module
            .rsplit_once("::")
            .map_or(module, |(parent, _)| parent)
            .to_owned()
    };
    let root = from.split("::").next().unwrap_or(from).to_owned();
    let starts: Vec<String> = match first.as_str() {
        "crate" => vec![root],
        "self" => vec![from.to_owned()],
        "super" => vec![parent(from)],
        name => {
            let brought = imports.get(from).into_iter().flatten();
            brought
                .filter_map(|(as_name, module)| match as_name.as_str() {
                    "" => Some(format!("{module}::{name}")),
                    _ => (as_name == name).then(|| module.clone()),
                })
                .chain([format!("{from}::{name}"), name.to_owned()])
                .filter(|module| modules.contains(module))
                .collect()
        }
    };
    starts
        .into_iter()
        .map(|start| {
            rest.iter()
                .try_fold(start, |module, segment| {
                    let next = if segment == "super" {
                        parent(&module)
                    } else {
                        format!("{module}::{segment}")
                    };
                    if modules.contains(&next) {
                        Ok(next)
                    } else {
                        Err(module)
                    }
                })
                .unwrap_or_else(|deepest| deepest)
        })
        .collect()
}
