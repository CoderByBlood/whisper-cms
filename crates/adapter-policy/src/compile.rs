//! Compiling the policy set and the owner's Cedar files together (research R7, R9).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use application::configuration::{Invalid, Position, Problem, ProblemCode};
use application::policy::{CedarSource, POLICY_DIRECTORY};
use cedar_policy::{
    ActionConstraint, Effect, Entities, Entity, Policy, PolicyId, PolicySet, PrincipalConstraint,
    Schema, ValidationMode, Validator,
};
use domain::policy::{Action, RoleName, RuleId, SignerRule};
use miette::Diagnostic;

use crate::schema::cedar_schema;
use crate::translate::{Names, policies};

/// The functions of Cedar's extensions, which WhisperCMS does not enable (research R7).
const EXTENSION_FUNCTIONS: [&str; 4] = ["ip", "decimal", "datetime", "duration"];

/// The policies that can apply to each action.
pub(crate) type Slices = BTreeMap<Action, PolicySet>;

/// The compiled policies of one policy set. A question is evaluated against only the policies
/// that can apply to it: those of its action, and of the generated ones, those of the roles its
/// identity holds, directly or by inclusion. Leaving out policies that cannot be satisfied does
/// not change Cedar's decision, and each one evaluated costs time (SC-003).
#[derive(Clone, Debug)]
pub struct CedarPolicies {
    /// The generated policies, by rule identifier.
    pub(crate) generated: BTreeMap<String, Policy>,
    /// The generated policies that can apply to each set of roles an admin or system identity
    /// holds.
    pub(crate) by_roles: BTreeMap<BTreeSet<RoleName>, Slices>,
    /// The owner's policies that can apply to each action.
    pub(crate) owned: Slices,
    /// The roles, admins, and system identities.
    pub(crate) entities: Entities,
    /// The roles alone, to which an extension is added for its questions.
    pub(crate) roles: Vec<Entity>,
    /// The Cedar names.
    pub(crate) names: Names,
    /// The owner's policies in canonical form, for the fingerprint.
    pub(crate) canonical: Vec<String>,
}

/// One source of policies: the translation of the TOML files, or one Cedar file.
struct Source<'a> {
    /// The path problems name.
    path: &'a Path,
    /// The path rule identifiers name, relative to the site repository.
    name: String,
    /// The text.
    text: &'a str,
    /// The rule identifier of each policy, in order, when the translation named them.
    rules: &'a [RuleId],
    /// Whether the owner wrote it, so that its policies count in the fingerprint and are checked
    /// against the constitution's rules.
    owned: bool,
}

/// A policy and the source it came from.
struct Parsed<'a> {
    source: &'a Source<'a>,
    policy: Policy,
}

/// Compiles `set` with the Cedar files `cedar`.
pub fn compile(
    set: &domain::policy::PolicySet,
    cedar: &[CedarSource],
) -> Result<CedarPolicies, Invalid> {
    let (generated, rules) = policies(set);
    let generated_path = PathBuf::from(POLICY_DIRECTORY);
    let sources: Vec<Source<'_>> = std::iter::once(Source {
        path: &generated_path,
        name: POLICY_DIRECTORY.to_owned(),
        text: &generated,
        rules: &rules,
        owned: false,
    })
    .chain(cedar.iter().map(|source| Source {
        path: &source.path,
        name: format!(
            "{POLICY_DIRECTORY}/{}",
            source
                .path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        ),
        text: &source.text,
        rules: &[],
        owned: true,
    }))
    .collect();
    let mut problems = Vec::new();
    let mut parsed = Vec::new();
    for source in &sources {
        match parse(source) {
            Ok(found) => parsed.extend(found),
            Err(found) => problems.extend(found),
        }
    }
    if !problems.is_empty() {
        return Err(Invalid::new(problems));
    }
    let builtin = Schema::from_cedarschema_str(&cedar_schema())
        .ok()
        .map(|(schema, _)| schema)
        .zip(Names::new());
    // The built-in schema and names are fixed, so the problem is built but never reported.
    let broken = Invalid::new(vec![Problem::new(
        ProblemCode::CedarInvalid,
        &generated_path,
        "the built-in Cedar schema is invalid",
    )]);
    builtin
        .ok_or(broken)
        .and_then(|(schema, names)| finish(set, &parsed, &schema, names))
}

