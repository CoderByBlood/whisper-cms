//! The conformance suite of the `TemplateEngine` port (specs/023-template-engine/contracts).

use std::path::{Path, PathBuf};

use application::configuration::ProblemCode;
use application::templates::{RenderSettings, TemplateEngine, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::html::RenderedContent;
use domain::template::{
    CleanedHtml, Decimal, PARENT, RenderFailure, RenderReason, TemplateLanguage, TemplateLimits,
    TemplateName, Value,
};
use domain::theme::AssetAddresses;

use super::verdict;

/// The output of `name` in `templates` with an empty context, after `before`.
fn rendered<E: TemplateEngine>(
    engine: &E,
    templates: &E::Templates,
    name: &TemplateName,
    before: &str,
) -> Result<String, RenderFailure> {
    let mut out = before.to_owned();
    engine
        .render(
            templates,
            name,
            &Value::fields([]),
            &RenderSettings::new(&TimeZoneName::utc()),
            &mut out,
        )
        .map(|()| out)
}

/// Checks through the port the rules of a template engine, in order:
///
/// 1. A theme without templates compiles, and has no names.
/// 2. The names of compiled templates are given in order.
/// 3. A template without tags renders as itself, after what `out` held.
/// 4. A name that the theme does not have fails with `no-template`, at no place.
/// 5. A template that is not UTF-8 is refused with `template-encoding` in its file.
/// 6. Compiling and rendering twice gives the same.
/// 7. `asset("…")` gives the address of an asset, and one that the theme does not have is refused with
///    `template-asset-missing` at its name (specs/025-theme-runtime research R13).
/// 8. A theme has the templates that were compiled, and no others.
/// 9. Templates that name no others have no parts.
/// 10. A parent's own template that no other names has no problem, and no name
///     (specs/033-child-themes research R4).
/// 11. The fields of a value that templates read are told with their places, in order, and not those of
///     others (specs/034-navigation-menus research R7).
///
/// # Errors
///
/// The rules that do not hold.
pub fn check<E: TemplateEngine>(engine: &E) -> Result<(), String> {
    let name = |text| TemplateName::new(text).ok();
    name("post")
        .zip(name("pages/about"))
        .zip(name("gone"))
        .map_or(Err(String::new()), |((post, about), missing)| {
            rules(engine, &post, &about, &missing)
        })
}

/// The rules, with the names of two templates of a theme, and of one it does not have.
fn rules<E: TemplateEngine>(
    engine: &E,
    post: &TemplateName,
    about: &TemplateName,
    missing: &TemplateName,
) -> Result<(), String> {
    let file = Path::new("templates/post.html");
    let other = Path::new("templates/pages/about.html");
    let sources = [
        TemplateSource {
            name: post,
            file,
            text: b"<p>Plain & simple</p>\n",
            original: false,
        },
        TemplateSource {
            name: about,
            file: other,
            text: b"About",
            original: false,
        },
    ];
    let empty = engine.compile(TemplateLanguage::Jinja, &[], &[]);
    let compiled = engine.compile(TemplateLanguage::Jinja, &sources, &[]);
    let again = engine.compile(TemplateLanguage::Jinja, &sources, &[]);
    let names: Vec<&TemplateName> = compiled
        .as_ref()
        .ok()
        .map_or_default(|templates| engine.names(templates).collect());
    let output = |templates: &Result<E::Templates, _>, name| {
        templates
            .as_ref()
            .ok()
            .map(|templates| rendered(engine, templates, name, "<!-- -->"))
    };
    verdict(
        "TemplateEngine",
        [
            (
                empty
                    .as_ref()
                    .is_ok_and(|templates| engine.names(templates).next().is_none()),
                "1: a theme without templates compiles, and has no names",
            ),
            (
                names == [about, post],
                "2: the names of compiled templates are given in order",
            ),
            (
                output(&compiled, post) == Some(Ok("<!-- --><p>Plain & simple</p>\n".to_owned())),
                "3: a template without tags renders as itself, after what `out` held",
            ),
            (
                output(&compiled, missing)
                    == Some(Err(RenderFailure {
                        reason: RenderReason::NoTemplate,
                        template: missing.clone(),
                        original: false,
                        line: 0,
                        column: 0,
                    })),
                "4: a name that the theme does not have fails with `no-template`, at no place",
            ),
            (
                encoding(engine, post, file),
                "5: a template that is not UTF-8 is refused with `template-encoding` in its file",
            ),
            (
                output(&compiled, about) == output(&again, about)
                    && output(&compiled, post) == output(&again, post),
                "6: compiling and rendering twice gives the same",
            ),
            (
                asset(engine, post, file),
                "7: `asset` gives the address of an asset, and refuses one that is not there",
            ),
            (
                empty.is_ok_and(|templates| !engine.has(&templates, post))
                    && compiled.as_ref().is_ok_and(|templates| {
                        [about, post].iter().all(|name| engine.has(templates, name))
                    }),
                "8: a theme has the templates that were compiled, and no others",
            ),
            (
                compiled.is_ok_and(|templates| engine.parts(&templates).next().is_none()),
                "9: templates that name no others have no parts",
            ),
            (
                original(engine, post, file),
                "10: a parent's own template that no other names has no problem, and no name",
            ),
            (
                reads(engine, &[(post, file), (about, other)]),
                "11: the fields of a value that templates read are told with their places",
            ),
        ],
    )
}

/// Whether the template `name` in `file` is refused when it is not UTF-8.
fn encoding<E: TemplateEngine>(engine: &E, name: &TemplateName, file: &Path) -> bool {
    let broken = [TemplateSource {
        name,
        file,
        text: b"caf\xe9",
        original: false,
    }];
    let compiled = engine.compile(TemplateLanguage::Jinja, &broken, &[]);
    let found = compiled.err().unwrap_or_default();
    let found = found
        .iter()
        .map(|problem| (problem.code, problem.file.as_path()));
    found.eq([(ProblemCode::TemplateEncoding, file)])
}

/// Whether the template `name` in `file` is compiled beside an original of the same name, with a mistake,
/// that nothing names, and is found alone.
fn original<E: TemplateEngine>(engine: &E, name: &TemplateName, file: &Path) -> bool {
    let source = |text, original| TemplateSource {
        name,
        file,
        text,
        original,
    };
    let sources = [source(b"own", false), source(b"caf\xe9", true)];
    let compiled = engine.compile(TemplateLanguage::Jinja, &sources, &[]);
    compiled.is_ok_and(|templates| {
        rendered(engine, &templates, name, "") == Ok("own".to_owned())
            && engine.names(&templates).eq([name])
            && engine.parts(&templates).next().is_none()
    })
}

/// Whether the fields of `menus` that the two templates `names`, the later one first, read are told.
fn reads<E: TemplateEngine>(engine: &E, names: &[(&TemplateName, &Path); 2]) -> bool {
    let texts: [&[u8]; 2] = [
        b"<p>\n\xc3\xa9 {{ menus.side.entries }}{{ site.menus.no }}{{ menus.a_b }}",
        b"{{ menu.no }}{{ menus.side }}",
    ];
    let sources = names
        .iter()
        .zip(texts)
        .map(|((name, file), text)| TemplateSource {
            name,
            file,
            text,
            original: false,
        });
    let sources: Vec<_> = sources.collect();
    let compiled = engine.compile(TemplateLanguage::Jinja, &sources, &[]);
    let read = compiled.map(|templates| {
        let never = engine.never_named(&templates, &["menus", "gallery", "side"]);
        (engine.fields_read(&templates, "menus"), never)
    });
    let (read, never) = read.unwrap_or_default();
    if never != ["gallery"] {
        return false;
    }
    let told = read.iter().map(|one| {
        let place = (one.line, one.column);
        (&one.template, one.original, one.field.as_str(), place)
    });
    let [(first, _), (second, _)] = names;
    told.eq([
        (*second, false, "side", (1, 17)),
        (*first, false, "side", (2, 6)),
        (*first, false, "a_b", (2, 49)),
    ])
}

/// Whether the template `name` in `file` can show the address of an asset that its theme has, and is
/// refused for one that it does not have.
fn asset<E: TemplateEngine>(engine: &E, name: &TemplateName, file: &Path) -> bool {
    let sources = [TemplateSource {
        name,
        file,
        text: b"<p>\n<img src=\"{{ asset(\"img/a.png\") }}\">",
        original: false,
    }];
    let address = "/blog/assets/img/a.png?v=0123456789abcdef";
    let assets = AssetAddresses::new([("img/a.png".to_owned(), address.to_owned())]);
    let compile = |assets: &[&str]| engine.compile(TemplateLanguage::Jinja, &sources, assets);
    let mut out = String::new();
    let shown = compile(&["img/a.png", "site.css"]).is_ok_and(|templates| {
        let settings = RenderSettings {
            time_zone: &TimeZoneName::utc(),
            assets: &assets,
        };
        let context = Value::fields([]);
        let rendered = engine.render(&templates, name, &context, &settings, &mut out);
        rendered.is_ok()
    });
    let refused = compile(&["a.png"]).err().unwrap_or_default();
    let spots: Vec<_> = refused
        .iter()
        .map(|problem| (problem.code, problem.line, problem.column))
        .collect();
    shown
        && out == format!("<p>\n<img src=\"{address}\">")
        && spots == [(ProblemCode::TemplateAssetMissing, 2, 20)]
}

/// The template that `written` names, whether it is an original, which is written with [`PARENT`], and its
/// file.
fn named(written: &str) -> Option<(TemplateName, bool, PathBuf)> {
    let own = written.strip_prefix(PARENT);
    let name = TemplateName::new(own.unwrap_or(written)).ok();
    let folder = Path::new(if own.is_some() { "parent" } else { "" });
    name.map(|name| {
        let file = folder.join(name.file());
        (name, own.is_some(), file)
    })
}

/// Who renders the page of a case: the template's name and text.
type Theme = &'static [(&'static str, &'static str)];

/// How a case ends: its output, or why and where it failed.
type Ending = Result<&'static str, (RenderReason, &'static str, u32, u32)>;

