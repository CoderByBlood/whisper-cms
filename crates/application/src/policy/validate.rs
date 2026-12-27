//! Checking policy files and building the policy set they describe (data-model.md "Policy files";
//! FR-014 to FR-017).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use domain::configuration::InvalidValue;
use domain::extension::Capability;
use domain::media::MediaHosts;
use domain::policy::{
    Action, AdminIdentity, Condition, DisplayName, ExtensionId, ExtensionSelector, Grant, Grants,
    IdentityKind, IdentityName, ItemKind, KeyFingerprint, POLICY_SCHEMA, PathPattern, PolicySet,
    Publisher, Role, RoleName, SignerRule, SigningKey, Status, SystemIdentity,
};
use domain::proposal::ScriptSources;
use domain::service::{ServiceGrant, ServiceGrants, ServiceHost};

use super::schema::{
    COMMON_SCHEMA, GRANTS_SCHEMA, IDENTITIES_SCHEMA, PUBLISHERS_SCHEMA, ROLES_SCHEMA,
    SIGNERS_SCHEMA,
};
use super::{
    GRANTS_KIND, IDENTITIES_KIND, POLICY_DIRECTORY, PUBLISHERS_KIND, ROLES_KIND, SIGNERS_KIND,
};
use crate::configuration::walk::suggestion;
use crate::configuration::{
    Field, FieldKind, Invalid, Key, Node, Position, Problem, ProblemCode, SourceFile, Value,
};
use crate::extensions::requests::unknown_capability;

/// Checks the TOML policy files `files`, read from the policy directory `directory`, and builds
/// the policy set they describe together.
///
/// # Errors
///
/// [`Invalid`] with every independent problem, grouped by file. Rules that concern the set as a
/// whole are reported at the lines that break them. When a file has problems of its own, the parts
/// it could not read are left out, which can only hide cycles and forbidden grants, never cause
/// them, so those are still reported; unknown roles and admins and a missing administrator could
/// be caused by what was left out, so they wait until every file is valid on its own (FR-016).
pub fn validate_policy_files(directory: &Path, files: &[SourceFile]) -> Result<PolicySet, Invalid> {
    let mut checker = Checker::default();
    for file in files {
        checker.file(file);
    }
    let Checker {
        problems,
        roles,
        admins,
        systems,
        extensions,
        signers,
        publishers,
        grants,
        references,
        admin_references,
        includes_at,
        identities_file,
        ..
    } = checker;
    let identities_file = identities_file.unwrap_or_else(|| directory.to_path_buf());
    let defined: Vec<String> = roles.iter().map(|r| r.name().to_string()).collect();
    let people: Vec<String> = admins.iter().map(|a| a.name().to_string()).collect();
    let place = Place {
        references: &references,
        admin_references: &admin_references,
        includes_at: &includes_at,
        identities_file: &identities_file,
        defined: &defined,
        people: &people,
    };
    let complete = problems.is_empty();
    let set_problems = |errors: Vec<InvalidValue>| -> Vec<Problem> {
        errors
            .iter()
            .filter(|error| complete || independent(error))
            .flat_map(|error| place.problems(error))
            .collect()
    };
    let set = PolicySet::new(roles, admins, systems, extensions, signers)
        .and_then(|set| set.with_publishers(publishers))
        .and_then(|set| set.with_grants(grants));
    match set {
        Ok(set) if complete => Ok(set),
        Ok(_) => Err(Invalid::new(problems)),
        Err(errors) => Err(Invalid::new(
            problems.into_iter().chain(set_problems(errors)).collect(),
        )),
    }
}

/// Whether a problem with the whole set is real even when some parts could not be read.
const fn independent(error: &InvalidValue) -> bool {
    matches!(
        error,
        InvalidValue::RoleCycle { .. }
            | InvalidValue::ForbiddenGrant { .. }
            | InvalidValue::DuplicateRole { .. }
            | InvalidValue::DuplicateIdentity { .. }
    )
}

/// Where a role or an admin is named: a role in `includes` or a signer rule (no kind) or given to
/// identities of `kind`; an admin in a signer rule.
struct Reference<T> {
    name: T,
    kind: Option<IdentityKind>,
    file: PathBuf,
    position: Position,
    setting: String,
}

/// The parts read from every file so far, where they are, and the problems found.
#[derive(Default)]
struct Checker {
    problems: Vec<Problem>,
    roles: Vec<Role>,
    role_names: BTreeSet<RoleName>,
    admins: Vec<AdminIdentity>,
    members: BTreeSet<String>,
    systems: BTreeMap<SystemIdentity, BTreeSet<RoleName>>,
    extensions: BTreeMap<ExtensionSelector, BTreeSet<RoleName>>,
    signers: Vec<SignerRule>,
    key_holders: BTreeMap<KeyFingerprint, IdentityName>,
    publishers: Vec<Publisher>,
    publisher_names: BTreeSet<IdentityName>,
    publisher_keys: BTreeMap<KeyFingerprint, IdentityName>,
    grants: Vec<Grants>,
    granted: BTreeSet<ExtensionId>,
    references: Vec<Reference<RoleName>>,
    admin_references: Vec<Reference<IdentityName>>,
    includes_at: BTreeMap<RoleName, (PathBuf, Position)>,
    identities_file: Option<PathBuf>,
}

/// One file being checked.
struct Context<'a> {
    file: &'a SourceFile,
    source: String,
}

