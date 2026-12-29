//! The values that a site gives an extension: which apply in each environment, and every problem of a
//! settings file at its place (specs/029-extension-configuration contracts/configuration.md, *Settings
//! files*).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::collections::BTreeSet;
use std::path::Path;

use application::configuration::{Position, Problem, ProblemCode};
use application::content::CheckedContent;
use application::extensions::{
    CheckedSettings, InstalledExtensions, NoticeCode, SettingsFiles, check_installed,
    check_settings, review_media,
};
use application::media::review_library;
use domain::content::Written;
use domain::extension::Manifest;
use domain::setting::{FileValues, Reading, SettingType, Settings, Source};
use testkit::fakes::FakePackageFiles;
use testkit::packages::Package;

use crate::support::packages::{Shop, extension, granting, signed};
use crate::support::settings::{SETTINGS, Site, environment, with};

use ProblemCode::{InvalidValue, MissingSetting, UnknownSetting, WrongType};

const SHARED: &str = "acme/shop/settings.toml";
const STAGING: &str = "acme/shop/settings.staging.toml";

/// The declarations of contracts/configuration.md.
const SHOP: &str = "
[settings.currency]
type = \"choice\"
values = [\"EUR\", \"USD\"]
required = true

[settings.days]
type = \"integer\"
min = 1
max = 90
default = 14

[settings.logo]
type = \"media\"

[settings.rates]
type = \"group\"
max_count = 3

[settings.rates.fields.country]
type = \"text\"
max_length = 2
required = true

[settings.rates.fields.price]
type = \"decimal\"
min = 0
default = 4.5
";

/// A package of `acme/shop` that declares `settings`.
fn package(settings: &str) -> Package {
    let end = "host_interface = \"^0.3\"\n";
    let request = if settings.is_empty() {
        ""
    } else {
        "[capabilities.read-settings]\nneed = \"optional\"\n"
    };
    let package = Package::plugin("acme/shop", "1.0.0")
        .manifest_with(end, &format!("{end}{request}{settings}"));
    signed(package)
}

fn manifest(settings: &str) -> Manifest {
    let checked = Shop::with(&package(settings)).check(None, None).unwrap();
    checked.manifest().clone()
}

/// What `files`, which are below the folder of settings, give an extension that declares `settings`, on a
/// site with `production` and `staging`.
fn check_in(settings: &str, files: FakePackageFiles) -> CheckedSettings {
    let shop = Shop::new(files);
    let site = Site::new(&["production", "staging"]);
    let site = site.settings();
    let found = SettingsFiles::find(&shop.files, &site);
    let ports = (&shop.files, &shop.documents);
    check_settings(
        ports,
        &manifest(settings),
        &found,
        &site,
        &FileValues::default(),
    )
}

fn check(settings: &str, files: &[(&str, &str)]) -> CheckedSettings {
    check_in(settings, with(FakePackageFiles::default(), files))
}

/// The settings in `name`.
fn given<'a>(checked: &'a CheckedSettings, name: &str) -> &'a Settings {
    let found = checked.settings(&environment(name));
    found.unwrap_or_else(|| panic!("{:#?}", checked.problems))
}

/// A file with `lines` below `[settings]`, which begin on line 3.
fn file(lines: &str) -> String {
    format!("schema = 1\n[settings]\n{lines}")
}

/// The code, the place, and the setting of each problem of a shared file with `lines`.
fn places(settings: &str, lines: &str) -> Vec<(ProblemCode, String, String)> {
    let checked = check(settings, &[(SHARED, &file(lines))]);
    let both: BTreeSet<_> = ["production", "staging"].map(environment).into();
    let problems = checked.problems.iter().map(|(problem, of)| {
        assert_eq!(*of, both);
        assert_eq!(problem.file, Path::new(SETTINGS).join(SHARED));
        let at = problem
            .position
            .map_or_else(String::new, |at| format!("{}:{}", at.line, at.column));
        (
            problem.code,
            at,
            problem.setting.clone().unwrap_or_default(),
        )
    });
    assert!(
        checked
            .environments
            .iter()
            .all(|one| one.settings.is_none())
    );
    problems.collect()
}

