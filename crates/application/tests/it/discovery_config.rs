//! Contract tests of what crawlers are told: `[discovery]` and `[sitemap]`
//! (specs/038-sitemaps-discovery contracts/configuration.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{Key, Node, Position, Problem, Value, validate_site};
use domain::configuration::{Discovery, EnvironmentName, SiteConfiguration, SitemapSettings};
use domain::content::{ContentKind, TaxonomySlug, TypeSlug};
use support::{entry, file, replace, site, site_entries, table, text};

type Entries = Vec<(Key, Node)>;

/// The site with `others`, in `environments`.
fn read(environments: &[&str], others: Entries) -> Result<SiteConfiguration, Vec<Problem>> {
    let mut entries = site_entries();
    let listed = environments.iter().map(|name| entry(7, name, text(name)));
    let listed = entry(6, "environments", table(listed.collect()));
    replace(&mut entries, "environments", listed);
    entries.extend(others);
    validate_site(&file(site(), entries)).map_err(|invalid| {
        let files = invalid.files.iter();
        files
            .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
            .collect()
    })
}

/// What is said of a problem: its code, setting, place, and message with its help.
fn said(problem: &Problem) -> (&'static str, String, (u32, u32), String) {
    let place = problem.position.unwrap();
    (
        problem.code.as_str(),
        problem.setting.clone().unwrap_or_default(),
        (place.line, place.column),
        format!(
            "{} {}",
            problem.message,
            problem.help.as_deref().unwrap_or_default()
        ),
    )
}

/// The one problem of the site with `others`, in `environments`.
fn refused(environments: &[&str], others: Entries) -> (&'static str, String, (u32, u32), String) {
    let problems = read(environments, others).unwrap_err();
    assert_eq!(problems.len(), 1, "{problems:?}");
    said(problems.first().unwrap())
}

/// `values` on `line`, each ten columns after the one before.
fn list(line: u32, values: &[Value]) -> Value {
    let columns = (20..).step_by(10);
    let node = |(value, column): (&Value, u32)| Node {
        position: Position::new(line, column),
        value: value.clone(),
    };
    Value::Array(values.iter().zip(columns).map(node).collect())
}

fn discovery(entries: Entries) -> Entries {
    vec![entry(20, "discovery", table(entries))]
}

fn sitemap(entries: Entries) -> Entries {
    vec![entry(20, "sitemap", table(entries))]
}

const ONE: &[&str] = &["production"];

#[test]
fn without_the_settings_all_is_in_the_sitemap_and_production_is_public() {
    let site = read(&["production", "staging"], Vec::new()).unwrap();
    assert_eq!(site.discovery(), &Discovery::default());
    assert_eq!(site.sitemap(), &SitemapSettings::default());
    assert!(site.discovery().search_engines && site.discovery().public.is_none());
    assert!(site.sitemap().enabled && site.sitemap().authors);
    let public = site.public_environment().unwrap();
    assert_eq!(public.as_str(), "production");
}

#[test]
fn every_setting_is_read() {
    let mut others = discovery(vec![
        entry(21, "search_engines", Value::Boolean(false)),
        entry(22, "public_environment", text("live")),
    ]);
    let recipes = table(vec![entry(31, "name", text("Recipes"))]);
    let courses = table(vec![
        entry(41, "name", text("Courses")),
        entry(42, "kinds", list(42, &[text("posts")])),
    ]);
    others.push(entry(
        30,
        "types",
        table(vec![entry(30, "recipes", recipes)]),
    ));
    others.push(entry(
        40,
        "taxonomies",
        table(vec![entry(40, "courses", courses)]),
    ));
    others.push(entry(
        50,
        "sitemap",
        table(vec![
            entry(51, "enabled", Value::Boolean(false)),
            entry(
                52,
                "without_types",
                list(52, &[text("recipes"), text("pages")]),
            ),
            entry(
                53,
                "without_taxonomies",
                list(53, &[text("courses"), text("tags")]),
            ),
            entry(54, "authors", Value::Boolean(false)),
        ]),
    ));
    let site = read(&["live", "staging"], others).unwrap();
    let live = EnvironmentName::new("live").unwrap();
    assert_eq!(site.public_environment(), Ok(&live));
    let expected = Discovery {
        search_engines: false,
        public: Some(live),
    };
    assert_eq!(site.discovery(), &expected);
    let recipes = ContentKind::Custom(TypeSlug::new("recipes").unwrap());
    let courses = TaxonomySlug::new("courses").unwrap();
    let expected = SitemapSettings {
        enabled: false,
        without_types: [recipes, ContentKind::Page].into(),
        without_taxonomies: [courses, TaxonomySlug::tags()].into(),
        authors: false,
    };
    assert_eq!(site.sitemap(), &expected);
}

