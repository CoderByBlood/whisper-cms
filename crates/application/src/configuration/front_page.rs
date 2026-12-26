//! The settings of the front page: the `[front_page]` table
//! (specs/032-default-theme contracts/configuration.md).

use domain::address::FrontPage;
use domain::content::ContentPath;

use super::walk::{Leaf, Walk, take};
use super::{FieldKind, Problem, ProblemCode};

/// The table of these settings.
const TABLE: &str = "front_page";

/// The front page that `walk` names, if any; the problems go into `problems`. Whether there are such pages
/// is a question to the content.
pub(super) fn front_page(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<FrontPage> {
    let page = walk.leaf("front_page.page");
    if let (Some(place), None) = (walk.table_at(TABLE), page) {
        let message = "the required setting `front_page.page` is missing";
        problems.push(
            Problem::new(ProblemCode::MissingSetting, walk.file_path(), message)
                .setting("front_page.page")
                .expected(FieldKind::String.article())
                .at(place)
                .help(Some(
                    "name the page that is at the home address, such as `page = \"welcome\"` for \
                     content/pages/welcome.md, or remove the table to have the latest posts there"
                        .to_owned(),
                )),
        );
    }
    let posts = walk.leaf("front_page.posts");
    let named = take(page.map(path), problems);
    let listing = take(posts.map(path), problems);
    let front = FrontPage::new(named?, listing);
    if let (None, Some(posts)) = (&front, posts) {
        let message = "the front page cannot also be the page of the latest posts";
        problems.push(
            Problem::new(ProblemCode::InvalidValue, posts.file, message)
                .at(posts.node.position)
                .setting(&posts.setting)
                .help(Some("name another page, or remove the setting".to_owned())),
        );
    }
    front
}

/// The path of the page that `leaf` names.
fn path(leaf: &Leaf<'_>) -> Result<ContentPath, Vec<Problem>> {
    leaf.string()
        .and_then(|text| leaf.check(ContentPath::new(text)))
}
