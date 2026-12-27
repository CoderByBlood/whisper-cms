//! What is wrong with an item's body: links that lead nowhere, HTML that is not permitted, and a
//! body over a limit (specs/016-content-rendering FR-010, research R6). No problem holds text of
//! the body.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use domain::content::{ContentId, LinkError, LinkTarget};
use domain::html::{AttributeName, ElementName};
use domain::repository::RepositoryPath;

use super::SiteRules;
use super::check::Document;
use super::media::{Named, Wanted, in_body, meant_in_body};
use super::validate::{Body, moved};
use crate::configuration::{Position, Problem, ProblemCode};
use crate::extensions::Notice;
use crate::markup::{ContentMarkup, Excess, Refused};

/// The help of a link to a file that is not there.
const FOLDER_HELP: &str = "check the path; it starts from this file's folder";

/// The links of an item's body to content files, each with its place in the item's file, and the media
/// that the item names, but for those elsewhere.
#[derive(Default)]
pub(super) struct FileLinks {
    pub(super) items: Vec<(RepositoryPath, Position)>,
    pub(super) media: Vec<Named>,
}

/// What a body has.
pub(super) struct FoundInBody {
    /// What is wrong with it.
    pub(super) problems: Vec<Problem>,
    /// What is worth knowing of it.
    pub(super) notices: Vec<Notice>,
    /// Its links, for [`unknown_links`] and for [`super::media::not_there`].
    pub(super) links: FileLinks,
    /// The body with what it uses, if that is something.
    pub(super) uses: Option<Document>,
}

/// What `markup` finds under `rules` in `body`, that of the item or pattern in `file`, which is `path` from the top of
/// the repository.
pub(super) fn body_problems(
    markup: &impl ContentMarkup,
    (path, file): (&str, &Path),
    body: Body<'_>,
    rules: SiteRules<'_>,
) -> FoundInBody {
    let report = markup.inspect(body.text, rules.markup());
    let at = |problem: Problem, position| problem.at(moved(position, body.before));
    let mut problems: Vec<Problem> = report
        .excess
        .iter()
        .map(|excess| too_complex(file, *excess))
        .chain(
            report
                .refused
                .iter()
                .map(|refused| at(refused_html(file, refused.what), refused.position)),
        )
        .collect();
    let mut links = FileLinks::default();
    let named = |wanted, position| Named {
        wanted,
        at: moved(position, body.before),
        in_front: false,
    };
    for link in report.links {
        match LinkTarget::in_file(path, &link.written, link.used) {
            Ok(LinkTarget::ContentFile { path, .. }) => {
                links.items.push((path, moved(link.position, body.before)));
            }
            Ok(LinkTarget::Media { path, .. }) => {
                let file = Wanted::File(path.as_str().to_owned());
                links.media.push(named(file, link.position));
            }
            Ok(LinkTarget::Library { source, name, .. }) => {
                let medium = Wanted::Library(source, name);
                links.media.push(named(medium, link.position));
            }
            Ok(_) => {}
            Err(error) => {
                let problem = bad_link(file, error);
                let problem = match meant_in_body(&link.written, rules.library) {
                    Some(meant) => problem.help(Some(meant)),
                    None => problem,
                };
                problems.push(at(problem, link.position));
            }
        }
    }
    let pictures = in_body((path, file), body, &report.pictures);
    problems.extend(pictures.problems);
    FoundInBody {
        problems,
        notices: pictures.notices,
        links,
        uses: (!report.uses.is_empty()).then(|| Document {
            file: file.to_owned(),
            path: path.to_owned(),
            pattern: None,
            before: body.before,
            uses: report.uses,
        }),
    }
}

/// The problem of each link of `links`, those of one file with its entry, that names none of
/// `items`.
pub(super) fn unknown_links<'a>(
    links: impl Iterator<Item = (usize, &'a PathBuf, &'a FileLinks)>,
    items: impl Iterator<Item = &'a ContentId>,
) -> Vec<(usize, Problem)> {
    let items: HashSet<String> = items.map(ToString::to_string).collect();
    let unknown: Vec<(usize, &PathBuf, &RepositoryPath, Position)> = links
        .flat_map(|(entry, file, links)| {
            { links.items.iter() }.map(move |(path, position)| (entry, file, path, *position))
        })
        .filter(|(_, _, path, _)| !items.contains(path.as_str()))
        .collect();
    if unknown.is_empty() {
        return Vec::new();
    }
    let folded: BTreeMap<String, &String> = items
        .iter()
        .map(|item| (item.to_lowercase(), item))
        .collect();
    unknown
        .into_iter()
        .map(|(entry, file, path, position)| {
            let (message, help) = match folded.get(&path.as_str().to_lowercase()) {
                Some(item) => (
                    format!("the link differs from `{item}` in capitals"),
                    "write it as the file is named",
                ),
                None => ("the link names no item of the site".to_owned(), FOLDER_HELP),
            };
            let problem = Problem::new(ProblemCode::UnknownLink, file, message)
                .at(position)
                .help(Some(help.to_owned()));
            (entry, problem)
        })
        .collect()
}

