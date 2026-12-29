//! Contract tests of the plain form of a component (specs/036-content-components
//! contracts/configuration.md, *The plain form*, and research R4).

use domain::component::{ComponentValue, Form, Piece, Values, stands_in};
use domain::configuration::{InvalidValue, TimeZoneName};
use domain::content::{FieldRules, Written};
use domain::setting::{About, GroupField, SettingName, SettingType};
use domain::template::{Decimal, Value};
use proptest::prelude::*;

use crate::component::{Broken, TestResult};

/// The values that the forms here can use.
fn declared(names: &[&str]) -> Result<Vec<ComponentValue>, InvalidValue> {
    let all = names.iter().map(|name| {
        let of = match *name {
            "count" => SettingType::Integer,
            "weight" => SettingType::Decimal,
            "open" => SettingType::Boolean,
            "kind" => SettingType::Choice,
            "when" => SettingType::Date,
            "more" => SettingType::Address,
            "picture" => SettingType::Media,
            _ => SettingType::Text,
        };
        let rules = FieldRules {
            values: if of == SettingType::Choice {
                vec!["note".to_owned(), "warning".to_owned()]
            } else {
                Vec::new()
            },
            ..FieldRules::default()
        };
        let none: Option<&Written<'_>> = None;
        let name = SettingName::new(name)?;
        ComponentValue::new(GroupField::new(
            name,
            About::default(),
            (of, false),
            rules,
            none,
        )?)
    });
    all.collect()
}

/// What the form `text` with `names` is refused for, as `line:column message`.
fn wrong(text: &str, names: &[&str], (inside, inline): (bool, bool)) -> Vec<String> {
    let values = declared(names).unwrap_or_default();
    let problems = Form::parse(text, &values, inside, inline).err();
    let problems = problems.unwrap_or_default().into_iter();
    problems
        .map(|one| format!("{}:{} {}", one.line, one.column, one.fault))
        .collect()
}

