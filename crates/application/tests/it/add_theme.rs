//! Putting a theme in a site: every row of `whisper theme add`, that only what is missing is written, and
//! that a failure at any step leaves everything as it was (specs/032-default-theme FR-032 to FR-034,
//! contracts/whisper-cli.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::{Path, PathBuf};

use application::configuration::{
    AddThemeError, Change, ConfigurationFiles as _, Invalid, Links, NewTheme, NotAdded, ThemeAdded,
    add_theme,
};
use application::extensions::{CheckError, InstallError, InstallOutcome, PlaceError};
use domain::extension::ExtensionVersion;
use domain::policy::{IdentityName, Publisher};
use domain::repository::RepositoryPath;
use testkit::fakes::{
    FakeConfigurationFiles, FakePackageFiles, FakePackagePlace, FakePolicyEngine, FakeThemeSetting,
};
use testkit::packages::Package;

use crate::support::packages::{FOLDER, Shop, extension, key, signed};
use crate::support::{abs, policy_files, policy_set};

const SITE: &str = "schema = 1\n[site]\ntitle = \"A\"\nbase_address = \"https://a.example/\"\n\
                    time_zone = \"UTC\"\n[environments]\nproduction = \"main\"\n";

const GRANTS: &str =
    "schema = 1\nkind = \"grants\"\n[grants.\"acme/plain\"]\ncapabilities = [\"log\"]\n";

/// The text that trusts `acme` with the key number `seed`.
fn trust(seed: u8) -> String {
    format!(
        "schema = 1\nkind = \"publishers\"\n[publishers.acme]\nkeys = [\"{}\"]\n",
        key(seed)
    )
}

fn top() -> &'static Path {
    Path::new(abs("/site/repository"))
}

fn at(path: &str) -> PathBuf {
    top().join(path)
}

fn plain(version: &str) -> Package {
    signed(Package::theme("acme/plain", version))
}

/// The site, with `present` installed, and what is offered to it.
fn shop(present: Option<&Package>) -> Shop {
    let files = plain("1.0.0").add_to(FakePackageFiles::default(), Path::new(FOLDER));
    let files = present.into_iter().fold(files, |files, package| {
        package.add_to(files, &at("extensions/acme/plain"))
    });
    let mut shop = Shop::new(files);
    shop.documents = policy_files(&policy_set().unwrap()).with_flat_documents();
    having(shop, "site.toml", SITE)
}

/// `shop` whose site has the text `text` at `path`.
fn having(mut shop: Shop, path: &str, text: &str) -> Shop {
    shop.documents = shop.documents.with_text(&at(path), text);
    shop
}

/// `shop`, whose file at `path` cannot be written once.
fn refusing(mut shop: Shop, path: &str) -> Shop {
    shop.documents = shop.documents.fail_at(&at(path));
    shop
}

fn add(shop: &Shop, place: &FakePackagePlace) -> Result<ThemeAdded, AddThemeError> {
    let acme = IdentityName::new("acme").unwrap();
    let theme = NewTheme {
        folder: Path::new(FOLDER),
        id: &extension("acme/plain"),
        publisher: &Publisher::new(acme, vec![key(1)]).unwrap(),
        trust: &trust(1),
        grants: GRANTS,
    };
    let engine = FakePolicyEngine::default();
    add_theme(
        &shop.ports(),
        &engine,
        place,
        &FakeThemeSetting,
        top(),
        &theme,
    )
}

fn text(documents: &FakeConfigurationFiles, path: &str) -> Option<String> {
    documents.read_text(&at(path), Links::Refused).ok()
}

/// What was written, replaced, or removed.
fn writes(shop: &Shop) -> Vec<String> {
    shop.documents.calls()
}

/// Whether the package was placed.
fn placed(place: &FakePackagePlace) -> bool {
    let folder = RepositoryPath::new("extensions/acme/plain").unwrap();
    place.package(&folder).is_some()
}

/// Adding fails with an error, and the site is as it was.
fn refused(shop: &Shop, place: &FakePackagePlace) -> AddThemeError {
    let state = || {
        let paths = shop.documents.paths();
        let texts: Vec<_> = paths
            .iter()
            .map(|path| shop.documents.read_text(path, Links::Refused).ok())
            .collect();
        (paths, texts)
    };
    let before = state();
    let error = add(shop, place).unwrap_err();
    assert_eq!(state(), before, "{error}");
    assert!(!placed(place), "{error}");
    error
}

