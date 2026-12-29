//! Contract tests of what a plugin declares about its components, and of the components of a site
//! (specs/036-content-components data-model.md, research R1, R5, and R9).

use std::collections::BTreeMap;

use domain::component::{
    Component, ComponentName, ComponentTag, ComponentValue, Components, Found, OfferedComponents,
    Unfit, ValueFault, Values,
};
use domain::configuration::InvalidValue;
use domain::content::{ContentDate, Decimal, FieldRules, FieldValue, Written};
use domain::extension::ShownText;
use domain::policy::ExtensionId;
use domain::setting::{About, GroupField, SettingName, SettingType};
use domain::template::{self, Value};

/// Why a test could not go on.
#[derive(Debug)]
pub struct Broken(#[expect(dead_code, reason = "it is shown when a test fails")] String);

impl<E: ToString> From<E> for Broken {
    fn from(error: E) -> Self {
        Self(error.to_string())
    }
}

pub type TestResult = Result<(), Broken>;

fn about(required: bool) -> About {
    About {
        required,
        ..About::default()
    }
}

/// The value `name` of the type `of`.
fn value(
    name: &str,
    of: SettingType,
    required: bool,
    rules: FieldRules,
    default: Option<&Written<'_>>,
) -> Result<ComponentValue, InvalidValue> {
    let name = SettingName::new(name)?;
    let field = GroupField::new(name, about(required), (of, false), rules, default)?;
    ComponentValue::new(field)
}

/// The component `name` with `values`, whose form uses each.
fn component(name: &str, values: Vec<ComponentValue>) -> Result<Component, InvalidValue> {
    let form: String = { values.iter() }
        .map(|value| {
            let name = value.name().as_str();
            format!("{{% if {name} %}}<b>x</b>{{% endif %}}")
        })
        .chain(["<br>".to_owned()])
        .collect();
    let description = ShownText::new("Something", ShownText::DESCRIPTION)?;
    let name = ComponentName::new(name)?;
    made(Component::new(
        name,
        description,
        values,
        (false, false),
        &form,
    ))
}

/// `component`, whose form is right.
fn made(component: Result<Component, Unfit>) -> Result<Component, InvalidValue> {
    component.map_err(|unfit| match unfit {
        Unfit::Invalid(error) => error,
        Unfit::Form(_) => InvalidValue::Malformed { reason: "a form" },
    })
}

fn offered(components: Vec<Component>) -> Result<OfferedComponents, InvalidValue> {
    OfferedComponents::new(components)
}

/// What `component` reads of `attributes`, or its problems as `name: message`.
fn read(component: &Component, attributes: &[(&str, &str)]) -> Result<Values, Vec<String>> {
    let attributes: Vec<_> = { attributes.iter() }
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect();
    component.read(&attributes).map_err(|problems| {
        let problems = problems.into_iter();
        let problems = problems.map(|one| format!("{}: {}", one.name, one.fault));
        problems.collect()
    })
}

fn values(all: &[(&str, Value)]) -> Values {
    let all = all.iter();
    all.map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect()
}

fn choice(values: &[&str]) -> FieldRules {
    FieldRules {
        values: values.iter().map(|one| (*one).to_owned()).collect(),
        ..FieldRules::default()
    }
}

#[test]
fn names_of_components_follow_the_rule_of_widgets() {
    let longest = "a".repeat(32);
    for name in ["notice", "a", "two-words-2", longest.as_str()] {
        assert!(ComponentName::new(name).is_ok(), "{name}");
    }
    let too_long = "a".repeat(33);
    for name in [
        "",
        "Notice",
        "2x",
        "-a",
        "a_b",
        "a.b",
        "é",
        too_long.as_str(),
    ] {
        assert!(ComponentName::new(name).is_err(), "{name}");
    }
}

#[test]
fn a_tag_has_the_names_of_the_publisher_the_plugin_and_the_component() -> TestResult {
    for (id, name, tag) in [
        ("acme/shop", "notice", "acme-shop-notice"),
        ("acme.co/my_shop", "two-words", "acme-co-my-shop-two-words"),
        ("a/1", "b", "a-1-b"),
    ] {
        let made = ComponentTag::of(&ExtensionId::parse(id)?, &ComponentName::new(name)?)?;
        assert_eq!(made.as_str(), tag);
        assert_eq!(made.to_string(), tag);
        assert_eq!(ComponentTag::parse(tag), Some(made));
    }
    // A tag begins with a letter, and some names are HTML's own.
    for (id, name) in [("1st/shop", "notice"), ("font/face", "name")] {
        let made = ComponentTag::of(&ExtensionId::parse(id)?, &ComponentName::new(name)?);
        assert!(made.is_err(), "{id} {name}");
    }
    Ok(())
}

#[test]
fn only_what_a_component_can_have_is_read_as_its_tag() {
    let capitals = ComponentTag::parse("Acme-Shop-Notice");
    assert_eq!(
        capitals.as_ref().map(ComponentTag::as_str),
        Some("acme-shop-notice")
    );
    for text in [
        "div",
        "use-pattern",
        "font-face-src",
        "1-2-3",
        "a-b-ü",
        "a-b.c-d",
        "a-b-",
        "",
    ] {
        assert_eq!(ComponentTag::parse(text), None, "{text}");
    }
}

#[test]
fn values_have_the_types_that_an_attribute_can_hold() -> TestResult {
    for of in ComponentValue::TYPES {
        let rules = if of == SettingType::Choice {
            choice(&["a"])
        } else {
            FieldRules::default()
        };
        let one = value("one", of, true, rules, None)?;
        assert_eq!(one.of(), of);
        assert_eq!(one.name().as_str(), "one");
        assert!(one.about().required);
    }
    for of in [SettingType::LongText, SettingType::Color] {
        assert!(value("one", of, false, FieldRules::default(), None).is_err());
    }
    let list = GroupField::new(
        SettingName::new("many")?,
        about(false),
        (SettingType::Text, true),
        FieldRules::default(),
        None,
    )?;
    assert!(ComponentValue::new(list).is_err());
    let inside = value(
        "inside",
        SettingType::Text,
        false,
        FieldRules::default(),
        None,
    );
    assert!(inside.is_err());
    Ok(())
}

#[test]
fn a_default_is_one_that_is_right_in_every_file() -> TestResult {
    let with = |of, default: &str| {
        let default = Written::Text(default);
        value("one", of, false, FieldRules::default(), Some(&default))
    };
    assert!(with(SettingType::Address, "https://example.com/").is_ok());
    assert!(with(SettingType::Address, "/shop/").is_ok());
    assert!(with(SettingType::Address, "../shop.md").is_err());
    assert!(with(SettingType::Media, "https://example.com/a.png").is_ok());
    assert!(with(SettingType::Media, "2026/a.png").is_err());
    let one = with(SettingType::Address, "/shop/")?;
    assert_eq!(one.default(), Some(Value::text("/shop/")));
    let none = value("one", SettingType::Text, false, FieldRules::default(), None)?;
    assert_eq!(none.default(), None);
    Ok(())
}

#[test]
fn a_component_has_at_most_thirty_two_values_each_once() -> TestResult {
    let some = |count: usize| {
        let all = (0..count).map(|at| {
            let rules = FieldRules::default();
            value(&format!("v{at}"), SettingType::Boolean, false, rules, None)
        });
        all.collect::<Result<Vec<_>, _>>()
    };
    assert!(component("most", some(32)?).is_ok());
    assert_eq!(
        component("more", some(33)?),
        Err(InvalidValue::TooMany { max: 32 })
    );
    let twice = some(1)?.into_iter().chain(some(1)?).collect();
    assert_eq!(component("twice", twice), Err(InvalidValue::Duplicate));
    Ok(())
}

#[test]
fn a_plugin_has_at_most_thirty_two_components_each_once() -> TestResult {
    let some = |count: usize| {
        let all = (0..count).map(|at| component(&format!("c{at}"), Vec::new()));
        all.collect::<Result<Vec<_>, _>>()
    };
    let most = offered(some(32)?)?;
    assert_eq!(most.all().len(), 32);
    assert!(!most.is_empty());
    assert!(OfferedComponents::default().is_empty());
    assert_eq!(offered(some(33)?), Err(InvalidValue::TooMany { max: 32 }));
    let twice = some(1)?.into_iter().chain(some(1)?).collect();
    assert_eq!(offered(twice), Err(InvalidValue::Duplicate));
    Ok(())
}

#[test]
fn a_component_says_what_was_declared() -> TestResult {
    let description = ShownText::new("A remark", ShownText::DESCRIPTION)?;
    let form = "<div>{{ inside }}</div>";
    let name = ComponentName::new("notice")?;
    let made = made(Component::new(
        name,
        description,
        Vec::new(),
        (true, false),
        form,
    ))?;
    assert_eq!(made.name().as_str(), "notice");
    assert_eq!(made.name().to_string(), "notice");
    assert_eq!(made.description().as_str(), "A remark");
    assert_eq!(made.values(), []);
    assert!(made.has_inside());
    assert!(!made.is_inline());
    assert_eq!(made.form().as_str(), form);
    let description = ShownText::new("A remark", ShownText::DESCRIPTION)?;
    let name = ComponentName::new("notice")?;
    let without = Component::new(name, description, Vec::new(), (true, false), "<div>");
    assert!(matches!(without, Err(Unfit::Form(problems)) if problems.len() == 2));
    Ok(())
}

#[test]
fn a_component_for_a_sentence_says_so_and_has_its_values() -> TestResult {
    let title = || {
        value(
            "title",
            SettingType::Text,
            false,
            FieldRules::default(),
            None,
        )
    };
    let description = ShownText::new("A remark", ShownText::DESCRIPTION)?;
    let name = ComponentName::new("mark")?;
    let form = "<b>{{ title }}</b>";
    let made = made(Component::new(
        name,
        description,
        vec![title()?],
        (false, true),
        form,
    ))?;
    assert_eq!(made.values(), [title()?]);
    assert!(!made.has_inside());
    assert!(made.is_inline());
    Ok(())
}

/// A form of several lines is written as it is, unless TOML would read it otherwise.
#[test]
fn a_form_is_written_for_people_where_that_can_be() -> TestResult {
    for (form, written) in [
        ("<b>x</b>", r#"form = "<b>x</b>""#),
        ("<b>\nx</b>", "form = '''\n<b>\nx</b>'''"),
        ("<b>\n'''x</b>", r#"form = "<b>\u000A'''x</b>""#),
        ("<b>\r\nx</b>", r#"form = "<b>\u000D\u000Ax</b>""#),
        ("<b>\nx</b>'", r#"form = "<b>\u000Ax</b>'""#),
        ("<b>\tx</b>", r#"form = "<b>\u0009x</b>""#),
    ] {
        let description = ShownText::new("A remark", ShownText::DESCRIPTION)?;
        let name = ComponentName::new("mark")?;
        let made = made(Component::new(
            name,
            description,
            Vec::new(),
            (false, true),
            form,
        ))?;
        let toml = made.to_toml();
        assert!(toml.ends_with(&format!("{written}\n")), "{toml}");
    }
    Ok(())
}

#[test]
fn attributes_are_read_by_the_types_of_their_values() -> TestResult {
    let none = FieldRules::default;
    let all = component(
        "all",
        vec![
            value("title", SettingType::Text, false, none(), None)?,
            value("servings", SettingType::Integer, false, none(), None)?,
            value("weight", SettingType::Decimal, false, none(), None)?,
            value("open", SettingType::Boolean, false, none(), None)?,
            value(
                "level",
                SettingType::Choice,
                false,
                choice(&["easy", "hard"]),
                None,
            )?,
            value("starts", SettingType::Date, false, none(), None)?,
            value("more", SettingType::Address, false, none(), None)?,
            value("picture", SettingType::Media, false, none(), None)?,
        ],
    )?;
    let given = [
        ("title", "Tom & \"Jerry\""),
        ("servings", " 4 "),
        ("weight", "1.50"),
        ("open", ""),
        ("level", "hard"),
        ("starts", "2026-12-26T18:00:00Z"),
        ("more", " ../pages/about.md#team "),
        ("picture", "../../media/a.png"),
    ];
    let expected = values(&[
        ("title", Value::text("Tom & \"Jerry\"")),
        ("servings", Value::Integer(4)),
        ("weight", Value::Decimal(template::Decimal::new(1.5)?)),
        ("open", Value::Bool(true)),
        ("level", Value::text("hard")),
        ("starts", Value::text("2026-12-26T18:00:00Z")),
        ("more", Value::text("../pages/about.md#team")),
        ("picture", Value::text("../../media/a.png")),
    ]);
    assert_eq!(read(&all, &given), Ok(expected));
    // Capitals are the same as small letters, as in HTML.
    assert_eq!(
        read(&all, &[("Servings", "+4"), ("OPEN", "false")]),
        Ok(values(&[
            ("servings", Value::Integer(4)),
            ("open", Value::Bool(false))
        ]))
    );
    assert_eq!(
        read(&all, &[("open", "true")]),
        Ok(values(&[("open", Value::Bool(true))]))
    );
    // A tag can go over several lines, and a text of one line stays one.
    assert_eq!(
        read(&all, &[("title", "two\r\n   lines")]),
        Ok(values(&[("title", Value::text("two lines"))]))
    );
    assert_eq!(read(&all, &[]), Ok(Values::new()));
    for (name, text, expected) in [
        ("servings", "four", "must be an integer"),
        ("servings", "", "must be an integer"),
        ("servings", "4.5", "must be an integer"),
        ("weight", "inf", "must be a number"),
        ("weight", "heavy", "must be a number"),
        ("open", "yes", "must be `true` or `false`"),
        ("level", "medium", "must be one of `easy` or `hard`"),
        ("starts", "tomorrow", "must be"),
        ("more", " ", "must not be empty"),
        ("title", "", "must not be empty"),
    ] {
        let problems = read(&all, &[(name, text)]).err().unwrap_or_default();
        assert_eq!(problems.len(), 1, "{name}={text}: {problems:?}");
        let start = format!("{name}: {expected}");
        assert!(
            problems.iter().all(|one| one.starts_with(&start)),
            "{problems:?}"
        );
    }
    Ok(())
}

#[test]
fn limits_defaults_and_needed_values_hold() -> TestResult {
    let range = FieldRules {
        min: Some(FieldValue::Integer(1)),
        max: Some(FieldValue::Integer(9)),
        ..FieldRules::default()
    };
    let one = component(
        "one",
        vec![
            value("time", SettingType::Integer, true, range, None)?,
            value(
                "kind",
                SettingType::Choice,
                false,
                choice(&["note", "warning"]),
                Some(&Written::Text("note")),
            )?,
        ],
    )?;
    let full = values(&[("time", Value::Integer(9)), ("kind", Value::text("note"))]);
    assert_eq!(read(&one, &[("time", "9")]), Ok(full));
    let given = values(&[
        ("time", Value::Integer(1)),
        ("kind", Value::text("warning")),
    ]);
    assert_eq!(read(&one, &[("time", "1"), ("kind", "warning")]), Ok(given));
    let problems = |attributes: &[(&str, &str)]| read(&one, attributes).err().unwrap_or_default();
    assert_eq!(problems(&[]), ["time: is required"]);
    assert_eq!(
        problems(&[("time", "10")]),
        ["time: is above the maximum, 9"]
    );
    // Every mistake is told, the unknown first, and a value given twice once.
    assert_eq!(
        problems(&[
            ("kin", "note"),
            ("kind", "a"),
            ("kind", "note"),
            ("KIND", "b")
        ]),
        [
            "kin: is not a value of this component",
            "time: is required",
            "kind: is given twice",
        ]
    );
    let fault = one.read(&[("x".to_owned(), "y".to_owned())]);
    let fault = fault.err().unwrap_or_default();
    assert!(matches!(
        fault.first().map(|one| &one.fault),
        Some(ValueFault::Unknown)
    ));
    Ok(())
}

/// The attributes of the single tag `written`, as a reader of HTML gives them; no value here has one of the
/// characters that this does not know.
fn attributes(written: &str) -> Vec<(String, String)> {
    let tag = written.strip_suffix(" />").unwrap_or_default();
    let mut rest = tag.split_once(' ').map_or("", |(_, rest)| rest);
    let mut found = Vec::new();
    loop {
        rest = rest.trim_matches([' ', '/']);
        if rest.is_empty() {
            return found;
        }
        let end = rest.find(['=', ' ']).unwrap_or(rest.len());
        let (name, after) = rest.split_at(end);
        let quoted = after
            .strip_prefix("=\"")
            .and_then(|after| after.split_once('"'));
        let (text, after) = quoted.unwrap_or(("", after));
        let text = text.replace("&quot;", "\"").replace("&lt;", "<");
        found.push((name.to_owned(), text.replace("&amp;", "&")));
        rest = after;
    }
}

#[test]
fn an_example_always_fits_its_declaration() -> TestResult {
    let tag = ComponentTag::parse("acme-shop-one").ok_or("no tag")?;
    let whole = |min: i64, max: i64| FieldRules {
        min: Some(FieldValue::Integer(min)),
        max: Some(FieldValue::Integer(max)),
        ..FieldRules::default()
    };
    let texts = |min: usize, max: usize| FieldRules {
        min_length: Some(min),
        max_length: Some(max),
        ..FieldRules::default()
    };
    let decimal = |number| Decimal::new(number).map(FieldValue::Decimal);
    let small = FieldRules {
        max: Some(decimal(-1e300)?),
        ..FieldRules::default()
    };
    let late = FieldRules {
        min: Some(FieldValue::Date(ContentDate::parse(
            "2030-01-01T00:00:00Z",
        )?)),
        ..FieldRules::default()
    };
    let none = FieldRules::default;
    for (of, rules) in [
        (SettingType::Text, none()),
        (SettingType::Text, texts(1, 1)),
        (SettingType::Text, texts(30, 40)),
        (SettingType::Integer, none()),
        (SettingType::Integer, whole(-5, -3)),
        (SettingType::Integer, whole(i64::MAX, i64::MAX)),
        (SettingType::Decimal, none()),
        (SettingType::Decimal, small),
        (SettingType::Boolean, none()),
        (SettingType::Choice, choice(&["a \"b\" <c> & d", "e"])),
        (SettingType::Date, none()),
        (SettingType::Date, late),
        (SettingType::Address, none()),
        (SettingType::Media, none()),
    ] {
        let one = component("one", vec![value("one", of, true, rules, None)?])?;
        let example = one.example(&tag);
        assert!(example.starts_with("<acme-shop-one one"), "{example}");
        assert!(example.ends_with(" />"), "{example}");
        let read = one.read(&attributes(&example));
        assert!(read.is_ok(), "{example}: {read:?}");
    }
    Ok(())
}

#[test]
fn an_example_has_what_is_needed_and_an_inside_where_there_is_one() -> TestResult {
    let tag = ComponentTag::parse("acme-shop-one").ok_or("no tag")?;
    let some = component(
        "one",
        vec![value(
            "one",
            SettingType::Text,
            false,
            FieldRules::default(),
            None,
        )?],
    )?;
    assert_eq!(some.example(&tag), "<acme-shop-one />");
    let with = |inline, form| {
        let description = ShownText::new("Something", ShownText::DESCRIPTION)?;
        let name = ComponentName::new("one")?;
        made(Component::new(
            name,
            description,
            Vec::new(),
            (true, inline),
            form,
        ))
    };
    let block = with(false, "<div>{{ inside }}</div>")?;
    assert_eq!(
        block.example(&tag),
        "<acme-shop-one>\n\nText\n\n</acme-shop-one>"
    );
    let inline = with(true, "<kbd>{{ inside }}</kbd>")?;
    assert_eq!(inline.example(&tag), "<acme-shop-one>text</acme-shop-one>");
    Ok(())
}

/// The components of a site with these plugins, each with components of these names.
fn site(plugins: &[(&str, &[&str])]) -> Result<Components, InvalidValue> {
    let all = plugins.iter().map(|(id, names)| {
        let names = names.iter().map(|name| component(name, Vec::new()));
        let all = offered(names.collect::<Result<_, _>>()?)?;
        Ok((ExtensionId::parse(id)?, all))
    });
    all.collect::<Result<Vec<_>, InvalidValue>>()
        .map(Components::new)
}

/// What `components` find for `tag`, as text.
fn found(components: &Components, tag: &str) -> String {
    let Some(tag) = ComponentTag::parse(tag) else {
        return "no tag".to_owned();
    };
    match components.find(&tag) {
        Found::Component(id, component) => format!("{id} {}", component.name()),
        Found::Taken(ids) => {
            let ids: Vec<_> = ids.iter().map(ToString::to_string).collect();
            format!("taken by {}", ids.join(" and "))
        }
        Found::Unknown(id) => format!("not of {id}"),
        Found::Missing => "missing".to_owned(),
    }
}

#[test]
fn a_tag_leads_to_the_component_of_one_plugin() -> TestResult {
    let plugins: [(&str, &[&str]); 6] = [
        ("acme/shop", &["notice", "facts"]),
        ("a-b/c", &["x", "own"]),
        ("a/b-c", &["x"]),
        ("a/b", &["c-x"]),
        ("acme/shop-more", &["own"]),
        ("acme/plain", &[]),
    ];
    let mut backwards = plugins;
    backwards.reverse();
    let (one, other) = (site(&plugins)?, site(&backwards)?);
    assert_eq!(one, other);
    assert_eq!(one.digest(), other.digest());
    for (tag, expected) in [
        ("acme-shop-notice", "acme/shop notice"),
        ("a-b-c-own", "a-b/c own"),
        ("a-b-c-x", "taken by a/b and a/b-c and a-b/c"),
        ("acme-shop-nothing", "not of acme/shop"),
        // Of the plugins it may be, the one with the longest name.
        ("acme-shop-more-x", "not of acme/shop-more"),
        ("acme-shopping-x", "missing"),
        // A plugin without components is as one that is not there.
        ("acme-plain-x", "missing"),
        ("other-shop-notice", "missing"),
    ] {
        assert_eq!(found(&one, tag), expected, "{tag}");
    }
    let tags: Vec<_> = one.tags().map(ComponentTag::as_str).collect();
    let expected = [
        "a-b-c-own",
        "acme-shop-facts",
        "acme-shop-more-own",
        "acme-shop-notice",
    ];
    assert_eq!(tags, expected);
    let all: Vec<_> = one.all().map(|(_, id, _)| id.to_string()).collect();
    assert_eq!(all, ["a-b/c", "acme/shop", "acme/shop-more", "acme/shop"]);
    let taken: Vec<_> = { one.taken() }
        .map(|(tag, ids)| (tag.as_str(), ids.len()))
        .collect();
    assert_eq!(taken, [("a-b-c-x", 3)]);
    assert!(!one.is_empty());
    assert!(Components::default().is_empty());
    Ok(())
}

#[test]
fn the_digest_tells_every_change_of_what_visitors_see() -> TestResult {
    let nothing = Components::default().digest();
    // A plugin without components changes nothing that visitors see.
    assert_eq!(site(&[("acme/shop", &[])])?.digest(), nothing);
    let one = site(&[("acme/shop", &["notice"])])?.digest();
    let mut all = BTreeMap::from([(nothing.to_string(), 0), (one.to_string(), 1)]);
    all.insert(site(&[("acme/shop", &["facts"])])?.digest().to_string(), 2);
    all.insert(
        site(&[("acme/other", &["notice"])])?.digest().to_string(),
        3,
    );
    // Nor does a tag that two plugins have.
    let taken = site(&[("a-b/c", &["x"]), ("a/b-c", &["x"])])?;
    assert_eq!(taken.digest(), nothing);
    let id = ExtensionId::parse("acme/shop")?;
    let of = |values| {
        let one = offered(vec![component("notice", values)?])?;
        Ok::<_, InvalidValue>(Components::new([(id.clone(), one)]).digest().to_string())
    };
    let open = |required| {
        let rules = FieldRules::default();
        value("open", SettingType::Boolean, required, rules, None)
    };
    all.insert(of(vec![open(false)?])?, 5);
    all.insert(of(vec![open(true)?])?, 6);
    assert_eq!(all.len(), 6);
    Ok(())
}
