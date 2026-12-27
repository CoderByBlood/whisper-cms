//! Where a link or image written in an item leads (specs/016-content-rendering research R6).

use std::ffi::OsStr;
use std::path::Path;

use super::ContentId;
use crate::address::{encode, unescape};
use crate::configuration::BaseAddress;
use crate::html::{AddressUse, absolute, plain};
use crate::media::{LibraryName, MediumName, after_library, is_mixed_up, library_in_body};
use crate::repository::RepositoryPath;

/// Where an address written in an item leads.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LinkTarget {
    /// An anchor of the item itself, with its `#`.
    Anchor(String),
    /// An address on the site, as written, starting with `/`.
    Site(String),
    /// An address elsewhere, as written.
    Elsewhere(String),
    /// A content file.
    ContentFile {
        /// Its path from the top of the repository, such as `content/pages/about.md`.
        path: RepositoryPath,
        /// The query and anchor written after it, such as `#team`.
        suffix: String,
    },
    /// A file in `media/`.
    Media {
        /// Its path from the top of the repository, such as `media/2026/soup.jpg`.
        path: RepositoryPath,
        /// The query and anchor written after it.
        suffix: String,
    },
    /// A medium with the service that the site gave a name (specs/037-media-references research R1).
    Library {
        /// The name of the source.
        source: LibraryName,
        /// The name of the medium with the service, decoded.
        name: MediumName,
        /// The anchor written after it, such as `#t=10`.
        suffix: String,
    },
}

/// Why an address written in an item leads nowhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum LinkError {
    /// A scheme that content may not use, or an address that starts with `//`.
    #[error("does not start with `https:`, `http:`, `mailto:`, or `tel:`")]
    Scheme,
    /// Something the page loads by itself from an `http:` address.
    #[error("must not use `http://` for what the page loads by itself")]
    Insecure,
    /// A user name or password in the address.
    #[error("must not contain a user name or password")]
    Credentials,
    /// A path that leaves both `content/` and `media/`.
    #[error("leads out of the folders `content/` and `media/`")]
    Outside,
    /// A relative path to something in `content/` that is not a content file.
    #[error("is a relative path that is neither a content file nor in `media/`")]
    NotAContentFile,
    /// An image, or something else the page loads, that is not a file in `media/`.
    #[error("must be a file in `media/` or an `https://` address")]
    NotMedia,
    /// What begins with `library:` and names no medium.
    #[error(
        "must be `library:`, the name that `site.toml` gives a source, `/`, and the name of the medium with the \
         service"
    )]
    Library,
    /// Not an address.
    #[error("is not a valid address")]
    Malformed,
}

/// The place `written`, decoded, names from the folder of `file`, as components from the top of
/// the repository, and whether it is written as a folder.
fn resolve(file: &str, written: &str) -> Result<(Vec<String>, bool), LinkError> {
    let mut parts: Vec<String> = file.split('/').map(str::to_owned).collect();
    parts.pop();
    let folder = written.ends_with(['/', '.']);
    for segment in written.strip_suffix('/').unwrap_or(written).split('/') {
        match unescape(segment)
            .map_err(|_| LinkError::Malformed)?
            .as_str()
        {
            "." => {}
            ".." => {
                parts.pop().ok_or(LinkError::Outside)?;
            }
            name => parts.push(crate::composed::composed(name)),
        }
    }
    Ok((parts, folder))
}

/// Whether `text` starts with a scheme, as in `https:`.
fn has_scheme(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    })
}

impl LinkTarget {
    /// Where `written`, an address in the content file of `item`, leads when it is `used` so. A
    /// relative path is read from that file's folder, percent-decoded and in Unicode composed
    /// form; whether the file exists is not checked.
    ///
    /// ```
    /// # use domain::content::{ContentId, ContentKind, ContentPath, LinkTarget};
    /// # use domain::html::AddressUse;
    /// let post = ContentId::new(ContentKind::Post, ContentPath::new("2026/hello")?);
    /// let target = LinkTarget::of(&post, "../../pages/about.md#team", AddressUse::Link);
    /// assert!(matches!(target, Ok(LinkTarget::ContentFile { path, suffix })
    ///     if path.as_str() == "content/pages/about.md" && suffix == "#team"));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The [`LinkError`] that says why it leads nowhere.
    pub fn of(item: &ContentId, written: &str, used: AddressUse) -> Result<Self, LinkError> {
        Self::in_file(&item.to_string(), written, used)
    }