/// The rules of the `jinja` language: the rule, the theme whose first template is rendered with
/// [`context`], and what that gives (specs/023-template-engine/contracts/template-languages.md).
const JINJA: &[(&str, Theme, Ending)] = &[
    (
        "a value is shown escaped",
        &[("page", "<p>{{ title }}</p>")],
        Ok("<p>Tom &amp; &quot;Jerry&quot; &lt;b&gt;</p>"),
    ),
    (
        "fields and items are looked up",
        &[(
            "page",
            "{{ post.name }} {{ post[\"name\"] }} {{ tags[0] }}{{ tags[-1] }}",
        )],
        Ok("Hi Hi ac"),
    ),
    (
        "conditions choose a branch",
        &[(
            "page",
            "{% if n > 2 and yes %}big{% elif n %}small{% else %}none{% endif %}",
        )],
        Ok("big"),
    ),
    (
        "a loop offers `loop`, and its filter",
        &[(
            "page",
            "{% for t in tags if t != \"x\" %}{{ loop.index }}{{ t }}{{ loop.cycle(\"-\", \"+\") }}\
             {% if loop.last %}{{ loop.length }}{% endif %}{% endfor %}",
        )],
        Ok("1a-2b+3c-3"),
    ),
    (
        "a loop without items shows its `else`",
        &[(
            "page",
            "{% for t in tags if t == \"x\" %}{{ t }}{% else %}none{% endfor %}",
        )],
        Ok("none"),
    ),
    (
        "`items` gives the fields in order",
        &[(
            "page",
            "{% for key, value in meta|items %}{{ key }}={{ value }};{% endfor %}",
        )],
        Ok("a=1;b=x;"),
    ),
    (
        "`include` shows a partial with the same context",
        &[
            ("page", "<p>{% include \"part\" %}</p>"),
            ("part", "{{ post.name }}"),
        ],
        Ok("<p>Hi</p>"),
    ),
    (
        "`with` and `set` name values",
        &[(
            "page",
            "{% with x = post.name %}{{ x }}{% endwith %}{% set y = n %}{{ y }}",
        )],
        Ok("Hi3"),
    ),
    (
        "a template builds on a layout, with `super()`",
        &[
            (
                "page",
                "{% extends \"base\" %}\n{% block title %}{{ post.name }} – {{ super() }}{% endblock %}\
                 {% block main %}<p>{{ title }}</p>{% endblock %}",
            ),
            (
                "base",
                "<title>{% block title %}Site{% endblock %}</title><main>{% block main %}{% endblock %}</main>",
            ),
        ],
        Ok("<title>Hi – Site</title><main><p>Tom &amp; &quot;Jerry&quot; &lt;b&gt;</p></main>"),
    ),
    (
        "`raw` shows its text as written",
        &[("page", "{% raw %}{{ title }}{% endraw %}")],
        Ok("{{ title }}"),
    ),
    (
        "`-` trims whitespace",
        &[("page", "<p>\n  {{- post.name -}}\n</p>")],
        Ok("<p>Hi</p>"),
    ),
    (
        "`default`, `length`, `lower`, `upper`, and `trim`",
        &[(
            "page",
            "{{ gone|default(\"none\") }} {{ nothing|default(\"e\") }} {{ tags|length }} {{ title|length }} \
             {{ post.name|lower }}{{ post.name|upper }}[{{ \"  x \"|trim }}]",
        )],
        Ok("none e 3 17 hiHI[x]"),
    ),
    (
        "`truncate`, `join`, `first`, `last`, `urlencode`, `escape`, and `e`",
        &[(
            "page",
            "{{ \"abcdef\"|truncate(4) }} {{ tags|join(\", \") }} {{ tags|first }}{{ tags|last }} \
             {{ part|urlencode }} {{ post.name|escape|e }}",
        )],
        Ok("abc… a, b, c ac a%2Fb%20c%3Ad Hi"),
    ),
    (
        "`css` gives a colour or a number, and nothing for a missing value",
        &[(
            "page",
            "<style>a{b:{{ accent|css }} {{ n|css }} {{ d|css }}{{ none_such|css }}}</style>\
             <p style=\"c:{{ accent|css }}\" STYLE='{{ n|css }}'>{{ accent|css }}",
        )],
        Ok("<style>a{b:#0a84ff 3 2.5}</style><p style=\"c:#0a84ff\" STYLE='3'>#0a84ff"),
    ),
    (
        "`picture` gives the `<img>` of a medium, its text without an address, and nothing for a missing value",
        &[(
            "page",
            "{{ medium|picture }}{{ medium|picture(sizes=\"50vw\", class=\"a\", loading=\"lazy\") }}\
             {{ medium_gone|picture }}{{ none_such|picture }}<p title=\"{{ medium_gone|picture }}\">",
        )],
        Ok(
            "<img src=\"/a.jpg\" alt=\"A &lt;b&gt;\" srcset=\"/s.jpg 320w, /a.jpg 800w\" width=\"800\" height=\"600\">\
             <img src=\"/a.jpg\" alt=\"A &lt;b&gt;\" srcset=\"/s.jpg 320w, /a.jpg 800w\" width=\"800\" height=\"600\" \
             sizes=\"50vw\" class=\"a\" loading=\"lazy\">A &lt;b&gt;<p title=\"A &lt;b&gt;\">",
        ),
    ),
    (
        "`file_size` gives a number of bytes in few digits, and nothing for a missing value",
        &[(
            "page",
            "{{ n|file_size }} {{ 12345|file_size }}{{ none_such|file_size }}",
        )],
        Ok("3 B 12 KB"),
    ),
    (
        "`date` and `number`",
        &[(
            "page",
            "{{ post.date|date(\"%Y-%m-%d %H:%M\") }} {{ d|number(2) }} {{ n|number(1) }} {{ n|number }}",
        )],
        Ok("2026-03-01 23:30 2.50 3.0 3"),
    ),
    (
        "the tests",
        &[(
            "page",
            "{% if gone is undefined and n is defined and n is odd and 2 is even and nothing is empty \
             and none is none and \"a\" in tags and \"om\" in title and gone is not defined %}ok{% endif %}",
        )],
        Ok("ok"),
    ),
    (
        "a missing value, and its fields, show nothing",
        &[(
            "page",
            "[{{ gone }}][{{ gone.field.deeper }}][{{ post.gone }}]",
        )],
        Ok("[][][]"),
    ),
    (
        "a recursive loop shows itself again for the values that it is called with",
        &[(
            "page",
            "<ul>{% for x in tree recursive %}<li title=\"{{ x.name }}\">{{ x.name }}{% if x.below %}\
             <ul>{{ loop(x.below) }}</ul>{% endif %}</li>{% endfor %}</ul>",
        )],
        Ok(
            "<ul><li title=\"&lt;a&gt;\">&lt;a&gt;<ul><li title=\"b\">b<ul><li title=\"c\">c</li></ul></li>\
             <li title=\"d\">d</li></ul></li><li title=\"e\">e</li></ul>",
        ),
    ),
    (
        "a recursive loop with `with` around the call, and a condition and an `else` for the first values only",
        &[(
            "page",
            "{% for x in tree if x.name != \"d\" recursive %}{{ loop.index }}{{ x.name }}(\
             {% with ys = x.below %}{{ loop(ys) }}{% endwith %}){% else %}-{% endfor %}",
        )],
        Ok("1&lt;a&gt;(1b(1c())2d())2e()"),
    ),
    (
        "a recursive loop without an end fails with `wrong-kind`",
        &[(
            "page",
            "{% for x in tags recursive %}{{ loop(tags) }}{% endfor %}",
        )],
        Err((RenderReason::WrongKind, "page", 1, 13)),
    ),
    (
        "a loop over a number fails with `wrong-kind` where it is",
        &[("page", "<p>\n  {% for x in n %}{{ x }}{% endfor %}</p>")],
        Err((RenderReason::WrongKind, "page", 2, 15)),
    ),
    (
        "a failure in a partial is reported in the partial",
        &[
            ("page", "<p>{% include \"part\" %}</p>"),
            ("part", "\n{{ title|date(\"%Y\") }}"),
        ],
        Err((RenderReason::WrongKind, "part", 2, 10)),
    ),
    (
        "values in RCDATA and in quoted attributes are escaped",
        &[(
            "page",
            "<textarea>{{ title }}</textarea><p title=\"{{ title }}\" class='{{ title }}'></p>",
        )],
        Ok("<textarea>Tom &amp; &quot;Jerry&quot; &lt;b&gt;</textarea>\
            <p title=\"Tom &amp; &quot;Jerry&quot; &lt;b&gt;\" class='Tom &amp; &quot;Jerry&quot; &lt;b&gt;'></p>"),
    ),
    (
        "an address must have an allowed scheme",
        &[(
            "page",
            "<a href=\"{{ evil }}\"></a><a href=\"{{ link }}\"></a><svg><a xlink:href=\"{{ evil }}\"></a></svg>",
        )],
        Ok(
            "<a href=\"about:invalid#whisper\"></a><a href=\"https://e.com/a b?c=1&amp;d\"></a>\
            <svg><a xlink:href=\"about:invalid#whisper\"></a></svg>",
        ),
    ),
    (
        "a value later in an address is percent-encoded",
        &[("page", "<a href=\"/tags/{{ part }}\"></a>")],
        Ok("<a href=\"/tags/a/b%20c%3Ad\"></a>"),
    ),
    (
        "each address of `srcset` must have an allowed scheme",
        &[(
            "page",
            "<img srcset=\"{{ sources }}\"><img srcset=\"{{ evil_sources }}\">",
        )],
        Ok("<img srcset=\"a.png 1x, /b.png 640w\"><img srcset=\"about:invalid#whisper\">"),
    ),
    (
        "cleaned HTML is shown unchanged in text, and escaped elsewhere",
        &[(
            "page",
            "{{ post.body }}<p title=\"{{ post.body }}\"></p><svg><text>{{ post.body }}</text></svg>",
        )],
        Ok(
            "<p>x</p><p title=\"&lt;p&gt;x&lt;/p&gt;\"></p><svg><text>&lt;p&gt;x&lt;/p&gt;</text></svg>",
        ),
    ),
    (
        "values in XML are escaped in text and in both sorts of quotes, addresses and styles too",
        &[(
            "feed.xml",
            "<?xml version=\"1.0\"?><a href=\"{{ evil }}\" style='{{ title }}'>{{ title }}</a>",
        )],
        Ok("<?xml version=\"1.0\"?><a href=\"javascript:alert(1)\" \
            style='Tom &amp; &quot;Jerry&quot; &lt;b&gt;'>Tom &amp; &quot;Jerry&quot; &lt;b&gt;</a>"),
    ),
    (
        "cleaned HTML is text in XML",
        &[(
            "feed.xml",
            "<content type=\"html\">{{ post.body }}</content>",
        )],
        Ok("<content type=\"html\">&lt;p&gt;x&lt;/p&gt;</content>"),
    ),
    (
        "characters that XML cannot hold are left out, and a carriage return is a reference",
        &[("feed.xml", "<a>{{ controls }}</a>")],
        Ok("<a>a\t\n&#13;b</a>"),
    ),
    (
        "elements of XML have no meaning of HTML",
        &[(
            "feed.xml",
            "<title>{{ title }}</title><script>{{ n }}</script><link>{{ link }}</link>{{ n }}",
        )],
        Ok(
            "<title>Tom &amp; &quot;Jerry&quot; &lt;b&gt;</title><script>3</script>\
            <link>https://e.com/a b?c=1&amp;d</link>3",
        ),
    ),
    (
        "comments, CDATA, and declarations of XML end where XML says",
        &[(
            "feed.xml",
            "<!DOCTYPE a><!-- > -- ' --><![CDATA[ ]] > <b x=\" ]]]><a b='>'>{{ n }}</a>",
        )],
        Ok("<!DOCTYPE a><!-- > -- ' --><![CDATA[ ]] > <b x=\" ]]]><a b='>'>3</a>"),
    ),
    (
        "XML templates include and extend XML ones",
        &[
            (
                "feed.xml",
                "{% extends \"base.xml\" %}{% block a %}{% include \"part.xml\" %}{% endblock %}",
            ),
            ("base.xml", "<r>{% block a %}{% endblock %}</r>"),
            ("part.xml", "<i>{{ title }}</i>"),
        ],
        Ok("<r><i>Tom &amp; &quot;Jerry&quot; &lt;b&gt;</i></r>"),
    ),
    (
        "dates for feeds are in UTC, and a missing one is nothing",
        &[(
            "feed.xml",
            "{{ post.date|rss_date }}|{{ post.date|atom_date }}|{{ none|rss_date }}{{ none|atom_date }}",
        )],
        Ok("Sun, 01 Mar 2026 23:30:00 +0000|2026-03-01T23:30:00Z|"),
    ),
];

