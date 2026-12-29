//! What an extension declares about its settings, in a manifest and in a project: every setting of a
//! declaration, and every problem at its place (specs/029-extension-configuration
//! contracts/configuration.md, *Manifest*).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::path::Path;

use application::configuration::{Key, Node, Problem, ProblemCode, Value};
use application::extensions::{SETTING_SCHEMA, declarations};
use domain::setting::{SettingDeclaration, SettingDeclarations, SettingType, Shape};
use testkit::packages::{Package, document};

use crate::support::packages::{Shop, problems, signed};

use ProblemCode::{InvalidValue, MissingSetting, UnknownSetting, WrongType};

const REQUEST: &str = "[capabilities.read-settings]\nneed = \"required\"\n";

/// A theme or plugin's package whose manifest has `more` at its end, from line 6 on.
fn package(more: &str) -> Package {
    let end = "host_interface = \"^0.3\"\n";
    let package = Package::plugin("acme/shop", "1.0.0").manifest_with(end, &format!("{end}{more}"));
    signed(package)
}

/// What a manifest declares that requests the capability and has `more` from line 8 on.
fn declared(more: &str) -> SettingDeclarations {
    let package = package(&format!("{REQUEST}{more}"));
    let checked = Shop::with(&package).check(None, None).unwrap();
    checked.manifest().settings.clone()
}

/// The problems of the same with a mistake.
fn refused(more: &str) -> Vec<Problem> {
    let package = package(&format!("{REQUEST}{more}"));
    problems(Shop::with(&package).check(None, None))
}

/// What a project with the same declarations gives, whose dates are texts, at the same places.
fn of_a_project(more: &str) -> Result<SettingDeclarations, Vec<Problem>> {
    let root = document(&format!("{}{more}", "\n".repeat(7)));
    let (_, node) = table(&root)
        .iter()
        .find(|(key, _)| key.name == "settings")
        .unwrap();
    declarations(Path::new("extension.toml"), "settings", &texts(node))
}

fn table(node: &Node) -> &[(Key, Node)] {
    match &node.value {
        Value::Table(entries) => entries,
        other => panic!("{other:?}"),
    }
}

/// `node` with its dates as texts.
fn texts(node: &Node) -> Node {
    let value = match &node.value {
        Value::DateTime(text) => Value::String(text.clone()),
        Value::Array(items) => Value::Array(items.iter().map(texts).collect()),
        Value::Table(entries) => {
            let entries = entries.iter().map(|(key, node)| (key.clone(), texts(node)));
            Value::Table(entries.collect())
        }
        other => other.clone(),
    };
    Node {
        position: node.position,
        value,
    }
}

/// The setting, line, column, and code of each problem.
fn places(problems: &[Problem]) -> Vec<(String, u32, u32, ProblemCode)> {
    let place = |one: &Problem| {
        let at = one.position.unwrap();
        (one.setting.clone().unwrap(), at.line, at.column, one.code)
    };
    problems.iter().map(place).collect()
}

/// Every type and every rule, each used.
const ALL: &str = r##"[settings.note]
type = "text"
label = "Note"
description = "Shown below the price."
min_length = 1
max_length = 40
[settings.about]
type = "long_text"
default = "Hello"
[settings.days]
type = "integer"
min = 1
max = 90
default = 14
[settings.factor]
type = "decimal"
min = 0
default = 4.5
[settings.open]
type = "boolean"
required = true
[settings.since]
type = "date"
min = 2026-01-01T00:00:00Z
max = 2027-01-01T00:00:00Z
default = 2026-12-24T08:00:00Z
[settings.holidays]
type = "date"
list = true
min_count = 1
max_count = 3
default = [2026-12-25T00:00:00Z, 2026-12-26T00:00:00Z]
[settings.currency]
type = "choice"
values = ["EUR", "USD"]
default = "EUR"
[settings.accent]
type = "color"
default = "#ff00aa"
[settings.terms]
type = "address"
default = "/terms/"
[settings.logo]
type = "media"
[settings.rates]
type = "group"
label = "Rates"
max_count = 50
default = [{ country = "AT", since = 2026-12-24T08:00:00Z }, { country = "DE", price = 6 }]
[settings.rates.fields.country]
type = "text"
required = true
[settings.rates.fields.price]
type = "decimal"
min = 0
default = 4.5
[settings.rates.fields.since]
type = "date"
"##;