/// Checks the parsed policies and, if they are valid, builds the compiled policies.
fn finish(
    set: &domain::policy::PolicySet,
    parsed: &[Parsed<'_>],
    schema: &Schema,
    names: Names,
) -> Result<CedarPolicies, Invalid> {
    let mut problems = Vec::new();
    let mut all = PolicySet::new();
    let mut by_id = BTreeMap::new();
    for item in parsed {
        let id = item.policy.id().clone();
        if all.add(item.policy.clone()).is_err() {
            problems.push(
                Problem::new(
                    ProblemCode::CedarInvalid,
                    item.source.path,
                    format!("two policies have the identifier `{id}`; identifiers must differ"),
                )
                .help(Some("give one of them another `@id`".to_owned())),
            );
        }
        if item.source.owned {
            problems.extend(constitution(item, &names));
            problems.extend(extensions(item));
        }
        by_id.insert(id, item.source);
    }
    problems.extend(validate(schema, &all, &by_id));
    if !problems.is_empty() {
        return Err(Invalid::new(problems));
    }
    let canonical = parsed
        .iter()
        .filter(|item| item.source.owned)
        .filter_map(|item| {
            item.policy
                .to_json()
                .ok()
                .map(|json| format!("{}\n{json}", item.policy.id()))
        })
        .collect();
    let roles = names.role_entities(set);
    let members = names.member_entities(set);
    let entities = Entities::from_entities(roles.iter().cloned().chain(members), Some(schema))
        .ok()
        .unwrap_or_else(Entities::empty);
    let generated: BTreeMap<String, Policy> = parsed
        .iter()
        .filter(|item| !item.source.owned)
        .map(|item| {
            (
                AsRef::<str>::as_ref(item.policy.id()).to_owned(),
                item.policy.clone(),
            )
        })
        .collect();
    let held: BTreeSet<&BTreeSet<RoleName>> = set
        .admins()
        .map(domain::policy::AdminIdentity::roles)
        .chain(set.systems().values())
        .collect();
    let by_roles = held
        .into_iter()
        .map(|roles| (roles.clone(), slices(&generated, set, roles)))
        .collect();
    let owned: Vec<&Policy> = parsed
        .iter()
        .filter(|item| item.source.owned)
        .map(|item| &item.policy)
        .collect();
    Ok(CedarPolicies {
        generated,
        by_roles,
        owned: by_action(owned),
        entities,
        roles,
        names,
        canonical,
    })
}

/// `policies` by the actions they can apply to: those they name, or every action.
fn by_action<'a>(policies: impl IntoIterator<Item = &'a Policy>) -> Slices {
    let policies: Vec<(&Policy, Vec<Action>)> = policies
        .into_iter()
        .map(|policy| (policy, actions(policy)))
        .collect();
    Action::ALL
        .into_iter()
        .map(|action| {
            let applying = policies
                .iter()
                .filter(|(_, actions)| actions.contains(&action))
                .map(|(policy, _)| (*policy).clone());
            // Identifiers were checked to differ when the policies were first collected.
            (
                action,
                PolicySet::from_policies(applying).unwrap_or_default(),
            )
        })
        .collect()
}

/// The generated policies that can apply to an identity holding `roles`: those of the grants of
/// `roles` and the roles they include, and those of the signer rules, which may name the identity.
pub(crate) fn slices(
    generated: &BTreeMap<String, Policy>,
    set: &domain::policy::PolicySet,
    roles: &BTreeSet<RoleName>,
) -> Slices {
    by_action(
        set.grants_of(roles)
            .into_iter()
            .map(|(role, grant)| role.rule(grant))
            .chain(set.signer_rules().iter().map(SignerRule::rule))
            .filter_map(|rule| generated.get(rule.as_str())),
    )
}

/// The actions `policy` can apply to.
fn actions(policy: &Policy) -> Vec<Action> {
    match policy.action_constraint() {
        ActionConstraint::Any => Action::ALL.to_vec(),
        ActionConstraint::Eq(uid) => Action::parse(uid.id().unescaped()).into_iter().collect(),
        ActionConstraint::In(uids) => uids
            .iter()
            .filter_map(|uid| Action::parse(uid.id().unescaped()))
            .collect(),
    }
}

/// The policies of `source`, each named by the translation, by its `@id`, or `<name>#<n>` for
/// the n-th policy of the file.
fn parse<'a>(source: &'a Source<'a>) -> Result<Vec<Parsed<'a>>, Vec<Problem>> {
    let set = PolicySet::from_str(source.text).map_err(|errors| {
        errors
            .iter()
            .map(|error| {
                problem(
                    ProblemCode::CedarSyntax,
                    source,
                    error.to_string(),
                    first_offset(error),
                )
            })
            .collect::<Vec<_>>()
    })?;
    // Cedar names the policies of a text `policy0`, `policy1`, … in the order written.
    let mut numbered: Vec<(usize, &Policy)> = set
        .policies()
        .map(|policy| {
            let n = AsRef::<str>::as_ref(policy.id())
                .strip_prefix("policy")
                .and_then(|n| n.parse().ok())
                .unwrap_or(usize::MAX);
            (n, policy)
        })
        .collect();
    numbered.sort_by_key(|(n, _)| *n);
    Ok(numbered
        .into_iter()
        .map(|(n, policy)| {
            let id = source
                .rules
                .get(n)
                .map(|rule| rule.as_str().to_owned())
                .or_else(|| policy.annotation("id").map(str::to_owned))
                .unwrap_or_else(|| format!("{}#{}", source.name, n.saturating_add(1)));
            Parsed {
                source,
                policy: policy.new_id(PolicyId::new(id)),
            }
        })
        .collect())
}