/// Values below values: `<a>` with `b`, which has `c`, and `d`; then `e`.
fn tree() -> Value {
    let node = |name: &str, below: Vec<Value>| {
        Value::fields([("name", Value::text(name)), ("below", Value::list(below))])
    };
    let inner = node("b", vec![node("c", Vec::new())]);
    let first = node("<a>", vec![inner, node("d", Vec::new())]);
    Value::list([first, node("e", Vec::new())])
}

/// A picture with everything that a medium can have.
fn medium() -> Value {
    let small = [
        ("address", Value::text("/s.jpg")),
        ("width", Value::Integer(320)),
    ];
    Value::fields([
        ("name", Value::text("a.jpg")),
        ("address", Value::text("/a.jpg")),
        ("alt", Value::text("A <b>")),
        ("width", Value::Integer(800)),
        ("height", Value::Integer(600)),
        ("variants", Value::list([Value::fields(small)])),
    ])
}

/// The context of every case of [`JINJA`].
fn context() -> Value {
    let text = Value::text;
    let html = CleanedHtml::from(RenderedContent {
        html: "<p>x</p>".to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    });
    Value::fields([
        ("title", text("Tom & \"Jerry\" <b>")),
        ("n", Value::Integer(3)),
        (
            "d",
            Decimal::new(2.5).map_or(Value::Integer(0), Value::Decimal),
        ),
        ("yes", Value::Bool(true)),
        ("nothing", text("")),
        ("tags", Value::list([text("a"), text("b"), text("c")])),
        ("tree", tree()),
        (
            "meta",
            Value::fields([("b", text("x")), ("a", Value::Integer(1))]),
        ),
        (
            "post",
            Value::fields([
                ("name", text("Hi")),
                ("body", Value::Html(html)),
                ("date", text("2026-03-01T23:30:00Z")),
            ]),
        ),
        ("medium", medium()),
        (
            "medium_gone",
            Value::fields([("name", text("a.jpg")), ("alt", text("A <b>"))]),
        ),
        ("evil", text("javascript:alert(1)")),
        ("accent", text("#0A84ff")),
        ("link", text("https://e.com/a b?c=1&d")),
        ("part", text("a/b c:d")),
        (
            "controls",
            text("a\0\u{8}\t\n\u{b}\r\u{1f}\u{fffe}\u{ffff}b"),
        ),
        ("sources", text("a.png 1x, /b.png 640w")),
        ("evil_sources", text("a.png 1x, javascript:x 2x")),
    ])
}

