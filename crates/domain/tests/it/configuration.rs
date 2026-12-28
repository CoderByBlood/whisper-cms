//! Contract tests for `domain::configuration` (contracts/library-api.md; data-model.md
//! "Domain types" and "Fingerprint encoding").

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use domain::address::Address;
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, Fingerprint, INDEX_DIRECTORY,
    InstanceSettings, InvalidValue, REPOSITORY_DIRECTORY, RemoteAddress, RepositorySource,
    SETTINGS_SCHEMA, SITE_CONFIGURATION_FILE, SITE_SCHEMA, SchemaVersion, ServerSettings,
    SiteConfiguration, SiteDescription, SiteDirectory, SiteTitle, TimeZoneName, time_zone_names,
};
use domain::extension::PluginOrder;
use domain::ingress::{CorsRule, CorsRules, Network, Origin, RateLimit, TrustedProxies};
use domain::policy::ExtensionId;
use domain::repository::CommitId;

type TestResult = Result<(), InvalidValue>;

fn absolute(path: &str) -> PathBuf {
    std::env::temp_dir().join(path)
}

/// Asserts that `error`'s message does not contain `value`.
fn assert_not_echoed(error: &InvalidValue, value: &str) {
    let message = error.to_string();
    assert!(!message.contains(value), "{message:?} echoes {value:?}");
}

fn environments(entries: &[(&str, &str)]) -> Result<Environments, InvalidValue> {
    let map = entries
        .iter()
        .map(|(name, branch)| Ok((EnvironmentName::new(*name)?, BranchName::new(*branch)?)))
        .collect::<Result<BTreeMap<_, _>, InvalidValue>>()?;
    Environments::new(map)
}

fn site(
    title: &str,
    description: Option<&str>,
    zone: &str,
    envs: &[(&str, &str)],
) -> Result<SiteConfiguration, InvalidValue> {
    Ok(SiteConfiguration::new(
        SiteTitle::new(title)?,
        description.map(SiteDescription::new).transpose()?,
        BaseAddress::parse("https://example.com/")?,
        TimeZoneName::parse(zone)?,
        environments(envs)?,
    ))
}

#[test]
fn schema_versions_accept_only_the_current_one() {
    assert_eq!(SITE_SCHEMA, 1);
    assert_eq!(SETTINGS_SCHEMA, 1);
    assert_eq!(SchemaVersion::site(1).map(SchemaVersion::get), Ok(1));
    assert_eq!(SchemaVersion::settings(1).map(SchemaVersion::get), Ok(1));
    let newer = SchemaVersion::site(2).err();
    assert_eq!(
        newer,
        Some(InvalidValue::Unsupported {
            found: 2,
            newest: 1
        })
    );
    let message = newer.map_or_default(|e| e.to_string());
    assert!(message.contains("newer release"), "{message}");
    let older = SchemaVersion::settings(0).err();
    let message = older.map_or_default(|e| e.to_string());
    assert!(
        message.contains("migrate the file to schema 1"),
        "{message}"
    );
    assert!(SchemaVersion::site(-1).is_err());
}

#[test]
fn titles_follow_their_rules() {
    assert_eq!(SiteTitle::new("").err(), Some(InvalidValue::Empty));
    let longest = "t".repeat(SiteTitle::MAX);
    assert_eq!(
        SiteTitle::new(longest.clone()).map(|t| t.as_str().len()),
        Ok(200)
    );
    assert_eq!(
        SiteTitle::new(format!("{longest}t")).err(),
        Some(InvalidValue::TooLong {
            max: 200,
            found: 201
        })
    );
    assert_eq!(
        SiteTitle::new("é".repeat(200)).map(|t| t.as_str().chars().count()),
        Ok(200)
    );
    assert_eq!(
        SiteTitle::new("a\nb").err(),
        Some(InvalidValue::ControlCharacter)
    );
    assert_eq!(
        SiteTitle::new(" a").err(),
        Some(InvalidValue::SurroundingWhitespace)
    );
    assert_eq!(
        SiteTitle::new("a ").err(),
        Some(InvalidValue::SurroundingWhitespace)
    );
    assert_eq!(
        SiteTitle::new("A b").map(|t| t.as_str().to_owned()),
        Ok("A b".to_owned())
    );
}

#[test]
fn the_default_title_is_my_site() {
    assert_eq!(SiteTitle::default().as_str(), "My site");
    assert_eq!(SiteTitle::new("My site"), Ok(SiteTitle::default()));
}