#[test]
fn every_setting_of_a_declaration_is_read() {
    let settings = declared(ALL);
    let names: Vec<_> = settings
        .all()
        .iter()
        .map(|one| one.name().as_str())
        .collect();
    let expected = [
        "note", "about", "days", "factor", "open", "since", "holidays", "currency", "accent",
        "terms", "logo", "rates",
    ];
    assert_eq!(names, expected, "in the manifest's order");
    // What the manifest writes of them has every rule and default.
    let written: Vec<_> = settings
        .all()
        .iter()
        .map(SettingDeclaration::to_toml)
        .collect();
    let written = written.concat();
    for part in [
        "label = \"Note\"",
        "description = \"Shown below the price.\"",
        "min_length = 1",
        "max_length = 40",
        "min = 2026-01-01T00:00:00Z",
        "max = 2027-01-01T00:00:00Z",
        "default = 2026-12-24T08:00:00Z",
        "min_count = 1",
        "max_count = 3",
        "values = [\"EUR\", \"USD\"]",
        "required = true",
    ] {
        assert!(written.contains(part), "{part}\n{written}");
    }
    let Shape::Group(rates) = settings.all().last().unwrap().shape() else {
        panic!("rates is a group")
    };
    let fields: Vec<_> = rates
        .fields()
        .iter()
        .map(|one| one.name().as_str())
        .collect();
    assert_eq!(fields, ["country", "price", "since"]);
    assert_eq!(rates.counts().1, Some(50));
    assert!(rates.default().is_some());
    assert_eq!(of_a_project(ALL).as_ref(), Ok(&settings));
}

#[test]
fn an_extension_without_settings_has_none() {
    let checked = Shop::with(&package("")).check(None, None).unwrap();
    assert!(checked.manifest().settings.is_empty());
}

/// Declarations with one mistake each, from line 8 on: what is wrong below `settings`, its line and column,
/// and the code.
const MISTAKES: &[(&str, &str, u32, u32, ProblemCode)] = &[
    // The declaration itself.
    ("[settings]\nx = 1\n", "x", 9, 5, WrongType),
    (
        "[settings.Days]\ntype = \"text\"\n",
        "Days",
        8,
        1,
        InvalidValue,
    ),
    (
        "[settings.x]\nlabel = \"X\"\n",
        "x.type",
        8,
        1,
        MissingSetting,
    ),
    ("[settings.x]\ntype = 1\n", "x.type", 9, 8, WrongType),
    (
        "[settings.x]\ntype = \"number\"\n",
        "x.type",
        9,
        8,
        InvalidValue,
    ),
    (
        "[settings.x]\ntype = \"text\"\nlable = \"X\"\n",
        "x.lable",
        10,
        1,
        UnknownSetting,
    ),
    (
        "[settings.x]\ntype = \"text\"\nlabel = 1\n",
        "x.label",
        10,
        9,
        WrongType,
    ),
    (
        "[settings.x]\ntype = \"text\"\nlabel = \"\"\n",
        "x.label",
        10,
        9,
        InvalidValue,
    ),
    (
        "[settings.x]\ntype = \"text\"\nrequired = 1\n",
        "x.required",
        10,
        12,
        WrongType,
    ),
    // Rules.
    (
        "[settings.x]\ntype = \"text\"\nmin = 1\n",
        "x.min",
        10,
        7,
        UnknownSetting,
    ),
    (
        "[settings.x]\ntype = \"integer\"\nmin = \"1\"\n",
        "x.min",
        10,
        7,
        WrongType,
    ),
    (
        "[settings.x]\ntype = \"date\"\nmax = 2026-12-24T08:00:00+02:00\n",
        "x.max",
        10,
        7,
        InvalidValue,
    ),
    (
        "[settings.x]\ntype = \"integer\"\nmin = 2\nmax = 1\n",
        "x",
        8,
        1,
        InvalidValue,
    ),
    (
        "[settings.x]\ntype = \"text\"\nmax_length = -1\n",
        "x",
        8,
        1,
        InvalidValue,
    ),
    (
        "[settings.x]\ntype = \"choice\"\n",
        "x",
        8,
        1,
        MissingSetting,
    ),
    (
        "[settings.x]\ntype = \"choice\"\nvalues = [1]\n",
        "x.values",
        10,
        11,
        WrongType,
    ),
    (
        "[settings.x]\ntype = \"text\"\nmin_count = 1\n",
        "x.min_count",
        10,
        13,
        UnknownSetting,
    ),
    (
        "[settings.x]\ntype = \"text\"\nfields = {}\n",
        "x.fields",
        10,
        10,
        UnknownSetting,
    ),
    // Defaults.
    (
        "[settings.x]\ntype = \"text\"\nrequired = true\ndefault = \"a\"\n",
        "x.default",
        11,
        11,
        InvalidValue,
    ),
    (
        "[settings.x]\ntype = \"integer\"\ndefault = \"1\"\n",
        "x.default",
        10,
        11,
        WrongType,
    ),
    (
        "[settings.x]\ntype = \"color\"\ndefault = \"red\"\n",
        "x.default",
        10,
        11,
        InvalidValue,
    ),
    (
        "[settings.x]\ntype = \"integer\"\nlist = true\nmax = 3\ndefault = [1, 4]\n",
        "x.default[2]",
        12,
        15,
        InvalidValue,
    ),
];