impl Context<'_> {
    fn path(&self) -> &Path {
        &self.file.path
    }

    /// A problem of kind `code` at `position` about `setting`.
    fn problem(
        &self,
        code: ProblemCode,
        position: Position,
        setting: &str,
        message: String,
    ) -> Problem {
        Problem::new(code, self.path(), message)
            .at(position)
            .setting(setting)
    }

    /// The problem for a rejected value of `setting`.
    fn rejected(&self, position: Position, setting: &str, error: &InvalidValue) -> Problem {
        self.problem(
            code_of(error),
            position,
            setting,
            format!("`{setting}` {error}"),
        )
        .help(
            matches!(error, InvalidValue::PathActionInRole)
                .then(|| format!("grant paths in a signers file, `kind = \"{SIGNERS_KIND}\"`")),
        )
    }

    /// The problem for a value of the wrong kind; `field` names the schema entry.
    fn wrong_type(&self, node: &Node, setting: &str, field: &str) -> Problem {
        let kind = field_kind(field);
        self.problem(
            ProblemCode::WrongType,
            node.position,
            setting,
            format!(
                "`{setting}` must be {}, but is {}",
                kind.article(),
                node.value.kind()
            ),
        )
        .expected(kind.article())
    }

    /// The problem for an entry of an array of tables that is not a table.
    fn not_a_table(&self, node: &Node, setting: &str) -> Problem {
        self.problem(
            ProblemCode::WrongType,
            node.position,
            setting,
            format!("`{setting}` must be a table, but is {}", node.value.kind()),
        )
        .expected("a table")
    }

    /// The problem for a missing required setting, reported at `position`.
    fn missing(&self, position: Position, setting: &str, field: &str) -> Problem {
        self.problem(
            ProblemCode::MissingSetting,
            position,
            setting,
            format!("the required setting `{setting}` is missing"),
        )
        .expected(field_kind(field).article())
    }

    /// The problems for keys of the table at `prefix` other than `known`.
    fn unknown_keys(&self, entries: &[(Key, Node)], prefix: &str, known: &[&str]) -> Vec<Problem> {
        entries
            .iter()
            .filter(|(key, _)| !known.contains(&key.name.as_str()))
            .map(|(key, _)| {
                let setting = join(prefix, &key.name);
                let names: Vec<String> = known.iter().map(|n| format!("`{n}`")).collect();
                self.problem(
                    ProblemCode::UnknownSetting,
                    key.position,
                    &setting,
                    format!("unknown setting `{setting}`"),
                )
                .expected(format!("one of {}", names.join(", ")))
                .help(
                    suggestion(&key.name, known.iter().copied())
                        .map(|name| format!("did you mean `{}`?", join(prefix, name))),
                )
            })
            .collect()
    }
}

impl Checker {
    /// Checks one file and keeps what it defines.
    fn file(&mut self, file: &SourceFile) {
        let name = file
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let cx = Context {
            file,
            source: format!("{POLICY_DIRECTORY}/{name}"),
        };
        let Value::Table(entries) = &file.root.value else {
            let problem = cx
                .problem(
                    ProblemCode::WrongType,
                    file.root.position,
                    "",
                    format!(
                        "the file must be a table, but is {}",
                        file.root.value.kind()
                    ),
                )
                .expected("a table");
            self.problems.push(problem);
            return;
        };
        let start = file.root.position;
        let schema = self.schema(&cx, entries, start);
        let kind = self.kind(&cx, entries, start);
        match (schema, kind) {
            (Some(true), Some(ROLES_KIND)) => {
                self.problems
                    .extend(cx.unknown_keys(entries, "", &["schema", "kind", "roles"]));
                self.roles_file(&cx, entries, start);
            }
            (Some(true), Some(SIGNERS_KIND)) => {
                self.problems
                    .extend(cx.unknown_keys(entries, "", &["schema", "kind", "rules"]));
                self.signers_file(&cx, entries, start);
            }
            (Some(true), Some(PUBLISHERS_KIND)) => {
                self.problems.extend(cx.unknown_keys(
                    entries,
                    "",
                    &["schema", "kind", "publishers"],
                ));
                self.publishers_file(&cx, entries, start);
            }
            (Some(true), Some(GRANTS_KIND)) => {
                self.problems
                    .extend(cx.unknown_keys(entries, "", &["schema", "kind", "grants"]));
                self.grants_file(&cx, entries, start);
            }
            (Some(true), Some(_)) => {
                self.problems.extend(cx.unknown_keys(
                    entries,
                    "",
                    &["schema", "kind", "admins", "systems", "extensions"],
                ));
                self.identities_file
                    .get_or_insert_with(|| file.path.clone());
                self.identities(&cx, entries);
            }
            _ => {}
        }
    }

    /// Checks `schema`: `Some(true)` when it is supported, `Some(false)` when the rest of the file
    /// cannot be read, `None` when it is missing or of the wrong type.
    fn schema(
        &mut self,
        cx: &Context<'_>,
        entries: &[(Key, Node)],
        start: Position,
    ) -> Option<bool> {
        let Some((_, node)) = get(entries, "schema") else {
            self.problems.push(cx.missing(start, "schema", "schema"));
            return None;
        };
        {
            match &node.value {
                Value::Integer(found) if *found == i64::from(POLICY_SCHEMA) => Some(true),
                Value::Integer(found) => {
                    let error = InvalidValue::Unsupported {
                        found: *found,
                        newest: POLICY_SCHEMA,
                    };
                    self.problems
                        .push(cx.rejected(node.position, "schema", &error));
                    Some(false)
                }
                _ => {
                    self.problems.push(cx.wrong_type(node, "schema", "schema"));
                    None
                }
            }
        }
    }