/// Renders the first template of `theme` with [`context`] in `zone`.
fn case<E: TemplateEngine>(
    engine: &E,
    theme: Theme,
    zone: &TimeZoneName,
) -> Result<String, String> {
    let names = theme
        .iter()
        .filter_map(|(name, text)| named(name).zip(Some(*text)));
    let names: Vec<_> = names.collect();
    let sources: Vec<TemplateSource<'_>> = names
        .iter()
        .map(|((name, original, file), text)| TemplateSource {
            name,
            file,
            text: text.as_bytes(),
            original: *original,
        })
        .collect();
    let compiled = engine
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .map_err(|problems| format!("{problems:?}"))?;
    let mut out = String::new();
    names
        .first()
        .ok_or_else(String::new)
        .and_then(|((name, _, _), _)| {
            engine
                .render(
                    &compiled,
                    name,
                    &context(),
                    &RenderSettings::new(zone),
                    &mut out,
                )
                .map_err(|failure| failure.to_string())
        })
        .map(|()| out)
}

/// What a case should give, as [`case`] gives it.
fn expected(ending: &Ending) -> Result<String, String> {
    match ending {
        Ok(output) => Ok((*output).to_owned()),
        Err((reason, template, line, column)) => Err(named(template).map_or(
            String::new(),
            |(template, original, _)| {
                RenderFailure {
                    reason: *reason,
                    template,
                    original,
                    line: *line,
                    column: *column,
                }
                .to_string()
            },
        )),
    }
}

/// Checks through the port the rules of the `jinja` language, from
/// `contracts/template-languages.md`: each case of [`JINJA`], dates in another time zone, and the
/// same bytes for the same theme and context.
///
/// # Errors
///
/// The rules that do not hold, with what they gave.
pub fn check_jinja<E: TemplateEngine>(engine: &E) -> Result<(), String> {
    let utc = TimeZoneName::utc();
    let tokyo = TimeZoneName::parse("Asia/Tokyo").unwrap_or(TimeZoneName::utc());
    let date: Theme = &[("page", "{{ post.date|date(\"%Y-%m-%d %H:%M %Z\") }}")];
    let mut checks: Vec<(bool, String)> = JINJA
        .iter()
        .map(|(rule, theme, ending)| {
            let gave = case(engine, theme, &utc);
            (gave == expected(ending), format!("{rule}: gave {gave:?}"))
        })
        .collect();
    let zoned = case(engine, date, &tokyo);
    checks.push((
        zoned == Ok("2026-03-02 08:30 JST".to_owned()),
        format!("dates are shown in the given time zone: gave {zoned:?}"),
    ));
    let first: Vec<_> = JINJA
        .iter()
        .map(|(_, theme, _)| case(engine, theme, &utc))
        .collect();
    let second: Vec<_> = JINJA
        .iter()
        .map(|(_, theme, _)| case(engine, theme, &utc))
        .collect();
    checks.push((
        first == second,
        "the same theme and context give the same bytes".to_owned(),
    ));
    verdict(
        "jinja",
        checks.iter().map(|(held, rule)| (*held, rule.as_str())),
    )
}

