//! Splitting a content file into its front matter and body (research R4).

use crate::configuration::Position;
use crate::repository::READ_LIMIT;

use super::FrontMatterFormat;

/// The most bytes of front matter read: 64 KiB.
pub const MAX_FRONT_MATTER: usize = 64 * 1024;

/// The UTF-8 byte-order mark, which content files must not start with.
const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

/// A content file's parts. The opening line, `front_matter`, the closing line, and `body` are the
/// whole file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split<'a> {
    /// The format the opening line chose.
    pub format: FrontMatterFormat,
    /// The text between the delimiter lines.
    pub front_matter: &'a str,
    /// Everything after the closing line, exactly as written.
    pub body: &'a str,
    /// The line of the file on which `front_matter` starts.
    pub first_line: u32,
}

/// Why a file's front matter cannot be found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SplitError {
    /// The file is larger than `limit` bytes.
    #[error("the file is larger than {limit} bytes")]
    TooLarge {
        /// The most bytes allowed.
        limit: u64,
    },
    /// The file starts with a byte-order mark.
    #[error("the file starts with a byte-order mark; save it as UTF-8 without one")]
    ByteOrderMark,
    /// The file is not UTF-8.
    #[error("the file is not UTF-8 text")]
    NotUtf8 {
        /// Where the first invalid byte is.
        position: Position,
    },
    /// The first line is neither `+++` nor `---`.
    #[error(
        "the file does not start with front matter: a line `+++` (TOML) or `---` (YAML), the \
         fields, then the same line again"
    )]
    Missing,
    /// The front matter is never closed.
    #[error("the front matter is never closed; end it with a line `{}`", format.delimiter())]
    Unclosed {
        /// The format it was opened in.
        format: FrontMatterFormat,
    },
    /// The front matter is longer than `limit` bytes.
    #[error("the front matter is larger than {limit} bytes")]
    FrontMatterTooLarge {
        /// The most bytes allowed.
        limit: usize,
    },
}

/// Splits `bytes` into front matter and body. The first line must be `+++` or `---`, maybe with
/// trailing spaces or tabs; the front matter ends at the next line that is the same delimiter.
/// Lines end with LF or CRLF. Sizes are checked before anything is parsed.
///
/// ```
/// # use application::content::{split, FrontMatterFormat};
/// let parts = split(b"---\ntitle: Hi\n---\nBody\n").unwrap();
/// assert_eq!((parts.format, parts.front_matter, parts.body), (FrontMatterFormat::Yaml, "title: Hi\n", "Body\n"));
/// ```
///
/// # Errors
///
/// A [`SplitError`] naming what is wrong.
pub fn split(bytes: &[u8]) -> Result<Split<'_>, SplitError> {
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > READ_LIMIT {
        return Err(SplitError::TooLarge { limit: READ_LIMIT });
    }
    if bytes.starts_with(BYTE_ORDER_MARK) {
        return Err(SplitError::ByteOrderMark);
    }
    let text = std::str::from_utf8(bytes).map_err(|error| {
        let valid = String::from_utf8_lossy(bytes.get(..error.valid_up_to()).unwrap_or_default());
        SplitError::NotUtf8 {
            position: Position::at(&valid, valid.len()),
        }
    })?;
    let mut lines = text.split_inclusive('\n');
    let opening = lines.next().unwrap_or_default();
    let format = FrontMatterFormat::ALL
        .into_iter()
        .find(|format| content(opening) == format.delimiter())
        .ok_or(SplitError::Missing)?;
    let start = opening.len();
    let mut offset = start;
    for line in lines {
        if offset - start > MAX_FRONT_MATTER {
            break;
        }
        if content(line) == format.delimiter() {
            return Ok(Split {
                format,
                front_matter: text.get(start..offset).unwrap_or_default(),
                body: text.get(offset + line.len()..).unwrap_or_default(),
                first_line: 2,
            });
        }
        offset += line.len();
    }
    if offset - start > MAX_FRONT_MATTER {
        Err(SplitError::FrontMatterTooLarge {
            limit: MAX_FRONT_MATTER,
        })
    } else {
        Err(SplitError::Unclosed { format })
    }
}

/// A line without its ending and trailing spaces and tabs.
fn content(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
        .trim_end_matches([' ', '\t'])
}