#[test]
fn descriptions_allow_line_feeds_and_up_to_a_thousand_characters() {
    assert!(SiteDescription::new("one\ntwo").is_ok());
    assert_eq!(
        SiteDescription::new("one\ttwo").err(),
        Some(InvalidValue::ControlCharacter)
    );
    assert!(SiteDescription::new("d".repeat(1000)).is_ok());
    assert_eq!(
        SiteDescription::new("d".repeat(1001)).err(),
        Some(InvalidValue::TooLong {
            max: 1000,
            found: 1001
        })
    );
    assert_eq!(SiteDescription::new("").err(), Some(InvalidValue::Empty));
    assert_eq!(
        SiteDescription::new("x\n").err(),
        Some(InvalidValue::SurroundingWhitespace)
    );
    assert_eq!(
        SiteDescription::new("x").map(|d| d.as_str().to_owned()),
        Ok("x".to_owned())
    );
}

#[test]
fn base_addresses_are_checked_and_normalized() -> TestResult {
    assert_eq!(
        BaseAddress::parse("https://Example.com")?.as_str(),
        "https://example.com/"
    );
    assert_eq!(
        BaseAddress::parse("https://example.com")?,
        BaseAddress::parse("https://example.com/")?
    );
    assert_eq!(
        BaseAddress::parse("http://localhost:8080/blog")?.as_str(),
        "http://localhost:8080/blog/"
    );
    for value in ["example.com", "", "not an address"] {
        assert!(
            matches!(
                BaseAddress::parse(value),
                Err(InvalidValue::Malformed { .. })
            ),
            "{value}"
        );
    }
    let scheme = BaseAddress::parse("ftp://example.com").err();
    assert_eq!(
        scheme.clone().map(|e| e.to_string()).as_deref(),
        Some("must use `http` or `https`")
    );
    assert!(matches!(scheme, Some(InvalidValue::Scheme { .. })));
    for value in [
        "https://user@example.com/",
        "https://user:hunter2@example.com/",
    ] {
        let error = BaseAddress::parse(value).err();
        assert_eq!(error, Some(InvalidValue::Credentials), "{value}");
        if let Some(error) = error {
            assert_not_echoed(&error, "hunter2");
        }
    }
    for value in ["https://example.com/?a=1", "https://example.com/#top"] {
        assert!(
            matches!(
                BaseAddress::parse(value),
                Err(InvalidValue::Malformed { .. })
            ),
            "{value}"
        );
    }
    Ok(())
}

#[test]
fn time_zones_come_from_the_bundled_database() -> TestResult {
    assert_eq!(
        TimeZoneName::parse("Europe/London")?.as_str(),
        "Europe/London"
    );
    assert_eq!(TimeZoneName::parse("UTC")?, TimeZoneName::utc());
    assert_eq!(TimeZoneName::utc().as_str(), "UTC");
    assert_eq!(
        TimeZoneName::parse("Europe/Lodon").err(),
        Some(InvalidValue::UnknownTimeZone)
    );
    assert_eq!(
        TimeZoneName::parse("").err(),
        Some(InvalidValue::UnknownTimeZone)
    );
    let names = time_zone_names();
    assert!(names.iter().any(|n| n == "Europe/London"));
    assert!(names.len() > 300, "{}", names.len());
    Ok(())
}

#[test]
fn environment_names_follow_their_rules() {
    assert!(EnvironmentName::new("production").is_ok());
    assert!(EnvironmentName::new("pre-2").is_ok());
    assert_eq!(EnvironmentName::new("").err(), Some(InvalidValue::Empty));
    assert!(EnvironmentName::new("e".repeat(32)).is_ok());
    assert_eq!(
        EnvironmentName::new("e".repeat(33)).err(),
        Some(InvalidValue::TooLong { max: 32, found: 33 })
    );
    for value in ["Production", "2nd", "-a", "a_b", "a b"] {
        assert!(
            matches!(
                EnvironmentName::new(value),
                Err(InvalidValue::Malformed { .. })
            ),
            "{value}"
        );
    }
    assert_eq!(
        EnvironmentName::new("live").map(|n| n.to_string()),
        Ok("live".to_owned())
    );
}

#[test]
fn branch_names_follow_their_rules() {
    for value in ["main", "release/1.0", "a_b-c.d", "x.LOCK"] {
        assert_eq!(
            BranchName::new(value).map(|b| b.as_str().to_owned()),
            Ok(value.to_owned())
        );
    }
    assert_eq!(BranchName::new("").err(), Some(InvalidValue::Empty));
    assert!(BranchName::new("b".repeat(100)).is_ok());
    assert_eq!(
        BranchName::new("b".repeat(101)).err(),
        Some(InvalidValue::TooLong {
            max: 100,
            found: 101
        })
    );
    for value in [
        "-a", ".a", "/a", "a/", "a.", "a.lock", "a..b", "a//b", "a/.b", "HEAD", "a b", "a~b",
        "a@{b",
    ] {
        assert!(
            matches!(BranchName::new(value), Err(InvalidValue::Malformed { .. })),
            "{value}"
        );
    }
}