    /// Checks `kind`: the kind, when this release reads it.
    fn kind(
        &mut self,
        cx: &Context<'_>,
        entries: &[(Key, Node)],
        start: Position,
    ) -> Option<&'static str> {
        let Some((_, node)) = get(entries, "kind") else {
            self.problems.push(cx.missing(start, "kind", "kind"));
            return None;
        };
        let Value::String(text) = &node.value else {
            self.problems.push(cx.wrong_type(node, "kind", "kind"));
            return None;
        };
        [
            ROLES_KIND,
            IDENTITIES_KIND,
            SIGNERS_KIND,
            PUBLISHERS_KIND,
            GRANTS_KIND,
        ]
        .into_iter()
        .find(|kind| kind == text)
        .or_else(|| {
            let problem = cx
                .problem(
                    ProblemCode::UnsupportedKind,
                    node.position,
                    "kind",
                    "`kind` names a kind of policy file this release does not read".to_owned(),
                )
                .expected("`roles`, `identities`, `signers`, `publishers`, or `grants`");
            self.problems.push(problem);
            None
        })
    }

    /// Checks the roles of a file of `kind = "roles"`.
    fn roles_file(&mut self, cx: &Context<'_>, entries: &[(Key, Node)], start: Position) {
        let Some((_, node)) = get(entries, "roles") else {
            self.problems
                .push(cx.missing(start, "roles", "roles.<name>"));
            return;
        };
        let Value::Table(roles) = &node.value else {
            self.problems
                .push(cx.wrong_type(node, "roles", "roles.<name>"));
            return;
        };
        if roles.is_empty() {
            let error = InvalidValue::TooFew { min: 1 };
            self.problems
                .push(cx.rejected(node.position, "roles", &error));
        }
        for (key, node) in roles {
            self.role(cx, key, node);
        }
    }

    /// Checks one role.
    fn role(&mut self, cx: &Context<'_>, key: &Key, node: &Node) {
        let setting = format!("roles.{}", key.name);
        let name = match RoleName::new(key.name.as_str()) {
            Ok(name) if self.role_names.contains(&name) => {
                let error = InvalidValue::DuplicateRole { role: name };
                self.problems
                    .push(cx.rejected(key.position, &setting, &error));
                None
            }
            Ok(name) => Some(name),
            Err(error) => {
                self.problems
                    .push(cx.rejected(key.position, &setting, &error));
                None
            }
        };
        let Value::Table(entries) = &node.value else {
            self.problems
                .push(cx.wrong_type(node, &setting, "roles.<name>"));
            return;
        };
        self.problems.extend(cx.unknown_keys(
            entries,
            &setting,
            &["description", "includes", "grants"],
        ));
        let description = get(entries, "description").and_then(|(_, node)| {
            let setting = format!("{setting}.description");
            self.string(cx, node, &setting, "roles.<name>.description")
                .and_then(|text| self.check(cx, node.position, &setting, DisplayName::new(text)))
        });
        let includes_setting = format!("{setting}.includes");
        let includes = get(entries, "includes").map_or_else(BTreeSet::new, |(key, node)| {
            if let Some(name) = &name {
                self.includes_at
                    .insert(name.clone(), (cx.path().to_path_buf(), key.position));
            }
            self.role_names(cx, node, &includes_setting, "roles.<name>.includes", None)
        });
        let grants = get(entries, "grants").map_or_else(Vec::new, |(_, node)| {
            self.grants(cx, node, &format!("{setting}.grants"))
        });
        if let Some(name) = name {
            self.role_names.insert(name.clone());
            self.roles
                .push(Role::new(name, description, includes, grants).defined_in(cx.source.clone()));
        }
    }

    /// Checks the grants of a role.
    fn grants(&mut self, cx: &Context<'_>, node: &Node, setting: &str) -> Vec<Grant> {
        let Value::Array(items) = &node.value else {
            self.problems
                .push(cx.wrong_type(node, setting, "roles.<name>.grants"));
            return Vec::new();
        };
        items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| self.grant(cx, item, &format!("{setting}[{index}]")))
            .collect()
    }

    /// Checks one grant.
    fn grant(&mut self, cx: &Context<'_>, node: &Node, setting: &str) -> Option<Grant> {
        let Value::Table(entries) = &node.value else {
            self.problems.push(cx.not_a_table(node, setting));
            return None;
        };
        self.problems.extend(cx.unknown_keys(
            entries,
            setting,
            &["action", "own", "kinds", "statuses"],
        ));
        let action_setting = format!("{setting}.action");
        let action = match get(entries, "action") {
            None => {
                let field = "roles.<name>.grants[].action";
                self.problems
                    .push(cx.missing(node.position, &action_setting, field));
                None
            }
            Some((_, node)) => self
                .string(cx, node, &action_setting, "roles.<name>.grants[].action")
                .and_then(|name| self.action(cx, node, &action_setting, name)),
        };
        let own = get(entries, "own").map_or(Some(false), |(_, node)| {
            self.boolean(
                cx,
                node,
                &format!("{setting}.own"),
                "roles.<name>.grants[].own",
            )
        });
        let kinds = get(entries, "kinds").map_or(Some(BTreeSet::new()), |(_, node)| {
            let names: Vec<&str> = ItemKind::ALL.iter().map(|k| k.as_str()).collect();
            self.names(
                cx,
                node,
                &format!("{setting}.kinds"),
                "roles.<name>.grants[].kinds",
                &names,
                ItemKind::parse,
            )
        });
        let statuses = get(entries, "statuses").map_or(Some(BTreeSet::new()), |(_, node)| {
            let names: Vec<&str> = Status::ALL.iter().map(|s| s.as_str()).collect();
            self.names(
                cx,
                node,
                &format!("{setting}.statuses"),
                "roles.<name>.grants[].statuses",
                &names,
                Status::parse,
            )
        });
        let (action, own, kinds, statuses) = (action?, own?, kinds?, statuses?);
        let condition = Condition {
            own,
            kinds,
            statuses,
        };
        self.check(cx, node.position, setting, Grant::new(action, condition))
    }

    /// The action named `name`, or an `unknown-action` problem with a suggestion.
    fn action(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        setting: &str,
        name: &str,
    ) -> Option<Action> {
        Action::parse(name).or_else(|| {
            let help = suggestion(name, Action::ALL.iter().map(|a| a.as_str()))
                .map(|action| format!("did you mean `{action}`?"));
            let problem = cx
                .rejected(node.position, setting, &InvalidValue::UnknownAction)
                .help(help)
                .expected("an action from the catalogue in docs/guide/policy.md");
            self.problems.push(problem);
            None
        })
    }

    /// Checks the rules of a file of `kind = "signers"`.
    fn signers_file(&mut self, cx: &Context<'_>, entries: &[(Key, Node)], start: Position) {
        let Some((_, node)) = get(entries, "rules") else {
            self.problems.push(cx.missing(start, "rules", "rules"));
            return;
        };
        let Value::Array(rules) = &node.value else {
            self.problems.push(cx.wrong_type(node, "rules", "rules"));
            return;
        };
        if rules.is_empty() {
            let error = InvalidValue::TooFew { min: 1 };
            self.problems
                .push(cx.rejected(node.position, "rules", &error));
        }
        for (index, rule) in rules.iter().enumerate() {
            self.signer_rule(cx, index, rule);
        }
    }

    /// Checks one signer rule.
    fn signer_rule(&mut self, cx: &Context<'_>, index: usize, node: &Node) {
        let setting = format!("rules[{index}]");
        let Value::Table(entries) = &node.value else {
            self.problems.push(cx.not_a_table(node, &setting));
            return;
        };
        let before = self.problems.len();
        self.problems
            .extend(cx.unknown_keys(entries, &setting, &["paths", "roles", "admins"]));
        let paths = self.patterns(cx, node, entries, &format!("{setting}.paths"));
        let roles = get(entries, "roles").map_or_else(BTreeSet::new, |(_, node)| {
            self.role_names(cx, node, &format!("{setting}.roles"), "rules[].roles", None)
        });
        let admins = get(entries, "admins").map_or_else(BTreeSet::new, |(_, node)| {
            self.admin_names(cx, node, &format!("{setting}.admins"))
        });
        // A rule with a problem of its own may seem to name nobody; that would only distract.
        if self.problems.len() == before {
            let rule = SignerRule::new(&cx.source, index, paths, roles, admins);
            let rule = self.check(cx, node.position, &setting, rule);
            self.signers.extend(rule);
        }
    }

    /// Checks the paths of a signer rule, written at `node`.
    fn patterns(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        entries: &[(Key, Node)],
        setting: &str,
    ) -> Vec<PathPattern> {
        let Some((_, list)) = get(entries, "paths") else {
            self.problems
                .push(cx.missing(node.position, setting, "rules[].paths"));
            return Vec::new();
        };
        let texts = self.strings(cx, list, setting, "rules[].paths");
        if texts.as_ref().is_some_and(Vec::is_empty) {
            let error = InvalidValue::TooFew { min: 1 };
            self.problems
                .push(cx.rejected(list.position, setting, &error));
        }
        texts
            .into_iter()
            .flatten()
            .filter_map(|(text, position)| {
                self.check(cx, position, setting, PathPattern::parse(text))
            })
            .collect()
    }

    /// Checks an array of admin names, recording where each is named.
    fn admin_names(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        setting: &str,
    ) -> BTreeSet<IdentityName> {
        let texts = self.strings(cx, node, setting, "rules[].admins");
        let mut names = BTreeSet::new();
        for (text, position) in texts.into_iter().flatten() {
            if let Some(admin) = self.check(cx, position, setting, IdentityName::new(text)) {
                self.admin_references.push(Reference {
                    name: admin.clone(),
                    kind: None,
                    file: cx.path().to_path_buf(),
                    position,
                    setting: setting.to_owned(),
                });
                names.insert(admin);
            }
        }
        names
    }

    /// Checks the publishers of a file of `kind = "publishers"`.
    fn publishers_file(&mut self, cx: &Context<'_>, entries: &[(Key, Node)], start: Position) {
        let Some((_, node)) = get(entries, "publishers") else {
            self.problems
                .push(cx.missing(start, "publishers", "publishers.<name>"));
            return;
        };
        let Value::Table(publishers) = &node.value else {
            self.problems
                .push(cx.wrong_type(node, "publishers", "publishers.<name>"));
            return;
        };
        if publishers.is_empty() {
            let error = InvalidValue::TooFew { min: 1 };
            self.problems
                .push(cx.rejected(node.position, "publishers", &error));
        }
        for (key, node) in publishers {
            self.publisher(cx, key, node);
        }
    }

    /// Checks one publisher.
    fn publisher(&mut self, cx: &Context<'_>, key: &Key, node: &Node) {
        let setting = format!("publishers.{}", key.name);
        let name = IdentityName::new(key.name.as_str()).and_then(|name| {
            if self.publisher_names.insert(name.clone()) {
                Ok(name)
            } else {
                Err(InvalidValue::DuplicatePublisher { publisher: name })
            }
        });
        let name = self.check(cx, key.position, &setting, name);
        let Value::Table(entries) = &node.value else {
            self.problems
                .push(cx.wrong_type(node, &setting, "publishers.<name>"));
            return;
        };
        self.problems
            .extend(cx.unknown_keys(entries, &setting, &["keys"]));
        let field = "publishers.<name>.keys";
        let keys_setting = format!("{setting}.keys");
        let Some((_, list)) = get(entries, "keys") else {
            self.problems
                .push(cx.missing(node.position, &keys_setting, field));
            return;
        };
        let before = self.problems.len();
        let keys = self.keys(cx, entries, &setting, field);
        let Some(name) = name else {
            return;
        };
        for (key, position) in &keys {
            let first = self
                .publisher_keys
                .entry(key.fingerprint().clone())
                .or_insert_with(|| name.clone())
                .clone();
            if first != name {
                let error = InvalidValue::KeyOfTwoPublishers {
                    key: key.fingerprint().clone(),
                    first,
                };
                self.problems
                    .push(cx.rejected(*position, &keys_setting, &error));
            }
        }
        // A key that could not be read is a problem already; that none is left would only distract.
        if self.problems.len() == before {
            let keys = keys.into_iter().map(|(key, _)| key).collect();
            let publisher = Publisher::new(name, keys);
            let publisher = self.check(cx, list.position, &keys_setting, publisher);
            self.publishers.extend(publisher);
        }
    }

    /// Checks the grants of a file of `kind = "grants"`.
    fn grants_file(&mut self, cx: &Context<'_>, entries: &[(Key, Node)], start: Position) {
        let Some((_, node)) = get(entries, "grants") else {
            self.problems
                .push(cx.missing(start, "grants", "grants.<id>"));
            return;
        };
        let Value::Table(grants) = &node.value else {
            self.problems
                .push(cx.wrong_type(node, "grants", "grants.<id>"));
            return;
        };
        if grants.is_empty() {
            let error = InvalidValue::TooFew { min: 1 };
            self.problems
                .push(cx.rejected(node.position, "grants", &error));
        }
        for (key, node) in grants {
            self.grants_of(cx, key, node);
        }
    }

    /// Checks the grants of one extension.
    fn grants_of(&mut self, cx: &Context<'_>, key: &Key, node: &Node) {
        let setting = format!("grants.{}", key.name);
        let extension = ExtensionId::parse(&key.name).and_then(|extension| {
            if self.granted.insert(extension.clone()) {
                Ok(extension)
            } else {
                Err(InvalidValue::DuplicateGrants { extension })
            }
        });
        let extension = extension
            .map_err(|error| {
                let every = "each extension is named; nothing is granted to every one, or to all \
                             of a publisher";
                let help = key.name.contains('*').then(|| every.to_owned());
                self.problems
                    .push(cx.rejected(key.position, &setting, &error).help(help));
            })
            .ok();
        let Value::Table(entries) = &node.value else {
            self.problems
                .push(cx.wrong_type(node, &setting, "grants.<id>"));
            return;
        };
        self.problems.extend(cx.unknown_keys(
            entries,
            &setting,
            &["capabilities", "scripts", "services", "media"],
        ));
        let before = self.problems.len();
        let scripts = get(entries, "scripts")
            .and_then(|(_, list)| self.script_sources(cx, list, &format!("{setting}.scripts")));
        let media = get(entries, "media")
            .and_then(|(_, list)| self.media_hosts(cx, list, &format!("{setting}.media")));
        let services = get(entries, "services")
            .and_then(|(_, list)| self.service_grants(cx, list, &format!("{setting}.services")));
        let field = "grants.<id>.capabilities";
        let setting = format!("{setting}.capabilities");
        let Some((_, list)) = get(entries, "capabilities") else {
            self.problems
                .push(cx.missing(node.position, &setting, field));
            return;
        };
        let names = self.strings(cx, list, &setting, field);
        let capabilities: Vec<_> = names
            .into_iter()
            .flatten()
            .filter_map(|(name, position)| {
                let capability = Capability::named(name);
                if capability.is_none() {
                    let problem = unknown_capability(cx.path(), position, &setting, name);
                    self.problems.push(problem);
                }
                capability
            })
            .collect();
        // One that does not exist is a problem already; that none is left would only distract.
        if let Some(extension) = extension.filter(|_| self.problems.len() == before) {
            let grants = Grants::with_media(
                extension,
                capabilities,
                scripts.unwrap_or_default(),
                services.unwrap_or_default(),
                media.unwrap_or_default(),
            );
            let grants = self.check(cx, list.position, &setting, grants);
            self.grants.extend(grants);
        }
    }

    /// Checks the list of services `node`, which `setting` has.
    fn service_grants(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        setting: &str,
    ) -> Option<ServiceGrants> {
        let Value::Array(items) = &node.value else {
            self.problems
                .push(cx.wrong_type(node, setting, "grants.<id>.services"));
            return None;
        };
        let before = self.problems.len();
        let grants = items
            .iter()
            .filter_map(|item| self.service_grant(cx, item, setting));
        let grants: Vec<_> = grants.collect();
        if self.problems.len() > before {
            return None;
        }
        let grants = if grants.is_empty() {
            Err((0, InvalidValue::TooFew { min: 1 }))
        } else {
            ServiceGrants::new(grants)
        };
        let (position, grants) = match grants {
            Ok(grants) => (node.position, Ok(grants)),
            // That there are too many is a problem of the whole list.
            Err((_, error @ InvalidValue::TooMany { .. })) => (node.position, Err(error)),
            Err((at, error)) => {
                let item = items.get(at).unwrap_or(node);
                (item.position, Err(error))
            }
        };
        self.check(cx, position, setting, grants)
    }

    /// Checks one service `node` of the list that `setting` has.
    fn service_grant(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        setting: &str,
    ) -> Option<ServiceGrant> {
        let grant = match &node.value {
            Value::String(host) => ServiceHost::parse(host).and_then(ServiceGrant::of),
            Value::Table(entries) => {
                let before = self.problems.len();
                let known = ["host", "internal", "encrypted", "wait"];
                self.problems
                    .extend(cx.unknown_keys(entries, setting, &known));
                let place = |name: &str| format!("{setting}.{name}");
                let field = |name: &str| format!("grants.<id>.services.{name}");
                let mut flag = |name: &str, otherwise: bool| {
                    get(entries, name).map_or(Some(otherwise), |(_, node)| {
                        self.boolean(cx, node, &place(name), &field(name))
                    })
                };
                let internal = flag("internal", false);
                let encrypted = flag("encrypted", true);
                let wait = flag("wait", false);
                let host = if let Some((_, node)) = get(entries, "host") {
                    self.string(cx, node, &place("host"), &field("host"))
                } else {
                    self.problems
                        .push(cx.missing(node.position, &place("host"), &field("host")));
                    None
                };
                let ((internal, encrypted), (wait, host)) =
                    internal.zip(encrypted).zip(wait.zip(host))?;
                if self.problems.len() > before {
                    return None;
                }
                ServiceHost::parse(host)
                    .and_then(|host| ServiceGrant::new(host, internal, encrypted, wait))
            }
            _ => {
                self.problems
                    .push(cx.wrong_type(node, setting, "grants.<id>.services"));
                return None;
            }
        };
        self.check(cx, node.position, setting, grant)
    }

    /// Checks the list of addresses `node`, which `setting` has.
    fn script_sources(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        setting: &str,
    ) -> Option<ScriptSources> {
        self.listed(cx, node, setting, "grants.<id>.scripts", |all| {
            ScriptSources::new(all)
        })
    }

    /// Checks the list of hosts `node`, which `setting` has.
    fn media_hosts(&mut self, cx: &Context<'_>, node: &Node, setting: &str) -> Option<MediaHosts> {
        self.listed(cx, node, setting, "grants.<id>.media", |all| {
            MediaHosts::new(all)
        })
    }

    /// Checks the list of texts `node`, which `setting` has and the schema calls `field`, with `read`, which gives a
    /// problem with the position of its text. An empty list is one.
    fn listed<T>(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        setting: &str,
        field: &str,
        read: impl FnOnce(&[&str]) -> Result<T, (usize, InvalidValue)>,
    ) -> Option<T> {
        let found = self.strings(cx, node, setting, field)?;
        let texts: Vec<_> = found.iter().map(|(text, _)| *text).collect();
        let all = if texts.is_empty() {
            Err((0, InvalidValue::TooFew { min: 1 }))
        } else {
            read(&texts)
        };
        let (at, all) = match all {
            Ok(all) => (0, Ok(all)),
            Err((at, error)) => (at, Err(error)),
        };
        let position = found
            .get(at)
            .map_or(node.position, |(_, position)| *position);
        self.check(cx, position, setting, all)
    }

    /// Checks the identities of a file of `kind = "identities"`.
    fn identities(&mut self, cx: &Context<'_>, entries: &[(Key, Node)]) {
        for (key, node) in entries {
            let tables = match key.name.as_str() {
                "admins" => "admins.<name>",
                "systems" => "systems.<name>",
                "extensions" => "extensions.<id>",
                _ => continue,
            };
            let Value::Table(members) = &node.value else {
                self.problems.push(cx.wrong_type(node, &key.name, tables));
                continue;
            };
            for (member, node) in members {
                let setting = format!("{}.{}", key.name, member.name);
                self.member(cx, &key.name, member, node, &setting);
            }
        }
    }

    /// Checks one identity of the group `group`.
    fn member(&mut self, cx: &Context<'_>, group: &str, key: &Key, node: &Node, setting: &str) {
        let (who, field) = match group {
            "admins" => (
                IdentityName::new(key.name.as_str()).map(Who::Admin),
                "admins.<name>",
            ),
            "systems" => (
                SystemIdentity::parse(&key.name).map(Who::System),
                "systems.<name>",
            ),
            _ => (
                extension_selector(&key.name).map(Who::Extension),
                "extensions.<id>",
            ),
        };
        let who = match who {
            Ok(_) if self.members.contains(setting) => {
                let problem = cx.problem(
                    ProblemCode::DuplicateIdentity,
                    key.position,
                    setting,
                    format!("`{setting}` is defined more than once"),
                );
                self.problems.push(problem);
                None
            }
            Ok(who) => Some(who),
            Err(error) => {
                self.problems
                    .push(cx.rejected(key.position, setting, &error));
                None
            }
        };
        self.members.insert(setting.to_owned());
        let Value::Table(entries) = &node.value else {
            self.problems.push(cx.wrong_type(node, setting, field));
            return;
        };
        let admin = group == "admins";
        let known: &[&str] = if admin {
            &["name", "roles", "disabled", "keys"]
        } else {
            &["roles"]
        };
        self.problems
            .extend(cx.unknown_keys(entries, setting, known));
        let roles_setting = format!("{setting}.roles");
        let roles_field = format!("{field}.roles");
        let kind = match &who {
            Some(Who::System(_)) => Some(IdentityKind::System),
            Some(Who::Extension(_)) => Some(IdentityKind::Extension),
            _ => Some(IdentityKind::Admin),
        };
        let roles = if let Some((_, node)) = get(entries, "roles") {
            Some(self.role_names(cx, node, &roles_setting, &roles_field, kind))
        } else {
            self.problems
                .push(cx.missing(node.position, &roles_setting, &roles_field));
            None
        };
        let fields = admin.then(|| self.admin_fields(cx, node, entries, setting));
        let keys = if admin {
            self.keys(cx, entries, setting, "admins.<name>.keys")
        } else {
            Vec::new()
        };
        match (who, roles, fields) {
            (Some(Who::Admin(name)), Some(roles), Some(Some((display, disabled)))) => {
                let keys = self.held_by(cx, &name, keys, setting);
                self.admins
                    .push(AdminIdentity::new(name, display, roles, disabled).with_keys(keys));
            }
            (Some(Who::System(system)), Some(roles), None) => {
                self.systems.insert(system, roles);
            }
            (Some(Who::Extension(selector)), Some(roles), None) => {
                self.extensions.insert(selector, roles);
            }
            _ => {}
        }
    }

    /// Checks `keys` of an admin or a publisher, which the schema has as `field`.
    fn keys(
        &mut self,
        cx: &Context<'_>,
        entries: &[(Key, Node)],
        setting: &str,
        field: &str,
    ) -> Vec<(SigningKey, Position)> {
        let setting = format!("{setting}.keys");
        let texts =
            get(entries, "keys").and_then(|(_, node)| self.strings(cx, node, &setting, field));
        texts
            .into_iter()
            .flatten()
            .filter_map(|(text, position)| {
                self.check(cx, position, &setting, SigningKey::parse(text))
                    .map(|key| (key, position))
            })
            .collect()
    }

    /// `keys`, now held by the admin `name`; a key another admin holds already is a problem.
    fn held_by(
        &mut self,
        cx: &Context<'_>,
        name: &IdentityName,
        keys: Vec<(SigningKey, Position)>,
        setting: &str,
    ) -> Vec<SigningKey> {
        keys.into_iter()
            .map(|(key, position)| {
                let first = self
                    .key_holders
                    .entry(key.fingerprint().clone())
                    .or_insert_with(|| name.clone())
                    .clone();
                if first != *name {
                    let error = InvalidValue::DuplicateKey {
                        key: key.fingerprint().clone(),
                        first,
                        second: name.clone(),
                    };
                    self.problems
                        .push(cx.rejected(position, &format!("{setting}.keys"), &error));
                }
                key
            })
            .collect()
    }

    /// Checks `name` and `disabled` of an admin.
    fn admin_fields(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        entries: &[(Key, Node)],
        setting: &str,
    ) -> Option<(DisplayName, bool)> {
        let name_setting = format!("{setting}.name");
        let display = if let Some((_, node)) = get(entries, "name") {
            self.string(cx, node, &name_setting, "admins.<name>.name")
                .and_then(|text| {
                    self.check(cx, node.position, &name_setting, DisplayName::new(text))
                })
        } else {
            self.problems
                .push(cx.missing(node.position, &name_setting, "admins.<name>.name"));
            None
        };
        let disabled = get(entries, "disabled").map_or(Some(false), |(_, node)| {
            self.boolean(
                cx,
                node,
                &format!("{setting}.disabled"),
                "admins.<name>.disabled",
            )
        });
        display.zip(disabled)
    }

    /// Checks an array of role names, recording where each is named.
    fn role_names(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        setting: &str,
        field: &str,
        kind: Option<IdentityKind>,
    ) -> BTreeSet<RoleName> {
        let Some(texts) = self.strings(cx, node, setting, field) else {
            return BTreeSet::new();
        };
        let mut names = BTreeSet::new();
        for (text, position) in texts {
            if let Some(role) = self.check(cx, position, setting, RoleName::new(text)) {
                self.references.push(Reference {
                    name: role.clone(),
                    kind,
                    file: cx.path().to_path_buf(),
                    position,
                    setting: setting.to_owned(),
                });
                names.insert(role);
            }
        }
        names
    }

    /// Checks an array of names, each one of `known`.
    fn names<T: Ord>(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        setting: &str,
        field: &str,
        known: &[&str],
        parse: fn(&str) -> Option<T>,
    ) -> Option<BTreeSet<T>> {
        let texts = self.strings(cx, node, setting, field)?;
        let mut values = BTreeSet::new();
        let mut valid = true;
        for (text, position) in texts {
            if let Some(value) = parse(text) {
                values.insert(value);
            } else {
                valid = false;
                let names: Vec<String> = known.iter().map(|n| format!("`{n}`")).collect();
                let problem = cx
                    .problem(
                        ProblemCode::InvalidValue,
                        position,
                        setting,
                        format!("`{setting}` names `{text}`, which is not one of them"),
                    )
                    .expected(format!("one of {}", names.join(", ")))
                    .help(
                        suggestion(text, known.iter().copied())
                            .map(|name| format!("did you mean `{name}`?")),
                    );
                self.problems.push(problem);
            }
        }
        valid.then_some(values)
    }

    /// The value as text.
    fn string<'n>(
        &mut self,
        cx: &Context<'_>,
        node: &'n Node,
        setting: &str,
        field: &str,
    ) -> Option<&'n str> {
        if let Value::String(text) = &node.value {
            Some(text)
        } else {
            self.problems.push(cx.wrong_type(node, setting, field));
            None
        }
    }

    /// The value as a boolean.
    fn boolean(
        &mut self,
        cx: &Context<'_>,
        node: &Node,
        setting: &str,
        field: &str,
    ) -> Option<bool> {
        if let Value::Boolean(value) = &node.value {
            Some(*value)
        } else {
            self.problems.push(cx.wrong_type(node, setting, field));
            None
        }
    }

    /// The value as an array of text, each with its position.
    fn strings<'n>(
        &mut self,
        cx: &Context<'_>,
        node: &'n Node,
        setting: &str,
        field: &str,
    ) -> Option<Vec<(&'n str, Position)>> {
        let found = match &node.value {
            Value::Array(items) => items
                .iter()
                .map(|item| match &item.value {
                    Value::String(text) => Some((text.as_str(), item.position)),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>(),
            _ => None,
        };
        if found.is_none() {
            self.problems.push(cx.wrong_type(node, setting, field));
        }
        found
    }

    /// `result`, with a rejected value turned into a problem at `position`.
    fn check<T>(
        &mut self,
        cx: &Context<'_>,
        position: Position,
        setting: &str,
        result: Result<T, InvalidValue>,
    ) -> Option<T> {
        result
            .map_err(|error| self.problems.push(cx.rejected(position, setting, &error)))
            .ok()
    }
}

/// The identity an entry of an identities file names.
enum Who {
    Admin(IdentityName),
    System(SystemIdentity),
    Extension(ExtensionSelector),
}

/// `*` or an extension identifier.
fn extension_selector(key: &str) -> Result<ExtensionSelector, InvalidValue> {
    if key == "*" {
        Ok(ExtensionSelector::All)
    } else {
        ExtensionId::parse(key).map(ExtensionSelector::One)
    }
}

/// Where the problems of a policy set as a whole are reported.
struct Place<'a> {
    references: &'a [Reference<RoleName>],
    admin_references: &'a [Reference<IdentityName>],
    includes_at: &'a BTreeMap<RoleName, (PathBuf, Position)>,
    identities_file: &'a Path,
    defined: &'a [String],
    people: &'a [String],
}

