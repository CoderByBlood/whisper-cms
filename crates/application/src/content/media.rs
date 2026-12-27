//! The media of front matter: the featured image, the gallery, the attachments, and the fields that are
//! media, each with its place (specs/037-media-references contracts/configuration.md).

use std::path::Path;

use domain::composed::composed;
use domain::content::{LinkTarget, NotOfType};
use domain::html::AddressUse;
use domain::media::{
    Alt, Attachments, Gallery, Library, LibraryName, MediaReference, MediaText, Medium, MediumName,
    Sort,
};

use super::ContentFiles;
use super::FrontMatterFormat;
use super::fields::written;
use super::media_files::{Finder, MediaFolder, Wrong};
use super::validate::{Body, checked, moved, wrong_type};
use crate::configuration::walk::{Leaf, shown, suggestion};
use crate::configuration::{Field, FieldKind, Node, Position, Problem, ProblemCode, Value};
use crate::extensions::{Notice, NoticeCode};
use crate::markup::FoundPicture;

/// Where front matter has a medium.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MediaPlace {
    /// As the featured image, which is a picture.
    FeaturedImage,
    /// In the gallery, which has pictures.
    Gallery,
    /// Among the attachments.
    Attachments,
    /// In a custom field.
    Field,
}

impl MediaPlace {
    /// How messages call it, if it takes pictures only.
    const fn of_pictures(self) -> Option<&'static str> {
        match self {
            Self::FeaturedImage => Some("`featured_image`"),
            Self::Gallery => Some("each of `gallery`"),
            Self::Attachments | Self::Field => None,
        }
    }
}

/// A medium of front matter, and where it is.
#[derive(Clone, Debug)]
pub(crate) struct Placed {
    pub(crate) place: MediaPlace,
    pub(crate) medium: Medium,
    pub(crate) at: Position,
}

/// One medium of a list, for the messages about it.
const ONE_OF_LIST: Field = Field {
    name: "medium",
    kind: FieldKind::StringOrTable,
    required: false,
    default: None,
    summary: "A medium.",
};

/// The medium that `leaf` gives.
pub(super) fn medium(leaf: &Leaf<'_>) -> Result<Medium, Vec<Problem>> {
    match Medium::read(&written(leaf.node)) {
        Ok(medium) => Ok(medium),
        Err(NotOfType::WrongType) => Err(vec![wrong_type(leaf, &leaf.node.value)]),
        Err(NotOfType::Invalid(error)) => {
            let meant = meant(leaf.node);
            checked(leaf, Err(error)).map_err(|problems| {
                let helped = problems.into_iter().map(|problem| match &meant {
                    Some(meant) => problem.help(Some(meant.clone())),
                    None => problem,
                });
                helped.collect()
            })
        }
    }
}

/// The text that names the medium in `value`: itself, or `file` in it.
fn named(value: &Value) -> Option<&str> {
    match value {
        Value::String(text) => Some(text),
        Value::Table(entries) => {
            let file = entries.iter().find(|(key, _)| key.name == "file");
            file.and_then(|(_, file)| named(&file.value))
        }
        _ => None,
    }
}

/// The help for the medium in `node`, if it begins with `media:` for `library:`.
pub(super) fn meant(node: &Node) -> Option<String> {
    let (begins, rest) = named(&node.value)?.split_once(':')?;
    let meant = format!("library:{rest}");
    let is_one = begins.eq_ignore_ascii_case("media") && MediaReference::parse(&meant).is_ok();
    is_one.then(|| format!("did you mean `{}`?", shown(&meant)))
}

/// The help for `written` in a body, where it is no address, if it is a medium of `library` in another form.
pub(super) fn meant_in_body(written: &str, library: &Library) -> Option<String> {
    let written = written.trim();
    let below = written.strip_prefix("./").unwrap_or(written);
    let below = { below.strip_prefix("library/") }.or_else(|| below.strip_prefix("media:"))?;
    let (source, _) = below.split_once('/')?;
    let is_one = LibraryName::new(source).is_ok_and(|source| library.has(&source));
    is_one.then(|| format!("did you mean `library:{}`?", shown(below)))
}

/// The gallery and the attachments that the two leaves give, or every problem of them.
pub(super) fn gallery(leaf: Option<&Leaf<'_>>) -> Option<Result<Gallery, Vec<Problem>>> {
    leaf.map(|leaf| media(leaf).and_then(|media| checked(leaf, Gallery::new(media))))
}

