//! A feed without the long texts that `WhisperCMS` gave (specs/031-feeds research R11). They are most of a feed, and
//! known, so its parser need not read them.

use application::feeds::{FeedPlaces, Given};

/// The fewest bytes of a text that is worth leaving out.
const LONG: usize = 256;

/// The elements whose texts may be left out, whatever their namespace. No other part of a feed is made from them.
const TEXTS: [&str; 4] = ["encoded", "description", "content", "summary"];

/// How a character that is special in XML may be written.
const REFERENCES: [(&str, &str); 6] = [
    ("&lt;", "<"),
    ("&gt;", ">"),
    ("&amp;", "&"),
    ("&quot;", "\""),
    ("&#39;", "'"),
    ("&#13;", "\r"),
];

/// A feed without the texts that were left out.
pub(super) struct Short {
    /// What is left.
    pub text: String,
    /// Where a text was in it, and how many bytes that text has.
    left_out: Vec<(usize, usize)>,
}

/// `feed` without the long texts in it that were `given`, if there are any.
///
/// If what is left keeps to the rules, so does `feed`: each text was all that is between a `>` and a `</`. There
/// are no comments and no CDATA, so such a place is either in the text of an element, or in something that the
/// rules refuse. The converse does not hold.
pub(super) fn short(feed: &str, given: &Given) -> Option<Short> {
    let mut short = Short {
        text: String::new(),
        left_out: Vec::new(),
    };
    let mut done = 0;
    let mut tags = feed.match_indices('<').map(|(at, _)| at).peekable();
    while let Some(tag) = tags.next() {
        let next = tags.peek().copied().unwrap_or(feed.len());
        let part = feed.get(tag + 1..next).unwrap_or_default();
        if part.starts_with('!') {
            return None;
        }
        let ends = feed.get(next..).unwrap_or_default().starts_with("</");
        let text = part.split_once('>').filter(|(names, text)| {
            ends && text.len() >= LONG
                && is_text(names)
                && read(text).is_some_and(|text| given.gave_text(&text))
        });
        if let Some((_, text)) = text {
            let kept = feed.get(done..next - text.len()).unwrap_or_default();
            short.text.push_str(kept);
            short.left_out.push((short.text.len(), text.len()));
            done = next;
        }
    }
    short.text.push_str(feed.get(done..).unwrap_or_default());
    (done > 0).then_some(short)
}

/// Whether the tag with `names`, its own first, is of an element whose text may be left out.
fn is_text(names: &str) -> bool {
    let name = names.split_ascii_whitespace().next().unwrap_or_default();
    let local = name.rsplit(':').next().unwrap_or_default();
    TEXTS.contains(&local)
}

/// `text` as a reader finds it, if it is written as templates write it.
fn read(text: &str) -> Option<String> {
    let mut read = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = special(rest) {
        let (before, reference) = rest.split_at(at);
        read.push_str(before);
        rest = REFERENCES.iter().find_map(|(written, character)| {
            let rest = reference.strip_prefix(written)?;
            read.push_str(character);
            Some(rest)
        })?;
    }
    Some(read + rest)
}

/// Where the first `&`, `>`, or carriage return is in `text`. Only the first of them begins a reference.
///
/// It is most often a whole post, so many bytes are looked at together, with one comparison after the other: a
/// pattern of several bytes takes twelve times as long.
fn special(text: &str) -> Option<usize> {
    let is = |byte: u8, one: u8| u8::from(byte == one);
    let marks = |byte: u8| is(byte, b'&') | is(byte, b'>') | is(byte, b'\r');
    let marked = |part: &[u8; 32]| part.iter().fold(0, |any, byte| any | marks(*byte)) != 0;
    let (parts, _) = text.as_bytes().as_chunks();
    let plain = parts.iter().take_while(|part| !marked(part)).count() * 32;
    let rest = text.as_bytes().get(plain..).unwrap_or_default();
    rest.iter()
        .position(|byte| marks(*byte) != 0)
        .map(|at| plain + at)
}

impl Short {
    /// `places` of what is left as places of the feed.
    pub(super) fn whole(&self, mut places: FeedPlaces) -> FeedPlaces {
        // Something that was left out at a place comes before all there but the start of its text.
        let before = |place: usize| {
            let earlier = self.left_out.iter().take_while(|(at, _)| *at < place);
            place + earlier.map(|(_, size)| size).sum::<usize>()
        };
        let after = |place: usize| {
            let earlier = self.left_out.iter().take_while(|(at, _)| *at <= place);
            place + earlier.map(|(_, size)| size).sum::<usize>()
        };
        places.feed.at = after(places.feed.at);
        for entry in &mut places.entries {
            entry.elements.at = after(entry.elements.at);
            if let Some(text) = &mut entry.text {
                text.start = before(text.start);
                text.end = after(text.end);
            }
        }
        places
    }
}