#[test]
fn every_problem_is_at_its_place_in_a_manifest_and_in_a_project() {
    for (more, place, line, column, code) in MISTAKES {
        check(more, place, (*line, *column), *code);
    }
}

#[test]
fn every_problem_of_a_group_is_at_its_place_too() {
    let fields = "[settings.r.fields.a]\ntype = \"integer\"\nrequired = true\n\
                  [settings.r.fields.b]\ntype = \"text\"\nlist = true\n";
    let group = |more: &str| format!("[settings.r]\ntype = \"group\"\n{more}\n{fields}");
    for (more, place, line, column, code) in [
        (
            "[settings.r]\ntype = \"group\"\n".to_owned(),
            "r",
            8,
            1,
            MissingSetting,
        ),
        (
            "[settings.r]\ntype = \"group\"\nfields = 1\n".to_owned(),
            "r.fields",
            10,
            10,
            WrongType,
        ),
        (
            "[settings.r]\ntype = \"group\"\nfields = {}\n".to_owned(),
            "r",
            8,
            1,
            InvalidValue,
        ),
        (group("list = true"), "r.list", 10, 8, UnknownSetting),
        (group("max_count = 1001"), "r", 8, 1, InvalidValue),
        (group("default = 1"), "r.default", 10, 11, WrongType),
        (group("default = [1]"), "r.default[1]", 10, 12, WrongType),
        (
            group("default = [{ a = 1 }, { b = [\"x\"] }]"),
            "r.default[2].a",
            10,
            23,
            MissingSetting,
        ),
        (
            group("default = [{ a = \"1\" }]"),
            "r.default[1].a",
            10,
            18,
            WrongType,
        ),
        (
            group("default = [{ a = 1, c = 1 }]"),
            "r.default[1].c",
            10,
            21,
            UnknownSetting,
        ),
        (
            group("default = [{ a = 1, b = [\"x\", 2] }]"),
            "r.default[1].b[2]",
            10,
            31,
            WrongType,
        ),
        (
            "[settings.r]\ntype = \"group\"\n[settings.r.fields.a]\ntype = \"group\"\n".to_owned(),
            "r.fields.a.type",
            11,
            8,
            InvalidValue,
        ),
        (
            "[settings.r]\ntype = \"group\"\n[settings.r.fields.a-b]\ntype = \"text\"\n".to_owned(),
            "r.fields.a-b",
            10,
            1,
            InvalidValue,
        ),
    ] {
        check(&more, place, (line, column), code);
    }
}

/// Both a manifest and a project with `more` have one problem, at `settings.<place>`.
fn check(more: &str, place: &str, (line, column): (u32, u32), code: ProblemCode) {
    let expected = [(format!("settings.{place}"), line, column, code)];
    let found = refused(more);
    assert_eq!(places(&found), expected, "{more}\n{found:?}");
    let of_project = of_a_project(more).unwrap_err();
    assert_eq!(places(&of_project), expected, "{more}\n{of_project:?}");
}

