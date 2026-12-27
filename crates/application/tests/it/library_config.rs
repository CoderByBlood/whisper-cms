//! Contract tests of `[library.<name>]` and `media.variants` in `site.toml` (specs/037-media-references
//! contracts/configuration.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;

use application::configuration::{ProblemCode, SourceFile, validate_site};
use domain::configuration::SiteConfiguration;

use crate::history::{SITE, document, settings};

/// The setting, code, and help of each problem of a site with `more`.
fn problems(more: &str) -> Vec<(String, ProblemCode, String)> {
    problems_of(&format!("{SITE}{more}"))
}

/// The same of the site `text`.
fn problems_of(text: &str) -> Vec<(String, ProblemCode, String)> {
    let file = SourceFile {
        path: PathBuf::from("site.toml"),
        root: document(text).unwrap(),
    };
    let told = validate_site(&file).unwrap_err();
    let told = { told.files.iter() }
        .flat_map(|(_, problems)| problems.iter())
        .map(|one| {
            assert!(one.position.is_some(), "{one:?}");
            (
                one.setting.clone().unwrap_or_default(),
                one.code,
                one.help.clone().unwrap_or_default(),
            )
        });
    told.collect()
}

const PHOTOS: &str = "[library.photos]\nplugin = \"acme/photocloud\"\n";

#[test]
fn a_site_names_its_sources_and_what_makes_variants() {
    let more = format!(
        "[media]\nvariants = \"photos\"\n{PHOTOS}[library.photos.values]\naccount = \"regatta\"\n[library.old-photos]\nplugin \
         = \"acme/photocloud\"\n"
    );
    let site = settings(&format!("{SITE}{more}"));
    let all: Vec<_> = site
        .library()
        .iter()
        .map(|(name, source)| {
            let values: Vec<_> = source
                .values
                .iter()
                .map(|(name, value)| format!("{name}={}", value.as_str()))
                .collect();
            format!("{name} {} {}", source.plugin, values.concat())
        })
        .collect();
    assert_eq!(
        all,
        [
            "old-photos acme/photocloud ",
            "photos acme/photocloud account=regatta"
        ]
    );
    assert_eq!(site.library().variants().unwrap().as_str(), "photos");
    assert_eq!(settings(SITE).library().iter().count(), 0);
}

#[test]
fn every_problem_of_a_source_is_told_at_its_place() {
    let (value, typed) = (ProblemCode::InvalidValue, ProblemCode::WrongType);
    let write = "write it as in `[library.photos]`, with `plugin = \"acme/photocloud\"` \
                 (docs/guide/media.md#media-with-a-service)";
    for (more, setting, code) in [
        (
            "[library.Photos]\nplugin = \"acme/photocloud\"\n",
            "library.Photos",
            value,
        ),
        (
            "[library.photos]\nplugin = \"photocloud\"\n",
            "library.photos.plugin",
            value,
        ),
        (
            "[library.photos]\nplugin = 1\n",
            "library.photos.plugin",
            typed,
        ),
        (
            "[library.photos]\nplugin = \"acme/a\"\nhost = \"x\"\n",
            "library.photos.host",
            ProblemCode::UnknownSetting,
        ),
        (
            "[library.photos.values]\naccount = \"a\"\n",
            "library.photos.plugin",
            ProblemCode::MissingSetting,
        ),
        ("[library]\nphotos = 1\n", "library.photos", typed),
        (
            "[library.photos]\nplugin = \"acme/a\"\nvalues = 1\n",
            "library.photos.values",
            typed,
        ),
        (
            "[library.photos]\nplugin = \"acme/a\"\n[library.photos.values]\naccount = 1\n",
            "library.photos.values.account",
            typed,
        ),
        (
            "[library.photos]\nplugin = \"acme/a\"\n[library.photos.values]\naccount = \"a/b\"\n",
            "library.photos.values.account",
            value,
        ),
        (
            "[library.photos]\nplugin = \"acme/a\"\n[library.photos.values]\nAccount = \"a\"\n",
            "library.photos.values.Account",
            value,
        ),
        ("[media]\nvariants = 1\n", "media.variants", typed),
        ("[media]\nvariants = \"A B\"\n", "media.variants", value),
    ] {
        let found = problems(more);
        let told: Vec<_> = found
            .iter()
            .map(|(setting, code, _)| (setting.as_str(), *code))
            .collect();
        assert_eq!(told, [(setting, code)], "{more}");
    }
    let found = problems_of(&format!("library = 1\n{SITE}"));
    assert_eq!((found.len(), found[0].0.as_str()), (1, "library"));
    assert_eq!(found[0].1, typed);
    let found = problems("[library.photos]\nplugin = 1\n");
    assert_eq!(found[0].2, write);
}

#[test]
fn what_makes_variants_is_a_source_of_the_site() {
    let help = |name: &str| -> String {
        let found = problems(&format!("[media]\nvariants = \"{name}\"\n{PHOTOS}"));
        found.into_iter().map(|(_, _, help)| help).collect()
    };
    assert_eq!(help("photo"), "did you mean `photos`?");
    assert_eq!(help("elsewhere"), "name it as in `[library.elsewhere]`");
    // Beside a source that is wrong, only that one is told.
    let found = problems("[media]\nvariants = \"photo\"\n[library.photo]\nplugin = 1\n");
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_site_has_a_limited_number_of_sources() {
    let many = |count: usize| {
        let all = (0..count).map(|n| format!("[library.s{n}]\nplugin = \"acme/a\"\n"));
        all.collect::<String>()
    };
    let site = settings(&format!("{SITE}{}", many(32)));
    assert_eq!(site.library().iter().count(), 32);
    let found = problems(&many(33));
    assert_eq!((found.len(), found[0].0.as_str()), (1, "library"));
}

/// Another account, plugin, or name is another configuration.
#[test]
fn the_fingerprint_changes_with_the_library() {
    let of = |more: &str| -> SiteConfiguration { settings(&format!("{SITE}{more}")) };
    let all = [
        String::new(),
        PHOTOS.to_owned(),
        PHOTOS.replace("[library.photos]", "[library.pictures]"),
        PHOTOS.replace("acme/", "other/"),
        format!("{PHOTOS}[library.photos.values]\naccount = \"a\"\n"),
        format!("{PHOTOS}[library.photos.values]\naccount = \"b\"\n"),
        format!("[media]\nvariants = \"photos\"\n{PHOTOS}"),
    ];
    let different: std::collections::BTreeSet<_> = all
        .iter()
        .map(|more| of(more).fingerprint().to_string())
        .collect();
    assert_eq!(different.len(), all.len());
}