/// The problems of validating `all` against `schema` in strict mode, each in the file of its
/// policy.
fn validate(
    schema: &Schema,
    all: &PolicySet,
    by_id: &BTreeMap<PolicyId, &Source<'_>>,
) -> Vec<Problem> {
    let result = Validator::new(schema.clone()).validate(all, ValidationMode::Strict);
    result
        .validation_errors()
        .filter_map(|error| {
            by_id.get(error.policy_id()).map(|source| {
                problem(
                    ProblemCode::CedarInvalid,
                    source,
                    format!("policy `{}`: {error}", error.policy_id()),
                    first_offset(error),
                )
            })
        })
        .collect()
}

/// The problems with an owner's `permit` policy that allows a kind of identity an action the
/// constitution never allows it (research R5): its principal is of one kind, by `is` or `==`, and
/// an action it names, or any action, is not allowed to that kind.
fn constitution(item: &Parsed<'_>, names: &Names) -> Vec<Problem> {
    let policy = &item.policy;
    let kind = match policy.principal_constraint() {
        PrincipalConstraint::Is(name) | PrincipalConstraint::IsIn(name, _) => names.kind_of(&name),
        PrincipalConstraint::Eq(uid) => names.kind_of(uid.type_name()),
        PrincipalConstraint::Any | PrincipalConstraint::In(_) => None,
    };
    let Some(kind) = kind.filter(|_| policy.effect() == Effect::Permit) else {
        return Vec::new();
    };
    actions(policy)
        .into_iter()
        .filter(|action| !action.allowed_kinds().contains(&kind))
        .map(|action| {
            Problem::new(
                ProblemCode::CedarInvalid,
                item.source.path,
                format!(
                    "policy `{}` permits {kind} identities `{action}`, which they may never be \
                     allowed",
                    policy.id()
                ),
            )
            .help(Some(
                "the constitution allows extensions only `proposal.submit`, system identities \
                 only `proposal.record` and `proposal.apply`, and admins everything else"
                    .to_owned(),
            ))
        })
        .collect()
}

/// The problems with an owner's policy that calls an extension function: Cedar accepts them, but
/// WhisperCMS does not enable them, so the policy could never be evaluated.
fn extensions(item: &Parsed<'_>) -> Vec<Problem> {
    let mut found = Vec::new();
    calls(&item.policy.to_json().unwrap_or_default(), &mut found);
    found.sort_unstable();
    found.dedup();
    found
        .into_iter()
        .map(|function| {
            Problem::new(
                ProblemCode::CedarInvalid,
                item.source.path,
                format!(
                    "policy `{}` calls `{function}`, an extension function WhisperCMS does not \
                     support",
                    item.policy.id()
                ),
            )
        })
        .collect()
}

/// Collects the extension functions called anywhere in `json`, a policy in Cedar's JSON form,
/// where a call is an object keyed by the function's name. The keys of record literals are data,
/// not calls.
fn calls(json: &serde_json::Value, found: &mut Vec<&'static str>) {
    match json {
        serde_json::Value::Object(object) => {
            for (key, value) in object {
                found.extend(EXTENSION_FUNCTIONS.into_iter().filter(|f| f == key));
                match (key.as_str(), value) {
                    ("Record", serde_json::Value::Object(fields)) => {
                        fields.values().for_each(|field| calls(field, found));
                    }
                    _ => calls(value, found),
                }
            }
        }
        serde_json::Value::Array(values) => values.iter().for_each(|value| calls(value, found)),
        _ => {}
    }
}

/// The first byte offset a diagnostic points at.
fn first_offset(diagnostic: &impl Diagnostic) -> Option<usize> {
    diagnostic
        .labels()
        .and_then(|mut labels| labels.next())
        .map(|label| label.offset())
}

/// A problem of kind `code` in `source`, at `offset` when known.
fn problem(
    code: ProblemCode,
    source: &Source<'_>,
    message: String,
    offset: Option<usize>,
) -> Problem {
    let mut problem = Problem::new(code, source.path, message);
    problem.position = offset.map(|offset| Position::at(source.text, offset));
    problem
}
