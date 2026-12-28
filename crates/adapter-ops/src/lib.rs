//! What a server has to remember that is not in Git: up to where its plugins were told of changed content
//! (specs/039-live-content-updates research R14), and the commit that it served last (specs/040-blue-green-swaps research
//! R13). Both are authoritative, one record each, and have one writer, so they are small files. Feature 57 takes them over
//! into its own engine, and nothing else may be put here until then.

mod note;
mod served;
mod told;

pub use served::FileServed;
pub use told::FileTold;
