//! References to media (specs/037-media-references research R1): a file in `media/`, a medium with a
//! service that the site gave a name, or an address elsewhere.

use std::fmt;

use super::{MEDIA_DIRECTORY, MediaType};
use crate::address::unescape;
use crate::composed::composed;
use crate::configuration::InvalidValue;
use crate::repository::RepositoryPath;

/// What a reference to a medium with a service begins with. No name in a repository has a colon, so it
/// can never be a file in `media/`.
const LIBRARY: &str = "library:";

/// The most characters an address may have.
const MAX_ADDRESS: usize = 2048;

/// The name that a site gives a source of media, such as `photos` in `library:photos/2026/soup.jpg`: 1–32
/// lowercase ASCII letters, digits, and `-`, a letter first and no `-` at the end.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LibraryName(String);

impl LibraryName {
    /// The most characters a name may have.
    pub const MAX: usize = 32;

    /// Checks a name.
    ///
    /// ```
    /// use domain::media::LibraryName;
    ///
    /// assert_eq!(LibraryName::new("photos")?.as_str(), "photos");
    /// assert!(LibraryName::new("Photos").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for a name that breaks a rule.
    pub fn new(name: &str) -> Result<Self, InvalidValue> {
        let right = name.starts_with(|c: char| c.is_ascii_lowercase())
            && !name.ends_with('-')
            && name.len() <= Self::MAX
            && { name.bytes() }.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if right {
            Ok(Self(name.to_owned()))
        } else {
            Err(InvalidValue::Malformed {
                reason: "must be 1 to 32 small letters `a` to `z`, digits, and `-`, a letter first and no `-` at the end",
            })
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LibraryName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a service calls a medium, such as `2026/soup.jpg`: 1–1,024 bytes of parts between `/`, none of them
/// empty, `.`, or `..`, without `\` and control characters. It is kept as it was written, as a service may
/// tell two ways of writing an accent apart.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MediumName(String);

impl MediumName {
    /// The most bytes a name may have.
    pub const MAX: usize = 1024;

    /// Checks a name.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`], or [`InvalidValue::Malformed`] for a name that breaks another rule.
    pub fn new(name: &str) -> Result<Self, InvalidValue> {
        let part = |part: &str| !matches!(part, "" | "." | "..");
        if name.len() > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: name.len(),
            })
        } else if name.split('/').all(part) && !name.contains(|c: char| c.is_control() || c == '\\')
        {
            Ok(Self(name.to_owned()))
        } else {
            Err(InvalidValue::Malformed {
                reason: "must have parts between `/`, none of them empty, `.`, or `..`, without `\\` and control characters",
            })
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a medium is: every place of a site that names one has this. It keeps what was written, and whether
/// there is a medium is not checked.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MediaReference {
    /// A file in the folder `media/`, with its path from there, such as `2026/soup.jpg`.
    Local(RepositoryPath),
    /// A medium with the service that the site gave a name, such as `library:photos/2026/soup.jpg`.
    Library(LibraryName, MediumName),
    /// An `https` address without a user name or password.
    Address(String),
}

impl MediaReference {
    /// Reads a reference as front matter and settings have it.
    ///
    /// ```
    /// use domain::media::MediaReference;
    ///
    /// let read = |text| MediaReference::parse(text);
    /// assert!(matches!(read("2026/soup.jpg")?, MediaReference::Local(_)));
    /// assert!(matches!(read("library:photos/2026/soup.jpg")?, MediaReference::Library(..)));
    /// assert!(matches!(read("https://example.com/soup.jpg")?, MediaReference::Address(_)));
    /// assert!(read("../soup.jpg").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// For what begins with `library:` or `media:`, [`InvalidValue::LibraryMedium`]; for a text with `://` in it, those of
    /// an address: [`InvalidValue::TooLong`], [`InvalidValue::Scheme`], [`InvalidValue::Credentials`], or
    /// [`InvalidValue::Media`]; and for every other, those of [`RepositoryPath::new`].
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        if is_mixed_up(text) {
            Err(InvalidValue::LibraryMedium)
        } else if let Some(rest) = after_library(text) {
            library(rest, text.starts_with(LIBRARY))
                .map(|(source, name)| Self::Library(source, name))
                .ok_or(InvalidValue::LibraryMedium)
        } else if text.contains("://") {
            https(text).map(|()| Self::Address(text.to_owned()))
        } else {
            RepositoryPath::new(text).map(Self::Local)
        }
    }

    /// The path of the file in `media/` that it names, from the top of the repository and with composed accents, as
    /// the links of a body have it. `None` for a medium that is elsewhere.
    ///
    /// ```
    /// use domain::media::MediaReference;
    ///
    /// let file = MediaReference::parse("2026/soup.jpg")?.file();
    /// assert_eq!(file.map(|path| path.to_string()).as_deref(), Some("media/2026/soup.jpg"));
    /// assert_eq!(MediaReference::parse("library:photos/soup.jpg")?.file(), None);
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn file(&self) -> Option<RepositoryPath> {
        match self {
            Self::Local(path) => {
                let path = composed(&format!("{MEDIA_DIRECTORY}/{path}"));
                RepositoryPath::new(path).ok()
            }
            Self::Library(..) | Self::Address(_) => None,
        }
    }

    /// The last part of its name, without the query of an address.
    #[must_use]
    pub fn file_name(&self) -> &str {
        let name = match self {
            Self::Local(path) => path.as_str(),
            Self::Library(_, name) => name.as_str(),
            Self::Address(address) => {
                let end = address.find(['?', '#']).unwrap_or(address.len());
                let path = address.get(..end).unwrap_or_default();
                let below = path.split_once("://").map_or(path, |(_, below)| below);
                below.split_once('/').map_or("", |(_, path)| path)
            }
        };
        name.rsplit('/').next().unwrap_or_default()
    }

    /// The type that its name's ending says, if that is known.
    #[must_use]
    pub fn media_type(&self) -> Option<MediaType> {
        MediaType::of(self.file_name())
    }

    /// The sort that its name's ending says.
    #[must_use]
    pub fn sort(&self) -> Sort {
        Sort::of(self.file_name())
    }
}

impl fmt::Display for MediaReference {
    /// The reference as it was written.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Local(path) => f.write_str(path.as_str()),
            Self::Library(source, name) => write!(f, "{LIBRARY}{source}/{}", name.as_str()),
            Self::Address(address) => f.write_str(address),
        }
    }
}

