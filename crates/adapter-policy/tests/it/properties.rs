//! Order and formatting never change a decision or the fingerprint; a rule change always changes
//! the fingerprint (FR-013, FR-018; SC-004).

use crate::support;

use std::collections::BTreeSet;

use domain::policy::{
    Action, AdminIdentity, Condition, DisplayName, Grant, IdentityKind, IdentityName, ItemKind,
    Question, Resource, Role, RoleName, Scope, Status,
};
use proptest::prelude::*;
use support::{decide, load, set};

/// A grant: an admin action, and for an item action, `own` and masks of kinds and statuses.
type GrantSpec = (usize, bool, u8, u8);

/// A role: its grants and the earlier roles it includes.
type RoleSpec = (Vec<GrantSpec>, Vec<usize>);

/// An admin: the roles it holds and whether it is disabled.
type AdminSpec = (Vec<usize>, bool);

/// The actions a role may grant an admin.
fn admin_actions() -> Vec<Action> {
    Action::ALL
        .into_iter()
        .filter(|action| action.allowed_kinds().contains(&IdentityKind::Admin))
        .filter(|action| action.scope() != Scope::Path)
        .collect()
}

fn picked<T: Copy + Ord>(all: &[T], mask: u8) -> BTreeSet<T> {
    all.iter()
        .enumerate()
        .filter(|(n, _)| mask & (1 << n) != 0)
        .map(|(_, value)| *value)
        .collect()
}

fn grant((action, own, kinds, statuses): GrantSpec) -> Option<Grant> {
    let action = admin_actions().get(action).copied()?;
    let condition = match action.scope() {
        Scope::Site | Scope::Path => Condition::default(),
        Scope::Item => Condition {
            own,
            kinds: picked(&ItemKind::ALL, kinds),
            statuses: picked(&Status::ALL, statuses),
        },
    };
    Grant::new(action, condition).ok()
}

fn role_name(n: usize) -> Option<RoleName> {
    RoleName::new(format!("r{n}")).ok()
}

/// The policy set of `roles` and `admins`, with every list reversed when `reverse` is set.
fn build(
    roles: &[RoleSpec],
    admins: &[AdminSpec],
    reverse: bool,
) -> Result<domain::policy::PolicySet, String> {
    let order = |n: usize| -> Vec<usize> {
        let mut all: Vec<usize> = (0..n).collect();
        if reverse {
            all.reverse();
        }
        all
    };
    let mut built = vec![Role::new(
        RoleName::new("administrator").map_err(|e| e.to_string())?,
        None,
        BTreeSet::new(),
        grant((admin_actions().len() - 1, false, 0, 0)),
    )];
    for n in order(roles.len()) {
        let (grants, includes) = roles.get(n).ok_or("no role")?;
        let mut grants: Vec<Grant> = grants.iter().copied().filter_map(grant).collect();
        if reverse {
            grants.reverse();
        }
        built.push(Role::new(
            role_name(n).ok_or("bad name")?,
            Some(DisplayName::new(format!("Role {n}")).map_err(|e| e.to_string())?),
            includes
                .iter()
                .filter(|i| **i < n)
                .filter_map(|i| role_name(*i))
                .collect(),
            grants,
        ));
    }
    let mut people = vec![AdminIdentity::new(
        IdentityName::new("root").map_err(|e| e.to_string())?,
        DisplayName::new("Root").map_err(|e| e.to_string())?,
        [RoleName::new("administrator").map_err(|e| e.to_string())?].into(),
        false,
    )];
    for n in order(admins.len()) {
        let (held, disabled) = admins.get(n).ok_or("no admin")?;
        people.push(AdminIdentity::new(
            IdentityName::new(format!("a{n}")).map_err(|e| e.to_string())?,
            DisplayName::new(format!("Admin {n}")).map_err(|e| e.to_string())?,
            held.iter()
                .filter(|r| **r < roles.len())
                .filter_map(|r| role_name(*r))
                .collect(),
            *disabled,
        ));
    }
    if reverse {
        built.reverse();
        people.reverse();
    }
    set(built, people)
}

