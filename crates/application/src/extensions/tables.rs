//! The tables of a manifest whose entries the extension names itself: `[emits]`, `[listens]`,
//! `[endpoints]`, and `[services]` (contracts/configuration.md of specs/081-plugin-events,
//! specs/027-plugin-endpoints, and specs/028-outbound-network).

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::extension::{Capability, ExtensionKind, Requests};

use crate::configuration::validate::{nested, not_a_table};
use crate::configuration::walk::{Leaf, Walk, shown};
use crate::configuration::{Field, Key, Position, Problem, ProblemCode, SourceFile, Value};

/// How the entries of a table are read, and how problems with them are told.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entries {
    /// The settings of an entry.
    pub(super) schema: &'static [Field],
    /// The code of what is wrong with an entry, but for its settings.
    pub(super) code: ProblemCode,
    /// The setting that an entry needs most, for one that is no table.
    pub(super) needs: &'static str,
    /// The help of a problem inside an entry that has none of its own.
    pub(super) help: &'static str,
}

impl Entries {
    /// The entries in the table `leaf` of an extension of `kind`, each a table that `read` reads, with
    /// the setting that it is, its key, and a walk that has the settings of that table alone. Only a
    /// plugin has such a table.
    pub(super) fn read<N: Ord, E>(
        &self,
        leaf: &Leaf<'_>,
        kind: Option<ExtensionKind>,
        read: impl Fn(&str, &Key, &Walk<'_>, &mut Vec<Problem>) -> Option<(N, E)>,
    ) -> Result<BTreeMap<N, E>, Vec<Problem>> {
        let entries = leaf.table()?;
        let mut problems = Vec::new();
        if kind == Some(ExtensionKind::Theme) {
            let message = format!("a theme has `[{}]`, which only plugins have", leaf.setting);
            let help = format!("delete `[{}]`, or make it a plugin", leaf.setting);
            problems.push(self.problem(leaf, message, Some(help)));
        }
        let mut found = BTreeMap::new();
        for (key, node) in entries {
            let setting = format!("{}.\"{}\"", leaf.setting, shown(&key.name));
            if !matches!(node.value, Value::Table(_)) {
                problems.push(not_a_table(leaf, node, &setting, self.needs));
                continue;
            }
            let file = SourceFile {
                path: leaf.file.to_path_buf(),
                root: node.clone(),
            };
            let walk = Walk::new(&file, self.schema, leaf.layer, &[]);
            // Those of the name are complete, and those of the table know only their part of the place.
            let mut inner = walk.problems.clone();
            found.extend(read(&setting, key, &walk, &mut inner));
            problems.extend(inner.iter().map(|problem| {
                if problem.setting.as_deref() == Some(&setting) {
                    problem.clone()
                } else {
                    nested(problem, &setting, key.position, self.help)
                }
            }));
        }
        if problems.is_empty() {
            Ok(found)
        } else {
            Err(problems)
        }
    }

    /// `name`, which `key` has, or its problem at `setting`.
    pub(super) fn name<T>(
        &self,
        leaf: &Leaf<'_>,
        setting: &str,
        key: &Key,
        name: Result<T, InvalidValue>,
        problems: &mut Vec<Problem>,
    ) -> Option<T> {
        name.map_err(|error| {
            let named = self.problem(leaf, format!("`{setting}` {error}"), None);
            problems.push(named.at(key.position).setting(setting));
        })
        .ok()
    }

    /// Adds to `problems` what is `wrong` with the settings of the entry that `walk` reads, each at its
    /// place, or else at `place`. What is missing or has the wrong type has a problem already.
    pub(super) fn tell(
        &self,
        walk: &Walk<'_>,
        place: Option<Position>,
        wrong: impl Iterator<Item = (&'static str, String)>,
        problems: &mut Vec<Problem>,
    ) {
        let told = problems.iter().filter_map(|one| one.setting.clone());
        let told: Vec<_> = told.collect();
        let is_told = |setting: &str| {
            let part = format!("{setting}.");
            told.iter()
                .any(|one| one == setting || one.starts_with(&part))
        };
        let wrong = wrong.filter(|(setting, _)| !is_told(setting));
        problems.extend(wrong.map(|(setting, message)| {
            let place = walk.leaf(setting).map(|leaf| leaf.node.position).or(place);
            let found = Problem::new(self.code, walk.file_path(), message).setting(setting);
            place.map_or(found.clone(), |place| found.at(place))
        }));
    }

    /// The problem `message` of what `leaf` says, at its place.
    pub(super) fn problem(
        &self,
        leaf: &Leaf<'_>,
        message: String,
        help: Option<String>,
    ) -> Problem {
        Problem::new(self.code, leaf.file, message)
            .at(leaf.node.position)
            .setting(&leaf.setting)
            .help(help)
    }
}

/// A capability that a plugin requests when, and only when, it has the entries of a table.
#[derive(Clone, Copy, Debug)]
pub(super) struct Paired {
    pub(super) capability: Capability,
    /// The table.
    pub(super) table: &'static str,
    /// What one entry is called, and several.
    pub(super) one: &'static str,
    pub(super) many: &'static str,
    /// How the reader is told to declare what is missing.
    pub(super) example: &'static str,
    /// The code of a request without an entry.
    pub(super) code: ProblemCode,
}

impl Paired {
    /// The problem of a manifest with `requests` that has the capability without an entry of the
    /// table, or entries without the capability. `walk` reads it, and the table is `empty` or not.
    pub(super) fn unmatched(
        &self,
        walk: &Walk<'_>,
        requests: &Requests,
        empty: bool,
    ) -> Option<Problem> {
        let Self {
            capability,
            table,
            one,
            many,
            example,
            code,
        } = *self;
        // What is said of a table is said where it is.
        let at = |setting: &str, problem: Problem| {
            let leaf = walk.leaf(setting).into_iter();
            leaf.fold(problem, |problem, leaf| problem.at(leaf.node.position))
        };
        match (requests.contains_key(&capability), empty) {
            (true, true) => {
                let message = format!(
                    "the manifest requests the capability `{capability}`, and declares no {one} in \
                     `[{table}]`"
                );
                let help = format!("{example}, or delete `[capabilities.{capability}]`");
                let problem = Problem::new(code, walk.file_path(), message)
                    .setting(format!("capabilities.{capability}"))
                    .help(Some(help));
                Some(at("capabilities", problem))
            }
            (false, false) => {
                let code = ProblemCode::CapabilityNotRequested;
                let message = format!(
                    "the manifest declares {many} in `[{table}]`, which needs the capability \
                     `{capability}`, and does not request it"
                );
                let help = format!(
                    "add this to extension.toml:\n\n[capabilities.{capability}]\nneed = \"required\""
                );
                let problem = Problem::new(code, walk.file_path(), message)
                    .setting(table)
                    .help(Some(help));
                Some(at(table, problem))
            }
            _ => None,
        }
    }
}
