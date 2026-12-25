//! Words that `domain::search` has already found in a text, given to `tantivy` with their positions:
//! it does not read a text itself, or keep it (specs/030-site-search research R8).
//!
//! `tantivy` has a type for this, which it writes as JSON and reads again for each document. That took
//! half of the time of a rebuild.

use std::fmt::Write as _;

use tantivy::tokenizer::{Token, TokenStream, Tokenizer};

/// The name by which the fields of words ask for [`GivenWords`].
pub const GIVEN: &str = "given";

/// `words` with their positions as one text: each on its line, after its position and a space. No word
/// has a line break.
pub fn written<'a>(words: impl Iterator<Item = (u32, &'a str)>) -> String {
    let mut text = String::new();
    for (position, word) in words {
        let _ = writeln!(text, "{position} {word}");
    }
    text
}

/// Reads what [`written`] writes.
#[derive(Clone, Copy, Debug)]
pub struct GivenWords;

/// The words of a text that are not read yet, and the one read last.
#[derive(Debug)]
pub struct Reading<'a> {
    rest: &'a str,
    token: Token,
}

impl Tokenizer for GivenWords {
    type TokenStream<'a> = Reading<'a>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> Reading<'a> {
        Reading {
            rest: text,
            token: Token {
                position_length: 1,
                ..Token::default()
            },
        }
    }
}

impl TokenStream for Reading<'_> {
    fn advance(&mut self) -> bool {
        let Some((line, rest)) = self.rest.split_once('\n') else {
            return false;
        };
        self.rest = rest;
        let (position, word) = line.split_once(' ').unwrap_or_default();
        let token = self.token_mut();
        token.position = position.parse().unwrap_or(usize::MAX);
        // One text for all words, so that none is allocated for each.
        token.text.clear();
        token.text.push_str(word);
        true
    }

    fn token(&self) -> &Token {
        &self.token
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.token
    }
}