/// Every question an admin of `admins` can be asked, about its own and others' posts.
fn questions(admins: usize) -> Vec<Question> {
    let mut all = Vec::new();
    for n in 0..admins {
        let Ok(me) = domain::policy::IdentityId::parse(&format!("admin:a{n}")) else {
            continue;
        };
        for action in Action::ALL {
            let resources = match action.scope() {
                Scope::Site => vec![Resource::Site],
                Scope::Path => vec![Resource::Path("site.toml".to_owned())],
                Scope::Item => [
                    me.clone(),
                    domain::policy::IdentityId::parse("admin:root").unwrap_or(me.clone()),
                ]
                .into_iter()
                .flat_map(|owner| {
                    [Status::Draft, Status::Published]
                        .into_iter()
                        .map(move |status| Resource::Item {
                            kind: ItemKind::Post,
                            owner: owner.clone(),
                            status,
                        })
                })
                .collect(),
            };
            all.extend(resources.into_iter().map(|resource| Question {
                identity: me.clone(),
                action,
                resource,
            }));
        }
    }
    all
}

fn roles() -> impl Strategy<Value = Vec<RoleSpec>> {
    let grant = (0..13usize, any::<bool>(), 0..8u8, 0..16u8);
    prop::collection::vec(
        (
            prop::collection::vec(grant, 0..4),
            prop::collection::vec(0..6usize, 0..3),
        ),
        1..6,
    )
}

fn admins() -> impl Strategy<Value = Vec<AdminSpec>> {
    prop::collection::vec(
        (prop::collection::vec(0..6usize, 0..3), any::<bool>()),
        1..4,
    )
}

/// A failed test case with `error`'s message.
fn fail(error: impl std::fmt::Display) -> TestCaseError {
    TestCaseError::fail(error.to_string())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn order_changes_neither_decisions_nor_the_fingerprint(roles in roles(), admins in admins()) {
        let forward = load(build(&roles, &admins, false).map_err(fail)?, &[]).map_err(fail)?;
        let backward = load(build(&roles, &admins, true).map_err(fail)?, &[]).map_err(fail)?;
        prop_assert_eq!(forward.fingerprint, backward.fingerprint);
        for question in questions(admins.len()) {
            let first = decide(&forward, question.clone());
            prop_assert_eq!(&first, &decide(&backward, question.clone()));
            prop_assert_eq!(&first, &decide(&forward, question));
        }
    }

    #[test]
    fn cedar_layout_does_not_change_the_fingerprint(split in 0..4usize, spaces in 1..4usize) {
        let policies = [
            "@id(\"a\")\npermit(principal, action == Whisper::Action::\"media.upload\", resource);",
            "@id(\"b\")\nforbid(principal, action == Whisper::Action::\"content.delete\", resource)\nwhen { context.item.kind == \"page\" };",
            "@id(\"c\")\npermit(principal is Whisper::Admin, action == Whisper::Action::\"taxonomy.manage\", resource);",
        ];
        let base = load(build(&[], &[], false).map_err(fail)?, &[("all.cedar", &policies.join("\n"))]).map_err(fail)?;
        let pad = " ".repeat(spaces);
        let laid: Vec<String> = policies
            .iter()
            .map(|p| format!("// a comment\n{pad}{}\n", p.replace(", ", &format!(",{pad}"))))
            .collect();
        let (first, second) = laid.split_at(split.min(laid.len()));
        let files = [("one.cedar", first.concat()), ("two.cedar", second.concat())];
        let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let moved = load(build(&[], &[], false).map_err(fail)?, &files).map_err(fail)?;
        prop_assert_eq!(base.fingerprint, moved.fingerprint);
        let changed = policies.join("\n").replace("\"page\"", "\"post\"");
        let other = load(build(&[], &[], false).map_err(fail)?, &[("all.cedar", &changed)]).map_err(fail)?;
        prop_assert_ne!(base.fingerprint, other.fingerprint);
    }
}
