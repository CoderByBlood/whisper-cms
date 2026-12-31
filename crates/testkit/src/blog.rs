//! The theme of an ordinary blog, what one of its posts shows, and the same page written by hand,
//! for the reference tests and the benchmark of templates (specs/023-template-engine SC-002, research
//! R14).

use std::fmt::Write as _;

use domain::html::RenderedContent;
use domain::template::{CleanedHtml, Value};

/// The templates of a theme, by name.
pub type Theme<'a> = &'a [(&'a str, &'a str)];

/// The layout, a partial, and a post of an ordinary blog, and a page that shows the post a hundred
/// times.
pub const BLOG: Theme<'static> = &[
    (
        "base",
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>{% block title %}{{ site.title }}{% endblock %}</title>\
         <link rel=\"stylesheet\" href=\"{{ site.base }}/assets/site.css\"></head>\n\
         <body>{% include \"parts/nav\" %}<main>{% block main %}{% endblock %}</main>\
         <footer>&copy; {{ site.title }}</footer></body></html>\n",
    ),
    (
        "parts/nav",
        "<nav>{% for item in menu %}<a href=\"{{ item.url }}\">{{ item.label }}</a>{% endfor %}</nav>",
    ),
    (
        "post",
        "{% extends \"base\" %}\n\
         {% block title %}{{ post.title }} · {{ super() }}{% endblock %}\n\
         {% block main %}<article><h1>{{ post.title }}</h1>\
         <p class=\"meta\">{{ post.date|date(\"%Y-%m-%d\") }} by {{ post.author }}</p>\n\
         {{ post.body }}\n\
         <ul class=\"tags\">{% for tag in post.tags %}<li><a href=\"/tags/{{ tag }}\">{{ tag }}</a></li>{% endfor %}</ul>\
         </article><aside><h2>Related</h2><ul>{% for other in related %}\
         <li><a href=\"{{ other.url }}\">{{ other.title }}</a></li>{% endfor %}</ul></aside>{% endblock %}\n",
    ),
    (
        "hundred",
        "{% for i in range(100) %}{% include \"parts/nav\" %}{% include \"post\" %}{% endfor %}",
    ),
];

const SITE_TITLE: &str = "Ana's \"small\" blog";
const SITE_BASE: &str = "https://example.com";
const TITLE: &str = "Templates & <escaping>";
const DATE: &str = "2026-03-01T23:30:00Z";
const AUTHOR: &str = "Ana";
const TAGS: [&str; 5] = ["rust", "web", "cms", "html & css", "safety"];
const PARAGRAPH: &str = "<p>Lorem ipsum dolor sit amet, <em>consectetur</em> adipiscing elit, sed \
                         do eiusmod tempor incididunt ut labore et dolore magna aliqua.</p>\n";

/// The cleaned body of the post: about 5 KB.
fn body() -> String {
    PARAGRAPH.repeat(40)
}

/// The address of the link `at`.
fn address(at: usize) -> String {
    format!("/posts/{at}/")
}

/// The title of the post that the link `at` leads to.
fn title(at: usize) -> String {
    format!("Post <{at}> & more")
}

/// What the menu shows for the link `at`.
fn label(at: usize) -> String {
    format!("Section {at}")
}

/// What an ordinary post shows: its text of about 5 KB, five tags, ten related posts, and a menu.
#[must_use]
pub fn post() -> Value {
    let text = Value::text;
    let body = CleanedHtml::from(RenderedContent {
        html: body(),
        outline: Vec::new(),
        uses: Vec::new(),
    });
    let links = |count| {
        let link = |at| {
            Value::fields([
                ("url", text(&address(at))),
                ("title", text(&title(at))),
                ("label", text(&label(at))),
            ])
        };
        Value::List((0..count).map(link).collect())
    };
    Value::fields([
        (
            "site",
            Value::fields([("title", text(SITE_TITLE)), ("base", text(SITE_BASE))]),
        ),
        ("menu", links(5)),
        (
            "post",
            Value::fields([
                ("title", text(TITLE)),
                ("date", text(DATE)),
                ("author", text(AUTHOR)),
                ("body", Value::Html(body)),
                ("tags", Value::list(TAGS.map(text))),
            ]),
        ),
        ("related", links(10)),
    ])
}

/// `text` with `&`, `<`, `>`, `"`, and `'` as entities, written to `page`.
fn escaped(page: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => page.push_str("&amp;"),
            '<' => page.push_str("&lt;"),
            '>' => page.push_str("&gt;"),
            '"' => page.push_str("&quot;"),
            '\'' => page.push_str("&#39;"),
            _ => page.push(character),
        }
    }
}

/// `text` percent-encoded for a later part of an address, written to `page`.
fn encoded(page: &mut String, text: &str) {
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            page.push(char::from(byte));
        } else {
            let _ = write!(page, "%{byte:02X}");
        }
    }
}

/// The page of the template `post` of [`BLOG`] with [`post`], written by hand in Rust with the same
/// escapers: what the engine is compared with.
#[must_use]
pub fn by_hand() -> String {
    let mut page = String::new();
    // The menu shows each link's label, and the related posts their titles, in a list.
    let links = |page: &mut String, count, menu: bool| {
        for at in 0..count {
            let (open, shown, close) = if menu {
                ("<a href=\"", label(at), "</a>")
            } else {
                ("<li><a href=\"", title(at), "</a></li>")
            };
            page.push_str(open);
            escaped(page, &address(at));
            page.push_str("\">");
            escaped(page, &shown);
            page.push_str(close);
        }
    };
    page.push_str("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>");
    escaped(&mut page, TITLE);
    page.push_str(" · ");
    escaped(&mut page, SITE_TITLE);
    page.push_str("</title><link rel=\"stylesheet\" href=\"");
    escaped(&mut page, SITE_BASE);
    page.push_str("/assets/site.css\"></head>\n<body><nav>");
    links(&mut page, 5, true);
    page.push_str("</nav><main><article><h1>");
    escaped(&mut page, TITLE);
    page.push_str("</h1><p class=\"meta\">");
    page.push_str(DATE.get(..10).unwrap_or(DATE));
    page.push_str(" by ");
    escaped(&mut page, AUTHOR);
    page.push_str("</p>\n");
    page.push_str(&body());
    page.push_str("\n<ul class=\"tags\">");
    for tag in TAGS {
        page.push_str("<li><a href=\"/tags/");
        encoded(&mut page, tag);
        page.push_str("\">");
        escaped(&mut page, tag);
        page.push_str("</a></li>");
    }
    page.push_str("</ul></article><aside><h2>Related</h2><ul>");
    links(&mut page, 10, false);
    page.push_str("</ul></aside></main><footer>&copy; ");
    escaped(&mut page, SITE_TITLE);
    page.push_str("</footer></body></html>\n");
    page
}
