//! The `dependency-graph` guardrail: allowed edges between workspace crates (data-model.md
//! *Workspace layout*) and banned crates reachable from the core (*Banned core crate list*).

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::Path;

use cargo_metadata::{DependencyKind, Metadata, MetadataCommand, Node, PackageId, TargetKind};
use serde::Deserialize;

use crate::report::{Finding, Outcome};
use crate::runner::{ToolError, ToolOutput, ToolRunner};

/// The banned core crate list shipped with `xtask` (`crates/xtask/banned-core-crates.toml`).
pub const BANNED_CORE_CRATES: &str = include_str!("../banned-core-crates.toml");

/// Why a crate is banned from the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// An async runtime.
    AsyncRuntime,
    /// Network or other I/O.
    Io,
    /// A web or service framework.
    Framework,
    /// A database or search engine.
    StorageEngine,
    /// A Git implementation.
    Git,
    /// A WebAssembly runtime.
    WasmRuntime,
    /// A telemetry subscriber, SDK, or exporter: only adapters and binaries set up telemetry
    /// output (FR-012 of feature 03).
    TelemetryBackend,
    /// A policy evaluator: only `adapter-policy` evaluates policies (feature 05, AD-046).
    PolicyEngine,
    /// A Markdown or HTML library: only `adapter-markup` reads markup (feature 16, AD-060).
    Markup,
}

impl Category {
    /// Every category.
    pub const ALL: [Self; 9] = [
        Self::AsyncRuntime,
        Self::Io,
        Self::Framework,
        Self::StorageEngine,
        Self::Git,
        Self::WasmRuntime,
        Self::TelemetryBackend,
        Self::PolicyEngine,
        Self::Markup,
    ];

    /// The category as written in `banned-core-crates.toml`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AsyncRuntime => "async-runtime",
            Self::Io => "io",
            Self::Framework => "framework",
            Self::StorageEngine => "storage-engine",
            Self::Git => "git",
            Self::WasmRuntime => "wasm-runtime",
            Self::TelemetryBackend => "telemetry-backend",
            Self::PolicyEngine => "policy-engine",
            Self::Markup => "markup",
        }
    }
}

/// Crates that `domain` and `application` must never reach (data-model.md
/// `Banned core crate list`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BannedList {
    crates: BTreeMap<String, Category>,
}

