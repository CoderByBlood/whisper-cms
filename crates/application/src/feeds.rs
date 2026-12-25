//! Making feeds (specs/031-feeds): the theme's own, or the built-in one, with what plugins add. What a
//! feed is, `domain::feed` says.

mod check;
mod facts;
mod insert;
mod make;
mod ports;
mod source;

pub(crate) use check::checked;
pub(crate) use facts::{Found, Handed};
pub(crate) use insert::spliced;
pub use insert::{Adding, ElementPlace, EntryPlaces, FeedPlaces, Inserted, TextPlace};
pub(crate) use make::plain;
pub use make::{FeedError, make};
pub use ports::{CheckedFeed, FeedFault, FeedMarkup, FeedRule, FeedRules, Given};
pub use source::{FeedSource, ItsPage};
