//! Proofs of who sent a message to an endpoint (specs/027-plugin-endpoints research R8). What an
//! endpoint needs, how a request is checked against a secret in two steps, and [`Proven`], without
//! which no handler is called. Everything here is pure; the secrets are read by the use case
//! `application::secrets`.

mod check;
mod form;
mod sign;

pub use check::{Pending, ProofKey, Proven, Unproven};
pub use form::{Form, ProofKind, ProofNeed, SecretLabel};