/// The word for what was `added`, and the line for a person, which must be `said`.
fn told(added: &ThemeAdded) -> (&'static str, &'static str) {
    let lines = [
        "added the theme acme/plain 1.0.0",
        "replaced acme/plain 0.9.0 with 1.0.0",
    ];
    let line = lines.into_iter().find(|line| *line == added.headline());
    (added.outcome(), line.unwrap())
}

#[test]
fn every_refusal_has_its_word() {
    let id = || Box::new(extension("acme/plain"));
    let version = |text: &str| ExtensionVersion::parse(text).unwrap();
    for (error, word) in [
        (AddThemeError::NoSite(String::new()), "no-site"),
        (
            AddThemeError::Site(Invalid::new(vec![])),
            "invalid-configuration",
        ),
        (
            AddThemeError::Policy(Invalid::new(vec![])),
            "invalid-policy",
        ),
        (
            AddThemeError::PublisherDiffers(IdentityName::new("acme").unwrap()),
            "publisher-differs",
        ),
        (AddThemeError::Changed(id()), "package-changed"),
        (
            AddThemeError::Newer {
                id: id(),
                installed: version("2.0.0"),
                offered: version("1.0.0"),
            },
            "package-newer",
        ),
        (AddThemeError::Setting(NotAdded::NoTable, id()), "not-added"),
        (AddThemeError::Package(CheckError::NotFound), "not-added"),
        (
            AddThemeError::Install(InstallError::Place(PlaceError::Busy)),
            "not-added",
        ),
    ] {
        assert_eq!(error.reason(), word, "{error}");
    }
}

#[test]
fn a_site_without_the_theme_gets_all_of_it() {
    let (shop, place) = (shop(None), FakePackagePlace::default());
    let added = add(&shop, &place).unwrap();
    let changes = [
        &added.package,
        &added.publisher,
        &added.grants,
        &added.theme,
    ];
    assert_eq!(changes, [&Change::Added; 4]);
    assert_eq!(told(&added), ("added", "added the theme acme/plain 1.0.0"));
    assert_eq!(added.installed.outcome, InstallOutcome::Installed);
    let files = ["policy/acme-publisher.toml", "policy/acme-grants.toml"];
    assert_eq!(added.files, files.map(at));
    assert_eq!(text(&shop.documents, files[0]).unwrap(), trust(1));
    assert_eq!(text(&shop.documents, files[1]).unwrap(), GRANTS);
    let named = SITE.replace("[site]\n", "[site]\ntheme = \"acme/plain\"\n");
    assert_eq!(text(&shop.documents, "site.toml").unwrap(), named);
    assert!(placed(&place));
}

#[test]
fn a_site_that_has_all_of_it_is_left_alone() {
    let shop = shop(Some(&plain("1.0.0")));
    let shop = having(shop, "policy/publishers.toml", &trust(1));
    let shop = having(
        shop,
        "policy/grants.toml",
        &GRANTS.replace("log", "read-content"),
    );
    let named = SITE.replace("[site]\n", "[site]\ntheme = \"acme/plain\"\n");
    let shop = having(shop, "site.toml", &named);
    let place = FakePackagePlace::default();
    let added = add(&shop, &place).unwrap();
    let changes = [
        &added.package,
        &added.publisher,
        &added.grants,
        &added.theme,
    ];
    assert_eq!(changes, [&Change::Unchanged; 4]);
    assert_eq!(added.outcome(), "unchanged");
    assert_eq!(writes(&shop), Vec::<String>::new(), "nothing is written");
    assert!(!placed(&place));
}

#[test]
fn an_older_version_gives_way_and_another_theme_stays() {
    let shop = shop(Some(&plain("0.9.0")));
    let shop = having(shop, "policy/publishers.toml", &trust(1));
    let named = SITE.replace("[site]\n", "[site]\ntheme = \"acme/other\"\n");
    let shop = having(shop, "site.toml", &named);
    let place = FakePackagePlace::default();
    let added = add(&shop, &place).unwrap();
    let before = added.installed.outcome.clone();
    let InstallOutcome::Replaced { from: Some(from) } = before else {
        panic!("{before:?}");
    };
    assert_eq!(added.package, Change::Replaced(from));
    let said = "replaced acme/plain 0.9.0 with 1.0.0";
    assert_eq!(told(&added), ("replaced", said));
    let words = [
        &added.package,
        &added.theme,
        &added.publisher,
        &added.grants,
    ]
    .map(|change| (change.name(), change.before()));
    let was = |text: &str| Some(text.to_owned());
    let expected = [
        ("replaced", was("0.9.0")),
        ("left", was("acme/other")),
        ("unchanged", None),
        ("added", None),
    ];
    assert_eq!(words, expected);
    assert_eq!(added.theme, Change::Left(extension("acme/other")));
    assert_eq!(added.publisher, Change::Unchanged);
    assert_eq!(added.grants, Change::Added);
    assert_eq!(text(&shop.documents, "site.toml").unwrap(), named);
    assert_eq!(writes(&shop).len(), 1, "the grants alone");
}