/// `pieces` as HTML, with `[inside]` for the inside.
fn html(pieces: &[Piece<'_>]) -> String {
    let escaped = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;");
    let pieces = pieces.iter().map(|piece| match piece {
        Piece::Open(name, attributes) => {
            let attributes = attributes.iter().flat_map(|(name, value)| {
                let value = escaped(value).replace('"', "&quot;");
                [" ", name, "=\"", &value, "\""].map(str::to_owned)
            });
            format!("<{name}{}>", attributes.collect::<String>())
        }
        Piece::Close(name) => format!("</{name}>"),
        Piece::Text(text) => escaped(text),
        Piece::Inside => "[inside]".to_owned(),
    });
    pieces.collect()
}

/// What the form `text` shows for `given`, in the time zone of Paris.
fn shown(text: &str, given: &[(&str, Value)], of: (bool, bool)) -> Result<String, Broken> {
    let names: Vec<&str> = given.iter().map(|(name, _)| *name).collect();
    let form = Form::parse(text, &declared(&names)?, of.0, of.1)
        .map_err(|problems| format!("{problems:?}"))?;
    assert_eq!(form.as_str(), text);
    let values: Values = { given.iter() }
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        // What is not there is written here as an empty list, which no value is.
        .filter(|(_, value)| *value != Value::list([]))
        .collect();
    Ok(html(
        &form.show(&values, &TimeZoneName::parse("Europe/Paris")?),
    ))
}

const BLOCK: (bool, bool) = (false, false);
const WITH_INSIDE: (bool, bool) = (true, false);
const INLINE: (bool, bool) = (false, true);
const INLINE_INSIDE: (bool, bool) = (true, true);

fn nothing() -> Value {
    Value::list([])
}

#[test]
fn values_are_shown_as_text_and_in_attributes() -> TestResult {
    let hostile = Value::text("<script>\"&'</p>");
    assert_eq!(
        shown(
            "<p title=\"a {{ title }}\">{{ title }}</p>",
            &[("title", hostile)],
            BLOCK
        )?,
        "<p title=\"a &lt;script>&quot;&amp;'&lt;/p>\">&lt;script>\"&amp;'&lt;/p></p>"
    );
    assert_eq!(
        shown(
            "<p>{{count}} at {{ weight }}</p>",
            &[
                ("count", Value::Integer(-4)),
                ("weight", Value::Decimal(Decimal::new(1.5)?))
            ],
            BLOCK
        )?,
        "<p>-4 at 1.5</p>"
    );
    // One that is not there is nothing.
    assert_eq!(
        shown(
            "<p title='x{{ title }}'>{{ title }}.</p>",
            &[("title", nothing())],
            BLOCK
        )?,
        "<p title=\"x\">.</p>"
    );
    Ok(())
}

#[test]
fn dates_are_shown_in_the_time_zone_of_the_site() -> TestResult {
    let when = Value::text("2026-12-26T23:30:00Z");
    let form = "<time datetime=\"{{ when }}\">{{ when|date(\"%-d %B %Y, %H:%M\") }}</time>";
    assert_eq!(
        shown(form, &[("when", when.clone())], INLINE)?,
        "<time datetime=\"2026-12-26T23:30:00Z\">27 December 2026, 00:30</time>"
    );
    let in_attribute = "<p title=\"{{ when | date('%Y') }}\">x</p>";
    assert_eq!(
        shown(in_attribute, &[("when", when)], BLOCK)?,
        "<p title=\"2026\">x</p>"
    );
    assert_eq!(
        shown(
            "<p>{{ when|date('%Y') }}</p>",
            &[("when", nothing())],
            BLOCK
        )?,
        "<p></p>"
    );
    // The host only gives dates in RFC 3339; nothing else can be shown as one.
    assert_eq!(
        shown(
            "<p>{{ when|date('%Y') }}</p>",
            &[("when", Value::text("x"))],
            BLOCK
        )?,
        "<p></p>"
    );
    Ok(())
}

#[test]
fn an_attribute_whose_only_value_is_missing_or_false_is_left_out() -> TestResult {
    let form = "<details open=\"{{ open }}\"><summary>x</summary></details>";
    for (open, expected) in [
        (
            Value::Bool(true),
            "<details open=\"\"><summary>x</summary></details>",
        ),
        (
            Value::Bool(false),
            "<details><summary>x</summary></details>",
        ),
        (nothing(), "<details><summary>x</summary></details>"),
    ] {
        assert_eq!(shown(form, &[("open", open)], BLOCK)?, expected);
    }
    Ok(())
}

#[test]
fn a_link_or_an_image_without_its_address_shows_what_it_has() -> TestResult {
    let form = "<p><a href=\"{{ more }}\">More</a> <img src='{{ picture }}' alt='A tin'></p>";
    let given = |more, picture| [("more", more), ("picture", picture)];
    assert_eq!(
        shown(
            form,
            &given(Value::text("/more/"), Value::text("/a.png")),
            BLOCK
        )?,
        "<p><a href=\"/more/\">More</a> <img src=\"/a.png\" alt=\"A tin\"></p>"
    );
    assert_eq!(
        shown(form, &given(nothing(), nothing()), BLOCK)?,
        "<p>More A tin</p>"
    );
    assert_eq!(
        shown(
            "<p><img src='{{ picture }}' alt=''></p>",
            &[("picture", nothing())],
            BLOCK
        )?,
        "<p></p>"
    );
    Ok(())
}

#[test]
fn conditions_choose_what_is_shown() -> TestResult {
    let titled = "{% if title == 'a' %}yes{% else %}no{% endif %}";
    for (title, expected) in [("a", "yes"), ("b", "no")] {
        let title = [("title", Value::text(title))];
        assert_eq!(shown(titled, &title, BLOCK)?, expected);
    }
    let form = "{% if kind == \"note\" %}<p>N</p>{% elif title %}<p>T</p>{% elif kind != 'warning' %}\
                <p>-</p>{% else %}<p>W</p>{%endif%}";
    let of = |kind, title| shown(form, &[("kind", kind), ("title", title)], BLOCK);
    assert_eq!(of(Value::text("note"), Value::text("x"))?, "<p>N</p>");
    assert_eq!(of(Value::text("warning"), Value::text("x"))?, "<p>T</p>");
    assert_eq!(of(nothing(), nothing())?, "<p>-</p>");
    assert_eq!(of(Value::text("warning"), nothing())?, "<p>W</p>");
    let alone = "{% if open %}<p>open</p>{% endif %}";
    assert_eq!(
        shown(alone, &[("open", Value::Bool(true))], BLOCK)?,
        "<p>open</p>"
    );
    assert_eq!(shown(alone, &[("open", Value::Bool(false))], BLOCK)?, "");
    assert_eq!(shown(alone, &[("open", nothing())], BLOCK)?, "");
    Ok(())
}

#[test]
fn html_is_kept_as_it_is_written() -> TestResult {
    let open = "<details open><summary title=\"a < b\">a</summary></details>";
    let written = "<details open=\"\"><summary title=\"a &lt; b\">a</summary></details>";
    assert_eq!(shown(open, &[], BLOCK)?, written);
    let form = "<UL>\n  <li>A &amp; B&nbsp;&#8211; &lt;&gt;&quot;&#x41;</li><li dir=rtl>c<br/>d<wbr></li>\n</ul>";
    assert_eq!(
        shown(form, &[], BLOCK)?,
        "<ul>\n  <li>A &amp; B\u{a0}\u{2013} &lt;>\"A</li><li dir=\"rtl\">c<br>d<wbr></li>\n</ul>"
    );
    let table = "<table><caption>c</caption><thead><tr><th scope=\"col\">h</th></tr></thead>\
                 <tbody><tr><td>d</td></tr></tbody></table>";
    assert_eq!(shown(table, &[], BLOCK)?, table);
    for whole in [
        "<dl><dt>a</dt><dd><p>b</p></dd></dl>",
        "<figure><img src=\"https://example.com/a.png\" alt=\"\"><figcaption>f</figcaption></figure>",
        "<a href=\"/shop/\"><div>card</div></a>",
        "<p><ruby>a<rp>(</rp><rt>b</rt><rp>)</rp></ruby></p>",
        "<table><colgroup><col span=\"2\"></colgroup><tr><td>x</td></tr></table>",
        "<input type=\"checkbox\" disabled=\"\" checked=\"\">",
    ] {
        assert_eq!(shown(whole, &[], BLOCK)?, whole);
    }
    Ok(())
}

#[test]
fn the_inside_is_there_once_on_every_way() -> TestResult {
    assert_eq!(
        shown("<div>{{ inside }}</div>", &[], WITH_INSIDE)?,
        "<div>[inside]</div>"
    );
    assert_eq!(
        shown("<kbd>{{inside}}</kbd>", &[], INLINE_INSIDE)?,
        "<kbd>[inside]</kbd>"
    );
    let ways =
        "{% if title %}<p>{{ title }}</p>{{ inside }}{% else %}<div>{{ inside }}</div>{% endif %}";
    assert_eq!(
        shown(ways, &[("title", nothing())], WITH_INSIDE)?,
        "<div>[inside]</div>"
    );
    let once = "`{{ inside }}` must be there exactly once on every way through";
    for (form, place) in [
        ("<p>x</p>", "1:1"),
        ("{{ inside }}\n{{ inside }}", "2:1"),
        ("{% if title %}{{ inside }}{% endif %}", "1:15"),
        (
            "{{ inside }}{% if title %}{{ inside }}{% else %}{% endif %}",
            "1:27",
        ),
    ] {
        let names: &[&str] = if form.contains("title") {
            &["title"]
        } else {
            &[]
        };
        assert_eq!(
            wrong(form, names, WITH_INSIDE),
            [format!("{place} {once}")],
            "{form}"
        );
    }
    assert_eq!(
        wrong("<p>{{ inside }}</p>", &[], BLOCK),
        ["1:4 `{{ inside }}` needs `inside = true`"]
    );
    // Blocks do not fit into text.
    for form in [
        "<p>{{ inside }}</p>",
        "<h2>{{ inside }}</h2>",
        "<div><b>{% if title %}{{ inside }}{% else %}{{ inside }}{% endif %}</b></div>",
    ] {
        let names: &[&str] = if form.contains("title") {
            &["title"]
        } else {
            &[]
        };
        let problems = wrong(form, names, WITH_INSIDE);
        assert!(
            problems.iter().all(|one| one.contains("holds only text")) && !problems.is_empty(),
            "{form}: {problems:?}"
        );
    }
    assert_eq!(
        wrong("<ul>{{ inside }}</ul>", &[], INLINE_INSIDE),
        [
            "1:1 `<ul>` cannot stand in a sentence, and `inline = true` is for one",
            "1:5 text cannot stand in `<ul>`",
        ]
    );
    Ok(())
}

/// Each form with its first mistake, but for values that it does not use.
fn is_told(all: &[(&str, &str)]) {
    let names = ["title", "kind", "open", "when", "more", "picture"];
    for (form, expected) in all {
        let mut problems = wrong(form, &names, BLOCK);
        problems.retain(|one| !one.contains("never used"));
        let first = problems.first().map(String::as_str);
        assert_eq!(first, Some(*expected), "{form}: {problems:?}");
    }
}

/// Elements, attributes, references, and what is not closed.
#[test]
fn what_is_no_html_is_told_at_its_place() {
    is_told(&[
        (
            "<p>\n é<script>x</script></p>",
            "2:3 `<script>` is not an element that a body may have on every site",
        ),
        (
            "<x-y>a</x-y>",
            "1:1 `<x-y>` is not an element that a body may have on every site",
        ),
        (
            "<p class=\"x\">a</p>",
            "1:4 `<p>` cannot have the attribute `class`, or not with this value",
        ),
        (
            "<p id=\"x\">a</p>",
            "1:4 `<p>` cannot have the attribute `id`, or not with this value",
        ),
        (
            "<p onclick=\"x\">a</p>",
            "1:4 `<p>` cannot have the attribute `onclick`, or not with this value",
        ),
        ("<p dir=a dir=b>a</p>", "1:10 `dir` is there twice"),
        ("<p title=\"a", "1:1 is not finished"),
        ("<p", "1:1 is not finished"),
        ("a {{ title", "1:3 is not finished"),
        ("a {% if title", "1:3 is not finished"),
        ("<p>a", "1:1 `<p>` is not closed"),
        ("<p><b>a</p>", "1:4 `<b>` is not closed"),
        ("a</p>", "1:2 `</p>` closes nothing that is open"),
        ("a</br>", "1:2 `</br>` closes nothing that is open"),
        ("<p/>", "1:1 `<p>` is not closed"),
        ("{% if title %}a", "1:1 `{% if %}` is not closed"),
        (
            "<p>{% if title %}</p>{% endif %}",
            "1:1 `<p>` is not closed",
        ),
        ("a{% endif %}", "1:2 has no `{% if %}` before it"),
        ("a{% else %}", "1:2 has no `{% if %}` before it"),
        (
            "{% if title %}{% else %}{% else %}{% endif %}",
            "1:25 has no `{% if %}` before it",
        ),
        (
            "{% if title %}{% else %}{% elif kind %}{% endif %}",
            "1:25 has no `{% if %}` before it",
        ),
        (
            "<!-- a -->",
            "1:1 comments are for authors of the manifest: write them with `#` outside the form",
        ),
        (
            "{# a #}",
            "1:1 comments are for authors of the manifest: write them with `#` outside the form",
        ),
        ("a\u{0}b", "1:2 has a control character"),
        (
            "<p ?>a</p>",
            "1:4 is not understood here; see the rules of the plain form",
        ),
        (
            "a < b",
            "1:3 `<` begins an element; write `&lt;` for the character",
        ),
        (
            "a & b",
            "1:3 `&` begins a character reference; write `&amp;` for the character",
        ),
        (
            "&eacute;",
            "1:1 `&` begins a character reference; write `&amp;` for the character",
        ),
        (
            "&#0;",
            "1:1 `&` begins a character reference; write `&amp;` for the character",
        ),
        (
            "&#xzz;",
            "1:1 `&` begins a character reference; write `&amp;` for the character",
        ),
        (
            "<p title='&x;'>a</p>",
            "1:4 `&` begins a character reference; write `&amp;` for the character",
        ),
    ]);
}

/// The language of forms.
#[test]
fn what_is_wrong_with_values_and_conditions_is_told_at_its_place() {
    is_told(&[
        (
            "{{ titel }}",
            "1:1 `titel` is not a value of this component",
        ),
        (
            "{% if titel %}{% endif %}",
            "1:1 `titel` is not a value of this component",
        ),
        (
            "{{ title|upper }}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{{ title + 1 }}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{{ when|date(1) }}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{{ when|date '%Y' }}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{{ when|date('%Y' }}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{{ when|date('%Y) }}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{% if kind == note %}{% endif %}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{% if titel == 'a' %}{% endif %}",
            "1:1 `titel` is not a value of this component",
        ),
        (
            "<p title='{{ titel }}'>a</p>",
            "1:4 `titel` is not a value of this component",
        ),
        (
            "<p onclick='{{ title }}'>a</p>",
            "1:4 `<p>` cannot have the attribute `onclick`, or not with this value",
        ),
        (
            "{% for a in b %}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{% if title > 'a' %}{% endif %}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{% if not title %}{% endif %}",
            "1:1 is not understood here; see the rules of the plain form",
        ),
        (
            "{% if inside %}{% endif %}",
            "1:1 `inside` is not a value of this component",
        ),
        ("{{ title|date('%Y') }}", "1:1 `title` is not a date"),
        (
            "{{ when|date('%Q!%') }}",
            "1:1 has a format that dates do not have",
        ),
        (
            "{% if kind == 'nota' %}{% endif %}",
            "1:1 `kind` never is `nota`",
        ),
        (
            "{% if open == 'true' %}{% endif %}",
            "1:1 `open` cannot be compared: only a text or a choice can",
        ),
        (
            "{{ open }}",
            "1:1 `open` is for conditions and whole attributes, not for text",
        ),
        (
            "<p title='a{{ open }}'>a</p>",
            "1:4 `open` is for conditions and whole attributes, not for text",
        ),
        (
            "<p {{ title }}>a</p>",
            "1:4 conditions and values stand between elements or in the value of an attribute",
        ),
        (
            "<p title='{% if a %}'>a</p>",
            "1:4 conditions and values stand between elements or in the value of an attribute",
        ),
    ]);
}

/// Addresses, and what may stand where.
#[test]
fn what_stands_in_the_wrong_place_is_told_at_its_place() {
    is_told(&[
        (
            "<a href='{{ title }}'>a</a>",
            "1:4 `href` takes one value of the type `address` and nothing else",
        ),
        (
            "<a href='{{ more }}#x'>a</a>",
            "1:4 `href` takes one value of the type `address` and nothing else",
        ),
        (
            "<img src='{{ more }}' alt=''>",
            "1:6 `src` takes one value of the type `media` and nothing else",
        ),
        (
            "<q cite='{{ title }}'>a</q>",
            "1:4 `cite` takes one value of the type `address` and nothing else",
        ),
        (
            "<code class='language-{{ title }}'>a</code>",
            "1:7 `class` cannot have `{{ … }}`",
        ),
        (
            "<img srcset='{{ picture }}' alt=''>",
            "1:6 `srcset` cannot have `{{ … }}`",
        ),
        (
            "<a href='page.md'>a</a>",
            "1:4 `href` needs an address that begins with `/` or is a whole one that a body may use",
        ),
        (
            "<a href='#top'>a</a>",
            "1:4 `href` needs an address that begins with `/` or is a whole one that a body may use",
        ),
        (
            "<a href='javascript:x'>a</a>",
            "1:4 `href` needs an address that begins with `/` or is a whole one that a body may use",
        ),
        (
            "<img srcset='a.png 2x' alt=''>",
            "1:6 `srcset` needs an address that begins with `/` or is a whole one that a body may use",
        ),
        (
            "<input type='checkbox'>",
            "1:1 an `<input>` can only be `type=\"checkbox\"` with `disabled`",
        ),
        (
            "<p><div>a</div></p>",
            "1:4 `<div>` cannot stand in `<p>`, which holds only text",
        ),
        ("<ul><p>a</p></ul>", "1:5 `<p>` cannot stand in `<ul>`"),
        ("<ul>a</ul>", "1:5 text cannot stand in `<ul>`"),
        ("<ul>{{ title }}</ul>", "1:5 text cannot stand in `<ul>`"),
        ("<li>a</li>", "1:1 `<li>` stands only in `<ol>` or `<ul>`"),
        (
            "<div>{% if title %}<td>a</td>{% endif %}</div>",
            "1:20 `<td>` stands only in `<tr>`",
        ),
        (
            "<a href='/a'><b><a href='/b'>a</a></b></a>",
            "1:17 `<a>` cannot stand in `<a>`",
        ),
    ]);
}

#[test]
fn several_mistakes_are_told_together() {
    assert_eq!(
        wrong("<p>{{ a }}</p>\n<ul>b</ul>", &["title"], BLOCK),
        [
            "1:1 the value `title` is never used",
            "1:4 `a` is not a value of this component",
            "2:5 text cannot stand in `<ul>`",
        ]
    );
}

#[test]
fn nothing_follows_the_name_of_else_and_endif() {
    is_told(&[
        (
            "{% if open %}{% else open %}{% endif %}",
            "1:14 is not understood here; see the rules of the plain form",
        ),
        (
            "{% if open %}{% endif %}{% endif open %}",
            "1:25 is not understood here; see the rules of the plain form",
        ),
    ]);
}

/// Reading goes on right behind the `>` of a tag that is not understood: neither is that `>` a text in the list,
/// nor is the end of the list missed.
#[test]
fn reading_goes_on_behind_a_tag_that_is_not_understood() {
    assert_eq!(
        wrong("<ul><li {x}></ul>", &[], BLOCK),
        wrong("<ul></ul><li {x}>", &[], BLOCK)
            .iter()
            .map(|told| told.replace("1:14", "1:9"))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        wrong("</b$>", &[], BLOCK),
        ["1:1 is not understood here; see the rules of the plain form"]
    );
}

#[test]
fn a_component_for_sentences_has_only_elements_for_text() -> TestResult {
    assert_eq!(shown("<b>x</b>", &[], INLINE)?, "<b>x</b>");
    assert_eq!(
        wrong("<p>x</p>", &[], INLINE),
        ["1:1 `<p>` cannot stand in a sentence, and `inline = true` is for one"]
    );
    assert_eq!(
        wrong("<a href='/a'><div>x</div></a>", &[], INLINE),
        ["1:14 `<div>` cannot stand in a sentence, and `inline = true` is for one"]
    );
    Ok(())
}

#[test]
fn a_form_has_bounds() -> TestResult {
    let bytes = |count: usize| "a".repeat(count);
    assert!(Form::parse(&bytes(4096), &[], false, false).is_ok());
    assert_eq!(
        wrong(&bytes(4097), &[], BLOCK),
        ["1:1 has more than 4096 bytes"]
    );
    assert_eq!(wrong(" \n", &[], BLOCK), ["1:1 is empty"]);
    let deep = |count: usize| "<b>".repeat(count) + "x" + &"</b>".repeat(count);
    assert_eq!(shown(&deep(32), &[], BLOCK)?, deep(32));
    assert_eq!(
        wrong(&deep(33), &[], BLOCK),
        ["1:97 has more than 32 elements and conditions inside each other"]
    );
    Ok(())
}

#[test]
fn a_component_stands_where_its_form_fits() {
    // Of the names around it, the outermost first.
    for (around, block, inline) in [
        (&[][..], true, true),
        (&["blockquote", "div"], true, true),
        (&["ul", "li"], true, true),
        (&["p"], false, true),
        (&["div", "h2"], false, true),
        (&["div", "a"], true, true),
        (&["p", "a"], false, true),
        (&["table", "tbody"], false, false),
        (&["table", "tbody", "tr", "td"], true, true),
        (&["ul"], false, false),
        // What the site permits besides is not known here.
        (&["iframe"], true, true),
    ] {
        let fits = |inline| stands_in(around.iter().copied(), inline);
        assert_eq!((fits(false), fits(true)), (block, inline), "{around:?}");
    }
}

#[test]
fn a_value_that_no_declaration_gives_shows_nothing() -> TestResult {
    let form = Form::parse("<p>{{ title }}</p>", &declared(&["title"])?, false, false)
        .map_err(|problems| format!("{problems:?}"))?;
    let values = Values::from([("title".to_owned(), Value::Bool(true))]);
    assert_eq!(html(&form.show(&values, &TimeZoneName::utc())), "<p></p>");
    Ok(())
}

#[test]
fn a_picture_in_a_form_has_a_text_that_cannot_be_left_out() -> TestResult {
    let text = |name: &str, required, default: Option<&str>| {
        let about = About {
            required,
            ..About::default()
        };
        let default = default.map(Written::Text);
        let of = (SettingType::Text, false);
        let field = GroupField::new(
            SettingName::new(name)?,
            about,
            of,
            FieldRules::default(),
            default.as_ref(),
        )?;
        ComponentValue::new(field)
    };
    let values = [
        text("must", true, None)?,
        text("usual", false, Some("A tin"))?,
        text("may", false, None)?,
    ];
    let wrong = |alt: &str| {
        let form = format!("<img src='/a.png'{alt}>{{{{ must }}}}{{{{ usual }}}}{{{{ may }}}}");
        let problems = Form::parse(&form, &values, false, false)
            .err()
            .unwrap_or_default();
        let told = problems
            .iter()
            .map(|one| format!("{}:{} {}", one.line, one.column, one.fault));
        told.collect::<Vec<_>>()
    };
    for right in [
        " alt=''",
        " alt='A tin'",
        " alt='{{ must }}'",
        " alt='{{ usual }}'",
        " alt='A tin of {{ may }}'",
        " alt='{{ may }}{{ must }}'",
    ] {
        assert_eq!(wrong(right), Vec::<String>::new(), "{right}");
    }
    for (alt, place) in [
        ("", "1:1"),
        (" alt='  '", "1:19"),
        (" alt='{{ may }}'", "1:19"),
        (" alt=' {{ may }}'", "1:19"),
    ] {
        let told = "`<img>` needs `alt` with what the picture shows, or with a value that is required or has a default; \
                    `alt=\"\"` says that it tells a reader nothing";
        assert_eq!(wrong(alt), [format!("{place} {told}")], "{alt}");
    }
    Ok(())
}

/// Forms from pieces, right and wrong alike.
fn forms() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        Just("<p>"),
        Just("</p>"),
        Just("<ul>"),
        Just("</ul>"),
        Just("<li>"),
        Just("</li>"),
        Just("<b title=\"{{ title }}\">"),
        Just("</b>"),
        Just("<br>"),
        Just("{{ title }}"),
        Just("{{ inside }}"),
        Just("{% if open %}"),
        Just("{% elif title %}"),
        Just("{% else %}"),
        Just("{% endif %}"),
        Just("text"),
        Just("<div>"),
        Just("</div>"),
        Just("<"),
        Just("&"),
        Just("\""),
        Just("{"),
        Just("%}"),
        Just("é"),
    ];
    proptest::collection::vec(piece, 0..24).prop_map(|pieces| pieces.concat())
}

