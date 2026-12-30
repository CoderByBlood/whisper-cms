//! The language at its edges, through the port: what the guard reads as minijinja does, what it
//! refuses, the place it finds for each output, and what the filters give
//! (specs/023-template-engine/contracts/template-languages.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;

use adapter_templates::Templates;
use application::configuration::ProblemCode;
use application::templates::{RenderSettings, TemplateEngine, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::html::RenderedContent;
use domain::template::{CleanedHtml, Decimal, RenderReason, TemplateLanguage, TemplateName, Value};
use domain::theme::AssetAddresses;

/// What a theme gives for its first template.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The page.
    Page(String),
    /// The codes of the theme's problems, with each one's template, line, and column.
    Problems(Vec<(ProblemCode, String, u32, u32)>),
    /// Why and where the rendering stopped.
    Stopped(RenderReason, String, u32, u32),
}

use Outcome::{Page, Problems, Stopped};

/// What escaping `<"'&>` gives.
const ESCAPED: &str = "&lt;&quot;&#39;&amp;&gt;";

/// The assets of the theme.
const ASSETS: [&str; 2] = ["css/a.css", "b.png"];

/// The values that the cases show.
fn context() -> Value {
    let html = CleanedHtml::from(RenderedContent {
        html: "<b>cleaned</b>".to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    });
    let fields = Value::fields([("b", Value::Integer(2)), ("a", Value::text("one"))]);
    Value::fields([
        ("x", Value::text("<\"'&>")),
        ("n", Value::Integer(7)),
        ("half", Value::Decimal(Decimal::new(0.5).unwrap())),
        ("xs", Value::list([Value::text("ab"), Value::text("cd")])),
        (
            "spaced",
            Value::list([Value::text("a b"), Value::text("c")]),
        ),
        ("f", fields),
        ("date", Value::text("2026-03-01T23:30:00Z")),
        ("body", Value::Html(html)),
        (
            "huge",
            Value::text(&format!("javascript:{}", "a".repeat(1 << 16))),
        ),
    ])
}

/// What the theme `templates` gives for its first template with `context`.
fn theme_with(templates: &[(&str, &str)], context: &Value) -> Outcome {
    let named: Vec<(TemplateName, PathBuf, &str)> = templates
        .iter()
        .map(|(name, text)| {
            (
                TemplateName::new(name).unwrap(),
                PathBuf::from(format!("templates/{name}.html")),
                *text,
            )
        })
        .collect();
    let sources: Vec<TemplateSource<'_>> = named
        .iter()
        .map(|(name, file, text)| TemplateSource {
            name,
            file,
            text: text.as_bytes(),
            original: false,
        })
        .collect();
    let compiled = match Templates.compile(TemplateLanguage::Jinja, &sources, &ASSETS) {
        Ok(compiled) => compiled,
        Err(problems) => {
            return Problems(
                problems
                    .iter()
                    .map(|problem| {
                        let file = problem.file.display().to_string();
                        (problem.code, file, problem.line, problem.column)
                    })
                    .collect(),
            );
        }
    };
    let mut out = String::new();
    let first = named.first().map(|(name, _, _)| name.clone());
    let first = first.unwrap();
    let addresses = ASSETS.map(|name| (name.to_owned(), format!("/assets/{name}?v=1&2")));
    let settings = RenderSettings {
        time_zone: &TimeZoneName::utc(),
        assets: &AssetAddresses::new(addresses),
    };
    match Templates.render(&compiled, &first, context, &settings, &mut out) {
        Ok(()) => Page(out),
        Err(failure) => Stopped(
            failure.reason,
            failure.template.as_str().to_owned(),
            failure.line,
            failure.column,
        ),
    }
}

/// What the template `text` gives with [`context`].
fn page(text: &str) -> Outcome {
    theme_with(&[("page", text)], &context())
}

/// The problems of the template `page`: each one's code, line, and column.
fn problems(found: &[(ProblemCode, u32, u32)]) -> Outcome {
    Problems(
        found
            .iter()
            .map(|(code, line, column)| (*code, "templates/page.html".to_owned(), *line, *column))
            .collect(),
    )
}

