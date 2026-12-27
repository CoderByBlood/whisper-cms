//! The fingerprint depends only on values: equivalent TOML spellings give the same one, and any
//! changed value a different one (research R13, SC-004); a long file loads quickly (SC-003).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use adapter_config::{TomlFiles, parse};
use application::configuration::{ConfigurationFiles, Links, SourceFile, validate_site};
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InvalidValue, SiteConfiguration,
    SiteDescription, SiteTitle, TimeZoneName,
};
use proptest::prelude::*;

/// The values of one configuration, before they are checked.
#[derive(Clone, Debug)]
struct Values {
    title: String,
    description: Option<String>,
    host: String,
    time_zone: &'static str,
    environments: Vec<String>,
}

impl Values {
    fn site(&self) -> Result<SiteConfiguration, InvalidValue> {
        let environments = self
            .environments
            .iter()
            .map(|name| {
                Ok((
                    EnvironmentName::new(name.as_str())?,
                    BranchName::new(format!("b-{name}"))?,
                ))
            })
            .collect::<Result<BTreeMap<_, _>, InvalidValue>>()?;
        Ok(SiteConfiguration::new(
            SiteTitle::new(self.title.as_str())?,
            self.description
                .as_deref()
                .map(SiteDescription::new)
                .transpose()?,
            BaseAddress::parse(&format!("https://{}/", self.host))?,
            TimeZoneName::parse(self.time_zone)?,
            Environments::new(environments)?,
        ))
    }
}

fn values() -> impl Strategy<Value = Values> {
    (
        "[A-Za-z][A-Za-z0-9 ]{0,20}[A-Za-z0-9]",
        proptest::option::of("[A-Za-z][A-Za-z0-9 \"\\\\]{0,20}[A-Za-z0-9]"),
        "[a-z]{1,10}\\.example",
        prop::sample::select(vec![
            "UTC",
            "Europe/London",
            "Asia/Tokyo",
            "America/New_York",
        ]),
        prop::collection::btree_set("[a-z][a-z0-9-]{0,8}[a-z0-9]", 1..5),
    )
        .prop_map(
            |(title, description, host, time_zone, environments)| Values {
                title,
                description,
                host,
                time_zone,
                // Of several, `production` is the public one.
                environments: environments
                    .into_iter()
                    .chain(["production".to_owned()])
                    .collect(),
            },
        )
}

/// How one file spells the same values.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent spelling choice proptest varies"
)]
struct Spelling {
    style: u8,
    literal_strings: bool,
    trailing_slash: bool,
    upper_host: bool,
    spaces: usize,
    comments: bool,
    order: Vec<usize>,
}

fn spelling() -> impl Strategy<Value = Spelling> {
    (
        0u8..3,
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        0usize..3,
        any::<bool>(),
        Just((0..4).collect::<Vec<usize>>()).prop_shuffle(),
    )
        .prop_map(
            |(style, literal_strings, trailing_slash, upper_host, spaces, comments, order)| {
                Spelling {
                    style,
                    literal_strings,
                    trailing_slash,
                    upper_host,
                    spaces,
                    comments,
                    order,
                }
            },
        )
}

/// `value` as a TOML string: a literal string where the spelling asks for one and it can be.
fn string(value: &str, spelling: &Spelling) -> String {
    if spelling.literal_strings && !value.contains(['\'', '\n']) {
        format!("'{value}'")
    } else {
        toml::Value::String(value.to_owned()).to_string()
    }
}

fn render(values: &Values, spelling: &Spelling) -> String {
    let pad = " ".repeat(spelling.spaces);
    let host = if spelling.upper_host {
        values.host.to_uppercase()
    } else {
        values.host.clone()
    };
    let slash = if spelling.trailing_slash { "/" } else { "" };
    let mut site: Vec<(&str, String)> = vec![
        ("title", string(&values.title, spelling)),
        (
            "base_address",
            string(&format!("https://{host}{slash}"), spelling),
        ),
        ("time_zone", string(values.time_zone, spelling)),
    ];
    if let Some(description) = &values.description {
        site.push(("description", string(description, spelling)));
    }
    let site: Vec<(&str, String)> = spelling
        .order
        .iter()
        .filter_map(|index| site.get(*index).cloned())
        .collect();
    let environments: Vec<(String, String)> = values
        .environments
        .iter()
        .rev()
        .map(|name| (name.clone(), string(&format!("b-{name}"), spelling)))
        .collect();
    let comment = if spelling.comments {
        "\n# a comment\n\n"
    } else {
        "\n"
    };
    let mut text = format!("schema{pad}={pad}1{comment}");
    match spelling.style {
        0 => {
            text.push_str("[site]\n");
            for (key, value) in &site {
                let _ = write!(text, "{key}{pad}={pad}{value}{comment}");
            }
            text.push_str("[environments]\n");
            for (key, value) in &environments {
                let _ = write!(text, "{key}{pad}={pad}{value}{comment}");
            }
        }
        1 => {
            for (key, value) in &environments {
                let _ = write!(text, "environments.{key}{pad}={pad}{value}{comment}");
            }
            for (key, value) in &site {
                let _ = write!(text, "site.{key}{pad}={pad}{value}{comment}");
            }
        }
        _ => {
            let inline = |entries: Vec<String>| entries.join(&format!(",{pad} "));
            let _ = writeln!(
                text,
                "site = {{ {} }}{comment}environments = {{ {} }}",
                inline(site.iter().map(|(k, v)| format!("{k} = {v}")).collect()),
                inline(
                    environments
                        .iter()
                        .map(|(k, v)| format!("{k} = {v}"))
                        .collect()
                ),
            );
        }
    }
    text
}

