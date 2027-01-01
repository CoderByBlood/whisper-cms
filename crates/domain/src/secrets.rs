//! Secrets: credentials that trusted components use and nobody may see (Principle IX.4;
//! specs/006-secrets-store/data-model.md "Domain types").
//!
//! A secret's name and environment are not secret; its value is. Values and protection keys are
//! wiped from memory when dropped, print only as `[redacted]`, and cannot be cloned, compared, or
//! serialized, so they cannot leak through a log line, an error, or a failed assertion.

mod collection;
mod key;
mod name;
mod store_id;
mod value;

pub use collection::{SecretRecord, Secrets};
pub use key::{KeyCheck, ProtectionKey};
pub use name::SecretName;
pub use store_id::StoreId;
pub use value::SecretValue;
