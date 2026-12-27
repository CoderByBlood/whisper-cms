//! Media as content has them: a reference with its text, its caption, or its name
//! (specs/037-media-references research R2).

use super::{MediaReference, Sort};
use crate::configuration::InvalidValue;
use crate::configuration::site::text;
use crate::content::{ContentTitle, NotOfType, Written};
use crate::repository::RepositoryPath;

/// What a picture shows, or what stands beside it: 1–1,000 characters of plain text, line feeds allowed.
/// Surrounding whitespace is removed and Windows line endings become line feeds.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MediaText(String);

impl MediaText {
    /// The most characters a text may have.
    pub const MAX: usize = 1000;

    /// Checks a text.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`] when nothing is left after trimming, [`InvalidValue::TooLong`], or
    /// [`InvalidValue::ControlCharacter`] for a control character other than a line feed.
    pub fn new(value: &str) -> Result<Self, InvalidValue> {
        let value = value.replace("\r\n", "\n");
        text(value.trim().to_owned(), Self::MAX, true).map(Self)
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What a medium tells those who do not see it.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Alt {
    /// What the picture shows.
    Text(MediaText),
    /// On purpose nothing: the picture tells a reader nothing.
    Decorative,
    /// Nothing was said, which is a mistake for a picture.
    #[default]
    Missing,
}

impl Alt {
    /// The text, if there is one.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text.as_str()),
            Self::Decorative | Self::Missing => None,
        }
    }
}

/// The width and height of a picture in pixels, as it is shown: 1–65,535 each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PictureSize {
    width: u16,
    height: u16,
}

impl PictureSize {
    /// The size of `width` and `height`, if each is from 1 to 65,535.
    ///
    /// ```
    /// use domain::media::PictureSize;
    ///
    /// let size = PictureSize::new(4000, 3000).unwrap();
    /// assert_eq!((size.width(), size.height()), (4000, 3000));
    /// assert_eq!(PictureSize::new(0, 3000), None);
    /// ```
    #[must_use]
    pub fn new(width: u64, height: u64) -> Option<Self> {
        let pixels = |number: u64| u16::try_from(number).ok().filter(|number| *number > 0);
        pixels(width)
            .zip(pixels(height))
            .map(|(width, height)| Self { width, height })
    }

    /// The width.
    #[must_use]
    pub const fn width(self) -> u16 {
        self.width
    }

    /// The height.
    #[must_use]
    pub const fn height(self) -> u16 {
        self.height
    }

    /// The size of the picture after a turn of 90 degrees.
    #[must_use]
    pub const fn on_its_side(self) -> Self {
        Self {
            width: self.height,
            height: self.width,
        }
    }
}

/// What is known of a file in `media/` that content references. The same for the same commit, however a
/// repository keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LocalFacts {
    /// Its path from the top of the repository, such as `media/2026/soup.jpg`.
    pub path: RepositoryPath,
    /// Its size in bytes.
    pub bytes: u64,
    /// Its width and height, for a picture whose format says them.
    pub pixels: Option<PictureSize>,
}

/// A medium at a place of content: what is referenced, and what its author says of it there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Medium {
    reference: MediaReference,
    alt: Alt,
    caption: Option<MediaText>,
    name: Option<ContentTitle>,
    pixels: Option<PictureSize>,
}

/// The keys of the table that a medium can be written as.
const KEYS: [&str; 7] = [
    "file",
    "alt",
    "decorative",
    "caption",
    "name",
    "width",
    "height",
];

impl Medium {
    /// The medium at `reference`, of which nothing is said.
    #[must_use]
    pub const fn new(reference: MediaReference) -> Self {
        Self {
            reference,
            alt: Alt::Missing,
            caption: None,
            name: None,
            pixels: None,
        }
    }

