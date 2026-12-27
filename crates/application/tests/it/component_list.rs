//! Contract tests of the list of a site's components (specs/036-content-components contracts/whisper-cli.md).

use application::components::{ListedComponent, allowed, list};
use domain::component::{ComponentTag, ComponentValue, Components};
use domain::content::{FieldRules, FieldValue};
use domain::setting::{About, GroupField, SettingName, SettingType};
use testkit::components::of_plugins;

use crate::component_review::Uses;

/// What is listed of `uses` with `components`, a line for each.
fn lines(uses: &Uses, components: &Components, only: Option<&str>) -> Result<Vec<String>, String> {
    let all = list(components, &uses.checked, only).map_err(|error| error.to_string())?;
    let line = |one: ListedComponent| {
        let of = one.component.map(|(plugin, component)| {
            assert_eq!(
                ComponentTag::parse(one.tag.as_str()).as_ref(),
                Some(&one.tag)
            );
            format!("{plugin}/{}", component.name())
        });
        let (of, places) = (of.unwrap_or_default(), one.places.join(" "));
        format!("{} [{of}] {} {places}", one.tag, one.files)
    };
    Ok(all.into_iter().map(line).collect())
}

fn used() -> Uses {
    Uses::of(&[
        (
            "posts/a.md",
            "<acme-shop-notice>\nx\n</acme-shop-notice>\n\n<acme-shop-notice>\ny\n</acme-shop-notice>\n",
        ),
        (
            "pages/b.md",
            "Text.\n\n<other-gallery-row />\n\n<use-pattern name=\"c\" />\n",
        ),
        (
            "patterns/c.md",
            "<acme-shop-notice>\nx\n</acme-shop-notice>\n",
        ),
    ])
}

/// Each component of the site in the order of the tags, and every use of it, also in patterns.
#[test]
fn each_component_is_listed_with_its_uses() {
    let shop = of_plugins(&["acme/shop"]);
    let all = lines(&used(), &shop, None).unwrap();
    let names: Vec<_> = all
        .iter()
        .map(|line| line.split(' ').next().unwrap())
        .collect();
    let expected = [
        "acme-shop-button",
        "acme-shop-day",
        "acme-shop-facts",
        "acme-shop-key",
        "acme-shop-notice",
        "acme-shop-picture",
    ];
    assert_eq!(names, expected);
    assert_eq!(
        all.first().unwrap(),
        "acme-shop-button [acme/shop/button] 0 "
    );
    let notice = lines(&used(), &shop, Some("Acme-Shop-NOTICE")).unwrap();
    assert_eq!(notice, all.get(4..5).unwrap());
    let notice = notice.concat();
    let start = "acme-shop-notice [acme/shop/notice] 2 content/pat";
    assert!(notice.starts_with(start), "{notice}");
    assert_eq!(notice.matches("content/posts/a.md:").count(), 2, "{notice}");
    assert_eq!(
        lines(&used(), &Components::default(), None).unwrap(),
        [""; 0]
    );
}

/// One that only content names is found by its name, with where it is used; so is one that two plugins have.
#[test]
fn a_component_that_cannot_be_shown_has_its_places() {
    let shop = of_plugins(&["acme/shop"]);
    let missing = lines(&used(), &shop, Some("other-gallery-row")).unwrap();
    assert_eq!(missing.len(), 1);
    let missing = missing.concat();
    let start = "other-gallery-row [] 1 content/pages/b.md:";
    assert!(missing.starts_with(start), "{missing}");
    let both = of_plugins(&["acme-shop/x", "acme/shop-x"]);
    let uses = Uses::of(&[("posts/a.md", "<acme-shop-x-facts time=\"1\" />\n")]);
    let taken = lines(&uses, &both, Some("acme-shop-x-facts"))
        .unwrap()
        .concat();
    assert!(taken.starts_with("acme-shop-x-facts [] 1 "), "{taken}");
}

#[test]
fn a_name_that_nobody_knows_gives_the_nearest() {
    let shop = of_plugins(&["acme/shop"]);
    let unknown = |name: &str| lines(&used(), &shop, Some(name)).unwrap_err();
    assert_eq!(
        unknown("acme-shop-notise"),
        "there is no component `acme-shop-notise`, and nothing uses one; did you mean `acme-shop-notice`?"
    );
    assert_eq!(
        unknown("x"),
        "there is no component `x`, and nothing uses one"
    );
}

/// Every type and every limit in words.
#[test]
fn what_a_value_can_be_is_said_in_words() {
    let said = |of: SettingType, rules: FieldRules| {
        let name = SettingName::new("one").unwrap();
        let field = GroupField::new(name, About::default(), (of, false), rules, None).unwrap();
        allowed(&ComponentValue::new(field).unwrap())
    };
    let between = |min: Option<i64>, max: Option<i64>| FieldRules {
        min: min.map(FieldValue::Integer),
        max: max.map(FieldValue::Integer),
        ..FieldRules::default()
    };
    let long = |min_length, max_length| FieldRules {
        min_length,
        max_length,
        ..FieldRules::default()
    };
    let among = |values: &[&str]| FieldRules {
        values: values.iter().map(ToString::to_string).collect(),
        ..FieldRules::default()
    };
    let none = FieldRules::default;
    for (of, rules, expected) in [
        (SettingType::Text, none(), "text"),
        (
            SettingType::Text,
            long(Some(2), Some(9)),
            "text, from 2 to 9 characters",
        ),
        (
            SettingType::Text,
            long(None, Some(9)),
            "text, up to 9 characters",
        ),
        (
            SettingType::Integer,
            between(Some(1), None),
            "whole number, from 1",
        ),
        (
            SettingType::Integer,
            between(None, Some(9)),
            "whole number, up to 9",
        ),
        (SettingType::Decimal, none(), "number"),
        (SettingType::Boolean, none(), "`true` or `false`"),
        (SettingType::Choice, among(&["a"]), "a"),
        (SettingType::Choice, among(&["a", "b"]), "a or b"),
        (SettingType::Choice, among(&["a", "b", "c"]), "a, b, or c"),
        (
            SettingType::Date,
            none(),
            "date and time in UTC, such as `2026-12-26T18:00:00Z`",
        ),
        (SettingType::Address, none(), "address, as of a link"),
        (
            SettingType::Media,
            none(),
            "file in `media/`, medium of a library such as `library:photos/a.jpg`, or `https://` address, as of an image",
        ),
    ] {
        assert_eq!(said(of, rules), expected);
    }
}