impl Place<'_> {
    /// The problems for one broken rule of the set, at each line that breaks it.
    fn problems(&self, error: &InvalidValue) -> Vec<Problem> {
        match error {
            InvalidValue::UnknownRole { role } => self
                .references
                .iter()
                .filter(|r| r.name == *role)
                .map(|r| {
                    reference_problem(r, error).help(
                        suggestion(role.as_str(), self.defined.iter().map(String::as_str))
                            .map(|name| format!("did you mean `{name}`?")),
                    )
                })
                .collect(),
            InvalidValue::UnknownAdmin { admin } => self
                .admin_references
                .iter()
                .filter(|r| r.name == *admin)
                .map(|r| {
                    reference_problem(r, error).help(
                        suggestion(admin.as_str(), self.people.iter().map(String::as_str))
                            .map(|name| format!("did you mean `{name}`?")),
                    )
                })
                .collect(),
            InvalidValue::ForbiddenGrant { role, kind, .. } => self
                .references
                .iter()
                .filter(|r| r.name == *role && r.kind == Some(*kind))
                .map(|r| reference_problem(r, error))
                .collect(),
            InvalidValue::RoleCycle { roles } => roles
                .first()
                .and_then(|first| self.includes_at.get(first).map(|at| (first, at)))
                .map(|(first, (file, position))| {
                    let setting = format!("roles.{first}.includes");
                    Problem::new(ProblemCode::RoleCycle, file, format!("`{setting}` {error}"))
                        .at(*position)
                        .setting(setting)
                })
                .into_iter()
                .collect(),
            _ => vec![
                Problem::new(
                    code_of(error),
                    self.identities_file,
                    format!("the policy {error}"),
                )
                .setting("admins")
                .help(Some(
                    "give an enabled admin a role that grants `policy.change`, such as \
                         `administrator`"
                        .to_owned(),
                )),
            ],
        }
    }
}

