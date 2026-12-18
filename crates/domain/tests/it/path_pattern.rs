//! Contract tests for `domain::policy::PathPattern` and `SignerRule`
//! (specs/008-commit-signer-verification/data-model.md, research R9).

use std::collections::BTreeSet;

use domain::configuration::InvalidValue;
use domain::policy::{IdentityName, PathPattern, RoleName, SignerRule};

type TestResult = Result<(), InvalidValue>;

#[test]
fn patterns_are_relative_paths_with_wildcards() -> TestResult {
    for valid in [
        "*",
        "content/*",
        "*.md",
        "site.toml",
        "content/*/drafts/*",
        "ünï/*",
        &"a".repeat(4096),
    ] {
        assert_eq!(PathPattern::parse(valid)?.as_str(), valid);
        assert_eq!(PathPattern::parse(valid)?.to_string(), valid);
    }
    Ok(())
}

#[test]
fn other_patterns_are_refused_naming_the_rule() {
    assert_eq!(PathPattern::parse(""), Err(InvalidValue::Empty));
    assert_eq!(
        PathPattern::parse(&"a".repeat(4097)),
        Err(InvalidValue::TooLong {
            max: 4096,
            found: 4097
        })
    );
    for (text, rule) in [
        ("/content/*", "must not start with `/`"),
        ("content\\*", "must not contain `\\`"),
    ] {
        let error = PathPattern::parse(text).err();
        assert!(
            matches!(error, Some(InvalidValue::InvalidPattern { .. })),
            "{text}"
        );
        assert!(
            error.is_some_and(|error| error.to_string().contains(rule)),
            "{text}"
        );
    }
}

#[test]
fn a_rule_names_paths_and_someone_to_allow() -> TestResult {
    let paths = || Ok::<_, InvalidValue>(vec![PathPattern::parse("content/*")?]);
    let editors = BTreeSet::from([RoleName::new("editor")?]);
    let ana = BTreeSet::from([IdentityName::new("ana")?]);
    let file = "policy/signers.toml";
    let rule = SignerRule::new(file, 2, paths()?, editors.clone(), ana.clone())?;
    assert_eq!(rule.paths(), paths()?);
    assert_eq!(rule.roles(), &editors);
    assert_eq!(rule.admins(), &ana);
    assert_eq!(rule.source(), file);
    assert_eq!(rule.rule().as_str(), "policy/signers.toml#rules[2]");
    assert!(SignerRule::new(file, 0, paths()?, editors.clone(), BTreeSet::new()).is_ok());
    assert!(SignerRule::new(file, 0, paths()?, BTreeSet::new(), ana).is_ok());
    assert_eq!(
        SignerRule::new(file, 0, Vec::new(), editors, BTreeSet::new()),
        Err(InvalidValue::TooFew { min: 1 })
    );
    assert_eq!(
        SignerRule::new(file, 0, paths()?, BTreeSet::new(), BTreeSet::new()),
        Err(InvalidValue::NoSigners)
    );
    assert_eq!(
        InvalidValue::NoSigners.to_string(),
        "must name at least one role or admin"
    );
    Ok(())
}
