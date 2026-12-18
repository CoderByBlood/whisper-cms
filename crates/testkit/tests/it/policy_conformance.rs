//! The `PolicyEngine` conformance suite against the fake, and against engines that break a rule,
//! which the suite must reject (contracts/library-api.md).

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use application::configuration::{Invalid, Problem, ProblemCode};
use application::policy::{
    CedarSource, EngineVerdict, Identities, PolicyEngine, default_roles, default_signers,
};
use domain::policy::{
    Action, DisplayName, IdentityName, ItemKind, PolicySet, Question, Resource, RuleId, Status,
};
use testkit::conformance::policy_engine::{check, check_paths};
use testkit::fakes::FakePolicyEngine;

/// The default roles with `admin:root` as administrator and `admin:aaron` holding `role`.
fn set(role: &str) -> Result<PolicySet, String> {
    let text = |e: domain::configuration::InvalidValue| e.to_string();
    let mut identities = Identities::starter(
        IdentityName::new("root").map_err(text)?,
        DisplayName::new("Root").map_err(text)?,
        Vec::new(),
    );
    // First in name order, but holding no grants: the suite asks about the next admin.
    identities.admins.push(domain::policy::AdminIdentity::new(
        IdentityName::new("aardvark").map_err(text)?,
        DisplayName::new("Aardvark").map_err(text)?,
        std::collections::BTreeSet::new(),
        false,
    ));
    identities.admins.push(domain::policy::AdminIdentity::new(
        IdentityName::new("aaron").map_err(text)?,
        DisplayName::new("Aaron").map_err(text)?,
        [domain::policy::RoleName::new(role).map_err(text)?].into(),
        false,
    ));
    PolicySet::new(
        default_roles(),
        identities.admins,
        identities.systems,
        identities.extensions,
        default_signers(),
    )
    .map_err(|e| format!("{e:?}"))
}

#[test]
fn the_fake_engine_conforms() {
    assert_eq!(
        check(&FakePolicyEngine::default(), &set("author").unwrap()),
        Ok(())
    );
}

#[test]
fn the_suite_needs_an_admin_lacking_an_action() {
    let error = check(&FakePolicyEngine::default(), &set("administrator").unwrap()).unwrap_err();
    assert!(
        error.contains("must lack at least one admin action"),
        "{error}"
    );
    // The precondition is checked before the engine is used, whatever the engine.
    let broken = Broken {
        rule: Breaks::NeverPermits,
        calls: AtomicU32::new(0),
    };
    let error = check(&broken, &set("administrator").unwrap()).unwrap_err();
    assert!(
        error.contains("must lack at least one admin action"),
        "{error}"
    );
}

#[test]
fn the_fake_forbids_and_rejects_as_told() {
    let policy = set("author").unwrap();
    let question = Question {
        identity: domain::policy::IdentityId::parse("admin:aaron").unwrap(),
        action: Action::ContentEdit,
        resource: Resource::Item {
            kind: ItemKind::Post,
            owner: domain::policy::IdentityId::parse("admin:aaron").unwrap(),
            status: Status::Draft,
        },
    };
    let forbidding = FakePolicyEngine::default().forbidding(Action::ContentEdit, "no-edits");
    let compiled = forbidding.compile(&policy, &[]).unwrap();
    assert_eq!(
        forbidding.evaluate(&compiled, &policy, &question),
        EngineVerdict::Forbid {
            rule: RuleId::new("no-edits")
        }
    );
    let cedar = [CedarSource {
        path: Path::new("policy/a.cedar").to_path_buf(),
        text: "forbid(principal, action, resource);".to_owned(),
    }];
    assert_eq!(
        FakePolicyEngine::default().canonical(
            &FakePolicyEngine::default()
                .compile(&policy, &cedar)
                .unwrap()
        ),
        vec!["forbid(principal, action, resource);".to_owned()]
    );
    let problem = Problem::new(ProblemCode::CedarSyntax, Path::new("policy/a.cedar"), "bad");
    let rejecting = FakePolicyEngine::default().rejecting(problem.clone());
    assert_eq!(
        rejecting.compile(&policy, &[]).unwrap_err(),
        Invalid::one(problem)
    );
}

/// How a broken engine breaks the contract.
#[derive(Clone, Copy, Debug)]
enum Breaks {
    NeverPermits,
    NamesTheWrongRule,
    Changes,
    RefusesToCompile,
}

struct Broken {
    rule: Breaks,
    calls: AtomicU32,
}

