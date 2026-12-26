//! The text of HTML, for an excerpt (specs/025-theme-runtime research R6).

use super::RenderedContent;

/// The characters that a sanitizer writes as entities.
const ENTITIES: [(&str, &str); 5] = [
    ("&amp;", "&"),
    ("&lt;", "<"),
    ("&gt;", ">"),
    ("&quot;", "\""),
    ("&nbsp;", "\u{A0}"),
];

/// About how many bytes a piece of text has at most, so that who wants only the first words does not
/// look for the end of a long paragraph.
const LONGEST_TEXT: usize = 1_024;

/// A piece of HTML, as readers see it.
enum Piece<'a> {
    /// Text, or a space where a tag divides words.
    Text(&'a str),
    /// The description of an image, as it is written.
    Description(&'a str),
}

/// The pieces of `html`, which a sanitizer has written.
fn pieces(html: &str) -> impl Iterator<Item = Piece<'_>> {
    let mut rest = html;
    std::iter::from_fn(move || {
        let first = rest.chars().next()?;
        let mut entities = ENTITIES.iter().filter(|_| first == '&');
        let entity = entities.find(|(name, _)| rest.starts_with(name));
        let (piece, length) = if first == '<' {
            let length = tag(rest);
            let written = rest.get(..length).unwrap_or_default();
            let divides = if is_inline(written) { "" } else { " " };
            let piece = description(written).map_or(Piece::Text(divides), Piece::Description);
            (piece, length)
        } else if let Some((name, character)) = entity {
            (Piece::Text(character), name.len())
        } else {
            // An `&` that begins no entity is one.
            let ends = |(at, byte): &(usize, u8)| {
                matches!(byte, b'<' | b'&') || *at >= LONGEST_TEXT && rest.is_char_boundary(*at)
            };
            let next = rest.bytes().enumerate().skip(1).find(ends);
            let length = next.map_or(rest.len(), |(at, _)| at);
            (Piece::Text(rest.get(..length).unwrap_or_default()), length)
        };
        rest = rest.get(length..).unwrap_or_default();
        Some(piece)
    })
}

impl RenderedContent {
    /// The first `most` words of the text, without markup, each one space apart, and `…` after them
    /// when there are more. It is plain text, and has to be escaped wherever it is shown.
    ///
    /// ```
    /// use domain::html::RenderedContent;
    ///
    /// let html = "<h1>Rust &amp; <em>W</em>asm</h1><p title=\"a > b\">Two  worlds</p>".to_owned();
    /// let content = RenderedContent { html, outline: Vec::new(), uses: Vec::new() };
    /// assert_eq!(content.first_words(9), "Rust & Wasm Two worlds");
    /// assert_eq!(content.first_words(2), "Rust &…");
    /// ```
    #[must_use]
    pub fn first_words(&self, most: usize) -> String {
        let mut words = String::new();
        let mut begun = 0;
        let mut within = false;
        let texts = pieces(&self.html).filter_map(|piece| match piece {
            Piece::Text(text) => Some(text),
            Piece::Description(_) => None,
        });
        // A list has many excerpts, and a text may be one long piece: nothing is read after the word
        // that tells that there are more.
        for character in texts.flat_map(str::chars) {
            if character.is_whitespace() {
                within = false;
                continue;
            }
            if !within {
                if begun == most {
                    words.push('…');
                    break;
                }
                if begun > 0 {
                    words.push(' ');
                }
                begun += 1;
                within = true;
            }
            words.push(character);
        }
        words
    }

    /// The whole text, without markup, with the descriptions of images: what a search finds
    /// (specs/030-site-search research R6). Its words are apart, but not evenly.
    ///
    /// ```
    /// use domain::html::RenderedContent;
    ///
    /// let html = "<p>Two <b>b</b>oats<img src=\"a.jpg\" alt=\"at &lt;sea&gt;\"></p>".to_owned();
    /// let text = RenderedContent { html, outline: Vec::new(), uses: Vec::new() }.text();
    /// assert_eq!(text.split_whitespace().collect::<Vec<_>>(), ["Two", "boats", "at", "<sea>"]);
    /// ```
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = String::new();
        for piece in pieces(&self.html) {
            match piece {
                Piece::Text(piece) => text.push_str(piece),
                Piece::Description(written) => {
                    text.push(' ');
                    text.extend(pieces(written).map(|piece| match piece {
                        Piece::Text(piece) | Piece::Description(piece) => piece,
                    }));
                    text.push(' ');
                }
            }
        }
        text
    }
}

/// The description in `tag`, if it is one of an image that has one.
fn description(tag: &str) -> Option<&str> {
    // Between quotes is a value, and before it the name that it is of.
    let mut parts = tag.strip_prefix("<img")?.split('"');
    std::iter::from_fn(|| parts.next().zip(parts.next()))
        .find(|(name, _)| name.trim_start() == "alt=")
        .map(|(_, value)| value)
}

/// The length of the tag that `html` begins with: to the first `>` outside a quoted value.
pub(super) fn tag(html: &str) -> usize {
    let mut quoted = false;
    html.find(|character| {
        quoted ^= character == '"';
        character == '>' && !quoted
    })
    .map_or(html.len(), |at| at + 1)
}

/// Whether `tag` is one of an element that is part of a line of text: such tags do not divide words.
fn is_inline(tag: &str) -> bool {
    let name = tag.trim_start_matches(['<', '/']);
    let ends = name.bytes().position(|byte| !byte.is_ascii_alphanumeric());
    let name = ends.and_then(|end| name.get(..end)).unwrap_or(name);
    matches!(
        name,
        "a" | "abbr"
            | "b"
            | "bdi"
            | "bdo"
            | "cite"
            | "code"
            | "data"
            | "del"
            | "dfn"
            | "em"
            | "i"
            | "ins"
            | "kbd"
            | "mark"
            | "q"
            | "s"
            | "samp"
            | "small"
            | "span"
            | "strong"
            | "sub"
            | "sup"
            | "u"
            | "var"
    )
}