/// A problem: its code, and its template, line, and column.
type Spot = (ProblemCode, &'static str, u32, u32);

/// Themes with mistakes, and every problem that each has, in order
/// (specs/023-template-engine research R10).
const PROBLEMS: &[(&str, Theme, &[Spot])] = &[
    (
        "a tag that is not closed",
        &[("page", "<p>\n{% if x %}")],
        &[(ProblemCode::TemplateSyntax, "page", 2, 1)],
    ),
    (
        "tags left open inside a tag that is closed: one problem each, and the outer tag is closed",
        &[(
            "page",
            "{% for x in xs %}\n{% if x %}{% with y = x %}{% endfor %}\n{% for z in xs %}{% endfor %}",
        )],
        &[
            (ProblemCode::TemplateSyntax, "page", 2, 1),
            (ProblemCode::TemplateSyntax, "page", 2, 11),
        ],
    ),
    (
        "an output that is not closed",
        &[("page", "a\n {{ x[ }}")],
        &[(ProblemCode::TemplateSyntax, "page", 2, 2)],
    ),
    (
        "values without an operator between them, or an operator without its value",
        &[(
            "page",
            "{{ x y }}{{ x. }}\n{% if x == %}{% endif %}{{ not }}",
        )],
        &[
            (ProblemCode::TemplateSyntax, "page", 1, 6),
            (ProblemCode::TemplateSyntax, "page", 1, 14),
            (ProblemCode::TemplateSyntax, "page", 2, 9),
            (ProblemCode::TemplateSyntax, "page", 2, 28),
        ],
    ),
    (
        "a tag that closes nothing, and one that is not offered",
        &[("page", "{% endif %}{% else %}{% nope %}")],
        &[
            (ProblemCode::TemplateSyntax, "page", 1, 1),
            (ProblemCode::TemplateSyntax, "page", 1, 12),
            (ProblemCode::TemplateUnknownTag, "page", 1, 22),
        ],
    ),
    (
        "the tags that are refused",
        &[(
            "page",
            "{% macro m() %}{% endmacro %}{% call m() %}{% endcall %}{% import \"a\" as b %}\
             {% from \"a\" import b %}{% do x %}{% filter upper %}x{% endfilter %}\
             {% autoescape false %}{% endautoescape %}{% for x in y %}{% break %}{% continue %}\
             {% endfor %}{% set x %}y{% endset %}",
        )],
        &[
            (ProblemCode::TemplateUnknownTag, "page", 1, 1),
            (ProblemCode::TemplateUnknownTag, "page", 1, 30),
            (ProblemCode::TemplateUnknownTag, "page", 1, 57),
            (ProblemCode::TemplateUnknownTag, "page", 1, 78),
            (ProblemCode::TemplateUnknownTag, "page", 1, 101),
            (ProblemCode::TemplateUnknownTag, "page", 1, 111),
            (ProblemCode::TemplateUnknownTag, "page", 1, 145),
            (ProblemCode::TemplateUnknownTag, "page", 1, 202),
            (ProblemCode::TemplateUnknownTag, "page", 1, 213),
            (ProblemCode::TemplateUnknownTag, "page", 1, 239),
        ],
    ),
    (
        "templates named other than by one string",
        &[(
            "page",
            "{% include x %}{% include \"a\" ignore missing %}{% extends y %}",
        )],
        &[
            (ProblemCode::TemplateUnknownTag, "page", 1, 1),
            (ProblemCode::TemplateUnknownTag, "page", 1, 16),
            (ProblemCode::TemplateUnknownTag, "page", 1, 48),
        ],
    ),
    (
        "the expressions that are refused",
        &[(
            "page",
            "{{ x|safe }}{{ __x }}{{ x.__class__ }}{{ x|nope }}{% if x is nope %}{% endif %}\
             {{ x.upper() }}{{ lipsum() }}{{ x + 1 }}{{ x * 2 }}{{ x[1:2] }}{{ x|truncate(n=1) }}\
             {{ a if b else c }}{{ a, b }}{% for x in y %}{{ loop(x) }}{% endfor %}{{ }}{{ super() }}",
        )],
        &[
            (ProblemCode::TemplateUnsafeOutput, "page", 1, 6),
            (ProblemCode::TemplateUnknownTag, "page", 1, 16),
            (ProblemCode::TemplateUnknownTag, "page", 1, 27),
            (ProblemCode::TemplateUnknownTag, "page", 1, 44),
            (ProblemCode::TemplateUnknownTag, "page", 1, 62),
            (ProblemCode::TemplateUnknownTag, "page", 1, 90),
            (ProblemCode::TemplateUnknownTag, "page", 1, 104),
            (ProblemCode::TemplateUnknownTag, "page", 1, 114),
            (ProblemCode::TemplateUnknownTag, "page", 1, 125),
            (ProblemCode::TemplateUnknownTag, "page", 1, 137),
            (ProblemCode::TemplateUnknownTag, "page", 1, 158),
            (ProblemCode::TemplateUnknownTag, "page", 1, 169),
            (ProblemCode::TemplateUnknownTag, "page", 1, 174),
            (ProblemCode::TemplateSyntax, "page", 1, 183),
            (ProblemCode::TemplateUnknownTag, "page", 1, 216),
            (ProblemCode::TemplateSyntax, "page", 1, 234),
            (ProblemCode::TemplateUnsafePlace, "page", 1, 239),
        ],
    ),
    (
        "every place where no escaper is safe",
        &[(
            "page",
            "<p class={{ x }}>\n<p onclick=\"{{ x }}\">\n<script>{{ x }}</script>\n<!-- {{ x }} -->\n\
             <{{ x }}>\n<p {{ x }}=\"a\">\n<style>{{ x }}</style>\n<p style=\"{{ x|css|e }}\">\n\
             <style>a</sty{{ x|css }}</style>\n<script>{{ x|css }}</script>\n<p style={{ x|css }}>",
        )],
        &[
            (ProblemCode::TemplateUnsafePlace, "page", 1, 10),
            (ProblemCode::TemplateUnsafePlace, "page", 2, 13),
            (ProblemCode::TemplateUnsafePlace, "page", 3, 9),
            (ProblemCode::TemplateUnsafePlace, "page", 4, 6),
            (ProblemCode::TemplateUnsafePlace, "page", 5, 2),
            (ProblemCode::TemplateUnsafePlace, "page", 6, 4),
            (ProblemCode::TemplateUnsafePlace, "page", 7, 8),
            (ProblemCode::TemplateUnsafePlace, "page", 8, 11),
            (ProblemCode::TemplateUnsafePlace, "page", 9, 14),
            (ProblemCode::TemplateUnsafePlace, "page", 10, 9),
            (ProblemCode::TemplateUnsafePlace, "page", 11, 10),
        ],
    ),
    (
        "branches that end in different places of the HTML",
        &[(
            "page",
            "{% if x %}<p class=\"{% endif %}a\">\n{% for y in z %}<b title=\"{% endfor %}\">",
        )],
        &[
            (ProblemCode::TemplateBranches, "page", 1, 1),
            (ProblemCode::TemplateBranches, "page", 2, 1),
        ],
    ),
    (
        "a partial that ends inside a tag, included in text",
        &[("page", "{% include \"part\" %}"), ("part", "<p class=\"a")],
        &[(ProblemCode::TemplateBranches, "part", 1, 12)],
    ),
    (
        "a partial included inside a tag",
        &[("page", "<p {% include \"part\" %}>"), ("part", "")],
        &[(ProblemCode::TemplateUnsafePlace, "page", 1, 4)],
    ),
    (
        "a missing partial and layout, and `extends` that is not first",
        &[("page", "{% include \"gone\" %}{% extends \"also\" %}")],
        &[
            (ProblemCode::TemplateMissing, "page", 1, 1),
            (ProblemCode::TemplateSyntax, "page", 1, 21),
            (ProblemCode::TemplateMissing, "page", 1, 21),
        ],
    ),
    (
        "templates that include each other",
        &[("a", "{% include \"b\" %}"), ("b", "\n{% include \"a\" %}")],
        &[(ProblemCode::TemplateCircle, "b", 2, 1)],
    ),
    (
        "a block defined twice",
        &[(
            "page",
            "{% block a %}{% endblock %}\n{% block a %}{% endblock %}",
        )],
        &[(ProblemCode::TemplateBlockTwice, "page", 2, 1)],
    ),
    (
        "what a template that builds on a layout shows outside its blocks, and a block the layout lacks",
        &[
            (
                "page",
                "{% extends \"base\" %}x{{ y }}{% block b %}{% endblock %}",
            ),
            ("base", "{% block a %}{% endblock %}"),
        ],
        &[
            (ProblemCode::TemplateSyntax, "page", 1, 21),
            (ProblemCode::TemplateSyntax, "page", 1, 22),
            (ProblemCode::TemplateMissing, "page", 1, 29),
        ],
    ),
    (
        "`super()` where its block does not begin",
        &[
            (
                "page",
                "{% extends \"base\" %}{% block a %}<p title=\"{{ super() }}\">{% endblock %}",
            ),
            ("base", "<div>{% block a %}{% endblock %}</div>"),
        ],
        &[(ProblemCode::TemplateUnsafePlace, "page", 1, 44)],
    ),
    (
        "a syntax error that the engine finds, at its place in the file",
        &[("page", "{{ a }}{{ b }}\n{{ {x} }}")],
        &[(ProblemCode::TemplateSyntax, "page", 2, 6)],
    ),
    (
        "values where XML has no safe place for them",
        &[(
            "feed.xml",
            "<{{ x }}/>\n<a {{ x }}=\"\"/>\n<a b={{ x }}/>\n<!-- {{ x }} -->\n<![CDATA[{{ x }}]]>\n\
            <?a {{ x }}?>\n<!DOCTYPE {{ x }}>",
        )],
        &[
            (ProblemCode::TemplateUnsafePlace, "feed.xml", 1, 2),
            (ProblemCode::TemplateUnsafePlace, "feed.xml", 2, 4),
            (ProblemCode::TemplateUnsafePlace, "feed.xml", 3, 6),
            (ProblemCode::TemplateUnsafePlace, "feed.xml", 4, 6),
            (ProblemCode::TemplateUnsafePlace, "feed.xml", 5, 10),
            (ProblemCode::TemplateUnsafePlace, "feed.xml", 6, 5),
            (ProblemCode::TemplateUnsafePlace, "feed.xml", 7, 11),
        ],
    ),
    (
        "no filter leaves out escaping in XML",
        &[("feed.xml", "<a>{{ x|safe }}</a>")],
        &[(ProblemCode::TemplateUnsafeOutput, "feed.xml", 1, 9)],
    ),
    (
        "ways through XML that end in different places, and a partial inside a comment",
        &[
            ("feed.xml", "{% if x %}<!--{% endif %}"),
            ("other.xml", "<!--{% include \"part.xml\" %}-->"),
            ("part.xml", "x"),
        ],
        &[
            (ProblemCode::TemplateBranches, "feed.xml", 1, 1),
            (ProblemCode::TemplateUnsafePlace, "other.xml", 1, 5),
        ],
    ),
    (
        "XML and HTML do not mix",
        &[
            ("feed.xml", "{% include \"part\" %}"),
            ("page", "{% extends \"base.xml\" %}"),
            ("part", "x"),
            ("base.xml", "x"),
        ],
        &[
            (ProblemCode::TemplateMissing, "feed.xml", 1, 1),
            (ProblemCode::TemplateMissing, "page", 1, 1),
        ],
    ),
    (
        "the problems of every template at once",
        &[
            ("a", "{{ x|safe }}"),
            ("b", "{% nope %}"),
            ("c", "<script>{{ x }}</script>"),
        ],
        &[
            (ProblemCode::TemplateUnsafeOutput, "a", 1, 6),
            (ProblemCode::TemplateUnknownTag, "b", 1, 1),
            (ProblemCode::TemplateUnsafePlace, "c", 1, 9),
        ],
    ),
    (
        "the name of an attribute that a comment cuts, as the browser gets it",
        &[("page", "<p on{# #}click=\"{{ x }}\">")],
        &[(ProblemCode::TemplateUnsafePlace, "page", 1, 18)],
    ),
    (
        "the name of an attribute that a branch begins",
        &[("page", "<p a {% if x %}on{% endif %}click>")],
        &[(ProblemCode::TemplateBranches, "page", 1, 29)],
    ),
    (
        "`super()` in a nested block, in another place than the layout shows it",
        &[
            (
                "page",
                "{% extends \"base\" %}{% block a %}<script>{% block b %}{{ super() }}{% endblock %}</script>{% endblock %}",
            ),
            (
                "base",
                "{% block a %}{% block b %}{{ x }}{% endblock %}{% endblock %}",
            ),
        ],
        &[(ProblemCode::TemplateUnsafePlace, "page", 1, 42)],
    ),
    (
        "a script that a comment in it keeps open",
        &[("page", "<script><!--<script></script>{{ x }}")],
        &[(ProblemCode::TemplateUnsafePlace, "page", 1, 30)],
    ),
    (
        "what follows an element in a drawing that browsers read in two ways",
        &[("page", "<svg><title/></svg>\n{{ x }}")],
        &[(ProblemCode::TemplateUnsafePlace, "page", 2, 1)],
    ),
    (
        "an address whose parts give it a scheme",
        &[("page", "<a href=\"{{ x }}:{{ x }}\">")],
        &[(ProblemCode::TemplateUnsafePlace, "page", 1, 17)],
    ),
    (
        "a value in a refresh",
        &[(
            "page",
            "<meta http-equiv=\"refresh\" content=\"0;url={{ x }}\">",
        )],
        &[(ProblemCode::TemplateUnsafePlace, "page", 1, 43)],
    ),
    (
        "a value in what HTMX runs, with and without `data-`",
        &[(
            "page",
            "<p hx-on:click=\"{{ x }}\" data-hx-vals=\"{{ x }}\">",
        )],
        &[
            (ProblemCode::TemplateUnsafePlace, "page", 1, 17),
            (ProblemCode::TemplateUnsafePlace, "page", 1, 40),
        ],
    ),
];

/// The problems of compiling `theme`, as spots, and whether each has a help and its template's
/// file; or that it compiled.
fn problems<E: TemplateEngine>(
    engine: &E,
    theme: &[(String, String)],
) -> Result<Vec<(ProblemCode, String, u32, u32)>, ()> {
    let names = theme.iter().filter_map(|(written, text)| {
        named(written).map(|(name, original, file)| (written, name, original, file, text))
    });
    let names: Vec<_> = names.collect();
    let sources: Vec<TemplateSource<'_>> = names
        .iter()
        .map(|(_, name, original, file, text)| TemplateSource {
            name,
            file,
            text: text.as_bytes(),
            original: *original,
        })
        .collect();
    engine
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .map_or_else(
            |problems| {
                Ok(problems
                    .into_iter()
                    .map(|problem| {
                        let helped = problem.help.as_deref().is_some_and(|help| !help.is_empty());
                        // The template whose file it is, compared as paths, which have `\` on
                        // Windows.
                        let name = names
                            .iter()
                            .find(|(_, _, _, file, _)| *file == problem.file)
                            .filter(|_| helped)
                            .map_or("(no help, or another file)", |(written, ..)| {
                                written.as_str()
                            })
                            .to_owned();
                        (problem.code, name, problem.line, problem.column)
                    })
                    .collect())
            },
            |_| Err(()),
        )
}

/// The texts of `theme`, owned.
fn owned(theme: Theme) -> Vec<(String, String)> {
    theme
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect()
}

/// A chain of `length` partials, each including the next.
fn chain(length: usize) -> Vec<(String, String)> {
    (0..=length)
        .map(|at| {
            let text = if at < length {
                format!("{{% include \"t{:02}\" %}}", at + 1)
            } else {
                String::new()
            };
            (format!("t{at:02}"), text)
        })
        .collect()
}

/// Checks through the port that a template engine finds every problem of the `jinja` language at
/// once, each with its file, line, column, and help (research R10): each theme of [`PROBLEMS`], a
/// chain of partials too deep, a template too large, too many templates, and that every template of
/// a theme that compiles renders.
///
/// # Errors
///
/// The rules that do not hold, with what they gave.
pub fn check_problems<E: TemplateEngine>(engine: &E) -> Result<(), String> {
    let mut checks: Vec<(bool, String)> = PROBLEMS
        .iter()
        .map(|(rule, theme, spots)| {
            let found = problems(engine, &owned(theme));
            let expected: Vec<_> = spots
                .iter()
                .map(|(code, name, line, column)| (*code, (*name).to_owned(), *line, *column))
                .collect();
            (found == Ok(expected), format!("{rule}: gave {found:?}"))
        })
        .collect();
    let deep = problems(engine, &chain(TemplateLimits::DEPTH + 1));
    let deepest = problems(engine, &chain(TemplateLimits::DEPTH));
    checks.push((
        deep == Ok(vec![(ProblemCode::TemplateTooDeep, "t00".to_owned(), 1, 1)])
            && deepest == Err(()),
        format!(
            "partials nested {} deep, and no deeper: gave {deep:?} and {deepest:?}",
            TemplateLimits::DEPTH
        ),
    ));
    let large = usize::try_from(TemplateLimits::TEMPLATE).unwrap_or(usize::MAX);
    let sizes =
        [large + 1, large].map(|size| problems(engine, &[("page".to_owned(), "x".repeat(size))]));
    checks.push((
        sizes
            == [
                Ok(vec![(
                    ProblemCode::TemplateTooLarge,
                    "page".to_owned(),
                    0,
                    0,
                )]),
                Err(()),
            ],
        format!("a template of more than {large} bytes is too large: gave {sizes:?}"),
    ));
    let many = |count: usize| {
        (0..count)
            .map(|at| (format!("t{at:04}"), String::new()))
            .collect::<Vec<_>>()
    };
    let counts = [TemplateLimits::TEMPLATES + 1, TemplateLimits::TEMPLATES]
        .map(|count| problems(engine, &many(count)));
    checks.push((
        counts
            == [
                Ok(vec![(
                    ProblemCode::TemplateTooMany,
                    "t1000".to_owned(),
                    0,
                    0,
                )]),
                Err(()),
            ],
        format!(
            "more than {} templates are too many: gave {counts:?}",
            TemplateLimits::TEMPLATES
        ),
    ));
    let renders = every_template_renders(engine);
    checks.push((
        renders,
        "every template of a theme that compiles renders".to_owned(),
    ));
    verdict(
        "jinja problems",
        checks.iter().map(|(held, rule)| (*held, rule.as_str())),
    )
}

/// Whether every template of a theme with a layout, partials, and a page that builds on the layout
/// renders without `no-template` (SC-006).
fn every_template_renders<E: TemplateEngine>(engine: &E) -> bool {
    let theme: Theme = &[
        (
            "base",
            "<main>{% block main %}{% include \"partials/nav\" %}{% endblock %}</main>",
        ),
        ("partials/nav", "<nav>{{ title }}</nav>"),
        (
            "post",
            "{% extends \"base\" %}{% block main %}{{ super() }}<p>{% include \"partials/nav\" %}</p>{% endblock %}",
        ),
    ];
    let utc = TimeZoneName::utc();
    let names: Vec<(TemplateName, PathBuf, &str)> = theme
        .iter()
        .filter_map(|(name, text)| {
            TemplateName::new(name)
                .ok()
                .map(|name| (name, PathBuf::from("templates/x.html"), *text))
        })
        .collect();
    let sources: Vec<TemplateSource<'_>> = names
        .iter()
        .map(|(name, file, text)| TemplateSource {
            name,
            file,
            text: text.as_bytes(),
            original: false,
        })
        .collect();
    engine
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .is_ok_and(|compiled| {
            let all: Vec<&TemplateName> = engine.names(&compiled).collect();
            all.len() == theme.len()
                && all.iter().all(|name| {
                    let mut out = String::new();
                    engine
                        .render(
                            &compiled,
                            name,
                            &context(),
                            &RenderSettings::new(&utc),
                            &mut out,
                        )
                        .is_ok()
                })
        })
}

/// The compiled templates of `theme`, each in its file, or the problems.
fn compile_theme<E: TemplateEngine>(
    engine: &E,
    theme: &[(&str, &str)],
) -> Result<E::Templates, String> {
    let names: Vec<(TemplateName, PathBuf, &str)> = theme
        .iter()
        .filter_map(|(name, text)| {
            TemplateName::new(name).ok().map(|name| {
                let file = PathBuf::from(name.file());
                (name, file, *text)
            })
        })
        .collect();
    let sources: Vec<TemplateSource<'_>> = names
        .iter()
        .map(|(name, file, text)| TemplateSource {
            name,
            file,
            text: text.as_bytes(),
            original: false,
        })
        .collect();
    engine
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .map_err(|problems| format!("{problems:?}"))
}

/// The reason that `name` of `templates` fails for, or its output, after `before`; and the length
/// and capacity of the buffer it was written to.
fn bounded<E: TemplateEngine>(
    engine: &E,
    templates: &E::Templates,
    name: &str,
    before: &str,
) -> (Result<String, RenderReason>, usize, usize) {
    let mut out = before.to_owned();
    let rendered = TemplateName::new(name).map_or(Err(RenderReason::NoTemplate), |name| {
        engine
            .render(
                templates,
                &name,
                &Value::fields([]),
                &RenderSettings::new(&TimeZoneName::utc()),
                &mut out,
            )
            .map_err(|failure| failure.reason)
    });
    let (length, capacity) = (out.len(), out.capacity());
    (rendered.map(|()| out), length, capacity)
}

/// Checks through the port the limits of every rendering (research R6), in order:
///
/// 1. A page of more than [`TemplateLimits::OUTPUT`] bytes fails with `too-large`, and the buffer
///    it is written to grows by no more than that.
/// 2. Loops that would run for long fail with `too-much-work`.
/// 3. A `range` of more than [`TemplateLimits::RANGE`] numbers fails with `too-much-work`, and one
///    of that many renders.
/// 4. Renderings that fail leave others of the same templates, at the same time, unaffected.
///
/// # Errors
///
/// The rules that do not hold, with what they gave.
pub fn check_limits<E: TemplateEngine + Sync>(engine: &E) -> Result<(), String> {
    let chunk = "x".repeat(100_000);
    let large = format!("{{% for i in range(100) %}}{chunk}{{% endfor %}}");
    let largest = format!("{{% for i in range(83) %}}{chunk}{{% endfor %}}");
    let theme = [
        ("large", large.as_str()),
        ("largest", largest.as_str()),
        (
            "nested",
            "{% for a in range(10000) %}{% for b in range(10000) %}{% endfor %}{% endfor %}",
        ),
        ("wide", "{% for i in range(10001) %}{% endfor %}"),
        ("widest", "{% for i in range(10000) %}{% endfor %}."),
        ("page", "<p>{% for i in range(3) %}{{ i }}{% endfor %}</p>"),
    ];
    compile_theme(engine, &theme).and_then(|templates| limits(engine, &templates))
}

/// The rules of [`check_limits`], with the theme that it compiled.
fn limits<E: TemplateEngine + Sync>(engine: &E, templates: &E::Templates) -> Result<(), String> {
    let before = "before";
    let limit = before.len() + TemplateLimits::OUTPUT;
    let (over, length, capacity) = bounded(engine, templates, "large", before);
    let (under, _, _) = bounded(engine, templates, "largest", before);
    let failed = |name| bounded(engine, templates, name, "").0;
    let at_once = std::thread::scope(|scope| {
        let threads: Vec<_> = ["nested", "page", "large", "page", "wide", "page"]
            .into_iter()
            .map(|name| scope.spawn(move || failed(name)))
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap_or(Err(RenderReason::WrongKind)))
            .collect::<Vec<_>>()
    });
    let page = || Ok("<p>012</p>".to_owned());
    let checks = [
        (
            over == Err(RenderReason::TooLarge) && length <= limit && capacity <= limit,
            format!(
                "a page of more than {} bytes is too large, and its buffer grows no further: \
                 gave {:?}, {length} bytes, room for {capacity}",
                TemplateLimits::OUTPUT,
                over.map(|out| out.len())
            ),
        ),
        (
            under.as_ref().map(String::len) == Ok(before.len() + 8_300_000),
            format!(
                "a page of 8,300,000 bytes renders: gave {:?}",
                under.map(|out| out.len())
            ),
        ),
        (
            failed("nested") == Err(RenderReason::TooMuchWork),
            format!(
                "loops that would run for long are too much work: gave {:?}",
                failed("nested")
            ),
        ),
        (
            failed("wide") == Err(RenderReason::TooMuchWork)
                && failed("widest") == Ok(".".to_owned()),
            format!(
                "a range of more than {} numbers is too much work: gave {:?} and {:?}",
                TemplateLimits::RANGE,
                failed("wide"),
                failed("widest")
            ),
        ),
        (
            at_once
                == [
                    Err(RenderReason::TooMuchWork),
                    page(),
                    Err(RenderReason::TooLarge),
                    page(),
                    Err(RenderReason::TooMuchWork),
                    page(),
                ],
            format!("renderings at the same time are each their own: gave {at_once:?}"),
        ),
    ];
    verdict(
        "template limits",
        checks.iter().map(|(held, rule)| (*held, rule.as_str())),
    )
}