#[test]
fn environments_need_one_to_sixteen_distinct_branches() -> TestResult {
    assert_eq!(
        environments(&[]).err(),
        Some(InvalidValue::TooFew { min: 1 })
    );
    let names: Vec<(String, String)> = (0..17)
        .map(|i| (format!("e{i}"), format!("b{i}")))
        .collect();
    let borrowed: Vec<(&str, &str)> = names
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_str()))
        .collect();
    assert!(environments(borrowed.get(..16).unwrap_or_default()).is_ok());
    assert_eq!(
        environments(&borrowed).err(),
        Some(InvalidValue::TooMany { max: 16 })
    );
    let duplicate = environments(&[("production", "main"), ("staging", "main")]).err();
    assert_eq!(
        duplicate,
        Some(InvalidValue::DuplicateBranch {
            environment: EnvironmentName::new("staging")?,
            first: EnvironmentName::new("production")?,
        })
    );
    let message = duplicate.map_or_default(|e| e.to_string());
    assert_eq!(message, "names the same branch as environment `production`");
    let envs = environments(&[("production", "main"), ("staging", "staging")])?;
    assert_eq!(
        envs.branch("staging").map(BranchName::as_str),
        Some("staging")
    );
    assert_eq!(envs.branch("preview"), None);
    let order: Vec<&str> = envs.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(order, ["production", "staging"]);
    Ok(())
}

#[test]
fn site_configurations_expose_their_values() -> TestResult {
    let config = site(
        "Example",
        Some("About"),
        "Europe/London",
        &[("production", "main")],
    )?;
    assert_eq!(config.schema(), 1);
    assert_eq!(config.title().as_str(), "Example");
    assert_eq!(
        config.description().map(SiteDescription::as_str),
        Some("About")
    );
    assert_eq!(config.base_address().as_str(), "https://example.com/");
    assert_eq!(config.time_zone().as_str(), "Europe/London");
    assert_eq!(
        config
            .environments()
            .branch("production")
            .map(BranchName::as_str),
        Some("main")
    );
    Ok(())
}

