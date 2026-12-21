//! An independent reader of rendered pages: their tags and text, as a browser's tokenizer reads
//! them, switching to RCDATA and raw text after the elements that start them outside SVG and
//! `MathML`.

use std::cell::{Cell, RefCell};

use html5ever::buffer_queue::BufferQueue;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts};
use testkit::random_templates::Piece;

#[derive(Default)]
struct Pieces {
    found: RefCell<Vec<Piece>>,
    /// How deep inside `<svg>` and `<math>`.
    foreign: Cell<u32>,
    /// Comments, doctypes, and other tokens that a page made of the random templates never has.
    others: Cell<u32>,
}

impl TokenSink for Pieces {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut pieces = self.found.borrow_mut();
        match token {
            Token::TagToken(tag) => {
                let name = tag.name.to_string();
                let foreign = name == "svg" || name == "math";
                if tag.kind == TagKind::EndTag {
                    if foreign {
                        self.foreign.set(self.foreign.get().saturating_sub(1));
                    }
                    pieces.push(Piece::Close(name));
                    return TokenSinkResult::Continue;
                }
                let mut attributes: Vec<(String, String)> = tag
                    .attrs
                    .iter()
                    .map(|attribute| {
                        (
                            attribute.name.local.to_string(),
                            attribute.value.to_string(),
                        )
                    })
                    .collect();
                attributes.sort();
                pieces.push(Piece::Open(name.clone(), attributes));
                if foreign && !tag.self_closing {
                    self.foreign.set(self.foreign.get() + 1);
                }
                match name.as_str() {
                    _ if self.foreign.get() > 0 => TokenSinkResult::Continue,
                    "title" | "textarea" => TokenSinkResult::RawData(RawKind::Rcdata),
                    "style" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript" => {
                        TokenSinkResult::RawData(RawKind::Rawtext)
                    }
                    "script" => TokenSinkResult::RawData(RawKind::ScriptData),
                    "plaintext" => TokenSinkResult::Plaintext,
                    _ => TokenSinkResult::Continue,
                }
            }
            Token::CharacterTokens(text) => {
                if let Some(Piece::Text(before)) = pieces.last_mut() {
                    before.push_str(&text);
                } else {
                    pieces.push(Piece::Text(text.to_string()));
                }
                TokenSinkResult::Continue
            }
            Token::CommentToken(_) | Token::DoctypeToken(_) | Token::NullCharacterToken => {
                self.others.set(self.others.get() + 1);
                TokenSinkResult::Continue
            }
            Token::EOFToken | Token::ParseError(_) => TokenSinkResult::Continue,
        }
    }
}

/// The pieces of `html`, and the number of comments, doctypes, and null characters in it.
pub fn pieces(html: &str) -> (Vec<Piece>, u32) {
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(Pieces::default(), TokenizerOpts::default());
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    (tokenizer.sink.found.take(), tokenizer.sink.others.get())
}
