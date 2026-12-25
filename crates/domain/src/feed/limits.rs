//! The greatest sizes of a feed (specs/031-feeds research R10).

/// How large a feed may be. With these, the built-in feed of 100 entries with everything that plugins
/// may add is never too large.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeedLimits;

impl FeedLimits {
    /// The bytes of a whole feed, with what plugins add.
    pub const FEED: usize = 4 << 20;
    /// The bytes of all texts together, as they are written in the feed.
    pub const TEXTS: usize = 2 << 20;
    /// The bytes of everything else of one entry of the built-in feed, as they are written in it.
    pub const ENTRY: usize = 16 << 10;
    /// The characters of a summary that WhisperCMS makes.
    pub const SUMMARY: usize = 1_000;
}
