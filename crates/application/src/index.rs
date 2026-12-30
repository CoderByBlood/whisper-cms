//! The derived content index (specs/010-content-index): its ports, the encoding of an item that
//! every engine stores, the snapshot that defines when two indexes are equivalent, and the rebuild
//! from the checked-out commit, with the redirects from the addresses its history had.
//!
//! The index holds nothing that cannot be rebuilt from Git (Principle IV); its engine stays in
//! its adapter, behind [`IndexStore`].

mod codec;
mod commit_content;
mod digest;
mod history;
mod media;
mod ports;
mod prepared;
mod query;
mod rebuild;
mod redirects;
pub(crate) mod rendered;
mod searching;
mod snapshot;
mod states;
mod update;
mod words;

pub use codec::{
    decode_build, decode_content, decode_fields, decode_former, decode_item, decode_made,
    decode_redirect, decode_sitemap_file, decode_state, decode_target, decode_term, encode_build,
    encode_content, encode_fields, encode_former, encode_item, encode_made, encode_redirect,
    encode_sitemap_file, encode_state, encode_target, encode_term,
};
pub use commit_content::CommitContent;
pub use history::{FormerAddresses, former_addresses};
pub use ports::{
    Around, ContentIndex, FormerAddress, INDEX_SCHEMA_VERSION, IndexBuild, IndexError,
    IndexRebuild, IndexStore, IndexUpdate, IndexedItem, IndexedTerm, PROGRAM, StoredContent,
    UsesNotShown,
};
pub use query::{
    Condition, Direction, FieldQuery, MAX_CONDITIONS, QueryError, Test, order, sort_bytes,
};
pub use rebuild::{RebuildError, Rebuilt, index_commit, index_files, rebuild_index};
pub(crate) use rebuild::{page_visibility, visible_from};
pub use searching::{Among, Matches, Search};
pub use snapshot::{
    Archive, AtMoment, AuthorsAtMoment, Children, Filtered, IndexSnapshot, Queried,
    QueriesAtMoment, TermsAtMoment, ancestors, snapshot,
};
pub use states::{Asked, ItemState, RecordName, RecordState, Used, digest_of};
pub use update::{Updated, update};