/// The problem for `error` at the reference `r`.
fn reference_problem<T>(r: &Reference<T>, error: &InvalidValue) -> Problem {
    Problem::new(code_of(error), &r.file, format!("`{}` {error}", r.setting))
        .at(r.position)
        .setting(&r.setting)
}

/// The problem code for a rejected policy value.
const fn code_of(error: &InvalidValue) -> ProblemCode {
    match error {
        InvalidValue::UnknownAction => ProblemCode::UnknownAction,
        InvalidValue::UnknownRole { .. } => ProblemCode::UnknownRole,
        InvalidValue::DuplicateRole { .. } => ProblemCode::DuplicateRole,
        InvalidValue::DuplicatePublisher { .. } | InvalidValue::DuplicateGrants { .. } => {
            ProblemCode::DuplicateIdentity
        }
        InvalidValue::KeyOfTwoPublishers { .. } => ProblemCode::DuplicateKey,
        InvalidValue::ForbiddenGrant { .. } => ProblemCode::ForbiddenGrant,
        InvalidValue::ConditionOnSiteAction => ProblemCode::ConditionOnSiteAction,
        InvalidValue::NoAdministrator => ProblemCode::NoAdministrator,
        InvalidValue::Unsupported { .. } => ProblemCode::UnsupportedSchema,
        _ => ProblemCode::InvalidValue,
    }
}

/// The kind of the schema entry `name`.
fn field_kind(name: &str) -> FieldKind {
    COMMON_SCHEMA
        .iter()
        .chain(ROLES_SCHEMA)
        .chain(IDENTITIES_SCHEMA)
        .chain(SIGNERS_SCHEMA)
        .chain(PUBLISHERS_SCHEMA)
        .chain(GRANTS_SCHEMA)
        .find(|field: &&Field| field.name == name)
        .map_or(FieldKind::String, |field| field.kind)
}

/// The entry `name` of a table.
fn get<'a>(entries: &'a [(Key, Node)], name: &str) -> Option<&'a (Key, Node)> {
    entries.iter().find(|(key, _)| key.name == name)
}

/// `prefix.name`, or `name` at the top level.
fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}.{name}")
    }
}