    /// Where `written` leads as [`Self::of`] says, in `file`, whose path starts at the top of the repository: a
    /// pattern is no item (specs/036-content-components FR-020).
    ///
    /// # Errors
    ///
    /// The [`LinkError`] that says why it leads nowhere.
    pub fn in_file(file: &str, written: &str, used: AddressUse) -> Result<Self, LinkError> {
        let written = written.trim();
        if written.is_empty() || !plain(written) {
            return Err(LinkError::Malformed);
        }
        if written.starts_with('#') {
            return match used {
                AddressUse::Link => Ok(Self::Anchor(written.to_owned())),
                AddressUse::Load => Err(LinkError::NotMedia),
            };
        }
        if written.starts_with("//") {
            return Err(LinkError::Scheme);
        }
        if written.starts_with('/') {
            return Ok(Self::Site(written.to_owned()));
        }
        if is_mixed_up(written) {
            return Err(LinkError::Library);
        }
        if after_library(written).is_some() {
            return library_in_body(written)
                .map(|(source, name, suffix)| Self::Library {
                    source,
                    name,
                    suffix,
                })
                .ok_or(LinkError::Library);
        }
        if has_scheme(written) {
            return absolute(written, used).map(|()| Self::Elsewhere(written.to_owned()));
        }
        let end = written.find(['?', '#']).unwrap_or(written.len());
        let (path, suffix) = written.split_at(end);
        if path.is_empty() {
            return Err(LinkError::Malformed);
        }
        let (parts, folder) = resolve(file, path)?;
        let root = parts.first().map(String::as_str);
        let named = parts.len() > 1 && !folder;
        let path = RepositoryPath::new(parts.join("/"));
        match (root, used) {
            (Some("media"), _) if named => path
                .map(|path| Self::Media {
                    path,
                    suffix: suffix.to_owned(),
                })
                .map_err(|_| LinkError::Malformed),
            (Some("content"), _) => {
                let path = path.map_err(|_| LinkError::Malformed)?;
                let file = named && Path::new(path.as_str()).extension() == Some(OsStr::new("md"));
                match used {
                    AddressUse::Link if file => Ok(Self::ContentFile {
                        path,
                        suffix: suffix.to_owned(),
                    }),
                    AddressUse::Load if file => Err(LinkError::NotMedia),
                    _ => Err(LinkError::NotAContentFile),
                }
            }
            _ => Err(LinkError::Outside),
        }
    }

    /// The address of the file `path`, in `media/`, on a site at `base`, with `suffix` after it:
    /// below the base address, percent-encoded.
    #[must_use]
    pub fn media_address(path: &RepositoryPath, suffix: &str, base: &BaseAddress) -> String {
        Self::address_of(path.components(), suffix, base)
    }

    /// The address of a featured image, whose `path` is one inside `media/`, on a site at `base`.
    ///
    /// ```
    /// use domain::configuration::BaseAddress;
    /// use domain::content::LinkTarget;
    /// use domain::repository::RepositoryPath;
    ///
    /// let base = BaseAddress::parse("https://example.com/blog/").unwrap();
    /// let path = RepositoryPath::new("2026/a b.jpg").unwrap();
    /// assert_eq!(LinkTarget::image_address(&path, &base), "/blog/media/2026/a%20b.jpg");
    /// ```
    #[must_use]
    pub fn image_address(path: &RepositoryPath, base: &BaseAddress) -> String {
        let parts = std::iter::once("media").chain(path.components());
        Self::address_of(parts, "", base)
    }

    /// The address of `parts` below `base`, with `suffix` after it.
    fn address_of<'a>(
        parts: impl Iterator<Item = &'a str>,
        suffix: &str,
        base: &BaseAddress,
    ) -> String {
        let mut address = base.path().to_owned();
        for (index, part) in parts.enumerate() {
            if index > 0 {
                address.push('/');
            }
            encode(part, &mut address);
        }
        address.push_str(suffix);
        address
    }
}