impl BannedList {
    /// The category of the banned crate `name`, if it is banned.
    #[must_use]
    pub fn category(&self, name: &str) -> Option<Category> {
        self.crates.get(name).copied()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BannedFile {
    #[serde(rename = "crate", default)]
    crates: Vec<BannedEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BannedEntry {
    name: String,
    category: String,
}

/// Parses `banned-core-crates.toml`.
///
/// # Errors
///
/// Findings for invalid TOML, an unknown category, a missing field, or a duplicate name.
pub fn parse_banned_list(text: &str) -> Result<BannedList, Vec<Finding>> {
    let rule = "dependency-graph: banned core crate list";
    let file: BannedFile = toml::from_str(text).map_err(|error| {
        vec![Finding::new(
            rule,
            "banned-core-crates.toml",
            error.to_string(),
        )]
    })?;
    let mut crates = BTreeMap::new();
    let findings: Vec<Finding> = file
        .crates
        .into_iter()
        .filter_map(|entry| {
            let location = format!(
                "banned-core-crates.toml [[crate]] name = \"{}\"",
                entry.name
            );
            let Some(category) = Category::ALL
                .into_iter()
                .find(|c| c.as_str() == entry.category)
            else {
                let known: Vec<&str> = Category::ALL.iter().map(|c| c.as_str()).collect();
                return Some(Finding::new(
                    rule,
                    location,
                    format!(
                        "unknown category `{}`; use one of: {}",
                        entry.category,
                        known.join(", ")
                    ),
                ));
            };
            crates.insert(entry.name, category).map(|_| {
                Finding::new(
                    rule,
                    location,
                    "the crate is listed more than once; keep one entry",
                )
            })
        })
        .collect();
    if findings.is_empty() {
        Ok(BannedList { crates })
    } else {
        Err(findings)
    }
}

/// The circle a workspace crate belongs to, from its name (data-model.md *Workspace layout*).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Domain,
    Application,
    Adapter,
    Binary,
    Testkit,
    Xtask,
}

impl Role {
    fn of(name: &str, is_binary: bool) -> Option<Self> {
        match name {
            "domain" => Some(Self::Domain),
            "application" => Some(Self::Application),
            "testkit" => Some(Self::Testkit),
            "xtask" => Some(Self::Xtask),
            _ if name.starts_with("adapter-") => Some(Self::Adapter),
            _ if is_binary => Some(Self::Binary),
            _ => None,
        }
    }

    /// The roles a crate of this role may depend on with an edge of `kind`: dev-dependencies may
    /// also use `testkit`, which no other edge may.
    fn allowed(self, kind: DependencyKind) -> Vec<Self> {
        let normal: &[Self] = match self {
            Self::Domain | Self::Xtask => &[],
            Self::Application => &[Self::Domain],
            Self::Adapter | Self::Testkit => &[Self::Domain, Self::Application],
            Self::Binary => &[Self::Domain, Self::Application, Self::Adapter],
        };
        let dev: &[Self] = if kind == DependencyKind::Development {
            &[Self::Testkit]
        } else {
            &[]
        };
        normal.iter().chain(dev).copied().collect()
    }
}

/// How each role is named in messages; `xtask` and binaries are never allowed dependencies.
const ROLE_NAMES: [(Role, &str); 4] = [
    (Role::Domain, "domain"),
    (Role::Application, "application"),
    (Role::Adapter, "adapter-*"),
    (Role::Testkit, "testkit"),
];

/// Disallowed edges between workspace crates and banned crates reachable from the core, from
/// `cargo metadata` output.
#[must_use]
pub fn dependency_graph_findings(metadata: &Metadata, banned: &BannedList) -> Vec<Finding> {
    let Some(resolve) = &metadata.resolve else {
        return vec![Finding::new(
            "dependency-graph: metadata",
            "cargo metadata",
            "the output has no resolved dependency graph; run it without `--no-deps`",
        )];
    };
    let names: HashMap<&PackageId, &str> = metadata
        .packages
        .iter()
        .map(|p| (&p.id, p.name.as_str()))
        .collect();
    let roles: HashMap<&PackageId, (&str, Option<Role>)> = metadata
        .workspace_packages()
        .into_iter()
        .map(|p| {
            let is_binary = p.targets.iter().any(|t| t.is_kind(TargetKind::Bin));
            (&p.id, (p.name.as_str(), Role::of(&p.name, is_binary)))
        })
        .collect();
    let nodes: HashMap<&PackageId, &Node> = resolve.nodes.iter().map(|n| (&n.id, n)).collect();
    let name_of = |id: &PackageId| names.get(id).copied().unwrap_or("?");

    let unknown = roles
        .values()
        .filter(|(_, role)| role.is_none())
        .map(|(name, _)| {
            Finding::new(
                "dependency-graph: crate outside the layout",
                (*name).to_owned(),
                "every workspace crate must be domain, application, testkit, xtask, an adapter-* \
                 library, or a binary (docs/engineering-standards.md, layout table)",
            )
        });
    let roles_ref = &roles;
    let edges = roles.iter().flat_map(|(id, (name, role))| {
        nodes.get(id).into_iter().flat_map(move |node| {
            node.deps.iter().flat_map(move |dep| {
                dep.dep_kinds.iter().filter_map(move |info| {
                    let (dep_name, dep_role) = roles_ref.get(&dep.pkg).copied()?;
                    edge_finding(name, (*role)?, dep_name, dep_role?, info.kind)
                })
            })
        })
    });
    let reach = roles
        .iter()
        .filter(|(_, (_, role))| matches!(role, Some(Role::Domain | Role::Application)))
        .flat_map(|(id, _)| banned_paths(id, &nodes, banned, &name_of));

    let mut findings: Vec<Finding> = unknown.chain(edges).chain(reach).collect();
    findings.sort_by(|a, b| (&a.rule, &a.location).cmp(&(&b.rule, &b.location)));
    findings.dedup();
    findings
}

fn edge_finding(
    name: &str,
    role: Role,
    dep_name: &str,
    dep_role: Role,
    kind: DependencyKind,
) -> Option<Finding> {
    let allowed = role.allowed(kind);
    if allowed.contains(&dep_role) {
        return None;
    }
    let names: Vec<&str> = ROLE_NAMES
        .iter()
        .filter(|(r, _)| allowed.contains(r))
        .map(|(_, n)| *n)
        .collect();
    let list = if names.is_empty() {
        "no workspace crate".to_owned()
    } else {
        names.join(", ")
    };
    Some(Finding::new(
        "dependency-graph: disallowed edge",
        format!("{name} -> {dep_name} ({kind} dependency)"),
        format!(
            "{kind} dependencies of {name} may include only: {list} (Principle I; \
             docs/engineering-standards.md, layout table)"
        ),
    ))
}

/// Shortest paths from the core crate `start` to each banned crate it reaches through normal and
/// build dependencies.
fn banned_paths<'a>(
    start: &'a PackageId,
    nodes: &HashMap<&'a PackageId, &'a Node>,
    banned: &BannedList,
    name_of: &impl Fn(&PackageId) -> &'a str,
) -> Vec<Finding> {
    let mut previous: HashMap<&PackageId, &PackageId> = HashMap::new();
    let mut seen: BTreeSet<&PackageId> = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    let mut found = Vec::new();
    while let Some(id) = queue.pop_front() {
        if id != start
            && let Some(category) = banned.category(name_of(id))
        {
            found.push(banned_finding(start, id, category, &previous, name_of));
        }
        let next = nodes.get(id).into_iter().flat_map(|node| {
            node.deps
                .iter()
                .filter(|dep| {
                    dep.dep_kinds
                        .iter()
                        .any(|info| info.kind != DependencyKind::Development)
                })
                .map(|dep| &dep.pkg)
        });
        for dep in next {
            if seen.insert(dep) {
                previous.insert(dep, id);
                queue.push_back(dep);
            }
        }
    }
    found
}

fn banned_finding<'a>(
    start: &PackageId,
    end: &'a PackageId,
    category: Category,
    previous: &HashMap<&PackageId, &'a PackageId>,
    name_of: &impl Fn(&PackageId) -> &'a str,
) -> Finding {
    let path: Vec<&str> = std::iter::successors(Some(end), |id| previous.get(id).copied())
        .map(name_of)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Finding::new(
        "dependency-graph: banned core crate",
        path.join(" -> "),
        format!(
            "{} reaches {} ({}), which the core must not use (Principle I); \
             move the code that needs it into an adapter",
            name_of(start),
            name_of(end),
            category.as_str(),
        ),
    )
}

/// The `dependency-graph` guardrail: reads the resolved graph with `cargo metadata`.
///
/// Generic code here stays free of branches: coverage counts the best single instantiation of a
/// generic function, so all decisions live in the non-generic [`outcome`].
pub(crate) fn guardrail<R: ToolRunner>(root: &Path, runner: &R, banned_text: &str) -> Outcome {
    outcome(
        banned_text,
        runner.run("cargo", &["metadata", "--format-version", "1"], root),
    )
}

fn outcome(banned_text: &str, metadata: Result<ToolOutput, ToolError>) -> Outcome {
    let banned = match parse_banned_list(banned_text) {
        Ok(banned) => banned,
        Err(findings) => return Outcome::from_findings(findings),
    };
    let metadata = metadata
        .map_err(|error| error.to_string())
        .and_then(|output| {
            if output.success() {
                MetadataCommand::parse(&output.stdout).map_err(|error| error.to_string())
            } else {
                Err(output.combined())
            }
        });
    match metadata {
        Ok(metadata) => Outcome::from_findings(dependency_graph_findings(&metadata, &banned)),
        Err(message) => Outcome::failed(Finding::new(
            "dependency-graph: metadata",
            "cargo metadata --format-version 1",
            message,
        )),
    }
}