#[test]
fn an_installed_package_that_the_site_does_not_trust_yet_is_known_by_its_key() {
    let place = FakePackagePlace::default();
    let added = add(&shop(Some(&plain("1.0.0"))), &place).unwrap();
    assert_eq!(added.package, Change::Unchanged);
    assert_eq!(added.publisher, Change::Added);
}

#[test]
fn a_changed_and_a_newer_package_are_left_alone() {
    let place = FakePackagePlace::default();
    let changed = plain("1.0.0").with("assets/css/site.css", b"body { margin: 1px }\n");
    let error = refused(&shop(Some(&changed)), &place);
    assert!(matches!(error, AddThemeError::Changed(_)), "{error}");
    assert!(error.to_string().contains("were changed"), "{error}");
    let error = refused(&shop(Some(&plain("1.0.1"))), &place);
    assert!(matches!(error, AddThemeError::Newer { .. }), "{error}");
    let said = error.to_string();
    assert!(said.starts_with("acme/plain 1.0.1 is installed, which is newer than 1.0.0"));
}

#[test]
fn a_publisher_that_the_site_knows_with_another_key_is_not_replaced() {
    let shop = having(shop(None), "policy/publishers.toml", &trust(2));
    let error = refused(&shop, &FakePackagePlace::default());
    assert!(matches!(error, AddThemeError::PublisherDiffers(_)));
    assert!(error.to_string().contains("trusts `acme` with another key"));
}

#[test]
fn a_site_that_is_not_valid_is_left_alone() {
    let place = FakePackagePlace::default();
    let error = refused(&having(shop(None), "site.toml", "schema = 1\n"), &place);
    assert!(matches!(error, AddThemeError::Site(_)), "{error}");
    let error = refused(&having(shop(None), "site.toml", "nothing"), &place);
    assert!(matches!(error, AddThemeError::Site(_)), "{error}");
    let shop_with = having(shop(None), "policy/more.toml", "schema = 1\n");
    let error = refused(&shop_with, &place);
    assert!(matches!(error, AddThemeError::Policy(_)), "{error}");
}

#[test]
fn a_site_configuration_without_a_line_for_the_setting_is_left_alone() {
    let inline = "schema = 1\nsite = { title = \"A\", base_address = \"https://a.example/\", time_zone = \"UTC\" }\n\
                  [environments]\nproduction = \"main\"\n";
    let shop = having(shop(None), "site.toml", inline);
    let error = refused(&shop, &FakePackagePlace::default());
    let id = Box::new(extension("acme/plain"));
    assert_eq!(error, AddThemeError::Setting(NotAdded::NoTable, id));
    let said = error.to_string();
    assert!(said.contains("write `theme = \"acme/plain\"`"), "{said}");
}

#[test]
fn a_package_that_is_not_accepted_is_not_added() {
    let mut shop = shop(None);
    shop.files = FakePackageFiles::default();
    let error = refused(&shop, &FakePackagePlace::default());
    assert_eq!(error, AddThemeError::Package(CheckError::NotFound));
}

#[test]
fn a_failure_at_any_step_leaves_everything_as_it_was() {
    for path in [
        "policy/acme-publisher.toml",
        "policy/acme-grants.toml",
        "site.toml",
    ] {
        let shop = refusing(shop(None), path);
        let error = refused(&shop, &FakePackagePlace::default());
        assert!(matches!(error, AddThemeError::Write(_)), "{path}: {error}");
        assert_eq!(error.reason(), "unwritable");
    }
    let error = refused(&shop(None), &FakePackagePlace::busy());
    let busy = InstallError::Place(PlaceError::Busy);
    assert_eq!(error, AddThemeError::Install(busy));
}

#[test]
fn a_key_that_another_publisher_has_is_a_problem_of_the_policy() {
    let other = trust(1).replace("publishers.acme", "publishers.other");
    let shop = having(shop(None), "policy/publishers.toml", &other);
    let error = refused(&shop, &FakePackagePlace::default());
    let AddThemeError::Install(InstallError::Policy(_)) = error else {
        panic!("{error:?}");
    };
}