#[test]
fn fingerprints_identify_values() -> TestResult {
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    assert_eq!(base.fingerprint(), base.clone().fingerprint());
    let variants = [
        site("Example!", None, "UTC", &[("production", "main")])?,
        site("Example", Some("About"), "UTC", &[("production", "main")])?,
        site("Example", None, "Europe/London", &[("production", "main")])?,
        site("Example", None, "UTC", &[("production", "trunk")])?,
        site("Example", None, "UTC", &[("live", "main")])?,
        site(
            "Example",
            None,
            "UTC",
            &[("production", "main"), ("staging", "staging")],
        )?,
    ];
    for variant in &variants {
        assert_ne!(variant.fingerprint(), base.fingerprint(), "{variant:?}");
    }
    let text = base.fingerprint().to_string();
    assert!(text.starts_with("sha256:"), "{text}");
    assert_eq!(text.len(), 7 + 64);
    assert!(
        text.chars()
            .skip(7)
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert_eq!(base.fingerprint().as_bytes().len(), 32);
    Ok(())
}

#[test]
fn content_types_are_part_of_a_site_and_of_its_fingerprint_only_when_declared() -> TestResult {
    use std::collections::BTreeSet;

    use domain::content::{
        ContentKind, ContentType, ContentTypes, Taxonomies, Taxonomy, TaxonomySlug, TermName,
        TypeSlug,
    };
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    assert_eq!(base.content_types(), &ContentTypes::default());
    assert_eq!(
        base.clone()
            .with_content_types(ContentTypes::default())?
            .fingerprint(),
        base.fingerprint(),
        "a site without declarations keeps its fingerprint"
    );
    let kind = |slug: &str| TypeSlug::new(slug).map(ContentKind::Custom);
    let declared = |list: &[(&str, &str, bool)]| -> Result<_, InvalidValue> {
        let types = list
            .iter()
            .map(|&(slug, name, hierarchical)| {
                Ok(ContentType::new(
                    kind(slug)?,
                    TermName::new(name)?,
                    hierarchical,
                ))
            })
            .collect::<Result<Vec<_>, InvalidValue>>()?;
        base.clone().with_content_types(ContentTypes::new(types)?)
    };
    let recipes = declared(&[("recipes", "Recipes", false)])?;
    assert_eq!(recipes.content_types().declared().count(), 1);
    let variants = [
        recipes.clone(),
        declared(&[("recipes", "Recipes", true)])?,
        declared(&[("recipes", "Dishes", false)])?,
        declared(&[("dishes", "Recipes", false)])?,
    ];
    let prints: BTreeSet<String> = variants
        .iter()
        .map(|v| v.fingerprint().to_string())
        .collect();
    assert_eq!(prints.len(), variants.len(), "every value changes it");
    assert!(!prints.contains(&base.fingerprint().to_string()));
    assert_eq!(
        declared(&[("recipes", "Recipes", false), ("docs", "Docs", true)])?.fingerprint(),
        declared(&[("docs", "Docs", true), ("recipes", "Recipes", false)])?.fingerprint(),
        "order does not matter"
    );
    let series = Taxonomies::new(
        vec![Taxonomy::new(
            TaxonomySlug::new("series")?,
            TermName::new("Series")?,
            true,
            BTreeSet::from([kind("recipes")?]),
        )?],
        None,
    )?;
    let classified = base.clone().with_taxonomies(series);
    assert_eq!(
        classified
            .clone()
            .with_content_types(ContentTypes::default()),
        Err(InvalidValue::UnknownKind),
        "a taxonomy may classify only declared kinds"
    );
    let with_recipes = ContentTypes::new(vec![ContentType::new(
        kind("recipes")?,
        TermName::new("Recipes")?,
        false,
    )])?;
    assert!(classified.with_content_types(with_recipes).is_ok());
    let named_like_a_taxonomy = ContentTypes::new(vec![ContentType::new(
        kind("tags")?,
        TermName::new("Tags")?,
        false,
    )])?;
    assert_eq!(
        base.with_content_types(named_like_a_taxonomy),
        Err(InvalidValue::ReservedType {
            slug: "tags".to_owned()
        })
    );
    Ok(())
}

#[test]
fn taxonomies_are_part_of_a_site_and_of_its_fingerprint_only_when_declared() -> TestResult {
    use std::collections::BTreeSet;

    use domain::content::{ContentKind, Taxonomies, Taxonomy, TaxonomySlug, TermName, TermPath};
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    assert_eq!(base.taxonomies(), &Taxonomies::default());
    assert_eq!(
        base.clone()
            .with_taxonomies(Taxonomies::default())
            .fingerprint(),
        base.fingerprint(),
        "a site without declarations keeps its fingerprint"
    );
    let taxonomy = |slug: &str, hierarchical: bool, kinds: &[ContentKind]| {
        Taxonomy::new(
            TaxonomySlug::new(slug)?,
            TermName::new("Series")?,
            hierarchical,
            kinds.iter().copied().collect::<BTreeSet<_>>(),
        )
    };
    let declared = |list: Vec<Taxonomy>, default: Option<&str>| -> Result<_, InvalidValue> {
        let default = default.map(TermPath::new).transpose()?;
        Ok(base
            .clone()
            .with_taxonomies(Taxonomies::new(list, default)?))
    };
    let series = declared(vec![taxonomy("series", true, &[ContentKind::Post])?], None)?;
    assert_eq!(series.taxonomies().declared().count(), 1);
    let variants = [
        series.clone(),
        declared(vec![taxonomy("series", false, &[ContentKind::Post])?], None)?,
        declared(vec![taxonomy("series", true, &[ContentKind::Page])?], None)?,
        declared(
            vec![taxonomy(
                "series",
                true,
                &[ContentKind::Post, ContentKind::Page],
            )?],
            None,
        )?,
        declared(vec![taxonomy("topics", true, &[ContentKind::Post])?], None)?,
        declared(Vec::new(), Some("news"))?,
        declared(Vec::new(), Some("news/general"))?,
    ];
    let prints: BTreeSet<String> = variants
        .iter()
        .map(|v| v.fingerprint().to_string())
        .collect();
    assert_eq!(
        prints.len(),
        variants.len(),
        "every value changes the fingerprint"
    );
    assert!(!prints.contains(&base.fingerprint().to_string()));
    let both = declared(
        vec![
            taxonomy("series", true, &[ContentKind::Post])?,
            taxonomy("audience", false, &[ContentKind::Page])?,
        ],
        None,
    )?;
    let swapped = declared(
        vec![
            taxonomy("audience", false, &[ContentKind::Page])?,
            taxonomy("series", true, &[ContentKind::Post])?,
        ],
        None,
    )?;
    assert_eq!(
        both.fingerprint(),
        swapped.fingerprint(),
        "order does not matter"
    );
    Ok(())
}

#[test]
fn permalinks_are_part_of_a_site_and_of_its_fingerprint_only_when_set() -> TestResult {
    use std::collections::BTreeSet;

    use domain::address::{Permalinks, Segment, Structure};
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    assert_eq!(base.permalinks(), &Permalinks::default());
    assert_eq!(
        base.clone()
            .with_permalinks(Permalinks::default())?
            .fingerprint(),
        base.fingerprint(),
        "a site with the defaults keeps its fingerprint"
    );
    let segment = Segment::new;
    let settings = [
        Permalinks {
            posts: Structure::parse("/{slug}/")?,
            ..Permalinks::default()
        },
        Permalinks {
            category_base: segment("topics")?,
            ..Permalinks::default()
        },
        Permalinks {
            tag_base: segment("labels")?,
            ..Permalinks::default()
        },
        Permalinks {
            author_base: segment("by")?,
            ..Permalinks::default()
        },
        Permalinks {
            page_base: segment("p")?,
            ..Permalinks::default()
        },
        Permalinks {
            date_base: Some(segment("date")?),
            ..Permalinks::default()
        },
        Permalinks {
            per_page: domain::address::PerPage::new(20)?,
            ..Permalinks::default()
        },
    ];
    let mut prints = BTreeSet::from([base.fingerprint().to_string()]);
    for permalinks in settings {
        let changed = base.clone().with_permalinks(permalinks.clone())?;
        assert_eq!(changed.permalinks(), &permalinks);
        assert!(
            prints.insert(changed.fingerprint().to_string()),
            "{permalinks:?}"
        );
    }
    assert_eq!(
        base.clone().with_permalinks(Permalinks {
            tag_base: segment("category")?,
            ..Permalinks::default()
        }),
        Err(InvalidValue::SameBase {
            first: "permalinks.category_base".to_owned(),
            second: "permalinks.tag_base".to_owned()
        })
    );
    Ok(())
}

#[test]
fn bases_of_types_and_taxonomies_are_part_of_a_fingerprint_and_checked() -> TestResult {
    use std::collections::BTreeSet;

    use domain::address::{Permalinks, Segment, Structure};
    use domain::content::{
        ContentKind, ContentType, ContentTypes, Taxonomies, Taxonomy, TaxonomySlug, TermName,
        TypeSlug,
    };
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    let recipes = ContentKind::Custom(TypeSlug::new("recipes")?);
    let typed = |base_of: Option<&str>, permalink: Option<&str>| -> Result<_, InvalidValue> {
        let declared = ContentType::new(recipes, TermName::new("Recipes")?, false).with_address(
            base_of.map(Segment::new).transpose()?,
            permalink.map(Structure::parse).transpose()?,
        )?;
        base.clone()
            .with_content_types(ContentTypes::new(vec![declared])?)
    };
    let plain = typed(None, None)?;
    for variant in [
        typed(Some("food"), None)?,
        typed(None, Some("/food/{slug}/"))?,
    ] {
        assert_ne!(variant.fingerprint(), plain.fingerprint());
    }
    assert_eq!(
        typed(Some("author"), None),
        Err(InvalidValue::SameBase {
            first: "permalinks.author_base".to_owned(),
            second: "types.recipes.base".to_owned()
        }),
        "types are checked against the permalinks"
    );
    let audience = |base_of: Option<&str>| -> Result<_, InvalidValue> {
        let taxonomy = Taxonomy::new(
            TaxonomySlug::new("audience")?,
            TermName::new("Audience")?,
            false,
            BTreeSet::from([ContentKind::Post]),
        )?
        .with_base(base_of.map(Segment::new).transpose()?);
        Ok(base
            .clone()
            .with_taxonomies(Taxonomies::new(vec![taxonomy], None)?))
    };
    assert_ne!(
        audience(Some("for"))?.fingerprint(),
        audience(None)?.fingerprint()
    );
    let addresses = base.addresses();
    assert_eq!(addresses.permalinks(), &Permalinks::default());
    Ok(())
}

#[test]
fn the_fingerprint_of_a_fixed_configuration_never_changes() -> TestResult {
    // The same on every platform and every build of this release (research R6, SC-004).
    let fixed = site(
        "Example",
        Some("Notes on examples"),
        "Europe/London",
        &[("production", "main"), ("staging", "staging")],
    )?;
    let fingerprint: Fingerprint = fixed.fingerprint();
    assert_eq!(fingerprint.to_string(), GOLDEN);
    Ok(())
}

/// The fingerprint `the_fingerprint_of_a_fixed_configuration_never_changes` expects.
pub const GOLDEN: &str = "sha256:07c24820f224e5690e79104f76893c8e7f5a2d40b1a63eb6af9076fcafefd550";

#[test]
fn site_directories_are_absolute() -> TestResult {
    assert_eq!(
        SiteDirectory::new(PathBuf::new()).err(),
        Some(InvalidValue::Empty)
    );
    assert_eq!(
        SiteDirectory::new(PathBuf::from("relative")).err(),
        Some(InvalidValue::NotAbsolute)
    );
    let directory = SiteDirectory::new(absolute("site"))?;
    assert_eq!(directory.path(), absolute("site"));
    assert_eq!(
        directory.repository(),
        absolute("site").join(REPOSITORY_DIRECTORY)
    );
    assert_eq!(
        directory.site_configuration(),
        absolute("site")
            .join("repository")
            .join(SITE_CONFIGURATION_FILE)
    );
    assert_eq!(SITE_CONFIGURATION_FILE, "site.toml");
    Ok(())
}

#[test]
fn remote_addresses_refuse_credentials_and_unencrypted_protocols() {
    for value in [
        "https://git.example.com/site.git",
        "ssh://git@git.example.com:2222/site.git",
        "ssh://git.example.com/site.git",
        "git@git.example.com:site.git",
        "git.example.com:site.git",
    ] {
        assert_eq!(
            RemoteAddress::parse(value).map(|a| a.as_str().to_owned()),
            Ok(value.to_owned())
        );
    }
    for value in [
        "https://token@git.example.com/site.git",
        "https://user:hunter2@git.example.com/site.git",
        "ssh://git:hunter2@git.example.com/site.git",
    ] {
        let error = RemoteAddress::parse(value).err();
        assert_eq!(error, Some(InvalidValue::Credentials), "{value}");
        if let Some(error) = error {
            assert_not_echoed(&error, "hunter2");
            assert_not_echoed(&error, "token");
        }
    }
    for value in [
        "http://git.example.com/site.git",
        "git://git.example.com/site.git",
    ] {
        assert_eq!(
            RemoteAddress::parse(value).err(),
            Some(InvalidValue::Insecure),
            "{value}"
        );
    }
    assert!(matches!(
        RemoteAddress::parse("ftp://x/y"),
        Err(InvalidValue::Scheme { .. })
    ));
    assert_eq!(RemoteAddress::parse("").err(), Some(InvalidValue::Empty));
    for value in [
        "https://",
        "ssh:///path",
        "git@:path",
        "host:",
        "a b:c",
        "nocolon",
    ] {
        assert!(
            matches!(
                RemoteAddress::parse(value),
                Err(InvalidValue::Malformed { .. })
            ),
            "{value}"
        );
    }
}

#[test]
fn repository_sources_are_paths_or_remote_addresses() -> TestResult {
    let base = absolute("settings");
    assert_eq!(
        RepositorySource::parse("../origin", &base)?,
        RepositorySource::Local(base.join("../origin"))
    );
    let elsewhere = absolute("elsewhere");
    assert_eq!(
        RepositorySource::parse(&elsewhere.to_string_lossy(), &base)?,
        RepositorySource::Local(elsewhere)
    );
    assert!(matches!(
        RepositorySource::parse("git@host:site.git", &base)?,
        RepositorySource::Remote(_)
    ));
    assert!(matches!(
        RepositorySource::parse("https://host/site.git", &base)?,
        RepositorySource::Remote(_)
    ));
    assert_eq!(
        RepositorySource::parse("http://host/site.git", &base).err(),
        Some(InvalidValue::Insecure)
    );
    assert_eq!(
        RepositorySource::parse("", &base).err(),
        Some(InvalidValue::Empty)
    );
    assert_eq!(
        RepositorySource::parse("origin", Path::new("relative")).err(),
        Some(InvalidValue::NotAbsolute)
    );
    Ok(())
}

#[test]
fn instance_settings_hold_their_values() -> TestResult {
    let directory = SiteDirectory::new(absolute("site"))?;
    let remote = RepositorySource::Remote(RemoteAddress::parse("git@host:site.git")?);
    let settings = InstanceSettings::new(directory.clone(), Some(remote.clone()));
    assert_eq!(settings.site_directory(), &directory);
    assert_eq!(settings.repository(), Some(&remote));
    let commit = CommitId::from_bytes([7; 20]);
    assert_eq!(settings.trusted_commit(), None);
    assert_eq!(
        settings
            .with_trusted_commit(Some(commit.clone()))
            .trusted_commit(),
        Some(&commit)
    );
    assert_eq!(InstanceSettings::new(directory, None).repository(), None);
    Ok(())
}

#[test]
fn messages_name_the_rule() {
    let cases = [
        (InvalidValue::Empty, "must not be empty"),
        (
            InvalidValue::TooLong { max: 3, found: 4 },
            "must be at most 3 characters long, but is 4",
        ),
        (
            InvalidValue::ControlCharacter,
            "must not contain control characters",
        ),
        (
            InvalidValue::SurroundingWhitespace,
            "must not start or end with whitespace",
        ),
        (InvalidValue::NotAbsolute, "must be an absolute path"),
        (
            InvalidValue::UnknownTimeZone,
            "is not a time zone in the IANA database",
        ),
        (
            InvalidValue::TooMany { max: 16 },
            "must have at most 16 entries",
        ),
        (
            InvalidValue::TooFew { min: 1 },
            "must have at least 1 entry",
        ),
    ];
    for (error, message) in cases {
        assert_eq!(error.to_string(), message);
    }
    assert!(
        InvalidValue::Credentials
            .to_string()
            .contains("user name or password")
    );
    assert!(InvalidValue::Insecure.to_string().contains("unencrypted"));
}

#[test]
fn the_index_lives_beside_the_repository_never_inside_it() -> TestResult {
    let directory = SiteDirectory::new(absolute("site"))?;
    assert_eq!(directory.index(), absolute("site").join(INDEX_DIRECTORY));
    assert!(!directory.index().starts_with(directory.repository()));
    assert_eq!(directory.index().parent(), Some(directory.path()));
    assert_eq!(directory.former_index(), directory.index().join("told"));
    assert_eq!(directory.operations(), absolute("site").join("ops"));
    Ok(())
}

#[test]
fn redirects_are_part_of_a_site_and_of_its_fingerprint_only_when_set() -> TestResult {
    use std::collections::BTreeSet;

    use domain::redirect::{Declared, Destination, Redirects};
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    assert_eq!(base.redirects(), &Redirects::default());
    assert_eq!(
        base.clone()
            .with_redirects(Redirects::default())
            .fingerprint(),
        base.fingerprint(),
        "a site without redirects keeps its fingerprint"
    );
    let redirects = |from: &str, to: &str, permanent, below| {
        let at = base.base_address();
        let declared = Declared::new(
            Declared::source(from, at)?,
            Destination::parse(to, at)?,
            permanent,
            below,
        )?;
        Redirects::new(true, vec![declared]).map_err(|_| InvalidValue::Duplicate)
    };
    let off = Redirects::new(false, Vec::new()).map_err(|_| InvalidValue::Duplicate)?;
    let mut prints = BTreeSet::from([base.fingerprint().to_string()]);
    for settings in [
        off,
        redirects("/a/", "/b/", true, false)?,
        redirects("/c/", "/b/", true, false)?,
        redirects("/a/", "/c/", true, false)?,
        redirects("/a/", "/b/", false, false)?,
        redirects("/a/", "/b/", true, true)?,
    ] {
        let changed = base.clone().with_redirects(settings.clone());
        assert_eq!(changed.redirects(), &settings);
        assert!(
            prints.insert(changed.fingerprint().to_string()),
            "{settings:?}"
        );
    }
    Ok(())
}

#[test]
fn permitted_html_is_part_of_a_site_and_of_its_fingerprint_only_when_added_to() -> TestResult {
    use std::collections::{BTreeMap, BTreeSet};

    use domain::html::{AttributeName, ElementName, PermittedHtml};
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    assert_eq!(base.html(), &PermittedHtml::built_in());
    let html = |everywhere: &[&str], elements: &[(&str, &[&str])]| {
        let names = |names: &[&str]| {
            names
                .iter()
                .map(|name| AttributeName::parse(name))
                .collect::<Result<BTreeSet<_>, _>>()
        };
        let elements = elements
            .iter()
            .map(|(name, own)| Ok((ElementName::parse(name)?, names(own)?)))
            .collect::<Result<BTreeMap<_, _>, InvalidValue>>()?;
        PermittedHtml::built_in().with(names(everywhere)?, elements)
    };
    let mut prints = BTreeSet::from([base.fingerprint().to_string()]);
    assert!(
        prints.contains(
            &base
                .clone()
                .with_html(html(&[], &[])?)
                .fingerprint()
                .to_string()
        ),
        "a site that adds nothing keeps its fingerprint"
    );
    for added in [
        html(&["class"], &[])?,
        html(&["class", "role"], &[])?,
        html(&[], &[("p", &["class"])])?,
        html(&[], &[("p", &["class"]), ("nav", &[])])?,
        html(&[], &[("nav", &[])])?,
        html(&["class"], &[("nav", &[])])?,
    ] {
        let changed = base.clone().with_html(added.clone());
        assert_eq!(changed.html(), &added);
        assert!(
            prints.insert(changed.fingerprint().to_string()),
            "{added:?}"
        );
    }
    Ok(())
}

#[test]
fn ingress_rules_are_part_of_a_site_and_of_its_fingerprint_only_when_changed() -> TestResult {
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    assert_eq!(base.rate_limit(), Some(RateLimit::default()));
    assert!(base.cors().is_empty());
    let mut prints = BTreeSet::from([base.fingerprint().to_string()]);
    let written = base
        .clone()
        .with_rate_limit(Some(RateLimit::new(1_200, Some(600))?))
        .with_cors(CorsRules::default());
    assert_eq!(written.fingerprint(), base.fingerprint());
    for limit in [
        None,
        Some(RateLimit::new(1_200, Some(601))?),
        Some(RateLimit::new(1_201, Some(600))?),
    ] {
        let changed = base.clone().with_rate_limit(limit);
        assert_eq!(changed.rate_limit(), limit);
        assert!(
            prints.insert(changed.fingerprint().to_string()),
            "{limit:?}"
        );
    }
    let origin = |text| Origin::parse(text);
    let app = origin("https://app.example.com")?;
    let other = origin("https://other.example")?;
    let media = Address::new(["media"])?;
    let named = |origins| CorsRule::named(media.clone(), origins).map_err(|_| InvalidValue::Empty);
    for rule in [
        CorsRule::everyone(Address::home()),
        CorsRule::everyone(media.clone()),
        named(vec![app.clone()])?,
        named(vec![app.clone(), other.clone()])?,
    ] {
        let rules = CorsRules::new(vec![rule]).map_err(|_| InvalidValue::Empty)?;
        let changed = base.clone().with_cors(rules.clone());
        assert_eq!(changed.cors(), &rules);
        assert!(
            prints.insert(changed.fingerprint().to_string()),
            "{rules:?}"
        );
    }
    let print = |origins| {
        named(origins).map(|rule| {
            CorsRules::new(vec![rule]).map(|rules| base.clone().with_cors(rules).fingerprint())
        })
    };
    assert_eq!(
        print(vec![app.clone(), other.clone()])?,
        print(vec![other, app])?
    );
    Ok(())
}

#[test]
fn a_theme_is_part_of_a_site_and_of_its_fingerprint_only_when_named() -> TestResult {
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    assert_eq!(base.theme(), None);
    let none = base.clone().with_theme(None);
    assert_eq!(none.fingerprint(), base.fingerprint());
    let mut prints = BTreeSet::from([base.fingerprint().to_string()]);
    for name in ["acme/plain", "acme/other"] {
        let theme = ExtensionId::parse(name)?;
        let shown = base.clone().with_theme(Some(theme.clone()));
        assert_eq!(shown.theme(), Some(&theme));
        assert!(prints.insert(shown.fingerprint().to_string()), "{name}");
    }
    Ok(())
}

/// specs/026-plugin-response-proposals research R11.
#[test]
fn an_order_of_plugins_is_part_of_a_site_and_of_its_fingerprint_only_when_given() -> TestResult {
    let base = site("Example", None, "UTC", &[("production", "main")])?;
    assert_eq!(base.plugin_order().names(), []);
    let (a, b) = (ExtensionId::parse("acme/a")?, ExtensionId::parse("beta/b")?);
    let with = |names: Vec<ExtensionId>| {
        let order = PluginOrder::new(names).map_err(|(_, error)| error)?;
        let site = base.clone().with_plugin_order(order.clone());
        assert_eq!(site.plugin_order(), &order);
        Ok::<_, InvalidValue>(site.fingerprint().to_string())
    };
    assert_eq!(with(Vec::new())?, base.fingerprint().to_string());
    let prints = [
        with(Vec::new())?,
        with(vec![a.clone()])?,
        with(vec![a.clone(), b.clone()])?,
        with(vec![b, a])?,
    ];
    assert_eq!(BTreeSet::from(prints).len(), 4);
    Ok(())
}

#[test]
fn a_base_address_cannot_lie_where_the_servers_own_addresses_are() -> TestResult {
    for address in [
        "https://example.com/_whisper",
        "https://example.com/_whisper/blog/",
        "https://example.com/%5FWhisper/",
    ] {
        assert!(
            matches!(
                BaseAddress::parse(address),
                Err(InvalidValue::Malformed { .. })
            ),
            "{address}"
        );
    }
    BaseAddress::parse("https://example.com/blog/_whisper/").map(|_| ())
}

#[test]
fn a_server_listens_on_this_machine_only_unless_told_otherwise() -> TestResult {
    let settings = InstanceSettings::new(SiteDirectory::new(absolute("site"))?, None);
    assert_eq!(settings.server(), &ServerSettings::default());
    assert_eq!(settings.server().listen.to_string(), "127.0.0.1:8080");
    assert_eq!(settings.server().environment, None);
    assert_eq!(settings.server().trusted_proxies, TrustedProxies::default());
    let server = ServerSettings {
        listen: ServerSettings::listen("[::1]:0")?,
        environment: Some(EnvironmentName::new("staging")?),
        trusted_proxies: TrustedProxies::new(vec![Network::parse("10.0.0.0/8")?])?,
        ..ServerSettings::default()
    };
    assert_eq!(settings.with_server(server.clone()).server(), &server);
    for refused in ["localhost:8080", "127.0.0.1", "8080", ":8080", "", "::1:80"] {
        let error = ServerSettings::listen(refused);
        assert!(
            matches!(error, Err(InvalidValue::Malformed { .. })),
            "{refused}"
        );
    }
    Ok(())
}

#[test]
fn delivered_media_is_kept_outside_the_repository() -> TestResult {
    let directory = SiteDirectory::new(absolute("site"))?;
    assert_eq!(
        directory.media_cache(),
        absolute("site").join("cache").join("media")
    );
    Ok(())
}