/// Checks every case, and reports those that give something else.
fn check(cases: &[(&str, Outcome)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(text, expected)| {
            let gave = page(text);
            (gave != *expected)
                .then(|| format!("{text:?}\n  expected {expected:?}\n  gave     {gave:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn text(page: &str) -> Outcome {
    Page(page.to_owned())
}

#[test]
fn comments_whitespace_control_and_raw_text_are_read_as_minijinja_reads_them() {
    use ProblemCode::TemplateSyntax as Syntax;
    check(&[
        ("a {# note #} b", text("a  b")),
        ("a {#- note -#} b", text("ab")),
        ("a {# not closed", problems(&[(Syntax, 1, 5)])),
        ("a\n{%+ if true %}x{% endif %}", text("a\nx")),
        (
            "{%- raw -%}  {{ x }} {% if %}  {%- endraw -%} b",
            text("{{ x }} {% if %}b"),
        ),
        ("{% raw %}{{ x }}", problems(&[(Syntax, 1, 10)])),
        ("a {% if n", problems(&[(Syntax, 1, 3)])),
    ]);
}

#[test]
fn strings_and_numbers_are_read_as_minijinja_reads_them() {
    use ProblemCode::TemplateSyntax as Syntax;
    check(&[
        ("{{ \"a\\\"b\" }} {{ 'it\\'s' }}", text("a&quot;b it&#39;s")),
        ("{{ \"open }}", problems(&[(Syntax, 1, 4)])),
        ("{{ x @ n }}", problems(&[(Syntax, 1, 6)])),
        (
            "{{ 1.5 }} {{ 0x1F }} {{ 0Xff }} {{ 0b101 }} {{ 0o17 }} {{ 1_000 }}",
            text("1.5 31 255 5 15 1000"),
        ),
        (
            "{{ 1e3 }} {{ 2.5e-1 }} {{ 1.e2 }}",
            text("1000.0 0.25 100.0"),
        ),
        ("{{ xs.1.0 }}|{{ 1.real }}|", text("c||")),
        ("{{ 1_ }}", problems(&[(Syntax, 1, 4)])),
        ("{{ 0x }}", problems(&[(Syntax, 1, 4)])),
        ("{{ 0b2 }}", problems(&[(Syntax, 1, 4)])),
    ]);
}

#[test]
fn tags_that_are_not_written_as_the_language_has_them_are_problems() {
    use ProblemCode::{TemplateSyntax as Syntax, TemplateUnknownTag as Unknown};
    let deep = format!("{}{}", "{% if n %}".repeat(65), "{% endif %}".repeat(65));
    check(&[
        ("{% %}", problems(&[(Syntax, 1, 1)])),
        (
            "{% macro m() %}{% %}{% if n %}{{ n }}{% endmacro %}ok",
            problems(&[(Unknown, 1, 1)]),
        ),
        (&deep, problems(&[(Syntax, 1, 641)])),
        (
            "{% if n %}{% else n %}{% endif %}",
            problems(&[(Syntax, 1, 11)]),
        ),
        (
            "{% block a %}{% endblock b %}",
            problems(&[(Syntax, 1, 14)]),
        ),
        ("{% if n %}{% endif n %}", problems(&[(Syntax, 1, 11)])),
        (
            "{% block a %}{% endblock a b %}",
            problems(&[(Syntax, 1, 14)]),
        ),
        ("{% block %}{% endblock %}", problems(&[(Syntax, 1, 1)])),
        ("{% for x %}{% endfor %}", problems(&[(Syntax, 1, 1)])),
        ("{% for 1 in xs %}{% endfor %}", problems(&[(Syntax, 1, 1)])),
        (
            "{% with a = 1, b = xs %}{{ a }}{{ b|join }}{% endwith %}",
            text("1abcd"),
        ),
        (
            "{% with a.b = 1 %}{% endwith %}",
            problems(&[(Syntax, 1, 1)]),
        ),
        ("{% with a %}{% endwith %}", problems(&[(Syntax, 1, 1)])),
    ]);
}

#[test]
fn expressions_that_the_language_does_not_offer_are_problems() {
    use ProblemCode::{TemplateSyntax as Syntax, TemplateUnknownTag as Unknown};
    check(&[
        ("{{ n - n }}", problems(&[(Unknown, 1, 6)])),
        ("{{ __x() }}", problems(&[(Unknown, 1, 4)])),
        ("{{ super() ~ x }}", problems(&[(Unknown, 1, 9)])),
        ("{{ \"a\"() }}", problems(&[(Unknown, 1, 7)])),
        ("{{ x ~ (n) }}", Page(format!("{ESCAPED}7"))),
        ("{{ x y }}", problems(&[(Syntax, 1, 6)])),
    ]);
}

#[test]
fn the_place_of_an_output_follows_the_html_around_it() {
    use ProblemCode::TemplateUnsafePlace as Unsafe;
    check(&[
        ("<?x>{{ x }}", Page(format!("<?x>{ESCAPED}"))),
        (
            "</>{{ x }}</ p>{{ x }}",
            Page(format!("</>{ESCAPED}</ p>{ESCAPED}")),
        ),
        ("<p a/>{{ x }}", Page(format!("<p a/>{ESCAPED}"))),
        (
            "<svg><![CDATA[ a ]]>{{ x }}</svg>",
            problems(&[(Unsafe, 1, 21)]),
        ),
        (
            "<svg><![CDATA[ {{ x }} ]]></svg>",
            problems(&[(Unsafe, 1, 16)]),
        ),
        (
            "<br/>{{ x }}<br />{{ x }}",
            Page(format!("<br/>{ESCAPED}<br />{ESCAPED}")),
        ),
        (
            "<p a=bc>{{ x }}<p a=b c>{{ x }}",
            Page(format!("<p a=bc>{ESCAPED}<p a=b c>{ESCAPED}")),
        ),
        (
            "<p a=\"b\"c=\"{{ x }}\">",
            Page(format!("<p a=\"b\"c=\"{ESCAPED}\">")),
        ),
        (
            "<script><<</script>{{ x }}",
            Page(format!("<script><<</script>{ESCAPED}")),
        ),
        ("<plaintext>{{ x }}", problems(&[(Unsafe, 1, 12)])),
        (
            "<p class=\"a\"{% if n %} hidden{% endif %}>{{ x }}",
            Page(format!("<p class=\"a\" hidden>{ESCAPED}")),
        ),
        (
            "<a href=\"{% if n %}{{ x }}{% endif %}/{{ x }}\">",
            Page(format!("<a href=\"{ESCAPED}/%3C%22%27%26%3E\">")),
        ),
        (
            "<a href=\"{% if n %}{% else %}{{ x }}{% endif %}/{{ x }}\">",
            Page("<a href=\"/%3C%22%27%26%3E\">".to_owned()),
        ),
        (
            "<a href=\"{% for p in spaced %}{{ p }}{% endfor %}\">",
            text("<a href=\"a%20bc\">"),
        ),
        (
            "<a href=\"/{{ \"é ü\" }}\">",
            text("<a href=\"/%C3%A9%20%C3%BC\">"),
        ),
        (
            "<a href=\"{{ huge|truncate(11) }}\">",
            text("<a href=\"javascript…\">"),
        ),
    ]);
}

#[test]
fn blocks_and_layouts_that_do_not_fit_are_problems() {
    use ProblemCode::{TemplateBranches as Branches, TemplateMissing as Missing};
    check(&[(
        "{% block a %}<p{% endblock %}>",
        problems(&[(Branches, 1, 1)]),
    )]);
    let chain = theme_with(
        &[
            (
                "post",
                "{% extends \"base\" %}{% block a %}{{ x }}{% endblock %}",
            ),
            ("base", "{% extends \"gone\" %}"),
        ],
        &context(),
    );
    assert_eq!(
        chain,
        Problems(vec![(Missing, "templates/base.html".to_owned(), 1, 1)])
    );
}

/// Whatever a partial is included in, it has to end where text can be.
#[test]
fn a_partial_that_ends_inside_a_tag_says_what_it_is() {
    for (name, format) in [("part", "HTML"), ("part.xml", "XML")] {
        let layout = name.replace("part", "page");
        let including = format!("{{% include \"{name}\" %}}");
        let named = [(layout.as_str(), including.as_str()), (name, "<a")];
        let named = named.map(|(name, text)| (TemplateName::new(name).unwrap(), text));
        let file = PathBuf::from("templates/part");
        let sources = named.each_ref().map(|(name, text)| TemplateSource {
            name,
            file: &file,
            text: text.as_bytes(),
            original: false,
        });
        let problems = Templates.compile(TemplateLanguage::Jinja, &sources, &[]);
        let told = format!("{:?}", problems.err().unwrap());
        let text = format!("is included where {format} text is");
        assert!(told.contains(&text), "{told}");
    }
}

#[test]
fn filters_and_tests_take_the_kinds_of_values_they_name() {
    let wrong = |line, column| Stopped(RenderReason::WrongKind, "page".to_owned(), line, column);
    check(&[
        ("{{ xs|upper }}", wrong(1, 7)),
        ("{{ f|upper }}", wrong(1, 6)),
        ("{{ range|upper }}", wrong(1, 10)),
        (
            "{{ body|upper }}|{{ body|length }}",
            text("&lt;B&gt;CLEANED&lt;/B&gt;|14"),
        ),
        // Letters of every script, also where a capital is two letters.
        (
            "{{ \"Straße élan\"|upper }}|{{ \"ÉLAN Ж\"|lower }}|{{ n|upper }}|{{ \"Ab\"|lower }}",
            text("STRASSE ÉLAN|élan ж|7|ab"),
        ),
        ("{{ n|length }}", wrong(1, 6)),
        ("{{ n|first }}", wrong(1, 6)),
        ("{{ xs|date(\"%Y\") }}", wrong(1, 7)),
        ("{{ gone|length }}|{{ range(2, 4)|join }}", text("0|23")),
        (
            "{{ x|default(\"d\") }}|{% if body is empty %}no{% else %}{{ body|default(\"d\") }}{% endif %}",
            Page(format!("{ESCAPED}|<b>cleaned</b>")),
        ),
        (
            "{{ \"ab\"|truncate(5) }}|{{ \"abc\"|truncate(0) }}|",
            text("ab||"),
        ),
        (
            "{{ gone|join }}|{{ gone|first }}|{{ gone|items|length }}|",
            text("||0|"),
        ),
        ("{{ n|join }}", wrong(1, 6)),
        ("{{ [xs, xs]|join }}", wrong(1, 13)),
        ("{{ xs|items }}", wrong(1, 7)),
        ("{{ date|date(\"%\") }}", wrong(1, 9)),
        ("{{ gone|date(\"%Y\") }}|{{ gone|number }}|", text("||")),
        ("{{ \"a\"|number }}", wrong(1, 8)),
        ("{{ half|number(21) }}", wrong(1, 9)),
        (
            "{{ gone|file_size }}|{{ 0|file_size }}|{{ 999|file_size }}|{{ 1000|file_size }}|{{ 999999|file_size }}",
            text("|0 B|999 B|1 KB|999 KB"),
        ),
        (
            "{{ 1000000|file_size }}|{{ 2590000|file_size }}|{{ 999999999|file_size }}|{{ 7340000000|file_size }}",
            text("1.0 MB|2.5 MB|999.9 MB|7.3 GB"),
        ),
        ("{{ \"a\"|file_size }}", wrong(1, 8)),
        ("{{ half|file_size }}", wrong(1, 9)),
        (
            "{{ \"b\" is in \"abc\" }} {{ \"ab\" is in xs }} {{ 3 is in xs }}",
            text("True True False"),
        ),
        (
            "{{ \"b\" is in(\"abc\") }} {{ n is even() }} {{ n is not even() }}",
            text("True False True"),
        ),
    ]);
}

#[test]
fn the_values_of_a_context_behave_as_their_kinds() {
    check(&[
        ("{% if body %}shown{% endif %}", text("shown")),
        ("{{ body ~ \"!\" }}", text("&lt;b&gt;cleaned&lt;/b&gt;!")),
        ("{{ f|length }}", text("2")),
        (
            "{% for p in f|items %}{{ p|join(\"=\") }}{{ p.key }}{{ p.other }};{% endfor %}",
            text("a=onea;b=2b;"),
        ),
    ]);
    assert_eq!(
        theme_with(&[("page", "[{{ x }}]")], &Value::text("not fields")),
        text("[]"),
        "a context that is not fields gives no names"
    );
}

#[test]
fn a_rendering_that_stops_is_told_where_in_the_file_it_stopped() {
    // The guard adds `(` and `)|__url_start` to this output, and the escaper runs out of work: the
    // place is the end of the output in the file, where the escaper was added, not a place in what
    // the guard added.
    let endless = "<ul>\n{% for i in range(10000) %}<li><a href=\"{{ huge }}\">{% endfor %}";
    assert_eq!(
        page(endless),
        Stopped(RenderReason::TooMuchWork, "page".to_owned(), 2, 49)
    );
    let after = "<p title=\"{{ x }}\">\n{% for c in n %}{% endfor %}";
    assert_eq!(
        page(after),
        Stopped(RenderReason::WrongKind, "page".to_owned(), 2, 13)
    );
    let before = "{% for c in n %}{% endfor %}\n<p title=\"{{ x }}\">";
    assert_eq!(
        page(before),
        Stopped(RenderReason::WrongKind, "page".to_owned(), 1, 13)
    );
}

#[test]
fn compiled_templates_name_themselves_when_debugged() {
    let name = TemplateName::new("page").unwrap();
    let file = PathBuf::from("templates/page.html");
    let sources = [TemplateSource {
        name: &name,
        file: &file,
        text: b"x",
        original: false,
    }];
    let compiled = Templates.compile(TemplateLanguage::Jinja, &sources, &[]);
    assert!(format!("{compiled:?}").contains("page"));
}

/// specs/025-theme-runtime research R13.
#[test]
fn an_asset_is_named_by_one_string_and_escaped_for_its_place() {
    check(&[
        (
            "<link href=\"{{ asset(\"css/a.css\") }}\">",
            text("<link href=\"/assets/css/a.css?v=1&amp;2\">"),
        ),
        ("{{ asset('b.png') }}", text("/assets/b.png?v=1&amp;2")),
        (
            "{% set icon = asset(\"b.png\") %}{% if asset(\"b.png\") == icon %}{{ x ~ asset(\"b.png\")|upper }}{% endif %}",
            Page(format!("{ESCAPED}/ASSETS/B.PNG?V=1&amp;2")),
        ),
        (
            "{% for one in [asset(\"b.png\"), \"c\"] %}{{ one }},{% endfor %}",
            text("/assets/b.png?v=1&amp;2,c,"),
        ),
        // A place after a call is still that of the file.
        (
            "{{ asset(\"b.png\") }}{{ asset(\"css/a.css\") }}{{ xs|upper }}",
            Stopped(RenderReason::WrongKind, "page".to_owned(), 1, 51),
        ),
        // Every missing one is a problem, wherever it is named.
        (
            "{{ asset(\"a.css\") }}\n{% if x == asset(\"none\") %}{% endif %}",
            problems(&[
                (ProblemCode::TemplateAssetMissing, 1, 10),
                (ProblemCode::TemplateAssetMissing, 2, 18),
            ]),
        ),
        // A name that is only like it is something else.
        ("{{ f.asset }}{{ asset }}", text("")),
    ]);
    let unknown = |column| problems(&[(ProblemCode::TemplateUnknownTag, 1, column)]);
    check(&[
        ("{{ asset(x) }}", unknown(9)),
        ("{{ asset() }}", unknown(9)),
        ("{{ asset(\"b.png\", 1) }}", unknown(9)),
        ("{{ asset(\"b\" ~ \".png\") }}", unknown(9)),
        ("{{ asset(\"b\\u002epng\") }}", unknown(9)),
        ("{{ f.asset(\"b.png\") }}", unknown(11)),
        ("{{ x|asset(\"b.png\") }}", unknown(6)),
        ("{{ __asset(\"b.png\") }}", unknown(4)),
        (
            "{% set asset = x %}",
            problems(&[(ProblemCode::TemplateSyntax, 1, 1)]),
        ),
    ]);
}

/// A field of the context cannot take the place of the call.
#[test]
fn a_field_does_not_hide_the_call_of_an_asset() {
    let context = Value::fields([
        ("asset", Value::text("mine")),
        ("__asset", Value::text("x")),
    ]);
    let gave = theme_with(&[("page", "{{ asset }} {{ asset(\"b.png\") }}")], &context);
    assert_eq!(gave, text("mine /assets/b.png?v=1&amp;2"));
}

/// A template that is rendered without the addresses of its theme shows none.
#[test]
fn an_asset_without_an_address_shows_nothing() {
    let name = TemplateName::new("page").unwrap();
    let sources = [TemplateSource {
        name: &name,
        file: "templates/page.html".as_ref(),
        text: b"[{{ asset(\"b.png\") }}]",
        original: false,
    }];
    let compiled = Templates.compile(TemplateLanguage::Jinja, &sources, &ASSETS);
    let mut out = String::new();
    let zone = TimeZoneName::utc();
    let settings = RenderSettings::new(&zone);
    let context = Value::fields([]);
    let rendered = Templates.render(&compiled.unwrap(), &name, &context, &settings, &mut out);
    assert_eq!((rendered, out.as_str()), (Ok(()), "[]"));
}

/// specs/032-default-theme/contracts/configuration.md: a template that others use is never said to be
/// unused, however they name it.
#[test]
fn the_templates_that_others_include_or_build_on_are_known() {
    let texts = [
        ("layout", "{% block main %}{% endblock %}"),
        (
            "page",
            "{% extends \"layout\" %}{% block main %}{% include \"parts/item\" %}{% endblock %}",
        ),
        (
            "parts/item",
            "{% if a %}{% include \"parts/deep\" %}{% endif %}",
        ),
        ("parts/deep", "x"),
        ("category-Boats", "y"),
    ];
    let named: Vec<(TemplateName, PathBuf, &str)> = texts
        .iter()
        .map(|(name, text)| {
            let name = TemplateName::new(name).unwrap();
            (name.clone(), PathBuf::from(name.file()), *text)
        })
        .collect();
    let sources: Vec<TemplateSource<'_>> = named
        .iter()
        .map(|(name, file, text)| TemplateSource {
            name,
            file,
            text: text.as_bytes(),
            original: false,
        })
        .collect();
    let compiled = Templates
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .unwrap();
    let parts: Vec<String> = Templates
        .parts(&compiled)
        .map(ToString::to_string)
        .collect();
    assert_eq!(parts, ["layout", "parts/deep", "parts/item"]);
}

/// specs/034-navigation-menus contracts/host-interface.md, *Recursive loops*.
#[test]
fn a_recursive_loop_calls_itself_only_alone_and_where_it_begins() {
    let call = ProblemCode::TemplateUnknownTag;
    let place = ProblemCode::TemplateUnsafePlace;
    let branches = ProblemCode::TemplateBranches;
    let syntax = ProblemCode::TemplateSyntax;
    let tag = "{% for x in xs recursive %}";
    let recursive = |inside: &str| format!("{tag}{inside}{{% endfor %}}");
    let at = |code, column: usize| {
        let column = u32::try_from(tag.len() + column).unwrap();
        problems(&[(code, 1, column)])
    };
    let cases = [
        // Not alone.
        ("{{ loop(xs) ~ x }}", at(call, 8)),
        ("{{ loop(xs)|upper }}", at(call, 8)),
        ("{{ [loop(xs)] }}", at(call, 9)),
        ("{% if loop(xs) %}{% endif %}", at(call, 11)),
        ("{% set y = loop(xs) %}", at(call, 16)),
        ("{{ loop(xs)(xs) }}", at(call, 12)),
        ("{{ loop(loop(xs)) }}", at(call, 13)),
        ("{{ loop() }}", at(syntax, 1)),
        ("{{ loop(xs, xs) }}", at(syntax, 1)),
        // Not directly in the loop.
        ("{% for y in xs %}{{ loop(xs) }}{% endfor %}", at(call, 25)),
        ("{% else %}{{ loop(xs) }}", at(call, 18)),
        ("{% block b %}{{ loop(xs) }}{% endblock %}", at(call, 21)),
        // Not where the loop begins.
        ("<p title=\"{{ loop(xs) }}\"></p>", at(place, 11)),
        ("<p {{ loop(xs) }}></p>", at(place, 4)),
        ("<style>{{ loop(xs) }}</style>", at(place, 8)),
        ("<!-- {{ loop(xs) }} -->", at(place, 6)),
    ];
    for (inside, expected) in cases {
        assert_eq!(page(&recursive(inside)), expected, "{inside}");
    }
    let whole = [
        ("{{ loop(xs) }}".to_owned(), problems(&[(call, 1, 8)])),
        (
            "{% for x in xs %}{{ loop(xs) }}{% endfor %}".to_owned(),
            problems(&[(call, 1, 25)]),
        ),
        (recursive("<b"), problems(&[(branches, 1, 1)])),
        (recursive("a{% else %}<b"), problems(&[(branches, 1, 1)])),
        // The word is a value where one is missing.
        (
            "{% for x in recursive %}{% else %}none{% endfor %}".to_owned(),
            Page("none".to_owned()),
        ),
        (
            "{% for x in f.recursive %}{% else %}none{% endfor %}".to_owned(),
            Page("none".to_owned()),
        ),
        (
            "{% for x in xs if recursive %}{% else %}none{% endfor %}".to_owned(),
            Page("none".to_owned()),
        ),
        (
            "{% for x recursive %}{% endfor %}".to_owned(),
            problems(&[(syntax, 1, 1)]),
        ),
        // Without a call, and with loops of its own, it is a loop as any other.
        (
            recursive("{{ x }}{% for y in xs %}{{ loop.index }}{% endfor %}"),
            Page("ab12cd12".to_owned()),
        ),
        // What it is called with has to be a list.
        (
            recursive("{{ loop(7) }}"),
            Stopped(RenderReason::WrongKind, "page".to_owned(), 1, 13),
        ),
    ];
    for (text, expected) in whole {
        assert_eq!(page(&text), expected, "{text}");
    }
}

/// specs/034-navigation-menus research R7.
#[test]
fn the_fields_of_a_value_that_templates_read_are_told_where_they_are() {
    let read = |text: &str| -> Vec<(String, u32, u32)> {
        let name = TemplateName::new("page").unwrap();
        let source = TemplateSource {
            name: &name,
            file: &PathBuf::from("page.html"),
            text: text.as_bytes(),
            original: false,
        };
        let compiled = Templates.compile(TemplateLanguage::Jinja, &[source], &[]);
        let read = Templates
            .fields_read(&compiled.unwrap(), "menus")
            .into_iter();
        read.map(|one| (one.field, one.line, one.column)).collect()
    };
    let one = |field: &str, column| vec![(field.to_owned(), 1, column)];
    for (text, expected) in [
        ("é{{ menus.a.entries }}", one("a", 5)),
        ("{{ menus[\"a-b\"] }}", one("a-b", 4)),
        ("{% for x in menus.a %}{% endfor %}", one("a", 13)),
        ("{% with x = menus.a %}{% endwith %}", one("a", 13)),
        ("{% set x = menus.a %}", one("a", 12)),
        ("{% if menus.a %}{% endif %}", one("a", 7)),
        (
            "{% raw %}{{ menus.a }}{% endraw %}{# menus.a #}",
            Vec::new(),
        ),
        (
            "{{ menus }}{{ menus[x] }}{{ menus[0] }}{{ x.menus.a }}",
            Vec::new(),
        ),
        (
            "{{ menus[\"a\" ~ x] }}{{ menus[\"\\n\"] }}{{ \"menus.a\" }}",
            Vec::new(),
        ),
        // What it gives itself is its own.
        ("{% set menus = x %}{{ menus.a }}", Vec::new()),
        (
            "{% with y = 1, menus = x %}{{ menus.a }}{% endwith %}",
            Vec::new(),
        ),
        (
            "{% for k, menus in x|items %}{{ menus.a }}{% endfor %}",
            Vec::new(),
        ),
    ] {
        assert_eq!(read(text), expected, "{text}");
    }
}
