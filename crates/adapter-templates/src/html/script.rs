//! The text of a `<script>` of HTML, in which a comment can keep the script open after an end tag
//! (specs/089-page-feed-repairs research R4).

/// How far a script is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Script {
    #[default]
    Plain,
    /// After `<!--`.
    Comment,
    /// After a `<script` in that, whose end tag does not end the script.
    Inner,
}

impl Script {
    /// What begins or ends something here, in lowercase.
    const fn marks(self) -> &'static [&'static str] {
        match self {
            Self::Plain => &["</script", "<!--"],
            Self::Comment => &["</script", "<script", "-->"],
            Self::Inner => &["</script", "-->"],
        }
    }

    /// Reads `character` after `held`, the last characters that can begin a mark: whether it ends the name of
    /// the script's end tag.
    pub(super) fn step(&mut self, held: &mut String, character: char) -> bool {
        if matches!(character, '\t' | '\n' | '\u{c}' | '\r' | ' ' | '/' | '>') {
            *self = match (*self, held.as_str()) {
                (Self::Inner, "</script") => Self::Comment,
                (_, "</script") => {
                    held.clear();
                    *self = Self::Plain;
                    return true;
                }
                (Self::Comment, "<script") => Self::Inner,
                (state, _) => state,
            };
        }
        held.push(character.to_ascii_lowercase());
        match (*self, held.as_str()) {
            (Self::Plain, "<!--") => {
                *self = Self::Comment;
                "--".clone_into(held);
            }
            (_, "-->") => *self = Self::Plain,
            _ => {}
        }
        let begins = |held: &str| self.marks().iter().any(|mark| mark.starts_with(held));
        while !begins(held) {
            held.remove(0);
        }
        false
    }
}