impl PolicyEngine for Broken {
    type Compiled = ();

    fn compile(&self, _: &PolicySet, _: &[CedarSource]) -> Result<(), Invalid> {
        match self.rule {
            Breaks::RefusesToCompile => Err(Invalid::one(Problem::new(
                ProblemCode::CedarInvalid,
                Path::new("policy"),
                "refused",
            ))),
            _ => Ok(()),
        }
    }

    fn canonical(&self, (): &()) -> Vec<String> {
        Vec::new()
    }

    fn evaluate(&self, (): &(), set: &PolicySet, question: &Question) -> EngineVerdict {
        let fake = FakePolicyEngine::default();
        let right = fake.evaluate(&Vec::new(), set, question);
        match self.rule {
            Breaks::NeverPermits => EngineVerdict::NoDecision,
            Breaks::NamesTheWrongRule => EngineVerdict::Permit {
                rule: RuleId::new("zzz"),
            },
            Breaks::Changes if self.calls.fetch_add(1, Ordering::Relaxed) >= 2 => {
                EngineVerdict::Forbid {
                    rule: RuleId::new("later"),
                }
            }
            Breaks::Changes | Breaks::RefusesToCompile => right,
        }
    }
}

#[test]
fn the_suite_rejects_each_broken_rule() {
    let cases = [
        (
            Breaks::NeverPermits,
            "a question a grant allows must be permitted",
        ),
        (
            Breaks::NamesTheWrongRule,
            "must name the first allowing grant's rule",
        ),
        (
            Breaks::NamesTheWrongRule,
            "a question no grant allows must get no decision",
        ),
        (
            Breaks::Changes,
            "evaluating again must give the same verdict",
        ),
        (Breaks::RefusesToCompile, "compiling failed"),
    ];
    for (rule, message) in cases {
        let broken = Broken {
            rule,
            calls: AtomicU32::new(0),
        };
        let error = check(&broken, &set("author").unwrap()).unwrap_err();
        assert!(error.contains("PolicyEngine"), "{rule:?}: {error}");
        assert!(error.contains(message), "{rule:?}: {error}");
    }
}

#[test]
fn the_path_suite_accepts_the_fake_and_rejects_broken_engines() {
    let set = set("author").unwrap();
    let admin = |name: &str| domain::policy::IdentityId::Admin(IdentityName::new(name).unwrap());
    let rule = RuleId::new("policy/signers.toml#rules[0]");
    let cases = [
        (admin("root"), "site.toml", Some(rule)),
        (admin("aaron"), "site.toml", None),
    ];
    assert_eq!(
        check_paths(&FakePolicyEngine::default(), &set, &cases),
        Ok(())
    );
    // One whose first verdicts are right passes: each path is asked about once.
    let right = Broken {
        rule: Breaks::Changes,
        calls: AtomicU32::new(0),
    };
    assert_eq!(check_paths(&right, &set, &cases), Ok(()));
    for (rule, message) in [
        (
            Breaks::NeverPermits,
            "admin:root changing `site.toml` must be",
        ),
        (
            Breaks::NamesTheWrongRule,
            "admin:aaron changing `site.toml`",
        ),
        (Breaks::RefusesToCompile, "compiling failed"),
    ] {
        let broken = Broken {
            rule,
            calls: AtomicU32::new(0),
        };
        let error = check_paths(&broken, &set, &cases).unwrap_err();
        assert!(error.contains(message), "{rule:?}: {error}");
    }
}

#[test]
fn the_fake_follows_included_roles_once_each() {
    // Both roles include `contributor`, which no rule names.
    let role = |name: &str| domain::policy::RoleName::new(name).unwrap();
    let mut admins: Vec<_> = set("author").unwrap().admins().cloned().collect();
    admins.push(domain::policy::AdminIdentity::new(
        IdentityName::new("both").unwrap(),
        DisplayName::new("Both").unwrap(),
        [role("author"), role("contributor"), role("editor")].into(),
        false,
    ));
    let set = PolicySet::new(
        default_roles(),
        admins,
        std::collections::BTreeMap::new(),
        std::collections::BTreeMap::new(),
        default_signers(),
    )
    .unwrap();
    let both = domain::policy::IdentityId::parse("admin:both").unwrap();
    let cases = [(both, "content/a.md", None)];
    assert_eq!(
        check_paths(&FakePolicyEngine::default(), &set, &cases),
        Ok(())
    );
}