#[test]
fn an_unclear_public_environment_is_a_problem() {
    let (code, setting, (line, _), said) = refused(&["live", "staging"], Vec::new());
    assert_eq!(
        (code, setting.as_str(), line),
        ("no-public-environment", "environments", 6)
    );
    for part in ["`live`, `staging`", "public_environment", "[discovery]"] {
        assert!(said.contains(part), "{said}");
    }
    // The only one is public whatever its name is.
    assert!(read(&["live"], Vec::new()).is_ok());
}

#[test]
fn the_public_environment_is_one_of_the_site() {
    let named = |name: Value| discovery(vec![entry(21, "public_environment", name)]);
    let (code, setting, (line, _), said) = refused(&["live", "staging"], named(text("lve")));
    assert_eq!(
        (code, setting.as_str(), line),
        ("unknown-environment", "discovery.public_environment", 21)
    );
    assert!(said.contains("`live`, `staging`"), "{said}");
    // A name that no environment can have, or none at all, is one problem and not two.
    let (code, ..) = refused(&["live", "staging"], named(text("Live")));
    assert_eq!(code, "invalid-value");
    let (code, ..) = refused(&["live", "staging"], named(Value::Integer(1)));
    assert_eq!(code, "wrong-type");
}

#[test]
fn nothing_is_said_of_the_public_one_among_environments_with_problems() {
    let problems = read(&["Live", "staging"], Vec::new()).unwrap_err();
    let codes: Vec<_> = problems
        .iter()
        .map(|problem| problem.code.as_str())
        .collect();
    assert_eq!(codes, ["invalid-value"]);
}

#[test]
fn each_switch_is_true_or_false() {
    for (others, setting) in [
        (
            discovery(vec![entry(21, "search_engines", text("no"))]),
            "discovery.search_engines",
        ),
        (
            sitemap(vec![entry(21, "enabled", text("no"))]),
            "sitemap.enabled",
        ),
        (
            sitemap(vec![entry(21, "authors", Value::Integer(0))]),
            "sitemap.authors",
        ),
    ] {
        let (code, found, (line, _), _) = refused(ONE, others);
        assert_eq!((code, found.as_str(), line), ("wrong-type", setting, 21));
    }
}

#[test]
fn what_is_left_out_is_something_the_site_has() {
    for (key, wrong, known) in [
        ("without_types", "recipes", "`posts`, `pages`"),
        ("without_taxonomies", "courses", "`categories`, `tags`"),
    ] {
        let right = if key == "without_types" {
            "posts"
        } else {
            "tags"
        };
        let setting = format!("sitemap.{key}");
        let values = [text(right), text(wrong), Value::Integer(1)];
        let problems = read(ONE, sitemap(vec![entry(21, key, list(21, &values))])).unwrap_err();
        assert_eq!(problems.as_slice().len(), 2);
        let mut all = problems.as_slice().iter().map(said);
        let (code, found, place, words) = all.next().unwrap();
        assert_eq!(
            (code, found.as_str(), place),
            ("invalid-value", setting.as_str(), (21, 30))
        );
        assert!(
            words.contains(known) && words.contains(&format!(".{wrong}]`")),
            "{words}"
        );
        let (code, _, place, _) = all.next().unwrap();
        assert_eq!((code, place), ("wrong-type", (21, 40)));
        let (code, ..) = refused(ONE, sitemap(vec![entry(21, key, text(right))]));
        assert_eq!(code, "wrong-type");
    }
}

/// Whether a name is right is not known while the taxonomies themselves have a problem.
#[test]
fn only_the_problem_of_the_taxonomies_is_said() {
    let mut others = sitemap(vec![entry(
        21,
        "without_taxonomies",
        list(21, &[text("a")]),
    )]);
    others.push(entry(30, "taxonomies", Value::Integer(1)));
    let (code, setting, ..) = refused(ONE, others);
    assert_eq!((code, setting.as_str()), ("wrong-type", "taxonomies"));
}
