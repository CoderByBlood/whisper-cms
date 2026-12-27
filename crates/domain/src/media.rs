//! The files that visitors ask for: those of the site's `media/` folder
//! (specs/018-server-runtime research R7) and a theme's assets. Which file an address names, and as
//! what type it is delivered. And the media that content references, in that folder or with a service
//! (specs/037-media-references).

use std::fmt;

mod form;
mod library;
mod medium;
mod provider;
mod reference;
mod turned;

pub use form::{AddressFault, AddressForm, AddressOf, AddressProblem, SourceValue};
pub use library::{Library, MediaPlugin, NotUsable, Shown, Variant};
pub use medium::{Alt, Attachments, Gallery, LocalFacts, MediaText, Medium, PictureSize};
pub use provider::{
    LibrarySource, LibrarySources, MediaHosts, MediaProvider, ProviderValues, Widths,
    WrittenVariants,
};
pub use reference::{LibraryName, MediaReference, MediumName, Sort};
pub(crate) use reference::{after_library, https, is_mixed_up, library_in_body};
pub use turned::turned;

use unicode_normalization::UnicodeNormalization as _;

use crate::address::RequestPath;
use crate::extension::EXTENSIONS_DIRECTORY;
use crate::policy::ExtensionId;
use crate::repository::RepositoryPath;
use crate::theme::AssetPath;

/// The folder of the site's media, at the top of its repository and of its addresses.
pub const MEDIA_DIRECTORY: &str = "media";

/// The path of a file below `media/` that visitors may ask for: no part of it starts with `.`, so
/// files that tools keep for themselves are never delivered.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MediaPath(RepositoryPath);

impl MediaPath {
    /// The file that `request` asks for, if it is an address below `/media/` that a file can have.
    /// An address that ends in `/` names no file. Whether the file exists is not checked.
    ///
    /// ```
    /// # use domain::address::RequestPath;
    /// # use domain::configuration::BaseAddress;
    /// # use domain::media::MediaPath;
    /// let blog = BaseAddress::parse("https://example.com/blog/")?;
    /// let file = |request| MediaPath::of(&RequestPath::parse(request, &blog).ok()?);
    /// assert_eq!(
    ///     file("/blog/media/2026/caf%C3%A9.jpg").map(|path| path.to_string()),
    ///     Some("media/2026/café.jpg".to_owned())
    /// );
    /// assert_eq!(file("/blog/media/.gitignore"), None);
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn of(request: &RequestPath) -> Option<Self> {
        let segments = request.segments();
        let named = segments.len() > 1
            && segments
                .first()
                .is_some_and(|first| first == MEDIA_DIRECTORY)
            && !request.ends_in_slash()
            && !segments.iter().any(|segment| segment.starts_with('.'));
        if named {
            RepositoryPath::new(segments.join("/")).ok().map(Self)
        } else {
            None
        }
    }

    /// Its path from the top of the repository.
    #[must_use]
    pub const fn path(&self) -> &RepositoryPath {
        &self.0
    }

    /// The type it is delivered as, by its name's extension.
    #[must_use]
    pub fn media_type(&self) -> MediaType {
        MediaType::of(self.0.as_str()).unwrap_or(MediaType::UNKNOWN)
    }
}

/// The path of a file that visitors may ask for, from the top of the repository: one below `media/`, or
/// an asset of a theme. Nothing else in the repository can be named.
///
/// ```
/// use domain::extension::PackagePath;
/// use domain::media::ServedPath;
/// use domain::policy::ExtensionId;
/// use domain::theme::AssetPath;
///
/// let theme = ExtensionId::parse("acme/plain")?;
/// let css = AssetPath::of(&PackagePath::new("assets/site.css")?);
/// let css = css.and_then(|path| ServedPath::asset(&theme, &path));
/// assert_eq!(
///     css.map(|path| path.to_string()),
///     Some("extensions/acme/plain/assets/site.css".to_owned())
/// );
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ServedPath(RepositoryPath);

impl ServedPath {
    /// That of the asset `path` of `theme`.
    #[must_use]
    pub fn asset(theme: &ExtensionId, path: &AssetPath) -> Option<Self> {
        let path = format!("{EXTENSIONS_DIRECTORY}/{theme}/{}", path.path());
        RepositoryPath::new(path).ok().map(Self)
    }

    /// Its path from the top of the repository.
    #[must_use]
    pub const fn path(&self) -> &RepositoryPath {
        &self.0
    }
}

impl From<MediaPath> for ServedPath {
    fn from(path: MediaPath) -> Self {
        Self(path.0)
    }
}

impl fmt::Display for ServedPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}

impl fmt::Display for MediaPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}

/// Whether `written`, a name in the repository, is the one that an address calls `asked`. The names in
/// an address are always composed, and a file's may write an accent as a character of its own.
///
/// ```
/// use domain::media::same_name;
/// assert!(same_name("cafe\u{301}.jpg", "caf\u{e9}.jpg"));
/// assert!(!same_name("cafe.jpg", "caf\u{e9}.jpg"));
/// ```
#[must_use]
pub fn same_name(written: &str, asked: &str) -> bool {
    written.nfc().eq(asked.chars())
}