/// What the templates of a child theme and its parent give together: the rule, the resolved theme with the
/// parent's own templates, written with [`PARENT`], and what its first template gives
/// (specs/033-child-themes contracts/host-interface.md).
const CHILD: &[(&str, Theme, Ending)] = &[
    (
        "a template builds on the parent's of the same name, with `super()`",
        &[
            (
                "single",
                "{% extends \"parent:single\" %}{% block main %}{{ super() }}!{% endblock %}",
            ),
            (
                "parent:single",
                "{% extends \"layout\" %}{% block main %}{{ title }}{% endblock %}",
            ),
            ("layout", "<main>{% block main %}{% endblock %}</main>"),
        ],
        Ok("<main>Tom &amp; &quot;Jerry&quot; &lt;b&gt;!</main>"),
    ),
    (
        "a partial wraps the parent's, which names the resolved theme's",
        &[
            ("footer", "<div>{% include \"parent:footer\" %}</div>"),
            ("parent:footer", "<p>{% include \"note\" %}</p>"),
            ("note", "child"),
            ("parent:note", "parent"),
        ],
        Ok("<div><p>child</p></div>"),
    ),
    (
        "templates of XML name originals of XML",
        &[
            ("feed.xml", "{% include \"parent:feed.xml\" %}"),
            ("parent:feed.xml", "<a>{{ title }}</a>"),
        ],
        Ok("<a>Tom &amp; &quot;Jerry&quot; &lt;b&gt;</a>"),
    ),
    (
        "a failure in an original is told of it",
        &[
            ("page", "{% include \"parent:page\" %}"),
            ("parent:page", "\n{{ title|date(\"%Y\") }}"),
        ],
        Err((RenderReason::WrongKind, "parent:page", 2, 10)),
    ),
    (
        "a failure beside an original is told of the theme's own",
        &[
            (
                "page",
                "{% include \"parent:page\" %}\n{{ title|date(\"%Y\") }}",
            ),
            ("parent:page", "x"),
        ],
        Err((RenderReason::WrongKind, "page", 2, 10)),
    ),
];