    /// Reads a medium as a file has it: a string that is its reference, or a table with `file`, and `alt` or
    /// `decorative = true`, `caption`, `name`, `width`, and `height`. An `alt` of nothing but white space
    /// counts as none. Whether a text is needed is not checked, as an earlier commit may have none.
    ///
    /// ```
    /// use domain::content::Written;
    /// use domain::media::Medium;
    ///
    /// let medium = Medium::read(&Written::Table(vec![
    ///     ("file", Written::Text("2026/soup.jpg")),
    ///     ("alt", Written::Text("A bowl of soup")),
    /// ]));
    /// assert_eq!(medium.unwrap().alt().text(), Some("A bowl of soup"));
    /// ```
    ///
    /// # Errors
    ///
    /// [`NotOfType::WrongType`] for what is neither a string nor a table; else [`NotOfType::Invalid`] with the
    /// error of [`MediaReference::parse`] for a string, [`InvalidValue::MediumKeys`] for a key that no medium
    /// has, or [`InvalidValue::MediumKey`] with the key of the
    /// table that is wrong.
    pub fn read(written: &Written<'_>) -> Result<Self, NotOfType> {
        match written {
            Written::Text(text) => MediaReference::parse(text).map(Self::new),
            Written::Table(entries) => Self::of_table(entries),
            _ => return Err(NotOfType::WrongType),
        }
        .map_err(NotOfType::Invalid)
    }

    /// Reads the table with `entries`.
    fn of_table(entries: &[(&str, Written<'_>)]) -> Result<Self, InvalidValue> {
        if entries.iter().any(|(key, _)| !KEYS.contains(key)) {
            return Err(InvalidValue::MediumKeys);
        }
        let get = |key: &str| {
            entries
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, one)| one)
        };
        let file = string("file", get("file"))?.ok_or_else(|| wrong("file", "is required"))?;
        let reference = MediaReference::parse(file).map_err(|error| in_key("file", error))?;
        let words = |key| {
            let given = string(key, get(key))?.map(MediaText::new);
            given.transpose().map_err(|error| in_key(key, error))
        };
        let blank = matches!(get("alt"), Some(Written::Text(text)) if text.trim().is_empty());
        let alt = if blank { None } else { words("alt")? };
        let decorative = match get("decorative") {
            Some(Written::Boolean(value)) => *value,
            None => false,
            Some(_) => return Err(wrong("decorative", "must be `true` or `false`")),
        };
        let alt = match (alt, decorative) {
            (Some(_), true) => {
                return Err(wrong(
                    "decorative",
                    "cannot be `true` beside a text in `alt`",
                ));
            }
            (Some(text), false) => Alt::Text(text),
            (None, true) => Alt::Decorative,
            (None, false) => Alt::Missing,
        };
        let name = string("name", get("name"))?.map(ContentTitle::new);
        let medium = Self {
            reference,
            alt,
            caption: words("caption")?,
            name: name.transpose().map_err(|error| in_key("name", error))?,
            pixels: None,
        };
        match (get("width"), get("height")) {
            (None, None) => Ok(medium),
            (Some(Written::Integer(width)), Some(Written::Integer(height))) => {
                let number = |number: &i64| u64::try_from(*number).unwrap_or_default();
                PictureSize::new(number(width), number(height))
                    .ok_or_else(|| wrong("width", "must be from 1 to 65535, as must `height`"))
                    .and_then(|pixels| medium.with_pixels(pixels))
            }
            _ => Err(wrong("width", "needs a `height`, both whole numbers")),
        }
    }

    /// The medium with `alt`.
    #[must_use]
    pub fn with_alt(self, alt: Alt) -> Self {
        Self { alt, ..self }
    }

    /// The medium with `caption`.
    #[must_use]
    pub fn with_caption(self, caption: MediaText) -> Self {
        Self {
            caption: Some(caption),
            ..self
        }
    }

    /// The medium with `name`.
    #[must_use]
    pub fn with_name(self, name: ContentTitle) -> Self {
        Self {
            name: Some(name),
            ..self
        }
    }