/// What a medium is, as far as its place asks for it (specs/037-media-references research R3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
    /// A picture.
    Picture,
    /// A sound, a video, a document, or another known file that is no picture.
    Other,
    /// The name has no ending that is known, as the names of many services.
    Unknown,
}

impl Sort {
    /// What `name` is, by its ending.
    ///
    /// ```
    /// use domain::media::Sort;
    ///
    /// assert_eq!(Sort::of("2026/soup.JPG"), Sort::Picture);
    /// assert_eq!(Sort::of("interview.mp3"), Sort::Other);
    /// assert_eq!(Sort::of("a1b2c3"), Sort::Unknown);
    /// ```
    #[must_use]
    pub fn of(name: &str) -> Self {
        match MediaType::of(name) {
            Some(found) if found.name().starts_with("image/") => Self::Picture,
            Some(_) => Self::Other,
            None => Self::Unknown,
        }
    }
}

/// Whether `text` begins with `media:`, as if that were the word for a medium with a service.
pub(crate) fn is_mixed_up(text: &str) -> bool {
    let begins = text.split_once(':');
    begins.is_some_and(|(begins, _)| begins.eq_ignore_ascii_case(MEDIA_DIRECTORY))
}

/// What follows `library:` in `text`, in letters of any size, if it begins so.
pub(crate) fn after_library(text: &str) -> Option<&str> {
    text.split_at_checked(LIBRARY.len())
        .filter(|(begins, _)| begins.eq_ignore_ascii_case(LIBRARY))
        .map(|(_, rest)| rest)
}

/// The medium that `rest`, what follows `library:`, names, if `begins_right`.
fn library(rest: &str, begins_right: bool) -> Option<(LibraryName, MediumName)> {
    let (source, name) = rest.split_once('/').filter(|_| begins_right)?;
    LibraryName::new(source)
        .ok()
        .zip(MediumName::new(name).ok())
}

/// The source, the name, and what follows it, such as `#t=10`, that `written`, an address in a body that
/// begins with `library:`, has. The name is percent-decoded, and a query belongs to the service.
pub(crate) fn library_in_body(written: &str) -> Option<(LibraryName, MediumName, String)> {
    let (path, suffix) = written.split_at(written.find('#').unwrap_or(written.len()));
    if path.contains('?') {
        return None;
    }
    let parts = path.split('/').map(unescape).collect::<Result<Vec<_>, _>>();
    let path = parts.ok()?.join("/");
    after_library(&path)
        .and_then(|rest| library(rest, path.starts_with(LIBRARY)))
        .map(|(source, name)| (source, name, suffix.to_owned()))
}

/// Whether `text` is an `https` address without a user name or password.
pub(crate) fn https(text: &str) -> Result<(), InvalidValue> {
    let length = text.chars().count();
    let plain = text.trim() == text && !text.contains(char::is_control);
    match url::Url::parse(text) {
        _ if length > MAX_ADDRESS => Err(InvalidValue::TooLong {
            max: MAX_ADDRESS,
            found: length,
        }),
        Ok(address) if plain && address.scheme() != "https" => Err(InvalidValue::Scheme {
            allowed: &["https"],
        }),
        Ok(address)
            if plain && (!address.username().is_empty() || address.password().is_some()) =>
        {
            Err(InvalidValue::Credentials)
        }
        Ok(_) if plain => Ok(()),
        _ => Err(InvalidValue::Media),
    }
}