/// Child themes with mistakes in the names of originals, or in these, and every problem.
const CHILD_PROBLEMS: &[(&str, Theme, &[Spot])] = &[
    (
        "an original that is not there",
        &[
            ("page", "<p>{% include \"parent:gone\" %}"),
            ("parent:page", ""),
        ],
        &[(ProblemCode::TemplateMissing, "page", 1, 4)],
    ),
    (
        "an original in a theme without a parent",
        &[("page", "{% extends \"parent:page\" %}")],
        &[(ProblemCode::TemplateMissing, "page", 1, 1)],
    ),
    (
        "an original of the other format",
        &[
            ("page", "{% include \"parent:feed.xml\" %}"),
            ("parent:feed.xml", ""),
        ],
        &[(ProblemCode::TemplateMissing, "page", 1, 1)],
    ),
    (
        "a circle through an original",
        &[
            ("page", "{% include \"parent:page\" %}"),
            ("parent:page", "{% include \"page\" %}"),
        ],
        &[(ProblemCode::TemplateCircle, "parent:page", 1, 1)],
    ),
    (
        "mistakes only in originals that are named",
        &[
            ("page", "{% include \"parent:page\" %}"),
            ("parent:page", "{% nope %}"),
            ("parent:other", "{% nope %}"),
        ],
        &[(ProblemCode::TemplateUnknownTag, "parent:page", 1, 1)],
    ),
    (
        "a block that the layout of the child does not have",
        &[
            ("layout", "<p></p>"),
            (
                "single",
                "{% extends \"layout\" %}{% block main %}{% endblock %}",
            ),
            ("parent:layout", "{% block main %}{% endblock %}"),
        ],
        &[(ProblemCode::TemplateMissing, "single", 1, 23)],
    ),
];