/// The attachments that `leaf` gives, or every problem of them.
pub(super) fn attachments(leaf: Option<&Leaf<'_>>) -> Option<Result<Attachments, Vec<Problem>>> {
    leaf.map(|leaf| media(leaf).and_then(|media| checked(leaf, Attachments::new(media))))
}

/// The media that `leaf` lists.
fn media(leaf: &Leaf<'_>) -> Result<Vec<Medium>, Vec<Problem>> {
    let Value::Array(nodes) = &leaf.node.value else {
        return Err(vec![wrong_type(leaf, &leaf.node.value)]);
    };
    let mut problems = Vec::new();
    let mut found = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        let one = Leaf {
            file: leaf.file,
            field: &ONE_OF_LIST,
            setting: format!("{}[{}]", leaf.setting, index + 1),
            node,
            layer: leaf.layer,
        };
        match medium(&one) {
            Ok(medium) => found.push(medium),
            Err(wrong) => problems.extend(wrong),
        }
    }
    if problems.is_empty() {
        Ok(found)
    } else {
        Err(problems)
    }
}

/// Each of `media`, which `node` gives one or a list of, at `place`.
pub(super) fn placed(place: MediaPlace, node: &Node, media: &[Medium]) -> Vec<Placed> {
    let nodes = match &node.value {
        Value::Array(nodes) => nodes.as_slice(),
        _ => std::slice::from_ref(node),
    };
    let each = media.iter().zip(nodes);
    each.map(|(medium, node)| Placed {
        place,
        medium: medium.clone(),
        at: node.position,
    })
    .collect()
}

/// A medium whose place the site must have.
#[derive(Clone, Debug)]
pub(crate) enum Wanted {
    /// The file in `media/` with this path from the top of the repository.
    File(String),
    /// A medium of a source.
    Library(LibraryName, MediumName),
}

impl Wanted {
    /// What `reference` needs, unless it is elsewhere.
    pub(crate) fn of(reference: &MediaReference) -> Option<Self> {
        match reference {
            MediaReference::Library(source, name) => {
                Some(Self::Library(source.clone(), name.clone()))
            }
            local => { local.file() }.map(|path| Self::File(path.as_str().to_owned())),
        }
    }
}

/// A medium that is named, and where.
#[derive(Clone, Debug)]
pub(crate) struct Named {
    pub(crate) wanted: Wanted,
    pub(crate) at: Position,
    /// Whether it is in front matter, where the names are those below `media/`.
    pub(crate) in_front: bool,
}

/// What is found of the media of one file.
#[derive(Clone, Debug, Default)]
pub(super) struct Found {
    pub(super) problems: Vec<Problem>,
    pub(super) notices: Vec<Notice>,
    pub(super) named: Vec<Named>,
}

/// Where the text of a picture is, for the notices about it: `path` is the file from the top of the repository.
fn place(path: &str, at: Position) -> String {
    format!("`{path}` at line {}, column {}", at.line, at.column)
}

/// Whether `alt` is only the name of the file `name`, with its ending, or without if that is no plain word.
fn is_name(alt: &str, name: &str) -> bool {
    let alt = alt.to_lowercase();
    let name = name.to_lowercase();
    let stem = name.rsplit_once('.').map_or("", |(stem, _)| stem);
    let is_word = stem.chars().all(char::is_alphabetic);
    !alt.is_empty() && (alt == name || (alt == stem && !is_word))
}

/// Whether `alt` could be the name of the file at `written`, or its beginning. This is quick, and hardly any is.
fn may_be_name(alt: &str, written: &str) -> bool {
    let end = written.find(['?', '#']).unwrap_or(written.len());
    let path = written.get(..end).unwrap_or_default().trim();
    let name = path.rsplit('/').next().unwrap_or_default();
    let is_plain = name.is_ascii() && !name.contains('%');
    let begins = || {
        name.get(..alt.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(alt))
    };
    !is_plain || begins()
}

/// The notice that a picture in `file` has the name of its file for a text.
fn named_only((path, file): (&str, &Path), at: Position) -> Notice {
    Notice {
        code: NoticeCode::AltIsFileName,
        file: file.to_owned(),
        message: format!(
            "the text of the picture in {} is the name of its file",
            place(path, at)
        ),
        help: "write what the picture shows, for those who do not see it".to_owned(),
    }
}

