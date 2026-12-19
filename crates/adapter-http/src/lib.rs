//! The HTTP adapter: the web server in front of the request path (specs/018-server-runtime
//! contracts/http.md). It speaks HTTP/1.1 with `hyper`, asks
//! [`Answers`](application::serving::Answers) for each request on a blocking thread, as the index
//! and files are read without `async`, and keeps to [`Limits`] whatever a visitor sends.
//!
//! What a visitor sends is never in telemetry, and what went wrong is never in an answer: an answer
//! holds a reference, which the log has too (docs/observability.md).

mod connection;
mod media;
mod pages;
mod range;
mod respond;
mod server;
mod signals;
mod stream;

pub use server::{BindError, Limits, Server, Stopped, Stopper};