/// The type a file is delivered as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MediaType {
    name: &'static str,
    runs_script: bool,
}

impl MediaType {
    /// A file of which nothing is known: browsers save it and do not show it.
    pub const UNKNOWN: Self = Self {
        name: "application/octet-stream",
        runs_script: false,
    };

    /// The type of a file at `path`, by its name's extension, if that is known.
    fn of(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or_default();
        let extension = name
            .rsplit_once('.')
            .map_or_default(|(_, extension)| extension.to_ascii_lowercase());
        TYPES
            .iter()
            .find(|(extensions, ..)| extensions.contains(&extension.as_str()))
            .map(|(_, name, runs_script)| Self {
                name,
                runs_script: *runs_script,
            })
    }

    /// The type of a theme's asset at `path`, by its name's extension: every known one but HTML, which
    /// themes make with templates. `None` for any other.
    #[must_use]
    pub fn of_asset(path: &str) -> Option<Self> {
        Self::of(path).filter(|found| !HTML.contains(&found.name))
    }

    /// Its name, as HTTP writes it.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Whether a browser that shows such a file by itself could run script in it, as if a page of
    /// the site had it.
    #[must_use]
    pub const fn runs_script(&self) -> bool {
        self.runs_script
    }
}

/// The types of whole pages.
const HTML: [&str; 2] = ["text/html; charset=utf-8", "application/xhtml+xml"];

/// The types files are delivered as: their extensions in lowercase, the type, and whether a browser
/// could run script in it.
const TYPES: &[(&[&str], &str, bool)] = &[
    // Images.
    (&["jpg", "jpeg", "jfif"], "image/jpeg", false),
    (&["png"], "image/png", false),
    (&["gif"], "image/gif", false),
    (&["webp"], "image/webp", false),
    (&["avif"], "image/avif", false),
    (&["apng"], "image/apng", false),
    (&["bmp"], "image/bmp", false),
    (&["ico"], "image/x-icon", false),
    (&["tif", "tiff"], "image/tiff", false),
    (&["heic"], "image/heic", false),
    (&["svg"], "image/svg+xml", true),
    // Sound.
    (&["mp3"], "audio/mpeg", false),
    (&["m4a"], "audio/mp4", false),
    (&["aac"], "audio/aac", false),
    (&["oga", "ogg", "opus"], "audio/ogg", false),
    (&["wav"], "audio/wav", false),
    (&["flac"], "audio/flac", false),
    (&["weba"], "audio/webm", false),
    // Video.
    (&["mp4", "m4v"], "video/mp4", false),
    (&["webm"], "video/webm", false),
    (&["ogv"], "video/ogg", false),
    (&["mov"], "video/quicktime", false),
    (&["vtt"], "text/vtt; charset=utf-8", false),
    // Fonts.
    (&["woff"], "font/woff", false),
    (&["woff2"], "font/woff2", false),
    (&["ttf"], "font/ttf", false),
    (&["otf"], "font/otf", false),
    // Documents.
    (&["pdf"], "application/pdf", false),
    (&["txt"], "text/plain; charset=utf-8", false),
    (&["md"], "text/markdown; charset=utf-8", false),
    (&["csv"], "text/csv; charset=utf-8", false),
    (&["ics"], "text/calendar; charset=utf-8", false),
    (&["json", "map"], "application/json", false),
    (&["epub"], "application/epub+zip", false),
    (&["rtf"], "application/rtf", false),
    (&["doc"], "application/msword", false),
    (
        &["docx"],
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        false,
    ),
    (&["xls"], "application/vnd.ms-excel", false),
    (
        &["xlsx"],
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        false,
    ),
    (&["ppt"], "application/vnd.ms-powerpoint", false),
    (
        &["pptx"],
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        false,
    ),
    (&["odt"], "application/vnd.oasis.opendocument.text", false),
    (
        &["ods"],
        "application/vnd.oasis.opendocument.spreadsheet",
        false,
    ),
    (
        &["odp"],
        "application/vnd.oasis.opendocument.presentation",
        false,
    ),
    // Archives.
    (&["zip"], "application/zip", false),
    (&["gz"], "application/gzip", false),
    (&["7z"], "application/x-7z-compressed", false),
    (&["tar"], "application/x-tar", false),
    // What pages are made of.
    (&["css"], "text/css; charset=utf-8", false),
    (&["js", "mjs"], "text/javascript; charset=utf-8", false),
    (&["wasm"], "application/wasm", false),
    (&["webmanifest"], "application/manifest+json", false),
    (&["html", "htm"], "text/html; charset=utf-8", true),
    (&["xhtml", "xht"], "application/xhtml+xml", true),
    (&["xml", "xsl", "xslt"], "application/xml", true),
    (&["rss"], "application/rss+xml", true),
    (&["atom"], "application/atom+xml", true),
];
