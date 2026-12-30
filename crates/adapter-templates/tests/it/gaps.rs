//! The ways past the guard that were found, each refused where it is, and what stays possible
//! (specs/089-page-feed-repairs research R1, contracts/templates.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;

use adapter_templates::Templates;
use application::configuration::ProblemCode::{
    self, TemplateBranches as Branches, TemplateUnsafePlace as Unsafe,
};
use application::templates::{RenderSettings, TemplateEngine, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::html::RenderedContent;
use domain::template::{CleanedHtml, TemplateLanguage, TemplateName, Value};

/// A theme: its templates by name, the first of which is shown.
type Theme<'a> = &'a [(&'a str, &'a str)];

/// A problem: its code, its template, its line and column, and a part of its message and of its help.
type Spot<'a> = (ProblemCode, &'a str, u32, u32, &'a str, &'a str);

/// The page that `theme` gives, or each of its problems: code, file, line, column, message, and help.
#[expect(clippy::type_complexity, reason = "what a problem says")]
pub fn given(
    theme: Theme<'_>,
) -> Result<String, Vec<(ProblemCode, String, u32, u32, String, String)>> {
    let named: Vec<(TemplateName, PathBuf, &str)> = theme
        .iter()
        .map(|(name, text)| (TemplateName::new(name).unwrap(), PathBuf::from(name), *text))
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
        .map_err(|problems| {
            let told = problems.into_iter().map(|one| {
                let file = one.file.display().to_string();
                let help = one.help.unwrap_or_default();
                (one.code, file, one.line, one.column, one.message, help)
            });
            told.collect::<Vec<_>>()
        })?;
    let html = CleanedHtml::from(RenderedContent {
        html: "<b title=\"q\">c</b>".to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    });
    let context = Value::fields([
        ("x", Value::text("alert(1)")),
        ("on", Value::text("yes")),
        ("evil", Value::text("javascript:alert(1)")),
        ("url", Value::text("/a?b=1&c")),
        ("body", Value::Html(html)),
        ("xs", Value::list([Value::text("a"), Value::text("b")])),
    ]);
    let mut out = String::new();
    let zone = TimeZoneName::utc();
    let first = &named.first().unwrap().0;
    let settings = RenderSettings::new(&zone);
    Templates
        .render(&compiled, first, &context, &settings, &mut out)
        .unwrap();
    Ok(out)
}