/// Checks through the port what templates of a child theme can name (specs/033-child-themes research R4):
/// each theme of [`CHILD`] and [`CHILD_PROBLEMS`], and that originals count as templates only if they are
/// named.
///
/// # Errors
///
/// The rules that do not hold, with what they gave.
pub fn check_child<E: TemplateEngine>(engine: &E) -> Result<(), String> {
    let utc = TimeZoneName::utc();
    let mut checks: Vec<(bool, String)> = CHILD
        .iter()
        .map(|(rule, theme, ending)| {
            let gave = case(engine, theme, &utc);
            (gave == expected(ending), format!("{rule}: gave {gave:?}"))
        })
        .collect();
    checks.extend(CHILD_PROBLEMS.iter().map(|(rule, theme, spots)| {
        let found = problems(engine, &owned(theme));
        let spots = spots.iter();
        let spots =
            spots.map(|(code, name, line, column)| (*code, (*name).to_owned(), *line, *column));
        (
            found == Ok(spots.collect()),
            format!("{rule}: gave {found:?}"),
        )
    }));
    let counts = ["parent:t0000", "t0001"].map(|name| {
        let first = format!("{{% include \"{name}\" %}}");
        let own = (1..TemplateLimits::TEMPLATES).map(|at| (format!("t{at:04}"), String::new()));
        let originals = (0..2).map(|at| (format!("parent:t{at:04}"), String::new()));
        let all: Vec<_> = [("t0000".to_owned(), first)]
            .into_iter()
            .chain(own)
            .chain(originals)
            .collect();
        problems(engine, &all)
    });
    let beyond = (
        ProblemCode::TemplateTooMany,
        "parent:t0000".to_owned(),
        0,
        0,
    );
    checks.push((
        counts == [Ok(vec![beyond]), Err(())],
        format!("only originals that are named count: gave {counts:?}"),
    ));
    verdict(
        "child templates",
        checks.iter().map(|(held, rule)| (*held, rule.as_str())),
    )
}
