//! What a server has to remember that is not in Git: up to where its plugins were told of changed content
//! (specs/039-live-content-updates research R14), and the commit that it served last (specs/040-blue-green-swaps research
//! R13). Both are authoritative, one record each, and have one writer, so they are small files, and
//! stay so: they say what this server did, and are no data of the site (AD-175). Feature 57 puts the site's own store beside
//! them.

mod note;
mod served;
mod told;

pub use served::FileServed;
pub use told::FileTold;