fn one(code: ProblemCode, at: &str, setting: &str) -> Vec<(ProblemCode, String, String)> {
    vec![(code, at.to_owned(), setting.to_owned())]
}

#[test]
fn values_come_from_the_file_and_else_from_the_declaration() {
    let text = file(
        "currency = \"EUR\"\nlogo = \"logo.svg\"\n[[settings.rates]]\ncountry = \"AT\"\n\
         [[settings.rates]]\ncountry = \"DE\"\nprice = 6\n",
    );
    let checked = check(SHOP, &[(SHARED, &text)]);
    assert_eq!(checked.problems, []);
    for name in ["production", "staging"] {
        assert_eq!(
            given(&checked, name).json(),
            r#"{"currency":"EUR","days":14,"logo":"/blog/media/logo.svg","rates":[{"country":"AT","price":4.5},{"country":"DE","price":6.0}]}"#
        );
    }
    let sources = checked.environments[0].sources.iter();
    let sources: Vec<_> = sources
        .map(|(name, source)| (name.as_str(), *source))
        .collect();
    assert_eq!(
        sources,
        [
            ("currency", Source::Shared),
            ("days", Source::Default),
            ("logo", Source::Shared),
            ("rates", Source::Shared),
        ]
    );
    let text = file("currency = \"USD\"\nrates = []\n");
    let checked = check(SHOP, &[(SHARED, &text)]);
    let settings = given(&checked, "production");
    assert_eq!(settings.read("logo"), Reading::NoValue);
    assert_eq!(settings.read("rates"), Reading::NoValue);
    assert_eq!(settings.read("days"), Reading::Value("14"));
}

