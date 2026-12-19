//! The files of the site's `media/` folder as visitors ask for them
//! (specs/018-server-runtime research R7): which file an address names, and as what type it is
//! delivered.

use std::fmt;

use unicode_normalization::UnicodeNormalization as _;

use crate::address::RequestPath;
use crate::repository::RepositoryPath;

/// The folder of the site's media, at the top of its repository and of its addresses.
const FOLDER: &str = "media";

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
            && segments.first().is_some_and(|first| first == FOLDER)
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
        let name = self.0.as_str().rsplit('/').next().unwrap_or_default();
        let extension = name
            .rsplit_once('.')
            .map_or_default(|(_, extension)| extension.to_ascii_lowercase());
        TYPES
            .iter()
            .find(|(extensions, ..)| extensions.contains(&extension.as_str()))
            .map_or(MediaType::UNKNOWN, |(_, name, runs_script)| MediaType {
                name,
                runs_script: *runs_script,
            })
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
    (&["json"], "application/json", false),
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
    (&["html", "htm"], "text/html; charset=utf-8", true),
    (&["xhtml", "xht"], "application/xhtml+xml", true),
    (&["xml", "xsl", "xslt"], "application/xml", true),
    (&["rss"], "application/rss+xml", true),
    (&["atom"], "application/atom+xml", true),
];