proptest! {
    /// Whatever is written, and whatever the values are: what is shown is closed in order, has the inside
    /// once, and has values only in texts and attributes.
    #[test]
    fn what_a_form_shows_is_always_whole(form in forms(), title in ".{0,20}", open: bool, there: bool) {
        let declared = declared(&["title", "open"]).unwrap_or_default();
        let whole = format!("{form}<div title='{{{{ title }}}}'>{{% if open %}}x{{% endif %}}</div>");
        if let Ok(form) = Form::parse(&whole, &declared, true, false) {
            let mut values = Values::from([("open".to_owned(), Value::Bool(open))]);
            if there {
                values.insert("title".to_owned(), Value::text(&title));
            }
            let mut around = Vec::new();
            let mut insides = 0;
            for piece in form.show(&values, &TimeZoneName::utc()) {
                match piece {
                    Piece::Open("br", _) | Piece::Text(_) => {}
                    Piece::Open(name, attributes) => {
                        prop_assert!(["p", "ul", "li", "b", "div"].contains(&name));
                        prop_assert!(attributes.iter().all(|(name, _)| *name == "title"));
                        around.push(name.to_owned());
                    }
                    Piece::Close(name) => prop_assert_eq!(around.pop(), Some(name.to_owned())),
                    Piece::Inside => insides += 1,
                }
            }
            prop_assert!(around.is_empty());
            prop_assert_eq!(insides, 1);
        }
    }
}