#[test]
fn a_site_needs_no_file() {
    let days = "[settings.days]\ntype = \"integer\"\ndefault = 14\n";
    for files in [
        &[][..],
        &[(SHARED, "schema = 1\n")],
        &[(SHARED, "schema = 1\n[settings]\n")],
    ] {
        let checked = check(days, files);
        assert_eq!(given(&checked, "staging").json(), r#"{"days":14}"#);
        // Nor does an extension need settings.
        let checked = check("", files);
        assert_eq!(checked.problems, []);
        assert_eq!(given(&checked, "production").count(), 0);
    }
    let checked = check("", &[(SHARED, &file("days = 3\n"))]);
    let [(problem, _)] = checked.problems.as_slice() else {
        panic!("{checked:#?}")
    };
    assert_eq!(problem.code, UnknownSetting);
    assert_eq!(problem.position, Some(Position::new(3, 1)));
    let help = "delete it: this version of the extension declares no settings";
    assert_eq!(problem.help.as_deref(), Some(help));
}

#[test]
fn an_environment_has_what_differs_there() {
    let shared = file("currency = \"EUR\"\ndays = 30\n[[settings.rates]]\ncountry = \"AT\"\n");
    let own = file("days = 1\n[[settings.rates]]\ncountry = \"DE\"\n");
    let checked = check(SHOP, &[(SHARED, &shared), (STAGING, &own)]);
    let production = r#"{"currency":"EUR","days":30,"rates":[{"country":"AT","price":4.5}]}"#;
    let staging = r#"{"currency":"EUR","days":1,"rates":[{"country":"DE","price":4.5}]}"#;
    assert_eq!(given(&checked, "production").json(), production);
    assert_eq!(given(&checked, "staging").json(), staging);
    let sources = checked.environments[1].sources.iter();
    let sources: Vec<_> = sources.map(|(_, source)| source.as_str()).collect();
    assert_eq!(sources, ["shared", "own", "none", "own"]);
    // Without a shared file, the others have the defaults.
    let days = "[settings.days]\ntype = \"integer\"\ndefault = 14\n";
    let checked = check(days, &[(STAGING, &file("days = 1\n"))]);
    assert_eq!(given(&checked, "production").json(), r#"{"days":14}"#);
    assert_eq!(given(&checked, "staging").json(), r#"{"days":1}"#);
}

#[test]
fn a_mistake_in_the_file_of_an_environment_concerns_only_that() {
    let shared = file("currency = \"EUR\"\n");
    let own = file("days = 1.5\n");
    let checked = check(SHOP, &[(SHARED, &shared), (STAGING, &own)]);
    let (here, elsewhere) = checked.split(&environment("production"));
    assert_eq!(here, []);
    assert_eq!(elsewhere[0].file, Path::new(SETTINGS).join(STAGING));
    assert_eq!(elsewhere[0].code, WrongType);
    assert_eq!(checked.split(&environment("staging")), (elsewhere, here));
    assert!(checked.settings(&environment("production")).is_some());
    assert_eq!(checked.settings(&environment("staging")), None);
    assert_eq!(checked.settings(&environment("other")), None);
    // It is one in the shared file for all, also where another value applies.
    let (shared, own) = (file("days = 1.5\n"), file("currency = \"EUR\"\ndays = 2\n"));
    let checked = check(SHOP, &[(SHARED, &shared), (STAGING, &own)]);
    assert_eq!(checked.settings(&environment("staging")), None);
}

#[test]
fn a_needed_value_that_is_missing_is_told_with_the_lines_that_give_it() {
    let checked = check(SHOP, &[]);
    let [(problem, of)] = checked.problems.as_slice() else {
        panic!("{checked:#?}")
    };
    assert_eq!(of.len(), 2);
    assert_eq!(problem.code, MissingSetting);
    assert_eq!(problem.message, "`currency` needs a value, and has none");
    assert_eq!(problem.file, Path::new(SETTINGS).join(SHARED));
    let help = "write `settings/acme/shop/settings.toml`, with your value:\nschema = 1\n\n\
                [settings]\ncurrency = \"EUR\"\n";
    assert_eq!(problem.help.as_deref(), Some(help));
    // Only where it is missing.
    let own = file("currency = \"USD\"\n");
    let checked = check(SHOP, &[(SHARED, "schema = 1\n"), (STAGING, &own)]);
    let (here, elsewhere) = checked.split(&environment("production"));
    assert_eq!(elsewhere, []);
    assert_eq!(
        here[0].message,
        "`currency` needs a value, and has none in `production`"
    );
    let help = "add this to `settings/acme/shop/settings.toml` at its end, with your value:\n[settings]\n\
                currency = \"EUR\"\n";
    assert_eq!(here[0].help.as_deref(), Some(help));
    let in_file = |lines: &str| {
        let text = file(lines);
        let needed = SHOP.replace("max_count = 3\n", "max_count = 3\nrequired = true\n");
        let checked = check(&needed, &[(SHARED, &text)]);
        checked.problems[0].0.help.clone().unwrap()
    };
    // Lines to copy into a file that has `[settings]` do not begin with a second one.
    assert_eq!(
        in_file("days = 2\n"),
        "add this to `settings/acme/shop/settings.toml` below `[settings]`, with your value:\n\
         currency = \"EUR\"\n"
    );
    assert_eq!(
        in_file("currency = \"EUR\"\n"),
        "add this to `settings/acme/shop/settings.toml` at its end, with your value:\n\
         [[settings.rates]]\ncountry = \"xt\"\n"
    );
    // A value that is refused is told once.
    assert_eq!(
        places(SHOP, "currency = \"CHF\"\n"),
        one(InvalidValue, "3:12", "currency")
    );
}

/// The lines for a setting that needs a value, whatever it is, give it one that is accepted.
#[test]
fn the_lines_for_every_type_are_accepted() {
    for rules in [
        "type = \"text\"\n",
        "type = \"text\"\nmin_length = 9\nmax_length = 12\n",
        "type = \"text\"\nmax_length = 2\n",
        "type = \"text\"\nlist = true\nmin_count = 3\nmax_length = 3\n",
        "type = \"long_text\"\nmin_length = 300\n",
        "type = \"integer\"\n",
        "type = \"integer\"\nmin = 5\n",
        "type = \"integer\"\nmax = -5\n",
        "type = \"integer\"\nlist = true\nmin_count = 4\nmin = 2\n",
        "type = \"decimal\"\nmin = 0.5\nmax = 0.75\n",
        "type = \"decimal\"\n",
        "type = \"boolean\"\n",
        "type = \"boolean\"\nlist = true\nmin_count = 2\n",
        "type = \"date\"\n",
        "type = \"date\"\nmin = 2030-01-01T00:00:00Z\n",
        "type = \"date\"\nlist = true\nmin_count = 2\n",
        "type = \"choice\"\nvalues = [\"a\", \"b\"]\n",
        "type = \"choice\"\nvalues = [\"a\", \"b\"]\nlist = true\nmin_count = 2\n",
        "type = \"color\"\n",
        "type = \"color\"\nlist = true\nmin_count = 10\n",
        "type = \"address\"\n",
        "type = \"address\"\nlist = true\nmin_count = 2\n",
        "type = \"media\"\n",
        "type = \"media\"\nlist = true\nmin_count = 2\n",
        "type = \"group\"\n[settings.x.fields.a]\ntype = \"text\"\n",
        "type = \"group\"\nmin_count = 2\n[settings.x.fields.a]\ntype = \"text\"\n\
         [settings.x.fields.b]\ntype = \"integer\"\nrequired = true\n",
    ] {
        let of = rules.replacen('\n', "\nrequired = true\n", 1);
        let declared = format!("[settings.x]\n{of}");
        let checked = check(&declared, &[]);
        let help = checked.problems[0].0.help.clone().unwrap();
        let (_, lines) = help.split_once('\n').unwrap();
        let checked = check(&declared, &[(SHARED, lines)]);
        assert_eq!(checked.problems, [], "{lines}");
        assert_ne!(given(&checked, "staging").json(), "{}");
    }
}

#[test]
fn every_mistake_is_told_at_once_and_at_its_place() {
    let found = places(
        SHOP,
        "curency = \"EUR\"\ndays = \"fourteen\"\nlogo = 3\n[[settings.rates]]\nprice = -1\n\
         [[settings.rates]]\ncountry = \"AUT\"\npreis = 3\n",
    );
    let expected = [
        (UnknownSetting, "3:1", "curency"),
        (WrongType, "4:8", "days"),
        (WrongType, "5:8", "logo"),
        (UnknownSetting, "10:1", "rates[2].preis"),
        (MissingSetting, "6:1", "rates[1].country"),
        (InvalidValue, "7:9", "rates[1].price"),
        (InvalidValue, "9:11", "rates[2].country"),
        (MissingSetting, "", "currency"),
    ];
    let expected: BTreeSet<_> = expected
        .map(|(code, at, name)| (code, at.to_owned(), name.to_owned()))
        .into();
    assert_eq!(BTreeSet::from_iter(found), expected);
}

#[test]
fn an_unknown_name_gets_the_nearest() {
    let told = |lines: &str| {
        let checked = check(SHOP, &[(SHARED, &file(lines))]);
        let (problem, _) = checked.problems[0].clone();
        (problem.message, problem.expected, problem.help)
    };
    let (message, expected, help) = told("curency = \"EUR\"\n");
    assert_eq!(message, "`curency` is not a setting of this extension");
    let all = "one of `currency`, `days`, `logo`, `rates`";
    assert_eq!(expected.as_deref(), Some(all));
    assert_eq!(help.as_deref(), Some("did you mean `currency`?"));
    let (message, expected, help) = told("[[settings.rates]]\ncountry = \"AT\"\nprize = 1\n");
    assert_eq!(message, "`rates[1].prize` is not a field of this group");
    assert_eq!(expected.as_deref(), Some("one of `country`, `price`"));
    assert_eq!(help.as_deref(), Some("did you mean `price`?"));
    let (_, _, help) = told("zzz = 1\n");
    assert_eq!(help, None);
    // One that is not below the line that begins the settings.
    let checked = check(SHOP, &[(SHARED, "schema = 1\ncurrency = \"EUR\"\n")]);
    let (problem, _) = &checked.problems[0];
    assert_eq!(problem.code, UnknownSetting);
    let help = "put the extension's settings below the line `[settings]`";
    assert_eq!(problem.help.as_deref(), Some(help));
}

/// Rules of one value, a value that breaks them, and the code.
const BROKEN: &[(&str, &str, ProblemCode)] = &[
    ("type = \"text\"\n", "\"\"", InvalidValue),
    ("type = \"text\"\n", "3", WrongType),
    ("type = \"text\"\nmin_length = 3\n", "\"ab\"", InvalidValue),
    (
        "type = \"text\"\nmax_length = 3\n",
        "\"abcd\"",
        InvalidValue,
    ),
    ("type = \"long_text\"\n", "true", WrongType),
    ("type = \"integer\"\n", "1.5", WrongType),
    ("type = \"integer\"\n", "\"1\"", WrongType),
    ("type = \"integer\"\nmin = 3\n", "2", InvalidValue),
    ("type = \"integer\"\nmax = 3\n", "4", InvalidValue),
    ("type = \"decimal\"\nmin = 0.5\n", "0", InvalidValue),
    ("type = \"decimal\"\nmax = 0.5\n", "0.6", InvalidValue),
    ("type = \"decimal\"\n", "\"1.5\"", WrongType),
    ("type = \"boolean\"\n", "1", WrongType),
    ("type = \"date\"\n", "\"2026-12-24\"", WrongType),
    (
        "type = \"date\"\n",
        "2026-12-24T08:00:00+01:00",
        InvalidValue,
    ),
    (
        "type = \"date\"\nmin = 2026-12-24T00:00:00Z\n",
        "2026-12-23T00:00:00Z",
        InvalidValue,
    ),
    (
        "type = \"choice\"\nvalues = [\"a\"]\n",
        "\"b\"",
        InvalidValue,
    ),
    ("type = \"color\"\n", "\"red\"", InvalidValue),
    (
        "type = \"address\"\n",
        "\"http://a.example/\"",
        InvalidValue,
    ),
    ("type = \"address\"\n", "\"//a.example/\"", InvalidValue),
    ("type = \"media\"\n", "\"../a.png\"", InvalidValue),
    (
        "type = \"group\"\n[settings.x.fields.a]\ntype = \"text\"\n",
        "3",
        WrongType,
    ),
];

/// SC-002: every rule of every type.
#[test]
fn every_rule_refuses_what_breaks_it() {
    for (rules, value, code) in BROKEN {
        assert_eq!(
            broken(rules, value),
            [(*code, "3:5".to_owned())],
            "{rules}{value}"
        );
    }
    let list = "type = \"integer\"\nlist = true\nmin_count = 2\nmax_count = 3\nmax = 9\n";
    for (value, code, at) in [
        ("3", WrongType, "3:5"),
        ("[1]", InvalidValue, "3:5"),
        ("[1, 1]", InvalidValue, "3:5"),
        ("[1, 2, 3, 4]", InvalidValue, "3:5"),
        ("[1, 10]", InvalidValue, "3:9"),
        ("[1, \"b\"]", WrongType, "3:9"),
    ] {
        assert_eq!(broken(list, value), [(code, at.to_owned())], "{value}");
    }
}

/// The code and the place of each problem of `value` for a setting with `rules`.
fn broken(rules: &str, value: &str) -> Vec<(ProblemCode, String)> {
    let found = places(&format!("[settings.x]\n{rules}"), &format!("x = {value}\n"));
    found.into_iter().map(|(code, at, _)| (code, at)).collect()
}

#[test]
fn a_file_that_cannot_be_read_as_one_refuses_everything_once() {
    let whole = |text: &str| {
        let checked = check(SHOP, &[(SHARED, text)]);
        let problems = checked.problems.into_iter();
        problems
            .map(|(problem, _)| (problem.code, problem.setting))
            .collect::<Vec<_>>()
    };
    assert_eq!(whole("this is no such file"), [(ProblemCode::Syntax, None)]);
    let setting = |name: &str| Some(name.to_owned());
    let missing = (MissingSetting, setting("schema"));
    let currency = "[settings]\ncurrency = \"EUR\"\n";
    assert_eq!(whole(currency), [missing]);
    let schema = |version: &str| whole(&format!("schema = {version}\n{currency}"));
    let newer = (ProblemCode::UnsupportedSchema, setting("schema"));
    assert_eq!(schema("2"), [newer]);
    assert_eq!(schema("\"1\""), [(WrongType, setting("schema"))]);
    let table = whole("schema = 1\nsettings = 3\n");
    assert_eq!(table, [(WrongType, setting("settings"))]);

    let path = Path::new(SETTINGS).join(SHARED);
    let long = format!("{}{}", file("currency = \"EUR\"\n"), "#".repeat(1 << 20));
    for (files, code) in [
        (
            FakePackageFiles::default().with_file(&path, long),
            ProblemCode::TooLarge,
        ),
        (
            FakePackageFiles::default().with_file(&path, b"\xFF\xFE".to_vec()),
            ProblemCode::NotUtf8,
        ),
        (
            FakePackageFiles::default().with_link(&path),
            ProblemCode::IsLink,
        ),
    ] {
        let checked = check_in(SHOP, files);
        let codes: Vec<_> = checked.problems.iter().map(|(one, _)| one.code).collect();
        assert_eq!(codes, [code]);
        assert_eq!(checked.settings(&environment("staging")), None);
    }
}

#[test]
fn values_that_take_too_much_are_refused() {
    let declared = "[settings.notes]\ntype = \"long_text\"\nlist = true\n";
    let long = |count: usize| {
        let notes = (0..count).map(|at| format!("\"{at}{}\"", "x".repeat(9_000)));
        file(&format!(
            "notes = [{}]\n",
            notes.collect::<Vec<_>>().join(", ")
        ))
    };
    let checked = check(declared, &[(SHARED, &long(7))]);
    assert_eq!(checked.problems, []);
    let files = [(SHARED, &*long(7)), (STAGING, &*long(8))];
    let checked = check(declared, &files);
    let (here, elsewhere) = checked.split(&environment("staging"));
    assert_eq!(elsewhere, []);
    assert_eq!(here[0].code, ProblemCode::SettingsTooLarge);
    assert_eq!(
        here[0].message,
        "the values of `acme/shop` take 72043 bytes in `staging`, and may take 65536"
    );
}

/// What there is to say of the files that belong to no installed extension.
fn review(files: FakePackageFiles) -> (Vec<Problem>, Vec<(NoticeCode, String)>) {
    let files = package(SHOP).add_to(files, Path::new("/site/extensions/acme/shop"));
    let shop = Shop::new(files);
    let site = Site::new(&["production", "staging"]);
    let mut ports = shop.ports();
    ports.settings = Some(site.settings());
    let installed = check_installed(&ports, Path::new("/site/extensions"), Some(&granting(&[])));
    assert_eq!(installed.loaded[0].manifest().id(), &extension("acme/shop"));
    assert_eq!(installed.settings.len(), 1);
    let notices = installed.review.notices.into_iter();
    (
        installed.review.problems,
        notices.map(|one| (one.code, one.message)).collect(),
    )
}

#[test]
fn what_nothing_reads_is_told() {
    let files = [
        (SHARED, "schema = 1\n"),
        ("acme/shop/setings.toml", ""),
        ("acme/shop/settings.stagin.toml", ""),
        ("acme/shop/settings.elsewhere.toml", ""),
        ("acme/shop/settings.Up.toml", ""),
        ("acme/.DS_Store", ""),
        ("acme/gone/settings.toml", ""),
        ("acme/gone/settings.staging.toml", ""),
        ("notes.txt", ""),
    ];
    let files = with(FakePackageFiles::default(), &files);
    let files = files.with_link(&Path::new(SETTINGS).join("other"));
    let (problems, notices) = review(files);
    let found: BTreeSet<_> = problems
        .iter()
        .map(|one| {
            let path = one.file.strip_prefix(SETTINGS).unwrap();
            let help = one.help.as_deref().unwrap();
            (path.to_str().unwrap(), one.code.as_str(), help)
        })
        .collect();
    let rename = "rename it, or delete it if a tool left it behind, as `.DS_Store`";
    let add = "delete it, or add the environment to `[environments]` in site.toml";
    assert_eq!(
        found,
        [
            ("acme/.DS_Store", "unexpected-file", rename),
            ("acme/shop/setings.toml", "unexpected-file", rename),
            ("acme/shop/settings.Up.toml", "unexpected-file", rename),
            (
                "acme/shop/settings.elsewhere.toml",
                "unknown-environment",
                add
            ),
            (
                "acme/shop/settings.stagin.toml",
                "unknown-environment",
                "did you mean `settings.staging.toml`?"
            ),
            ("notes.txt", "unexpected-file", rename),
            ("other", "is-link", rename),
        ]
        .into()
    );
    let gone = "there are settings for `acme/gone`, which is not installed".to_owned();
    assert_eq!(notices, [(NoticeCode::SettingsNotInstalled, gone)]);
}

/// A folder of settings that cannot be listed refuses what declares settings, as nobody knows what it has.
#[test]
fn a_folder_that_cannot_be_listed_refuses_extensions_with_settings() {
    let top = Path::new(SETTINGS);
    let link = || FakePackageFiles::default().with_link(top);
    let many = || {
        (0..5_001).fold(FakePackageFiles::default(), |files, at| {
            files.with_file(&top.join(format!("{at}")), "")
        })
    };
    for (files, code) in [
        (link(), ProblemCode::Unreadable),
        (many(), ProblemCode::TooManyFiles),
    ] {
        let (problems, _) = review(files);
        assert_eq!(problems.len(), 1);
        assert_eq!((problems[0].code, &*problems[0].file), (code, top));
    }
    let checked = check_in(SHOP, link());
    assert_eq!(checked.problems[0].0.code, ProblemCode::Unreadable);
    assert_eq!(checked.settings(&environment("staging")), None);
    assert_eq!(check_in("", link()).problems, []);
}

/// FR-012, FR-021.
#[test]
fn no_problem_has_a_value() {
    let mark = "Geheim7";
    for lines in [
        format!("currency = \"{mark}\"\n"),
        format!("days = \"{mark}\"\n"),
        format!("logo = \"{mark}\"\n"),
        format!("rates = \"{mark}\"\n"),
        format!("unknown = \"{mark}\"\n"),
        format!("[[settings.rates]]\ncountry = \"{mark}\"\n"),
        format!("[[settings.rates]]\ncountry = [\"{mark}\"]\n"),
        format!("[[settings.rates]]\ncountry = \"AT\"\nunknown = \"{mark}\"\n"),
    ] {
        let checked = check(SHOP, &[(SHARED, &file(&lines))]);
        assert_ne!(checked.problems, []);
        assert!(!format!("{checked:?}").contains(mark), "{lines}");
    }
    let good = file(&format!("notes = \"{mark}\"\n"));
    let checked = check("[settings.notes]\ntype = \"text\"\n", &[(SHARED, &good)]);
    assert!(given(&checked, "staging").json().contains(mark));
    assert!(!format!("{checked:?}").contains(mark));
}

/// The declarations of media in each form.
const MEDIA: &str = "
[settings.logo]
type = \"media\"
default = \"never-told.svg\"

[settings.signs]
type = \"media\"
list = true

[settings.partners]
type = \"group\"

[settings.partners.fields.name]
type = \"text\"

[settings.partners.fields.mark]
type = \"media\"

[settings.partners.fields.more]
type = \"media\"
list = true
";

/// specs/037-media-references research R13: each file that a site names is looked for, at its place, and what an
/// extension names is not. Nothing is listed if there is none.
#[test]
fn media_that_are_not_there_are_told_at_their_place() {
    let shared = "logo = \"gone.svg\"\nsigns = [\"there.svg\", \"thre.svg\", \"https://example.com/a.svg\"]\n\
        [[settings.partners]]\nname = \"A\"\n[[settings.partners]]\nmark = \"gone.svg\"\n\
        more = [\"there.svg\", \"There.svg\"]\n";
    let own = "logo = \"there.svg\"\nsigns = [\"gone.svg\"]\n";
    let review = |settings: CheckedSettings, content: &CheckedContent| {
        let installed = InstalledExtensions {
            settings: vec![settings],
            ..InstalledExtensions::default()
        };
        let site = crate::media_site::Site::new(&[]).with(&["there.svg"]);
        let told = review_media(
            (site.files(), Path::new(crate::support::abs("/site"))),
            &installed,
            content,
            domain::media::Library::NONE,
        );
        (
            told,
            site.listed(Path::new(crate::support::abs("/site/media"))),
        )
    };
    let content = crate::media_site::Site::new(&[]).check();
    let (told, listed) = review(
        check(MEDIA, &[(SHARED, &file(shared)), (STAGING, &file(own))]),
        &content,
    );
    let told: Vec<_> = told
        .iter()
        .map(|one| {
            assert_eq!(one.code, ProblemCode::UnknownMedia);
            let at = one.position.unwrap();
            let file = one.file.file_name().unwrap().to_string_lossy();
            let setting = one.setting.as_deref().unwrap();
            format!(
                "{file}:{}:{} {setting} {}",
                at.line,
                at.column,
                one.help.as_deref().unwrap()
            )
        })
        .collect();
    let add = "add the file to `media/`, or check the path, which starts from `media/`";
    assert_eq!(
        told,
        [
            format!("settings.toml:3:8 logo {add}"),
            "settings.toml:4:23 signs[2] did you mean `there.svg`?".to_owned(),
            format!("settings.toml:8:8 partners[2].mark {add}"),
            "settings.toml:9:22 partners[2].more[2] write it as the file is named".to_owned(),
            format!("settings.staging.toml:4:10 signs[1] {add}"),
        ]
    );
    assert_eq!(listed, 1);
    let (told, listed) = review(check(MEDIA, &[]), &content);
    assert_eq!((told, listed), (Vec::new(), 0));
}

/// FR-012: a library that the site does not name, in a setting.
#[test]
fn a_library_that_the_site_does_not_name_is_told_at_the_setting() {
    let lines = "logo = \"library:photos/a.svg\"\nsigns = [\"library:sounds/a.svg\", \"library:photo/a.svg\"]\n";
    let installed = InstalledExtensions {
        settings: vec![check(MEDIA, &[(SHARED, &file(lines))])],
        ..InstalledExtensions::default()
    };
    let site = crate::media_site::Site::new(&[]);
    let content = site.check();
    let library = testkit::content::sample_library();
    let top = Path::new(crate::support::abs("/site"));
    let told = review_media((site.files(), top), &installed, &content, &library);
    assert_eq!(told.len(), 1, "{told:?}");
    let one = &told[0];
    assert_eq!(one.code, ProblemCode::UnknownLibrary);
    assert_eq!(one.setting.as_deref(), Some("signs[2]"));
    let at = one.position.unwrap();
    assert_eq!((at.line, at.column), (4, 34));
    let help = one.help.as_deref().unwrap();
    assert!(
        help.starts_with("did you mean `library:photos/a.svg`?"),
        "{help}"
    );
    // A source that only a setting uses is used.
    let notices = review_library(Path::new("site.toml"), &library, &content, &installed);
    let codes: Vec<_> = notices.iter().map(|one| one.code).collect();
    assert_eq!(codes, [NoticeCode::LibraryNotUsable; 2]);
}

/// What is told of a needed value that is missing names what it must be, in each form.
#[test]
fn a_missing_value_is_told_with_what_it_is() {
    let expected = |rules: &str| {
        let checked = check(&format!("[settings.x]\nrequired = true\n{rules}"), &[]);
        checked.problems[0].0.expected.clone().unwrap()
    };
    let text = SettingType::Text.expected();
    assert_eq!(expected("type = \"text\"\n"), text);
    assert_eq!(
        expected("type = \"text\"\nlist = true\n"),
        format!("an array of {text}")
    );
    assert_eq!(
        expected("type = \"group\"\n[settings.x.fields.a]\ntype = \"text\"\n"),
        "an array of tables"
    );
}

/// contracts/test-file.md: the settings of a test are judged as those of a site, and what is told is one line.
#[test]
fn the_settings_of_a_test_are_judged_as_those_of_a_site() {
    let declared = manifest(SHOP).settings;
    let given = |lines: &str| {
        let root = testkit::packages::document(lines);
        let application::configuration::Value::Table(entries) = root.value else {
            panic!("{lines}");
        };
        application::extensions::trial_settings(&declared, &entries)
    };
    let good = given("currency = \"EUR\"\ndays = 3\n");
    assert_eq!(good.refused, []);
    let expected = declared.read(&[
        ("currency", Written::Text("EUR")),
        ("days", Written::Integer(3)),
    ]);
    assert_eq!(good.values, expected.0);
    let bad = given("currency = \"EUR\"\ndays = \"x\"\nlogos = 1\n");
    let told: Vec<_> = { bad.refused.iter() }
        .map(|one| (one.setting.as_str(), one.message.as_str()))
        .collect();
    let unknown = "`logos` is not a setting of this extension; expected one of `currency`, `days`, `logo`, `rates`; \
        did you mean `logo`?";
    assert_eq!(
        told,
        [
            ("days", "`days` must be an integer, but is a string"),
            ("logos", unknown),
        ]
    );
}