fn validated(text: &str) -> Result<SiteConfiguration, String> {
    let root = parse(text).map_err(|errors| format!("{errors:?}\n{text}"))?;
    let file = SourceFile {
        path: "site.toml".into(),
        root,
    };
    validate_site(&file).map_err(|invalid| format!("{invalid:?}\n{text}"))
}

proptest! {
    #[test]
    fn equivalent_spellings_give_the_same_fingerprint(
        values in values(),
        first in spelling(),
        second in spelling(),
    ) {
        let expected = values.site().unwrap();
        let a = validated(&render(&values, &first)).unwrap();
        let b = validated(&render(&values, &second)).unwrap();
        prop_assert_eq!(&a, &expected);
        prop_assert_eq!(a.fingerprint(), b.fingerprint());
        prop_assert_eq!(a.fingerprint(), expected.fingerprint());
    }

    #[test]
    fn any_changed_value_changes_the_fingerprint(values in values(), which in 0usize..5) {
        let mut changed = values.clone();
        match which {
            0 => changed.title.push('x'),
            1 => changed.description = Some(changed.description.map_or("New".to_owned(), |d| format!("{d}x"))),
            2 => changed.host.insert(0, 'x'),
            3 => changed.time_zone = if values.time_zone == "UTC" { "Asia/Tokyo" } else { "UTC" },
            _ => changed.environments.push("zz-added".to_owned()),
        }
        prop_assert_ne!(
            values.site().unwrap().fingerprint(),
            changed.site().unwrap().fingerprint()
        );
    }
}

#[test]
fn a_thousand_line_file_loads_and_validates_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("site.toml");
    let mut text = String::from("schema = 1\n");
    while text.lines().count() < 995 {
        text.push_str("# A comment explaining the settings below, as people write them.\n\n");
    }
    text.push_str("[site]\ntitle = \"Example\"\nbase_address = \"https://example.com/\"\n\n[environments]\nproduction = \"main\"\n");
    std::fs::write(&path, &text).unwrap();
    assert!(text.lines().count() >= 1000);

    let started = Instant::now();
    let file = TomlFiles.read(&path, Links::Refused).unwrap();
    let site = validate_site(&file).unwrap();
    let elapsed = started.elapsed();
    assert_eq!(site.title().as_str(), "Example");
    assert!(elapsed < Duration::from_millis(50), "{elapsed:?}");
}

/// specs/034-navigation-menus contracts/configuration.md.
#[test]
fn menus_have_one_fingerprint_however_they_are_written_and_are_told_where_they_are_wrong() {
    let site = "schema = 1\n[site]\ntitle = \"A\"\nbase_address = \"https://a.example/\"\n\
                [environments]\nproduction = \"main\"\n";
    let print = |more: &str| {
        let site = validated(&format!("{site}{more}")).unwrap();
        site.fingerprint()
    };
    let lines = "[menus]\nmain = [\n  { item = \"pages/a\", below = [\n    { listing = \"posts\" },\n  ] },\n]\n\
                 [menu_locations]\nprimary = \"main\"\n";
    let tables = "[menu_locations]\n\"primary\" = 'main'\n[[menus.main]]\nitem = \"pages/a\"\n\
                  [[menus.main.below]]\nlisting = \"posts\"\n";
    assert_eq!(print(lines), print(tables));
    assert_eq!(print(""), print("[menus]\n[menu_locations]\n"));
    for (from, to) in [
        ("pages/a", "pages/b"),
        ("primary", "footer"),
        ("main", "other"),
    ] {
        assert_ne!(print(lines), print(&lines.replace(from, to)), "{from}");
    }
    let wrong = lines.replace("\"posts\"", "\"poste\"");
    let told = validated(&format!("{site}{wrong}")).unwrap_err();
    assert!(told.contains("line: 10, column: 17"), "{told}");
    assert!(told.contains("menus.main[0].below[0].listing"), "{told}");
    // A location assigned twice is an error of the format, with its line.
    let twice = parse("[menu_locations]\nprimary = \"a\"\nprimary = \"b\"\n").unwrap_err();
    assert_eq!(twice.first().map(|(at, _)| at.line), Some(3));
}

/// specs/035-theme-regions-widgets contracts/configuration.md.
#[test]
fn widgets_have_one_fingerprint_however_they_are_written_and_are_told_where_they_are_wrong() {
    let site = "schema = 1\n[site]\ntitle = \"A\"\nbase_address = \"https://a.example/\"\n\
                [environments]\nproduction = \"main\"\n";
    let print = |more: &str| {
        let site = validated(&format!("{site}{more}")).unwrap();
        site.fingerprint()
    };
    let lines = "[regions]\nsidebar = [\n  { widget = \"search\" },\n  { widget = \"archives\", count = 7 },\n]\n";
    let tables = "[[regions.sidebar]]\nwidget = \"search\"\n[[regions.\"sidebar\"]]\ncount = 7\nwidget = 'archives'\n";
    assert_eq!(print(lines), print(tables));
    // What is the default is as if it were not written, and a site without regions is as before.
    let written = lines.replace("count = 7", "count = 7, by = \"month\"");
    assert_eq!(print(lines), print(&written));
    assert_eq!(print(""), print("[regions]\n"));
    for (from, to) in [
        ("sidebar", "footer"),
        ("7", "8"),
        ("\"search\"", "\"search\", title = \"\""),
        ("\"search\"", "\"acme/shop:offers\""),
    ] {
        assert_ne!(print(lines), print(&lines.replace(from, to)), "{from}");
    }
    let told = validated(&format!("{site}{}", lines.replace('7', "0"))).unwrap_err();
    assert!(told.contains("line: 10, column: 34"), "{told}");
    assert!(told.contains("regions.sidebar[1].count"), "{told}");
}