/// What is found of `media`, those of the front matter in `format` of the item in `file`, which is `path` from the
/// top of the repository.
pub(super) fn in_front(
    (path, file): (&str, &Path),
    format: FrontMatterFormat,
    media: &[Placed],
) -> Found {
    let mut found = Found::default();
    for Placed { place, medium, at } in media {
        let reference = medium.reference();
        found
            .named
            .extend(Wanted::of(reference).map(|wanted| Named {
                wanted,
                at: *at,
                in_front: true,
            }));
        let only_pictures = place.of_pictures();
        let is_local = matches!(reference, MediaReference::Local(_));
        let sort = reference.sort();
        let problem = |code, message: String, help: String| {
            Problem::new(code, file, message).at(*at).help(Some(help))
        };
        if let Some(place) = only_pictures
            && (sort == Sort::Other || (sort == Sort::Unknown && is_local))
        {
            let message = format!(
                "{place} must be a picture, and `{}` is none",
                shown(reference.file_name())
            );
            let help = "name a picture, such as a `.jpg`, `.png`, or `.svg`; other files can be `attachments`";
            found
                .problems
                .push(problem(ProblemCode::WrongMedia, message, help.to_owned()));
            continue;
        }
        let is_said = medium.name().is_some() || is_local;
        let needs_text = match (place, sort) {
            (MediaPlace::Attachments, _) | (MediaPlace::Field, Sort::Other) => false,
            (MediaPlace::Field, Sort::Unknown) => !is_said,
            _ => true,
        };
        if needs_text && *medium.alt() == Alt::Missing {
            let name = shown(&reference.to_string());
            let (text, decorative) = match format {
                FrontMatterFormat::Toml => (
                    format!("{{ file = \"{name}\", alt = \"What it shows\" }}"),
                    "decorative = true",
                ),
                FrontMatterFormat::Yaml => (
                    format!("{{ file: \"{name}\", alt: \"What it shows\" }}"),
                    "decorative: true",
                ),
            };
            let other = if sort == Sort::Unknown && only_pictures.is_none() {
                "; if it is no picture, give it a `name`"
            } else {
                ""
            };
            let help = format!(
                "write `{text}`, or `{decorative}` in place of `alt` if it tells a reader nothing{other}"
            );
            let message = format!("the picture `{name}` has no text");
            found
                .problems
                .push(problem(ProblemCode::MissingAlt, message, help));
        }
        if { medium.alt().text() }.is_some_and(|alt| is_name(alt, reference.file_name())) {
            found.notices.push(named_only((path, file), *at));
        }
    }
    found
}

/// The name of the file at `target`, if that has one.
fn file_name(target: &LinkTarget) -> String {
    match target {
        LinkTarget::Media { path, .. } => path.name().unwrap_or_default().to_owned(),
        LinkTarget::Library { name, .. } => name
            .as_str()
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned(),
        LinkTarget::Elsewhere(address) => MediaReference::Address(address.clone())
            .file_name()
            .to_owned(),
        _ => String::new(),
    }
}

/// What is found of the texts of `pictures`, those in `body` of the item or pattern in `file`, which is `path` from
/// the top of the repository. No message has a text of the body.
pub(super) fn in_body(
    (path, file): (&str, &Path),
    body: Body<'_>,
    pictures: &[FoundPicture],
) -> Found {
    let mut found = Found::default();
    for picture in pictures {
        let at = moved(picture.position, body.before);
        let problem = |code, message: String, help: &str| {
            let problem = Problem::new(code, file, message);
            problem.at(at).help(Some(help.to_owned()))
        };
        let Some(alt) = &picture.alt else {
            found.problems.push(problem(
                ProblemCode::MissingAlt,
                "the picture has no text".to_owned(),
                "write what it shows, as in `![A bowl of soup](…)`; or `<img src=\"…\" alt=\"\">` if it tells a \
                 reader nothing",
            ));
            continue;
        };
        let length = alt.chars().count();
        if length > MediaText::MAX {
            found.problems.push(problem(
                ProblemCode::InvalidValue,
                format!(
                    "the text of the picture has {length} characters; the most is {}",
                    MediaText::MAX
                ),
                "say in short what it shows, and put the rest into the text beside it",
            ));
        }
        let is_named = || {
            let target = LinkTarget::in_file(path, &picture.written, AddressUse::Load);
            target.is_ok_and(|target| is_name(alt, &file_name(&target)))
        };
        if may_be_name(alt, &picture.written) && is_named() {
            found.notices.push(named_only((path, file), at));
        }
        if picture.is_alone {
            found.notices.push(Notice {
                code: NoticeCode::LinkWithoutName,
                file: file.to_owned(),
                message: format!(
                    "a decorative picture is all there is in the link in {}, so nobody can hear where it leads",
                    place(path, at)
                ),
                help: "write where the link leads as the text of the picture, or as words beside it".to_owned(),
            });
        }
    }
    found
}

