//! The filter `picture` (specs/037-media-references/contracts/host-interface.md).

use application::configuration::ProblemCode;
use domain::template::{Decimal, Value};

use crate::escaping::{render_as, render_with};

/// What escaping `<"'&>` gives.
const ESCAPED: &str = "&lt;&quot;&#39;&amp;&gt;";

/// A picture `a.jpg` with `more`, of which the last with a name counts.
fn medium(more: &[(&str, Value)]) -> Value {
    let own = [
        ("name", Value::text("a.jpg")),
        ("alt", Value::text("A <bowl>")),
        ("address", Value::text("/media/a.jpg")),
    ];
    let more = more.iter().map(|(name, value)| (*name, value.clone()));
    Value::fields(own.into_iter().chain(more))
}

fn variant(address: &str, width: i64) -> Value {
    let address = ("address", Value::text(address));
    Value::fields([address, ("width", Value::Integer(width))])
}

/// What `{{ x|picture… }}` shows of `medium`.
fn shown(arguments: &str, medium: &Value) -> Option<String> {
    render_with(&format!("{{{{ x|picture{arguments} }}}}"), medium).ok()
}

#[test]
fn a_picture_has_all_that_is_known_of_it() {
    let size = [
        ("width", Value::Integer(800)),
        ("height", Value::Integer(600)),
    ];
    let plain = "<img src=\"/media/a.jpg\" alt=\"A &lt;bowl&gt;\"";
    assert_eq!(shown("", &medium(&[])), Some(format!("{plain}>")));
    let known = format!("{plain} width=\"800\" height=\"600\">");
    assert_eq!(shown("", &medium(&size)), Some(known));
    let all = [
        &size[..],
        &[(
            "variants",
            Value::list([variant("https://a.example/320/a?b&c", 320)]),
        )],
    ]
    .concat();
    let srcset = "srcset=\"https://a.example/320/a?b&amp;c 320w, /media/a.jpg 800w\"";
    let arguments = "(loading=\"lazy\", class=\"wide\", sizes=\"50vw\")";
    assert_eq!(
        shown(arguments, &medium(&all)),
        Some(format!(
            "{plain} {srcset} width=\"800\" height=\"600\" sizes=\"50vw\" class=\"wide\" loading=\"lazy\">"
        ))
    );
    // Without variants nothing is to be chosen.
    assert_eq!(
        shown(
            "(sizes=\"50vw\", loading=\"eager\", class=gone)",
            &medium(&[])
        ),
        Some(format!("{plain} loading=\"eager\">"))
    );
    let decorative = medium(&[("alt", Value::text(""))]);
    assert_eq!(
        shown("", &decorative),
        Some("<img src=\"/media/a.jpg\" alt=\"\">".to_owned())
    );
}

#[test]
fn without_a_picture_there_is_its_text_or_name() {
    let fields = |fields: &[(&str, &str)]| {
        Value::fields(
            fields
                .iter()
                .map(|(name, value)| (*name, Value::text(value))),
        )
    };
    for (value, text) in [
        (fields(&[("name", "a"), ("alt", "<\"'&>")]), ESCAPED),
        (fields(&[("name", "a"), ("alt", "")]), ""),
        (
            fields(&[("name", "<\"'&>"), ("address", "/a.pdf")]),
            ESCAPED,
        ),
    ] {
        assert_eq!(shown("", &value), Some(text.to_owned()), "{value:?}");
    }
    let missing = render_with(
        "[{{ gone|picture }}{{ none|picture(class=\"a\") }}]",
        &medium(&[]),
    );
    assert_eq!(missing, Ok("[]".to_owned()));
}

#[test]
fn what_is_no_medium_stops_the_rendering() {
    let list = Value::list([medium(&[])]);
    for value in [
        Value::text("/media/a.jpg"),
        Value::Integer(1),
        list.clone(),
        Value::fields([("alt", Value::text("A"))]),
        medium(&[("alt", list.clone())]),
        medium(&[("address", list.clone())]),
        medium(&[("name", list.clone())]),
        medium(&[("variants", Value::Integer(1))]),
        medium(&[("variants", Value::list([Value::Integer(1)]))]),
    ] {
        assert_eq!(shown("", &value), None, "{value:?}");
    }
    for arguments in [
        "(\"50vw\")",
        "(class=x)",
        "(sizes=x)",
        "(loading=x)",
        "(loading=\"never\")",
        "(width=\"5\")",
    ] {
        assert_eq!(shown(arguments, &medium(&[])), None, "{arguments}");
    }
}

