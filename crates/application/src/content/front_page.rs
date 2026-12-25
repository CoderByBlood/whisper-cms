//! Whether the pages that `[front_page]` names are there, and whether visitors see them
//! (specs/032-default-theme contracts/configuration.md).

use std::path::Path;

use domain::address::Permalinks;
use domain::content::{ContentId, ContentItem, VisibleFrom};
use jiff::Timestamp;

use super::CheckedContent;
use super::addresses::pages_of;
use crate::configuration::walk::{shown, suggestion};
use crate::configuration::{Problem, ProblemCode};
use crate::extensions::{Notice, NoticeCode};
use crate::index::page_visibility;

/// The pages that `permalinks` name, each with its setting.
fn named(permalinks: &Permalinks) -> impl Iterator<Item = (&'static str, ContentId)> {
    let front = permalinks.front.as_ref();
    let page = front.map(|front| ("front_page.page", front.page()));
    let posts = front.and_then(|front| Some(("front_page.posts", front.posts()?)));
    page.into_iter().chain(posts)
}

/// The problems of the pages that `permalinks` name in the site configuration `file` and that are not
/// among `pages`, the paths of all pages.
pub(super) fn unknown_pages(
    permalinks: &Permalinks,
    pages: &[String],
    file: &Path,
) -> Vec<Problem> {
    let unknown =
        named(permalinks).filter(|(_, id)| !pages.iter().any(|page| page == id.path().as_str()));
    unknown
        .map(|(setting, id)| {
            let path = id.path().as_str();
            let message = format!("`{setting}` names {}, which is not a page", shown(path));
            let similar = suggestion(path, pages.iter().map(String::as_str));
            let help = similar.map_or_else(
                || format!("add `{id}`, or name a page of the site"),
                |similar| format!("did you mean `{similar}`?"),
            );
            Problem::new(ProblemCode::UnknownPage, file, message)
                .setting(setting)
                .help(Some(help))
        })
        .collect()
}

/// What is worth knowing of the pages that `permalinks` name in the site configuration `file`: that
/// visitors do not see one at `moment`.
#[must_use]
pub fn review_front_page(
    file: &Path,
    permalinks: &Permalinks,
    content: &CheckedContent,
    moment: Timestamp,
) -> Vec<Notice> {
    let pages = pages_of(&content.set);
    let hidden = named(permalinks).filter_map(|(setting, id)| match content.set.get(&id) {
        Some(ContentItem::Page(page)) => {
            let from = page_visibility(&pages, page);
            (!from.at(moment)).then_some((setting, id, from))
        }
        // Another report tells that it is not there.
        _ => None,
    });
    hidden
        .map(|(setting, id, from)| {
            let when = match from {
                VisibleFrom::From(instant) => format!("before {instant}"),
                VisibleFrom::Always | VisibleFrom::Never => "now".to_owned(),
            };
            let instead = if setting == "front_page.page" {
                "the latest posts are at the home address, as if no front page was named"
            } else {
                "no page lists the latest posts while the front page is there"
            };
            Notice {
                code: NoticeCode::HiddenFrontPage,
                file: file.to_owned(),
                message: format!(
                    "visitors do not see `{id}` {when}, which `{setting}` names: {instead}"
                ),
                help: "publish the page and those above it, or name another one".to_owned(),
            }
        })
        .collect()
}