/// `path`, that of a file in `media/`, as it is written `in_front` matter or elsewhere, as far as that is known.
fn as_written(path: &str, in_front: bool) -> String {
    let below = path.strip_prefix("media/").filter(|_| in_front);
    format!("`{}`", shown(below.unwrap_or(path)))
}

/// The problem of the medium `name` of `source`, which is none of `library`, in `file`. `is_file` says whether visitors
/// get a file in `media/`.
fn no_source(
    file: &Path,
    library: &Library,
    (source, name): (&LibraryName, &MediumName),
    in_front: bool,
    is_file: impl FnOnce(&str) -> bool,
) -> Problem {
    let name = name.as_str();
    let local = composed(&format!("media/{source}/{name}"));
    let near = suggestion(
        source.as_str(),
        library.sources().map(|(name, ..)| name.as_str()),
    );
    let help = match near {
        Some(near) => format!("did you mean `library:{near}/{}`?", shown(name)),
        None if is_file(&local) => format!(
            "for the file in `media/`, write {}",
            as_written(&local, in_front)
        ),
        None => format!(
            "name it in `site.toml`: `[library.{source}]`, and below it the plugin, as in `plugin = \"acme/photocloud\"`"
        ),
    };
    let message = format!("`site.toml` names no library `{source}`");
    Problem::new(ProblemCode::UnknownLibrary, file, message).help(Some(help))
}

/// The problem of each of `named`, those of `file`, that visitors do not get: a file that is not in `folder`, and a
/// medium of none of `library`.
pub(crate) fn not_there<'a>(
    folder: &'a MediaFolder<'_, impl ContentFiles>,
    library: &Library,
    finder: &mut Option<Finder<'a>>,
    file: &Path,
    named: &[Named],
) -> Vec<Problem> {
    let mut problems = Vec::new();
    for one in named {
        let path = match &one.wanted {
            Wanted::File(path) if folder.files().has(path) => continue,
            Wanted::Library(source, _) if library.has(source) => continue,
            Wanted::File(path) => path,
            Wanted::Library(source, name) => {
                let is_file = |path: &str| folder.files().has(path);
                let of = (source, name);
                let problem = no_source(file, library, of, one.in_front, is_file);
                problems.push(problem.at(one.at));
                continue;
            }
        };
        let finder = finder.get_or_insert_with(|| Finder::new(folder.files()));
        let name = |path: &str| as_written(path, one.in_front);
        let from_library = { path.strip_prefix("media/") }
            .filter(|_| one.in_front)
            .and_then(|below| meant_in_body(below, library));
        let (message, help) = match finder.wrong(path) {
            Wrong::Capitals(found) => (
                format!("the file is {}, which differs in capitals", name(&found)),
                "write it as the file is named".to_owned(),
            ),
            Wrong::Hidden => (
                "visitors do not get this file".to_owned(),
                "use a file that is no link, and no part of whose path starts with `.`".to_owned(),
            ),
            Wrong::Missing(near) => (
                "there is no such file in `media/`".to_owned(),
                from_library.unwrap_or_else(|| {
                    near.map_or_else(
                    || {
                        let start = if one.in_front {
                            "`media/`"
                        } else {
                            "this file's folder"
                        };
                        format!(
                            "add the file to `media/`, or check the path, which starts from {start}"
                        )
                    },
                    |near| format!("did you mean {}?", name(&near)),
                )
                }),
            ),
        };
        let problem = Problem::new(ProblemCode::UnknownMedia, file, message);
        problems.push(problem.at(one.at).help(Some(help)));
    }
    problems
}