#[test]
fn every_mistake_is_told_at_once() {
    let more = "[settings.X]\ntype = \"text\"\nmax_length = \"4\"\n\
                [settings.y]\ntype = \"integer\"\nmax = \"4\"\n";
    let mut found: Vec<_> = places(&refused(more))
        .into_iter()
        .map(|one| one.0)
        .collect();
    found.sort();
    let expected = ["X", "X.max_length", "y.max"];
    assert_eq!(found, expected.map(|name| format!("settings.{name}")));
    let found = places(&of_a_project("[settings]\nX = 1\n").unwrap_err());
    assert_eq!(found.len(), 2, "the name and the value: {found:?}");
}

#[test]
fn a_name_and_a_type_are_helped_with() {
    let help = |more: &str| refused(more).remove(0).help.unwrap_or_default();
    assert_eq!(
        help("[settings.Max-Days]\ntype = \"text\"\n"),
        "use `max_days`"
    );
    let found = refused("[settings.x]\ntype = \"number\"\n").remove(0);
    let expected = found.expected.unwrap_or_default();
    for of in SettingType::ALL {
        assert!(
            expected.contains(&format!("`{}`", of.as_str())),
            "{expected}"
        );
    }
    assert!(expected.contains("`group`"), "{expected}");
    assert_eq!(found.message, "`settings.x.type` names no type: `number`");
    let nested = "[settings.r]\ntype = \"group\"\n[settings.r.fields.a]\ntype = \"group\"\n";
    let found = refused(nested).remove(0);
    let message = found.message;
    assert!(message.contains("a group has no groups in it"), "{message}");
    // Of a field, a group is no choice.
    let expected = found.expected.unwrap();
    assert!(!expected.contains("group"), "{expected}");
    let found = refused(&nested.replace("a]\ntype = \"group\"", "a]\ntype = \"number\"")).remove(0);
    assert_eq!(
        found.message,
        "`settings.r.fields.a.type` names no type: `number`"
    );
}

#[test]
fn a_hundred_settings_are_the_most_with_the_fields_of_groups() {
    use std::fmt::Write as _;
    let settings = |singles: usize| {
        let mut text =
            "[settings.g]\ntype = \"group\"\n[settings.g.fields.a]\ntype = \"text\"\n".to_owned();
        for number in 0..singles {
            write!(text, "[settings.s{number}]\ntype = \"text\"\n").unwrap();
        }
        text
    };
    assert_eq!(declared(&settings(98)).all().len(), 99);
    let found = refused(&settings(99));
    let expected = ("settings".to_owned(), 8, 1, ProblemCode::TooManySettings);
    assert_eq!(places(&found), [expected]);
    assert_eq!(ProblemCode::TooManySettings.as_str(), "too-many-settings");
}

#[test]
fn defaults_that_take_too_much_together_are_refused() {
    let long = "a".repeat(9_000);
    let settings = (0..8).map(|number| {
        format!("[settings.s{number}]\ntype = \"long_text\"\ndefault = \"{long}\"\n")
    });
    let found = refused(&settings.collect::<String>());
    let expected = ("settings".to_owned(), 8, 1, ProblemCode::InvalidValue);
    assert_eq!(places(&found), [expected]);
}

#[test]
fn settings_and_the_capability_come_together() {
    let settings = "[settings.x]\ntype = \"text\"\n";
    let code = ProblemCode::CapabilityNotRequested;
    let without = problems(Shop::with(&package(settings)).check(None, None));
    assert_eq!(places(&without), [("settings".to_owned(), 6, 1, code)]);
    assert!(
        without[0]
            .help
            .as_ref()
            .unwrap()
            .contains("[capabilities.read-settings]")
    );
    let nothing = refused("");
    let expected = ("capabilities.read-settings".to_owned(), 6, 1, code);
    assert_eq!(places(&nothing), [expected]);
}

/// Research R1: `configuration` was kept for this feature, which calls it `settings`.
#[test]
fn configuration_names_settings_as_the_help() {
    let found =
        problems(Shop::with(&package("[configuration.x]\ntype = \"text\"\n")).check(None, None));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, ProblemCode::UnknownSetting);
    let help = found[0].help.as_ref().unwrap();
    assert!(help.contains("`[settings.days]`"), "{help}");
}

/// Every setting that the schema names is in [`ALL`].
#[test]
fn the_schema_has_what_is_read() {
    for field in SETTING_SCHEMA {
        let there = ALL.contains(&format!("\n{} = ", field.name));
        assert!(there || field.name == "fields", "{}", field.name);
    }
}
