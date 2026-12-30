//! What the texts of a feed are made of (specs/031-feeds contracts/host-interface.md).

use std::borrow::Cow;

use jiff::Timestamp;
use jiff::fmt::rfc2822::DateTimeParser;

use super::FeedFormat;

impl FeedFormat {
    /// Whether `text` is a date as this format needs it: in RSS that of RFC 822 with a year of four
    /// digits, and in Atom that of RFC 3339.
    ///
    /// ```
    /// use domain::feed::FeedFormat;
    ///
    /// assert!(FeedFormat::Rss.reads_date("Sun, 20 Dec 2026 08:00:00 +0000"));
    /// assert!(!FeedFormat::Rss.reads_date("Sun, 20 Dec 26 08:00:00 +0000"));
    /// assert!(FeedFormat::Atom.reads_date("2026-12-20T08:00:00Z"));
    /// assert!(!FeedFormat::Atom.reads_date("2026-12-20"));
    /// ```
    #[must_use]
    pub fn reads_date(self, text: &str) -> bool {
        match self {
            Self::Rss => {
                let year = |part: &str| part.len() == 4 && part.bytes().all(|b| b.is_ascii_digit());
                !text.contains('(')
                    && text.split_ascii_whitespace().any(year)
                    && DateTimeParser::new().parse_timestamp(text).is_ok()
            }
            Self::Atom => {
                let has = |at: usize, wanted: &str| text.get(at..=at) == Some(wanted);
                let zone = text.len().saturating_sub(3);
                has(10, "T")
                    && has(16, ":")
                    && (text.ends_with('Z') || has(zone, ":"))
                    && text
                        .bytes()
                        .all(|b| b.is_ascii_digit() || b"-+:.TZ".contains(&b))
                    && text.parse::<Timestamp>().is_ok()
            }
        }
    }
}

/// Whether `address` can be read without the page that it is on, as in a feed: it begins with
/// `http://`, `https://`, or `mailto:`, and has no spaces.
///
/// ```
/// use domain::feed::is_whole;
///
/// assert!(is_whole("https://example.com/a/"));
/// assert!(!is_whole("/a/"));
/// assert!(!is_whole("javascript:alert(1)"));
/// ```
#[must_use]
pub fn is_whole(address: &str) -> bool {
    let rest = ["http://", "https://", "mailto:"]
        .iter()
        .find_map(|scheme| {
            let (start, rest) = address.split_at_checked(scheme.len())?;
            start.eq_ignore_ascii_case(scheme).then_some(rest)
        });
    rest.is_some_and(|rest| !rest.is_empty())
        && !address.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// How many bytes `text` has once it is escaped in a feed, as templates that make XML write it.
///
/// ```
/// use domain::feed::xml_length;
///
/// assert_eq!(xml_length("a<é\u{0}"), "a&lt;é".len());
/// ```
#[must_use]
pub fn xml_length(text: &str) -> usize {
    let text = in_xml(text);
    let when = |held: bool, more: u8| if held { more } else { 0 };
    let more = |byte: u8| {
        when(matches!(byte, b'<' | b'>'), 3)
            + when(matches!(byte, b'&' | b'\'' | b'\r'), 4)
            + when(byte == b'"', 5)
    };
    // A feed has whole posts. The sum of a part fits into a byte, so the processor adds up many at once.
    let of = |part: &[u8; 32]| usize::from(part.iter().fold(0, |all, byte| all + more(*byte)));
    let (parts, last) = text.as_bytes().as_chunks();
    let last = last.iter().map(|byte| usize::from(more(*byte)));
    text.len() + parts.iter().map(of).sum::<usize>() + last.sum::<usize>()
}

/// `text` as it is written in XML, in a text or in an attribute, without the characters that XML cannot hold.
///
/// ```
/// use domain::feed::{escape_xml, xml_length};
///
/// let text = "a<b & \"c\"\u{0}";
/// assert_eq!(escape_xml(text), "a&lt;b &amp; &quot;c&quot;");
/// assert_eq!(escape_xml(text).len(), xml_length(text));
/// ```
#[must_use]
pub fn escape_xml(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '<' => written.push_str("&lt;"),
            '>' => written.push_str("&gt;"),
            '&' => written.push_str("&amp;"),
            '\'' => written.push_str("&#39;"),
            '\r' => written.push_str("&#13;"),
            '"' => written.push_str("&quot;"),
            other if is_xml(other) => written.push(other),
            _ => {}
        }
    }
    written
}

/// Whether XML can hold `character`, written as it is or as a reference.
#[must_use]
pub const fn is_xml(character: char) -> bool {
    !matches!(
        character,
        '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}'
    )
}

/// Whether all of `text` can be in XML for sure: a feed has whole posts, so this looks at bytes, of which
/// 0xEF begins, among others, the characters above that XML cannot hold.
fn is_plain(text: &str) -> bool {
    let good = |byte: u8| (byte != 0xEF) & ((byte >= b' ') | matches!(byte, b'\t' | b'\n' | b'\r'));
    // Without a way out in each part, the processor looks at many bytes at once.
    let of = |part: &[u8; 64]| part.iter().fold(true, |all, byte| all & good(*byte));
    let (parts, last) = text.as_bytes().as_chunks();
    parts.iter().all(of) && last.iter().all(|byte| good(*byte))
}

/// `text` as a reader finds it in XML: without the characters that XML cannot hold.
///
/// ```
/// use domain::feed::in_xml;
///
/// assert_eq!(in_xml("a\u{0}b\n"), "ab\n");
/// ```
#[must_use]
pub fn in_xml(text: &str) -> Cow<'_, str> {
    if is_plain(text) || text.chars().all(is_xml) {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(
            text.chars()
                .filter(|character| is_xml(*character))
                .collect(),
        )
    }
}
