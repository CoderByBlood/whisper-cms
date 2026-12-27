//! Contract tests of which environment is public (specs/038-sitemaps-discovery FR-015).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;

use domain::configuration::{BaseAddress, SiteConfiguration, SiteTitle, TimeZoneName};
use domain::configuration::{
    BranchName, Discovery, EnvironmentName, Environments, KeptOut, NoPublic,
};

fn name(name: &str) -> EnvironmentName {
    EnvironmentName::new(name).unwrap()
}

fn environments(names: &[&str]) -> Environments {
    let branch = |at: &str| BranchName::new(at).unwrap();
    let entries: BTreeMap<_, _> = names.iter().map(|at| (name(at), branch(at))).collect();
    Environments::new(entries).unwrap()
}

#[test]
fn one_environment_is_public_and_it_is_known_which() {
    use NoPublic::{Unclear, Unknown};
    for (names, named, expected) in [
        (&["production"][..], None, Ok("production")),
        (&["live"], None, Ok("live")),
        (&["production", "staging"], None, Ok("production")),
        (&["production", "staging"], Some("staging"), Ok("staging")),
        (&["live", "staging"], Some("live"), Ok("live")),
        (&["live", "staging"], None, Err(Unclear)),
        // A name that is almost right is not guessed.
        (&["prod", "staging"], None, Err(Unclear)),
        (&["production"], Some("live"), Err(Unknown)),
        (&["live"], Some("production"), Err(Unknown)),
    ] {
        let environments = environments(names);
        let named = named.map(name);
        let public = environments.public(named.as_ref());
        assert_eq!(
            public.map(EnvironmentName::as_str),
            expected,
            "{names:?} {named:?}"
        );
        let site = SiteConfiguration::new(
            SiteTitle::default(),
            None,
            BaseAddress::parse("https://example.com/").unwrap(),
            TimeZoneName::utc(),
            environments.clone(),
        );
        let discovery = Discovery {
            public: named,
            ..Discovery::default()
        };
        let site = site.with_discovery(discovery);
        assert_eq!(site.public_environment(), public);

        // Search engines may list this one only.
        for environment in environments.iter().map(|(name, _)| name) {
            let kept_out = site.kept_out(environment);
            let is_public = public == Ok(environment);
            let expected = (!is_public).then_some(KeptOut::Environment);
            assert_eq!(kept_out, expected, "{names:?} {environment}");
        }
        let discovery = Discovery {
            search_engines: false,
            ..site.discovery().clone()
        };
        let turned_away = site.with_discovery(discovery);
        for environment in environments.iter().map(|(name, _)| name) {
            let kept_out = turned_away.kept_out(environment);
            assert_eq!(kept_out, Some(KeptOut::Setting));
        }
    }
    let words = [KeptOut::Setting, KeptOut::Environment].map(KeptOut::as_str);
    assert_eq!(words, ["setting", "environment"]);
}
