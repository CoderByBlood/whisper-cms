//! The plain form of the widgets of the core: complete HTML that needs nothing from a theme (research
//! R4). It is written from values, never from anything that is HTML already, and every text in it is
//! escaped.

use std::fmt::Write as _;

use super::{Link, Shown, ShownItem, ShownTerm};
use crate::menu::ShownEntry;
use crate::template::CleanedHtml;

impl Shown {
    /// The plain form, without the title: lists of links, or the form of the search. It has no `id`,
    /// `class`, or landmark, so it can be on a page several times and beside anything. A link whose
    /// address `is_current` is marked as the page that the visitor is on. The host's own words are
    /// English; on a site in another language, `marked` is the language that they are marked with.
    ///
    /// ```
    /// use domain::widget::{Link, Shown, ShownItem};
    ///
    /// let link = Link { name: "R&D".to_owned(), address: "/r-d/".to_owned() };
    /// let posts = Shown::RecentPosts(vec![ShownItem { link, date: None }]);
    /// let html = posts.plain(None, |address| address == "/r-d/");
    /// let link = "<a href=\"/r-d/\" aria-current=\"page\"><bdi>R&amp;D</bdi></a>";
    /// assert_eq!(html.as_str(), format!("<ul>\n<li>{link}</li>\n</ul>"));
    /// ```
    #[must_use]
    pub fn plain(&self, marked: Option<&str>, is_current: impl Fn(&str) -> bool) -> CleanedHtml {
        let link = |link: &Link| linked(&link.name, &link.address, is_current(&link.address));
        let html = match self {
            Self::RecentPosts(items) => list(items.iter().map(|item| item.line(&link(&item.link)))),
            Self::Categories(terms) => categories(terms, &link),
            Self::TagCloud(tags) => list(
                tags.iter()
                    .map(|tag| counted(&link(&tag.link), Some(tag.count))),
            ),
            Self::Search(address) => search(address, marked),
            Self::Archives(periods) => list(periods.iter().map(|period| {
                let address = &period.address;
                let html = linked(&period.name(), address, is_current(address));
                counted(&html, period.count)
            })),
            Self::Html(html) => return html.clone(),
            Self::Menu(entries) => menu(entries, &is_current),
        };
        CleanedHtml::written(html)
    }
}

impl ShownItem {
    /// The `link` to it, with its date.
    fn line(&self, link: &str) -> String {
        let date = self.date.as_ref().map(|date| {
            let instant = escaped(&date.instant);
            format!(
                " <time datetime=\"{instant}\">{}</time>",
                escaped(&date.day)
            )
        });
        format!("{link}{}", date.unwrap_or_default())
    }
}

/// A list with `lines`, which are HTML.
fn list(lines: impl Iterator<Item = String>) -> String {
    let mut html = "<ul>\n".to_owned();
    for line in lines {
        // Writing to a text cannot fail.
        let _ = writeln!(html, "<li>{line}</li>");
    }
    html.push_str("</ul>");
    html
}

/// What is below a line: nothing, or the list `inner` of the `count` that are there.
fn nested(count: usize, inner: impl FnOnce() -> String) -> String {
    if count == 0 {
        String::new()
    } else {
        format!("\n{}\n", inner())
    }
}

/// The list of `terms`, each with those below it.
fn categories(terms: &[ShownTerm], link: &impl Fn(&Link) -> String) -> String {
    list(terms.iter().map(|term| {
        let below = nested(term.below.len(), || categories(&term.below, link));
        format!("{}{below}", counted(&link(&term.link), term.count))
    }))
}

/// The list of `entries`, each with those below it. A heading is text.
fn menu(entries: &[ShownEntry], is_current: &impl Fn(&str) -> bool) -> String {
    list(entries.iter().map(|entry| {
        let address = entry.address.as_ref();
        let line = address.map_or_else(
            || isolated(&entry.label),
            |address| linked(&entry.label, address, is_current(address)),
        );
        let below = nested(entry.below.len(), || menu(&entry.below, is_current));
        format!("{line}{below}")
    }))
}

/// The form of the search page at `address`. Its label has no `id` to name, as it is around the field.
fn search(address: &str, marked: Option<&str>) -> String {
    let language = marked.map(|language| format!(" lang=\"{}\"", escaped(language)));
    let language = language.unwrap_or_default();
    let address = escaped(address);
    format!(
        "<form action=\"{address}\">\n<label><span{language}>Search</span> \
         <input type=\"search\" name=\"q\" maxlength=\"200\"></label>\n\
         <button type=\"submit\"{language}>Find</button>\n</form>"
    )
}

/// `html` with a `count` after it.
fn counted(html: &str, count: Option<u64>) -> String {
    count.map_or_else(|| html.to_owned(), |count| format!("{html} ({count})"))
}

/// A link to `address` that shows `name`, marked if it is `current`.
fn linked(name: &str, address: &str, current: bool) -> String {
    let current = if current {
        " aria-current=\"page\""
    } else {
        ""
    };
    let address = escaped(address);
    format!("<a href=\"{address}\"{current}>{}</a>", isolated(name))
}

/// `text` whose direction of writing does not change that of a number after it.
fn isolated(text: &str) -> String {
    format!("<bdi>{}</bdi>", escaped(text))
}

/// `text` for HTML, also between quotes.
fn escaped(text: &str) -> String {
    CleanedHtml::plain(text).as_str().replace('"', "&quot;")
}
