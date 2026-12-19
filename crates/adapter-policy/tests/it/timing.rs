//! A large policy set loads and decides quickly (SC-003). The bounds are SC-003's in builds
//! without debug assertions and ten times them otherwise, where Cedar runs several times slower.
//!
//! The set is shaped like the default roles, scaled up: fifty roles in chains of five, each
//! including the one before it as Author includes Contributor, each granting three actions, some
//! limited by ownership, kind, and status. Cedar evaluates every policy that can apply to a
//! question, at about half a microsecond each in a release build (research R1), so a set where
//! one identity holds dozens of grants for the same action decides more slowly.

use crate::support;

use std::time::{Duration, Instant};

use adapter_policy::CedarPolicies;
use application::policy::LoadedPolicy;
use domain::policy::{
    Action, Condition, DisplayName, Grant, IdentityKind, ItemKind, Question, Role, RoleName, Scope,
    Status,
};
use support::{admin, change, decide, item, load, set, site};

/// How much slower a build with debug assertions may be.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

/// The actions an admin may be allowed.
fn admin_actions() -> Vec<Action> {
    Action::ALL
        .into_iter()
        .filter(|action| action.allowed_kinds().contains(&IdentityKind::Admin))
        .filter(|action| action.scope() != Scope::Path)
        .collect()
}

/// Role `n`'s grants: three actions, item actions limited as Author's are.
fn grants(n: usize) -> Result<Vec<Grant>, String> {
    let actions = admin_actions();
    (0..3)
        .filter_map(|k| actions.get((n * 3 + k * 5) % actions.len()).copied())
        .map(|action| {
            let condition = match (action.scope(), n % 3) {
                (Scope::Site | Scope::Path, _) | (Scope::Item, 0) => Condition::default(),
                (Scope::Item, 1) => Condition {
                    own: true,
                    ..Condition::default()
                },
                (Scope::Item, _) => Condition {
                    own: true,
                    kinds: [ItemKind::Post, ItemKind::Media].into(),
                    statuses: [Status::Draft].into(),
                },
            };
            Grant::new(action, condition).map_err(|e| e.to_string())
        })
        .collect()
}

/// How many of `questions` are allowed, and how long each took to decide, the quickest first.
fn timed_decisions(
    policy: &LoadedPolicy<CedarPolicies>,
    questions: Vec<Question>,
) -> (usize, Vec<Duration>) {
    let mut allowed = 0;
    let mut times: Vec<Duration> = questions
        .into_iter()
        .map(|question| {
            let started = Instant::now();
            let decision = decide(policy, question);
            let elapsed = started.elapsed();
            allowed += usize::from(decision.allowed());
            elapsed
        })
        .collect();
    times.sort();
    (allowed, times)
}

/// How often each time is measured: the best counts, so a busy machine does not fail the test.
const ROUNDS: usize = 5;

#[test]
fn a_thousand_identities_and_fifty_roles_meet_sc_003() -> Result<(), String> {
    let text = |e: domain::configuration::InvalidValue| e.to_string();
    let mut roles = vec![Role::new(
        RoleName::new("administrator").map_err(text)?,
        None,
        support::names(&[]).map_err(text)?,
        [Grant::new(Action::PolicyChange, Condition::default()).map_err(text)?],
    )];
    for n in 0..49 {
        let includes: Vec<String> = (n % 5 != 0)
            .then(|| format!("role{}", n - 1))
            .into_iter()
            .collect();
        let includes: Vec<&str> = includes.iter().map(String::as_str).collect();
        roles.push(Role::new(
            RoleName::new(format!("role{n}")).map_err(text)?,
            Some(DisplayName::new("A role").map_err(text)?),
            support::names(&includes).map_err(text)?,
            grants(n)?,
        ));
    }
    let admins = (0..1000)
        .map(|n| admin(&format!("a{n}"), &[&format!("role{}", n % 49)]))
        .chain([admin("ana", &["administrator"])])
        .collect::<Result<Vec<_>, _>>()
        .map_err(text)?;
    let policy_set = set(roles, admins)?;

    let mut compile = Duration::MAX;
    for _ in 0..ROUNDS {
        let started = Instant::now();
        load(policy_set.clone(), &[]).map_err(|e| e.to_string())?;
        compile = compile.min(started.elapsed());
    }
    let policy = load(policy_set, &[]).map_err(|e| e.to_string())?;
    assert!(
        compile < Duration::from_millis(100) * SLACK,
        "compiling took {compile:?}"
    );

    let actions = admin_actions();
    let questions = (0..10_000)
        .filter_map(|n| actions.get(n % actions.len()).map(|action| (n, *action)))
        .map(|(n, action)| {
            let who = format!("admin:a{}", n % 1000);
            let owner = if n % 2 == 0 {
                who.as_str()
            } else {
                "admin:ana"
            };
            match action.scope() {
                Scope::Item => item(&who, action, ItemKind::Post, owner, Status::Draft),
                Scope::Site => site(&who, action),
                Scope::Path => change(&who, "site.toml"),
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(text)?;
    let mut average = Duration::MAX;
    let mut p99 = Duration::MAX;
    for _ in 0..ROUNDS {
        let (allowed, times) = timed_decisions(&policy, questions.clone());
        // Both outcomes are common, so neither path alone is measured.
        assert!((1000..9000).contains(&allowed), "{allowed} allowed");
        let total: Duration = times.iter().sum();
        average = average.min(total / u32::try_from(times.len()).map_err(|e| e.to_string())?);
        let late = times.get(times.len() * 99 / 100).copied();
        p99 = p99.min(late.unwrap_or_default());
    }
    assert!(
        average < Duration::from_micros(10) * SLACK,
        "average {average:?}"
    );
    assert!(
        p99 < Duration::from_micros(100) * SLACK,
        "99th percentile {p99:?}"
    );
    Ok(())
}
