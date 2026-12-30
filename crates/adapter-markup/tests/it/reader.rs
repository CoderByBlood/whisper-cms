//! An independent reader of rendered HTML: its tags and text, as a browser's tokenizer gives them.

use std::cell::{Cell, RefCell};

use html5ever::buffer_queue::BufferQueue;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts};

/// A start tag with its attributes in order of name, an end tag, or text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// A start tag.
    Open(String, Vec<(String, String)>),
    /// An end tag.
    Close(String),
    /// Text between two tags.
    Text(String),
    /// Anything else, such as a comment.
    Other,
}

#[derive(Default)]
struct Pieces(RefCell<Vec<Piece>>);

impl TokenSink for Pieces {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut pieces = self.0.borrow_mut();
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                let mut attributes: Vec<(String, String)> = tag
                    .attrs
                    .iter()
                    .map(|a| (a.name.local.to_string(), a.value.to_string()))
                    .collect();
                attributes.sort();
                pieces.push(Piece::Open(tag.name.to_string(), attributes));
            }
            Token::TagToken(tag) => pieces.push(Piece::Close(tag.name.to_string())),
            Token::CharacterTokens(text) => {
                if let Some(Piece::Text(before)) = pieces.last_mut() {
                    before.push_str(&text);
                } else {
                    pieces.push(Piece::Text(text.to_string()));
                }
            }
            Token::CommentToken(_) | Token::DoctypeToken(_) => pieces.push(Piece::Other),
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

/// The pieces of `html`.
pub fn pieces(html: &str) -> Vec<Piece> {
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(Pieces::default(), TokenizerOpts::default());
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    tokenizer.sink.0.into_inner()
}

/// Counts the attributes that repeat a name on the first tag, which a browser leaves out.
#[derive(Default)]
struct Repeats {
    count: Cell<usize>,
    ended: Cell<bool>,
}

impl TokenSink for Repeats {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        match token {
            Token::TagToken(_) => self.ended.set(true),
            Token::ParseError(error) if !self.ended.get() && error == "Duplicate attribute" => {
                self.count.set(self.count.get() + 1);
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

/// How many attributes on the first tag of `html` repeat the name of one before.
pub fn repeats(html: &str) -> usize {
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(Repeats::default(), TokenizerOpts::default());
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    tokenizer.sink.count.get()
}

/// Finds the most attributes of one tag, where the content of elements such as `<style>` is text.
#[derive(Default)]
struct Most(Cell<usize>);

impl TokenSink for Most {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        if let Token::TagToken(tag) = token {
            self.0.set(self.0.get().max(tag.attrs.len()));
            let kind = match &*tag.name {
                "script" => Some(RawKind::ScriptData),
                "textarea" | "title" => Some(RawKind::Rcdata),
                "style" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript" => {
                    Some(RawKind::Rawtext)
                }
                _ => None,
            };
            if let Some(kind) = kind.filter(|_| tag.kind == TagKind::StartTag) {
                return TokenSinkResult::RawData(kind);
            }
        }
        TokenSinkResult::Continue
    }
}

/// The most attributes that one tag of `html` has, each name once.
pub fn most_attributes(html: &str) -> usize {
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(Most::default(), TokenizerOpts::default());
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    tokenizer.sink.0.get()
}