/// Checks that each theme has exactly its problems.
pub fn refused(cases: &[(Theme<'_>, &[Spot<'_>])]) {
    let mut wrong = Vec::new();
    for (theme, spots) in cases {
        let gave = given(theme);
        let same = gave.as_ref().is_err_and(|problems| {
            problems.len() == spots.len()
                && problems.iter().zip(*spots).all(|(one, spot)| {
                    (one.0, one.1.as_str(), one.2, one.3) == (spot.0, spot.1, spot.2, spot.3)
                        && one.4.contains(spot.4)
                        && one.5.contains(spot.5)
                })
        });
        if !same {
            wrong.push(format!(
                "{theme:?}\n  expected {spots:?}\n  gave     {gave:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The same for themes of the one template `page`, each with one problem in its first line.
pub fn one(cases: &[(&str, ProblemCode, u32, &str, &str)]) {
    for (text, code, column, message, help) in cases {
        refused(&[(
            &[("page", text)],
            &[(*code, "page", 1, *column, message, help)],
        )]);
    }
}

/// Checks that each template gives its page.
pub fn accepted(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(text, page)| {
            let gave = given(&[("page", text)]);
            (gave.as_deref() != Ok(page)).then(|| format!("{text:?}\n  gave {gave:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const WHOLE_NAME: &str = "write the whole name in each branch";
const EVENT: &str = "event attribute";
const SCRIPT: &str = "inside `<script>`";

#[test]
fn a_name_is_read_as_the_browser_gets_it() {
    one(&[
        ("<div on{# #}click=\"{{ x }}\">", Unsafe, 20, EVENT, "data-"),
        (
            "<div on{% set q = 1 %}click=\"{{ x }}\">",
            Unsafe,
            30,
            EVENT,
            "data-",
        ),
        (
            "<div o{# #}n{% set q = 1 %}{# #}click=\"{{ x }}\">",
            Unsafe,
            40,
            EVENT,
            "data-",
        ),
        (
            "<div on{#- -#}  click=\"{{ x }}\">",
            Unsafe,
            24,
            EVENT,
            "data-",
        ),
        ("<scr{# #}ipt>{{ x }}</script>", Unsafe, 14, SCRIPT, "data-"),
        (
            "<div {% if on %}on{% endif %}click=\"{{ x }}\">",
            Branches,
            30,
            "depends on",
            WHOLE_NAME,
        ),
        (
            "<scr{% if on %}ipt{% endif %}>{{ x }}</script>",
            Branches,
            5,
            "different places",
            "close every tag",
        ),
    ]);
    let depends = |column| (Branches, "page", 1, column, "depends on", WHOLE_NAME);
    refused(&[(
        &[("page", "<a hr{% if on %}ef{% endif %}=\"{{ evil }}\">")],
        &[depends(17), depends(30)],
    )]);
    accepted(&[(
        "<a hr{# #}ef=\"{{ evil }}\">",
        "<a href=\"about:invalid#whisper\">",
    )]);
}

#[test]
fn a_block_of_the_layout_is_shown_only_where_it_was_checked() {
    let place = "in another place of the HTML";
    let same = "in the same place as in the layout";
    refused(&[
        (
            &[
                (
                    "page",
                    "{% extends \"base\" %}{% block a %}<script>{% block b %}{{ super() }}{% endblock %}</script>{% endblock %}",
                ),
                (
                    "base",
                    "{% block a %}<div>{% block b %}{{ body }}{% endblock %}</div>{% endblock %}",
                ),
            ],
            &[(Unsafe, "page", 1, 42, place, same)],
        ),
        (
            &[
                (
                    "page",
                    "{% extends \"base\" %}{% block a %}{% block b %}{{ x }}{% endblock %}{% endblock %}",
                ),
                (
                    "base",
                    "{% block a %}{% endblock %}<script>{% block b %}{% endblock %}</script>",
                ),
            ],
            &[(Unsafe, "page", 1, 34, place, same)],
        ),
        (
            &[
                (
                    "page",
                    "{% extends \"base\" %}{% block a %}{% block c %}{{ super() }}{% endblock %}{% endblock %}",
                ),
                ("base", "{% block a %}{% endblock %}"),
            ],
            &[(Unsafe, "page", 1, 47, "no block", "delete it")],
        ),
    ]);
}

#[test]
fn a_comment_keeps_a_script_open() {
    one(&[
        (
            "<script><!--<script></script>{{ x }}</script>--></script>",
            Unsafe,
            30,
            SCRIPT,
            "data-",
        ),
        (
            "<script><!--<SCRIPT x></script>--{{ x }}",
            Unsafe,
            34,
            SCRIPT,
            "data-",
        ),
        (
            "<script><!--<script></script></script >{{ x }}<script>{{ x }}",
            Unsafe,
            55,
            SCRIPT,
            "data-",
        ),
    ]);
    accepted(&[
        (
            "<script><!-- a --></script>{{ x }}",
            "<script><!-- a --></script>alert(1)",
        ),
        (
            "<script><!--</script>{{ x }}",
            "<script><!--</script>alert(1)",
        ),
        (
            "<script><!--<script>--></script>{{ x }}",
            "<script><!--<script>--></script>alert(1)",
        ),
        (
            "<script><!--><script></script>{{ x }}",
            "<script><!--><script></script>alert(1)",
        ),
        (
            "<script><!--<scripts></script>{{ x }}",
            "<script><!--<scripts></script>alert(1)",
        ),
        (
            "<script>{% if on %}i--{% endif %}<!-- {% if on %}a{% endif %}--></script>{{ x }}",
            "<script>i--<!-- a--></script>alert(1)",
        ),
    ]);
}

const WAYS: &str = "in different ways";
const SLASH: &str = "`<title></title>`";

/// Each names the cause, and what to write instead.
#[test]
fn what_browsers_read_in_two_ways_ends_the_places_for_values() {
    let (ways, slash) = (WAYS, SLASH);
    let less = "no `<`";
    one(&[
        (
            "<svg><foreignObject><script/>{{ x }}</script></foreignObject></svg>",
            Unsafe,
            30,
            ways,
            slash,
        ),
        (
            "<svg><p><script/>{{ x }}</script></p></svg>",
            Unsafe,
            18,
            ways,
            slash,
        ),
        (
            "<svg><title><script/>{{ x }}</title></svg>",
            Unsafe,
            22,
            ways,
            less,
        ),
        (
            "<math><mtext><script/>{{ x }}</script></mtext></math>",
            Unsafe,
            23,
            ways,
            slash,
        ),
        (
            "<svg><foreignObject><div></svg></div></foreignObject><title><script>{{ x }}",
            Unsafe,
            69,
            ways,
            less,
        ),
        (
            "<svg><foreignObject><div/></foreignObject></svg><title><script>{{ x }}",
            Unsafe,
            64,
            ways,
            less,
        ),
        (
            "<svg><foreignObject><![CDATA[><a href=\"]]>{{ evil }}\">",
            Unsafe,
            43,
            ways,
            "CDATA",
        ),
        (
            "<svg><script><a title=\"</script>\">{{ x }}",
            Unsafe,
            35,
            ways,
            less,
        ),
        ("<select><title><script>{{ x }}", Unsafe, 24, ways, less),
        ("<select><style><script>{{ x }}", Unsafe, 24, ways, less),
        (
            "<frameset><title><frame src=\"{{ evil }}\"></title>",
            Unsafe,
            30,
            ways,
            less,
        ),
        ("<svg><plaintext>{{ x }}", Unsafe, 17, ways, "plaintext"),
    ]);
}

#[test]
fn the_cause_of_a_doubt_is_named_with_its_line_and_template() {
    let slash = SLASH;
    refused(&[
        (
            &[("page", "a\n<svg>\n<title/>\n</svg>\n{{ x }}")],
            &[(Unsafe, "page", 5, 1, "in line 3 of `page`", slash)],
        ),
        (
            &[
                (
                    "page",
                    "{% extends \"base\" %}{% block a %}{{ x }}{% endblock %}",
                ),
                ("base", "\n<svg><title/></svg>{% block a %}{% endblock %}"),
            ],
            &[(Unsafe, "page", 1, 34, "in line 2 of `base`", slash)],
        ),
        (
            &[(
                "page",
                "{% if on %}<svg><title/></svg>{% endif %}<p>{{ x }}</p>",
            )],
            &[(Unsafe, "page", 1, 45, "in line 1 of `page`", slash)],
        ),
        // Nothing may come after it that the layout checked without it.
        (
            &[("page", "{% block a %}<svg><title/></svg>{% endblock %}")],
            &[(Unsafe, "page", 1, 1, "in line 1 of `page`", slash)],
        ),
        (
            &[(
                "page",
                "{% for x in xs recursive %}<svg><title/></svg>{% endfor %}",
            )],
            &[(Unsafe, "page", 1, 1, "in line 1 of `page`", slash)],
        ),
        (
            &[
                ("page", "{% include \"part\" %}"),
                ("part", "<svg><title/></svg>"),
            ],
            &[(Unsafe, "part", 1, 20, "in line 1 of `part`", slash)],
        ),
        (
            &[
                ("page", "<svg><title/></svg>{% include \"part\" %}"),
                ("part", "a"),
            ],
            &[(Unsafe, "page", 1, 20, "in line 1 of `page`", slash)],
        ),
    ]);
}

#[test]
fn a_value_cannot_end_the_text_of_a_title() {
    let end = "write the end tag in one piece";
    one(&[
        ("<title></titl{{ x }}</title>", Unsafe, 14, "after `<`", end),
        ("<title><{{ x }}</title>", Unsafe, 9, "after `<`", end),
        (
            "<textarea>a</{{ x }}</textarea>",
            Unsafe,
            14,
            "after `<`",
            end,
        ),
    ]);
}

#[test]
fn an_address_gets_no_scheme_from_its_parts() {
    let whole = "give the whole address as one value";
    let scheme = "use `http:`";
    one(&[
        ("<a href=\"{{ x }}:{{ x }}\">", Unsafe, 17, "`:`", whole),
        (
            "<a href=\"{{ x }}&colon;alert(1)\">",
            Unsafe,
            23,
            "character reference",
            whole,
        ),
        ("<a href=\"java{{ x }}:x\">", Unsafe, 21, "`:`", whole),
        (
            "<a href=\"javascript:{{ x }}\">",
            Unsafe,
            21,
            "not permitted",
            scheme,
        ),
        (
            "<a href=\"{% if on %}javascript:{% endif %}{{ x }}\">",
            Unsafe,
            43,
            "not permitted",
            scheme,
        ),
    ]);
    accepted(&[(
        "<a href=\"{{ evil }}{{ evil }}\">",
        "<a href=\"about:invalid#whisperjavascript%3Aalert%281%29\">",
    )]);
}

#[test]
fn a_refresh_gets_no_value() {
    one(&[(
        "<meta http-equiv=\"refresh\" content=\"0;url={{ evil }}\">",
        Unsafe,
        43,
        "refresh",
        "redirect",
    )]);
}

#[test]
fn a_problem_in_a_name_does_not_hide_a_cleaned_value_in_an_attribute() {
    one(&[(
        "<div title {% if on %}{% endif %}= \"> {{ body }}\">",
        Branches,
        34,
        "depends on",
        WHOLE_NAME,
    )]);
}

/// contracts/templates.md, *What stays possible*, and the edge cases of the specification.
#[test]
fn ordinary_templates_stay_as_they_are() {
    accepted(&[
        (
            "<option value=\"a\"{% if on %} selected{% endif %}>",
            "<option value=\"a\" selected>",
        ),
        (
            "<div {% if on %}class=\"wide\"{% endif %} id=\"main\">",
            "<div class=\"wide\" id=\"main\">",
        ),
        (
            "<div {% if on %}hidden{% endif %} id=\"{{ x }}\">",
            "<div hidden id=\"alert(1)\">",
        ),
        (
            "<div {% if on %}hidden{% else %}title=\"a\"{% endif %}>",
            "<div hidden>",
        ),
        (
            "<div {% for one in xs %}data-{# #}x {% endfor %}id=\"{{ x }}\">",
            "<div data-x data-x id=\"alert(1)\">",
        ),
        ("<div{# #} title=\"{{ x }}\">", "<div title=\"alert(1)\">"),
        ("<div title{# #} =\"{{ x }}\">", "<div title =\"alert(1)\">"),
        (
            "<a href=\"{{ url }}#comments\">",
            "<a href=\"/a?b=1&amp;c#comments\">",
        ),
        (
            "<a href=\"{{ url }}&amp;page=2\">",
            "<a href=\"/a?b=1&amp;c&amp;page=2\">",
        ),
        (
            "<a href=\"{{ url }}&page=2\">",
            "<a href=\"/a?b=1&amp;c&page=2\">",
        ),
        (
            "<a href=\"https://{{ x }}/\">",
            "<a href=\"https://alert%281%29/\">",
        ),
        (
            "<a href=\"mailto:{{ x }}\">",
            "<a href=\"mailto:alert%281%29\">",
        ),
        (
            "<a href=\"{{ x }}.html?a=b:c\">",
            "<a href=\"alert(1).html?a=b:c\">",
        ),
        (
            "<svg viewBox=\"0 0 8 8\"><title>{{ x }}</title><path d=\"M0 0h8v8z\"/></svg>{{ body }}",
            "<svg viewBox=\"0 0 8 8\"><title>alert(1)</title><path d=\"M0 0h8v8z\"/></svg><b title=\"q\">c</b>",
        ),
        (
            "<svg><style>a { fill: red }</style><g><desc>{{ x }}</desc></g></svg><title>a < b {{ x }}</title>",
            "<svg><style>a { fill: red }</style><g><desc>alert(1)</desc></g></svg><title>a < b alert(1)</title>",
        ),
        (
            "<svg>{% for one in xs %}<path d=\"{{ one }}\">{% endfor %}</svg><script>1 < 2</script>{{ x }}",
            "<svg><path d=\"a\"><path d=\"b\"></svg><script>1 < 2</script>alert(1)",
        ),
        (
            "<math><mi>{{ x }}</mi><mo>=</mo></math><textarea><p>{{ x }}</textarea>",
            "<math><mi>alert(1)</mi><mo>=</mo></math><textarea><p>alert(1)</textarea>",
        ),
        (
            "<select>{% for one in xs %}<option>{{ one }}{% endfor %}</select><script>1 < 2</script>{{ body }}",
            "<select><option>a<option>b</select><script>1 < 2</script><b title=\"q\">c</b>",
        ),
        // Elements that are not closed in order do not refuse what is the same in both readings.
        (
            "<svg><foreignObject><p>a</foreignObject></svg><p title=\"{{ x }}\">{{ body }}<script>1</script>",
            "<svg><foreignObject><p>a</foreignObject></svg><p title=\"alert(1)\"><b title=\"q\">c</b><script>1</script>",
        ),
        (
            "<meta name=\"description\" content=\"{{ x }}\">",
            "<meta name=\"description\" content=\"alert(1)\">",
        ),
        (
            "<button hx-get=\"{{ url }}\" hx-trigger=\"click\" hx-target=\"#list\">",
            "<button hx-get=\"/a?b=1&amp;c\" hx-trigger=\"click\" hx-target=\"#list\">",
        ),
    ]);
}

/// A partial that is the same in both readings can also be included where browsers may differ.
#[test]
fn a_partial_is_included_where_both_readings_agree() {
    let options = "{% for one in xs %}<option>{{ one }}</option>{% endfor %}{% include \"deep\" %}";
    let page = given(&[
        ("page", "<select>{% include \"part\" %}</select>"),
        ("part", options),
        ("deep", "<option>c</option>"),
    ]);
    assert_eq!(
        page.as_deref(),
        Ok("<select><option>a</option><option>b</option><option>c</option></select>")
    );
    let agree = "in different ways";
    let split = "<title>a < b</title>{{ x }}";
    refused(&[
        (
            &[
                ("page", "<select>{% include \"part\" %}</select>"),
                ("part", split),
            ],
            &[(Unsafe, "page", 1, 9, agree, "move the include")],
        ),
        (
            &[
                ("page", "<select>{% include \"part\" %}</select>"),
                ("part", "{% include \"deep\" %}"),
                ("deep", split),
            ],
            &[(Unsafe, "page", 1, 9, agree, "move the include")],
        ),
        (
            &[
                ("page", "<select>{% include \"part\" %}</select>"),
                ("part", "{% extends \"base\" %}"),
                ("base", "a"),
            ],
            &[(Unsafe, "page", 1, 9, agree, "move the include")],
        ),
        (
            &[
                ("page", "<select>{% include \"part\" %}</select>"),
                ("part", "{% include \"part\" %}"),
            ],
            &[
                (Unsafe, "page", 1, 9, agree, "move the include"),
                (
                    ProblemCode::TemplateCircle,
                    "part",
                    1,
                    1,
                    "circle",
                    "break the circle",
                ),
            ],
        ),
    ]);
}

/// Every part of a template that branches ends a name that it cuts, with a value and without one.
#[test]
fn no_name_goes_on_over_a_branch() {
    for (open, close) in [
        ("{% if on %}", "{% endif %}"),
        ("{% if on %}", "{% else %}{% endif %}"),
        ("{% for one in xs %}", "{% endfor %}"),
        ("{% with q = 1 %}", "{% endwith %}"),
        ("{% block a %}", "{% endblock %}"),
    ] {
        let line = |text: &str| u32::try_from(text.chars().count()).unwrap() + 1;
        let begins = format!("<p a {open}");
        let ends = format!("<p a {open} cl{close}");
        for rest in ["ass>", "ass=\"a\">", "=\"a\">"] {
            let page = format!("{ends}{rest}");
            let spot = (Branches, "page", 1, line(&ends), "depends on", WHOLE_NAME);
            refused(&[(&[("page", &page)], &[spot])]);
        }
        let page = format!("<p a cl{open}ass{close}>");
        let cut = line(&format!("<p a cl{open}"));
        let spot = (Branches, "page", 1, cut, "depends on", WHOLE_NAME);
        refused(&[(&[("page", &page)], &[spot])]);
        // A whole name in it, and a space after it, are as before.
        let whole = given(&[(
            "page",
            &format!("{begins}class=\"b\"{close} id=\"{{{{ x }}}}\">"),
        )]);
        assert!(whole.is_ok(), "{begins}: {whole:?}");
        let alone = given(&[(
            "page",
            &format!("{begins}hidden{close} id=\"{{{{ x }}}}\">"),
        )]);
        // The next round of a loop would go on with the name.
        assert_eq!(alone.is_ok(), !open.contains("for"), "{begins}: {alone:?}");
    }
}

/// `super()` in the same place, over three levels of layouts.
#[test]
fn the_block_of_a_layout_is_shown_at_every_depth_in_its_place() {
    let base = "<main>{% block a %}<i>{% block b %}1{% endblock %}</i>{% endblock %}</main>";
    let middle = "{% extends \"base\" %}{% block b %}{{ super() }}2{% endblock %}";
    let page = "{% extends \"middle\" %}{% block a %}<b>{% block b %}{{ super() }}3{% endblock %}</b>{{ super() }}{% endblock %}";
    let theme = [("page", page), ("middle", middle), ("base", base)];
    assert_eq!(
        given(&theme).as_deref(),
        Ok("<main><b>123</b><i>123</i></main>")
    );
    let page = "{% extends \"middle\" %}{% block a %}<p title=\"{% block b %}{{ super() }}{% endblock %}\">{% endblock %}";
    refused(&[(
        &[("page", page), ("middle", middle), ("base", base)],
        &[(
            Unsafe,
            "page",
            1,
            46,
            "in another place of the HTML",
            "in the same place as in the layout",
        )],
    )]);
}

/// The states of an address, how each is left, and what branches that lead to two of them give.
#[test]
fn an_address_goes_from_state_to_state() {
    let (invalid, part) = ("about:invalid#whisper", "javascript%3Aalert%281%29");
    let shown = |before: &str| given(&[("page", &format!("<a href=\"{before}{{{{ evil }}}}\">"))]);
    let page = |start: &str, value: &str| Ok(format!("<a href=\"{start}{value}\">"));
    // Nothing yet: the whole address is checked.
    for start in ["", " ", "\n", "&#9;", "{# #}"] {
        let written = start.replace("{# #}", "");
        assert_eq!(shown(start), page(&written, invalid), "{start:?}");
    }
    // Letters that become no scheme, a permitted scheme in every notation, and what ends the scheme.
    for start in [
        "java",
        "a&amp;",
        "http:",
        "HTTPS://",
        "tel&#58;",
        "mailto&#x3a;",
        "ht\ntp:",
        "/",
        "?",
        "#",
        "a/b:",
    ] {
        assert_eq!(shown(start), page(start, part), "{start:?}");
    }
    // A scheme that is not permitted, or what may be one.
    for start in [
        "data:",
        "javascript:",
        "JavaScript:",
        "java\nscript:",
        " javascript:",
        "javascript&#58;",
        "javascript&#x3A;",
        "javascript&colon;",
        "java&Tab;script:",
        ":",
        "&#58;",
        "{% if on %}data:{% endif %}",
        "{% if on %}data:{% else %}/{% endif %}",
    ] {
        let gave = shown(start);
        let one = gave.as_ref().is_err_and(|found| {
            found.len() == 1 && found.iter().all(|one| one.4.contains("not permitted"))
        });
        assert!(one, "{start:?}: {gave:?}");
    }
    // Branches that differ in what is open: the value after them is a part.
    for start in [
        "{% if on %}java{% endif %}",
        "{% if on %}java{% else %}vb{% endif %}",
        "{% if on %}/{% else %}{% endif %}",
        "{% if on %}http:{% else %}/{% endif %}",
        "java{% block b %}{% endblock %}",
    ] {
        let gave = shown(start);
        assert!(
            gave.as_ref().is_ok_and(|page| page.contains(part)),
            "{start:?}: {gave:?}"
        );
    }
    // A reference that a value or a branch would end.
    for start in [
        "&",
        "&#",
        "&#5",
        "a&b",
        "javascript&",
        "{{ x }}&",
        "{{ x }}&#x3",
    ] {
        let gave = shown(start);
        assert!(gave.is_err(), "{start:?}: {gave:?}");
    }
    for text in [
        "<a href=\"{{ x }}{% if on %}&#x3a{% endif %}\">",
        "<a href=\"{{ x }}&{% if on %}colon{% endif %};\">",
        // Another template can fill the block with the rest of a scheme.
        "<a href=\"data{% block b %}{% endblock %}:{{ x }}\">",
        "<a href=\"{{ x }}&#58;b\">",
        "<a href=\"{{ x }}&#x3a\">",
        "<a href=\"{{ x }}&#58b\">",
        "<img src=\"{{ x }}\n:b\">",
        "<img srcset=\"a 1x, {{ x }}:b 2x\">",
    ] {
        assert!(given(&[("page", text)]).is_err(), "{text:?}");
    }
}

#[test]
fn each_address_of_a_srcset_is_one_of_its_own() {
    accepted(&[
        (
            "<img srcset=\"{{ url }} 1x, {{ url }} 2x\">",
            "<img srcset=\"/a?b=1&amp;c 1x, /a?b=1&amp;c 2x\">",
        ),
        (
            "<img srcset=\"/a/{{ x }}.png {{ on }}x\">",
            "<img srcset=\"/a/alert(1).png yesx\">",
        ),
    ]);
    one(&[(
        "<img srcset=\"/a 1x, data:{{ x }} 2x\">",
        Unsafe,
        26,
        "not permitted",
        "use `http:`",
    )]);
}

/// `http-equiv` before and after `content`, in every way that it can be `refresh`.
#[test]
fn whatever_can_be_a_refresh_gets_no_value() {
    for equiv in [
        "http-equiv=\"refresh\"",
        "HTTP-EQUIV='ReFresh'",
        "http-equiv=refresh",
        "http-equiv=\"{{ x }}\"",
        "http-equiv=\"&#114;efresh\"",
        "http-equiv=\"{% if on %}refresh{% else %}a{% endif %}\"",
        "{% if on %}http-equiv=\"refresh\"{% endif %}",
    ] {
        let after = format!("<meta a {equiv} content=\"0;url={{{{ evil }}}}\">");
        let before = format!("<meta a content=\"0;url={{{{ evil }}}}\" {equiv}>");
        for page in [after, before] {
            let gave = given(&[("page", &page)]);
            let told = gave.as_ref().is_err_and(|found| {
                found.len() == 1
                    && found.iter().all(|one| {
                        one.0 == Unsafe && one.4.contains("refresh") && one.5.contains("redirect")
                    })
            });
            assert!(told, "{page}: {gave:?}");
        }
    }
    accepted(&[
        (
            "<meta http-equiv=\"content-language\" content=\"{{ on }}\"><meta content=\"{{ on }}\" name=\"a\">",
            "<meta http-equiv=\"content-language\" content=\"yes\"><meta content=\"yes\" name=\"a\">",
        ),
        (
            "<meta http-equiv=\"refresh\" content=\"30\"><meta content=\"{{ on }}\" name=\"a\">",
            "<meta http-equiv=\"refresh\" content=\"30\"><meta content=\"yes\" name=\"a\">",
        ),
    ]);
}

const GUIDE: &str = include_str!("../../../../docs/guide/templates.md");

/// The cells of the first table after `heading` in docs/guide/templates.md, without its head.
fn rows(heading: &str) -> Vec<Vec<&'static str>> {
    let (_, after) = GUIDE.split_once(heading).unwrap();
    let table = { after.lines() }.skip_while(|line| !line.starts_with("| "));
    let table = table.take_while(|line| line.starts_with("| ")).skip(2);
    table
        .map(|line| line.trim_matches('|').split(" | ").map(str::trim).collect())
        .collect()
}

/// The parts of `cell` that are code.
fn code(cell: &'static str) -> impl Iterator<Item = &'static str> {
    cell.split('`').skip(1).step_by(2)
}

/// What the guide says is refused is, and what it says to write instead is accepted.
#[test]
fn the_examples_of_the_guide_are_true() {
    let examples = rows("Some refusals, and what to write instead");
    assert_eq!(examples.len(), 7);
    for row in examples {
        let [refused, instead] = [row[0], row[1]].map(|cell| code(cell).next().unwrap());
        assert!(given(&[("page", refused)]).is_err(), "{refused}");
        let page = given(&[("page", instead)]);
        assert!(page.is_ok(), "{instead}: {page:?}");
    }
    let after = GUIDE
        .split_once("Without a value, all of them can be in a template, as in `")
        .unwrap()
        .1;
    let button = after.split('`').next().unwrap();
    assert!(given(&[("page", button)]).is_ok(), "{button}");
}

/// The attributes of HTMX that the guide lists show values as it says.
#[test]
fn the_attributes_of_htmx_are_as_the_guide_says() {
    let table = rows("### HTMX");
    let page = |name: &str| given(&[("page", &format!("<b {name}=\"{{{{ evil }}}}\">"))]);
    let told = |row: usize| code(table[row][0]).collect::<Vec<_>>();
    assert_eq!(told(0).len(), 9);
    for name in told(0) {
        let shown = format!("<b {name}=\"about:invalid#whisper\">");
        assert_eq!(page(name), Ok(shown));
    }
    assert_eq!(told(1).len(), 9);
    for name in told(1) {
        assert!(page(name).is_err(), "{name}");
    }
    for name in told(2) {
        assert_eq!(
            page(name),
            Ok(format!("<b {name}=\"javascript:alert(1)\">"))
        );
    }
}