    /// The medium with the width and height that its author gives.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::MediumKey`] for a file in `media/`, which says them itself.
    pub fn with_pixels(self, pixels: PictureSize) -> Result<Self, InvalidValue> {
        if matches!(self.reference, MediaReference::Local(_)) {
            Err(wrong(
                "width",
                "is not needed: WhisperCMS reads the width and height of a file in `media/`",
            ))
        } else {
            Ok(Self {
                pixels: Some(pixels),
                ..self
            })
        }
    }

    /// What is referenced.
    #[must_use]
    pub const fn reference(&self) -> &MediaReference {
        &self.reference
    }

    /// What it tells those who do not see it.
    #[must_use]
    pub const fn alt(&self) -> &Alt {
        &self.alt
    }

    /// What is shown beside the picture.
    #[must_use]
    pub const fn caption(&self) -> Option<&MediaText> {
        self.caption.as_ref()
    }

    /// What an attachment is called instead of the name of its file.
    #[must_use]
    pub const fn name(&self) -> Option<&ContentTitle> {
        self.name.as_ref()
    }

    /// The width and height that its author gives, which a file in `media/` never has.
    #[must_use]
    pub const fn pixels(&self) -> Option<PictureSize> {
        self.pixels
    }

    /// The width that its author gives.
    #[must_use]
    pub fn width(&self) -> Option<u16> {
        self.pixels.map(PictureSize::width)
    }

    /// The height that its author gives.
    #[must_use]
    pub fn height(&self) -> Option<u16> {
        self.pixels.map(PictureSize::height)
    }

    /// Whether it is taken as a picture in a field, which takes every sort: its ending says so, or it has
    /// no ending that is known and its author gave it a text or called it decorative.
    #[must_use]
    pub fn is_picture(&self) -> bool {
        match self.reference.sort() {
            Sort::Picture => true,
            Sort::Other => false,
            Sort::Unknown => self.alt != Alt::Missing,
        }
    }
}

/// The error of the key `key`, whose value has `error`.
fn in_key(key: &'static str, error: InvalidValue) -> InvalidValue {
    InvalidValue::MediumKey {
        key,
        problem: Box::new(error),
    }
}

/// The error of the key `key`, for `reason`.
fn wrong(key: &'static str, reason: &'static str) -> InvalidValue {
    in_key(key, InvalidValue::Malformed { reason })
}

/// The text of the key `key`, if it is given.
fn string<'a>(
    key: &'static str,
    written: Option<&Written<'a>>,
) -> Result<Option<&'a str>, InvalidValue> {
    match written {
        None => Ok(None),
        Some(Written::Text(text)) => Ok(Some(*text)),
        Some(_) => Err(wrong(key, "must be a string")),
    }
}

/// The pictures of an item in its author's order, at most 200. That each is a picture is checked with the
/// texts, as a mistake of the content.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Gallery(Vec<Medium>);

impl Gallery {
    /// The most pictures a gallery may have.
    pub const MAX: usize = 200;

    /// The gallery of `pictures`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] for more than [`Self::MAX`].
    pub fn new(pictures: Vec<Medium>) -> Result<Self, InvalidValue> {
        at_most(pictures, Self::MAX).map(Self)
    }

    /// The pictures, in order.
    #[must_use]
    pub fn media(&self) -> &[Medium] {
        &self.0
    }
}

/// What an item offers for download in its author's order, at most 50 files.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attachments(Vec<Medium>);

impl Attachments {
    /// The most attachments an item may have.
    pub const MAX: usize = 50;

    /// The attachments `files`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] for more than [`Self::MAX`].
    pub fn new(files: Vec<Medium>) -> Result<Self, InvalidValue> {
        at_most(files, Self::MAX).map(Self)
    }

    /// The attachments, in order.
    #[must_use]
    pub fn media(&self) -> &[Medium] {
        &self.0
    }
}

/// `media`, if they are not more than `max`.
fn at_most(media: Vec<Medium>, max: usize) -> Result<Vec<Medium>, InvalidValue> {
    if media.len() > max {
        Err(InvalidValue::TooMany { max })
    } else {
        Ok(media)
    }
}