/// Values come from code of others too, so none is trusted to be what a medium has.
#[test]
fn nothing_in_a_medium_or_argument_can_become_markup_or_lead_to_script() {
    let hostile = "\"><script>";
    let escaped = "&quot;&gt;&lt;script&gt;";
    let values = medium(&[
        ("address", Value::text(&format!("/{hostile}"))),
        ("alt", Value::text(hostile)),
        (
            "variants",
            Value::list([variant(&format!("/{hostile}"), 5)]),
        ),
    ]);
    let page = format!("{{{{ x|picture(class='{hostile}', sizes='{hostile}') }}}}");
    assert_eq!(
        render_with(&page, &values),
        Ok(format!(
            "<img src=\"/{escaped}\" alt=\"{escaped}\" srcset=\"/{escaped} 5w\" sizes=\"{escaped}\" class=\"{escaped}\">"
        ))
    );
    let good = variant("/a", 5);
    let script = medium(&[
        ("address", Value::text(" java\tscript:alert(1)")),
        ("variants", Value::list([good.clone()])),
    ]);
    assert_eq!(
        shown("(sizes=\"1px\")", &script),
        Some("<img src=\"about:invalid#whisper\" alt=\"A &lt;bowl&gt;\">".to_owned())
    );
    let odd = Decimal::new(0.5).map_or(Value::Integer(0), Value::Decimal);
    for (variants, srcset) in [
        (
            vec![variant("data:x", 9), good.clone()],
            " srcset=\"/a 5w\"",
        ),
        (
            vec![variant("/a", 0), variant("/a", 70_000), variant("/a", -1)],
            "",
        ),
        (
            vec![Value::fields([("width", odd)]), good.clone()],
            " srcset=\"/a 5w\"",
        ),
        (vec![variant("/a 1w, /b", 9), good.clone()], ""),
        (vec![variant("/a,", 9), good.clone()], ""),
        (vec![variant(",/a", 9), good.clone()], ""),
        (vec![variant("", 9), good], ""),
    ] {
        let value = medium(&[
            ("variants", Value::list(variants.clone())),
            ("width", Value::Integer(70_000)),
            ("height", Value::text("9")),
        ]);
        assert_eq!(
            shown("", &value),
            Some(format!(
                "<img src=\"/media/a.jpg\" alt=\"A &lt;bowl&gt;\"{srcset}>"
            )),
            "{variants:?}"
        );
    }
}

#[test]
fn a_picture_is_markup_only_where_text_is() {
    let picture = medium(&[]);
    let escaped = "&lt;img src=&quot;/media/a.jpg&quot; alt=&quot;A &amp;lt;bowl&amp;gt;&quot;&gt;";
    for (before, after) in [
        ("<p title=\"", "\">"),
        ("<title>", "</title>"),
        ("<svg><text>", "</text></svg>"),
    ] {
        let page = render_with(&format!("{before}{{{{ x|picture }}}}{after}"), &picture);
        assert_eq!(page, Ok(format!("{before}{escaped}{after}")), "{before}");
    }
    let feed = render_as("feed.xml", "<a>{{ x|picture }}</a>", &picture);
    assert_eq!(feed, Ok(format!("<a>{escaped}</a>")));
    // Given a name, or put together, it is what it was.
    let named = render_with("{% set p = x|picture(class=\"a\") %}{{ p }}", &picture);
    let img = "<img src=\"/media/a.jpg\" alt=\"A &lt;bowl&gt;\" class=\"a\">";
    assert_eq!(named, Ok(img.to_owned()));
    let joined = render_with("{{ \"\" ~ x|picture }}", &picture);
    assert_eq!(joined, Ok(escaped.to_owned()));
}

#[test]
fn only_picture_has_named_arguments_and_only_its_own() {
    let picture = medium(&[]);
    for right in [
        "{{ x|picture() }}",
        "{% with p = x|picture(class=\"a\"), q = 1 %}{{ p }}{{ q }}{% endwith %}",
        "{{ x|picture(class=(\"a\"|upper)) }}",
        "{% if x|picture(class=\"a\") %}a{% endif %}",
    ] {
        assert!(render_with(right, &picture).is_ok(), "{right}");
    }
    for wrong in [
        "{{ x|picture(width=\"1\") }}",
        "{{ x|picture(\"class\"=\"1\") }}",
        "{{ x|picture(x|default(class=\"1\")) }}",
        "{{ x|picture(class=\"1\")|default(class=\"1\") }}",
        "{{ picture(class=\"1\") }}",
        "{{ x|truncate(class=1) }}",
        "{{ class=1 }}",
    ] {
        let problems = render_with(wrong, &picture).unwrap_err();
        assert!(
            problems.contains(&ProblemCode::TemplateUnknownTag),
            "{wrong}: {problems:?}"
        );
    }
}