/// The problem of an address that leads nowhere for `error`.
fn bad_link(file: &Path, error: LinkError) -> Problem {
    let (code, help) = match error {
        LinkError::Scheme => (
            ProblemCode::BadLink,
            "write a whole address, such as `https://example.com/`, or the path of an item's \
             `.md` file",
        ),
        LinkError::Insecure => (
            ProblemCode::InsecureAddress,
            "use `https://`, or add the file to `media/`",
        ),
        LinkError::Credentials => (
            ProblemCode::CredentialInAddress,
            "remove the user name and password",
        ),
        LinkError::Outside => (ProblemCode::BadLink, FOLDER_HELP),
        LinkError::NotAContentFile => (
            ProblemCode::BadLink,
            "link to the item's `.md` file, or write the whole address, starting with `/`",
        ),
        LinkError::NotMedia => (
            ProblemCode::BadLink,
            "add the file to `media/`, and write its path from this file's folder",
        ),
        LinkError::Library => (
            ProblemCode::BadLink,
            "write it as `library:photos/2026/soup.jpg`, with `%20` for a space, `%23` for `#`, and `%3F` for `?`; or without `library:` the path of a file in `media/` from \
             this file's folder",
        ),
        LinkError::Malformed => (
            ProblemCode::BadLink,
            "write `%20` for a space and `%25` for `%`, and leave no address empty",
        ),
    };
    Problem::new(code, file, format!("the address {error}")).help(Some(help.to_owned()))
}

/// The problem of HTML that is not permitted.
fn refused_html(file: &Path, what: Refused) -> Problem {
    let (message, help) = refused_words(what);
    Problem::new(ProblemCode::HtmlNotPermitted, file, message).help(Some(help.to_owned()))
}

/// What is wrong with HTML that is not permitted, and what to do.
pub(crate) fn refused_words(what: Refused) -> (String, &'static str) {
    let permit = "remove it, or permit it in `[html]` of `site.toml`";
    match what {
        Refused::Element(Some(name)) if ElementName::parse(name).is_ok() => (
            format!("`<{name}>` is not permitted"),
            "remove it, or permit it in `[html.elements]` of `site.toml`",
        ),
        Refused::Element(Some(name)) => (format!("`<{name}>` is never permitted"), "remove it"),
        Refused::Element(None) => (
            "an element that HTML does not have".to_owned(),
            "to show it as text, write it between backticks, or write `&lt;` for `<`",
        ),
        Refused::Attribute(Some(name)) if AttributeName::parse(name).is_ok() => (
            format!("the attribute `{name}`, or its value, is not permitted here"),
            permit,
        ),
        Refused::Attribute(Some(name)) => (
            format!("the attribute `{name}` is never permitted"),
            "remove it",
        ),
        Refused::Attribute(None) => ("an attribute is not permitted here".to_owned(), permit),
        Refused::StyleProperty => (
            "a property of an inline `style` is not permitted".to_owned(),
            "use only those of text, colour, and size that docs/guide/configuration.md lists",
        ),
        Refused::Unfinished => (
            "a tag is not finished, so what follows it would be lost".to_owned(),
            "finish or close it, or write `&lt;` for `<`",
        ),
    }
}

/// The problem of a body over the limit `excess`.
fn too_complex(file: &Path, excess: Excess) -> Problem {
    let help = match excess {
        Excess::Nesting => "put fewer lists and quotes inside each other, and close each element",
        Excess::Attributes => "remove attributes",
        Excess::Formatting => "close each `<b>`, `<i>`, and the like in the paragraph it is in",
        Excess::Text => "split the text into paragraphs",
    };
    Problem::new(ProblemCode::TooComplex, file, format!("the body {excess}"))
        .help(Some(help.to_owned()))
}
