//! The text of HTML, for an excerpt (specs/025-theme-runtime research R6).

use super::RenderedContent;

/// The elements that are part of a line of text: their tags do not divide words.
const INLINE: [&str; 25] = [
    "a", "abbr", "b", "bdi", "bdo", "cite", "code", "data", "del", "dfn", "em", "i", "ins", "kbd",
    "mark", "q", "s", "samp", "small", "span", "strong", "sub", "sup", "u", "var",
];

/// The characters that a sanitizer writes as entities.
const ENTITIES: [(&str, char); 5] = [
    ("&amp;", '&'),
    ("&lt;", '<'),
    ("&gt;", '>'),
    ("&quot;", '"'),
    ("&nbsp;", ' '),
];

impl RenderedContent {
    /// The first `most` words of the text, without markup, each one space apart, and `…` after them
    /// when there are more. It is plain text, and has to be escaped wherever it is shown.
    ///
    /// ```
    /// use domain::html::RenderedContent;
    ///
    /// let html = "<h1>Rust &amp; <em>W</em>asm</h1><p title=\"a > b\">Two  worlds</p>".to_owned();
    /// let content = RenderedContent { html, outline: Vec::new() };
    /// assert_eq!(content.first_words(9), "Rust & Wasm Two worlds");
    /// assert_eq!(content.first_words(2), "Rust &…");
    /// ```
    #[must_use]
    pub fn first_words(&self, most: usize) -> String {
        let mut words: Vec<String> = Vec::new();
        let mut word = String::new();
        let mut rest = self.html.as_str();
        // One word more than wanted tells that there are more.
        while words.len() <= most {
            let Some(first) = rest.chars().next() else {
                break;
            };
            let entity = ENTITIES.iter().find(|(name, _)| rest.starts_with(name));
            let (character, length) = if first == '<' {
                let length = tag(rest);
                let divides = !is_inline(rest.get(..length).unwrap_or_default());
                (divides.then_some(' '), length)
            } else if let Some((name, character)) = entity {
                (Some(*character), name.len())
            } else {
                (Some(first), first.len_utf8())
            };
            rest = rest.get(length..).unwrap_or_default();
            match character {
                Some(space) if space.is_whitespace() => end(&mut word, &mut words),
                Some(character) => word.push(character),
                None => {}
            }
        }
        end(&mut word, &mut words);
        let more = words.len() > most;
        words.truncate(most);
        words.join(" ") + if more { "…" } else { "" }
    }
}

/// Moves `word`, if there is one, to `words`.
fn end(word: &mut String, words: &mut Vec<String>) {
    if !word.is_empty() {
        words.push(std::mem::take(word));
    }
}

/// The length of the tag that `html` begins with: to the first `>` outside a quoted value.
fn tag(html: &str) -> usize {
    let mut quoted = false;
    html.find(|character| {
        quoted ^= character == '"';
        character == '>' && !quoted
    })
    .map_or(html.len(), |at| at + 1)
}

/// Whether `tag` is one of an element inside a line.
fn is_inline(tag: &str) -> bool {
    let name = tag
        .trim_start_matches(['<', '/'])
        .split(|character: char| !character.is_ascii_alphanumeric())
        .next()
        .unwrap_or_default();
    INLINE.contains(&name)
}
