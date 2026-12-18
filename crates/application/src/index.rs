//! The derived content index (specs/010-content-index): its ports, the encoding of an item that
//! every engine stores, the snapshot that defines when two indexes are equivalent, and the rebuild
//! from the checked-out commit.
//!
//! The index holds nothing that cannot be rebuilt from Git (Principle IV); its engine stays in
//! its adapter, behind [`IndexStore`].

mod codec;
mod commit_content;
mod ports;
mod rebuild;
mod snapshot;

pub use codec::{decode_build, decode_item, decode_term, encode_build, encode_item, encode_term};
pub use commit_content::CommitContent;
pub use ports::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore,
    IndexedItem, IndexedTerm,
};
pub use rebuild::{RebuildError, Rebuilt, rebuild_index};
pub use snapshot::{
    Archive, AtMoment, Children, Filtered, IndexSnapshot, TermsAtMoment, ancestors, snapshot,
};
