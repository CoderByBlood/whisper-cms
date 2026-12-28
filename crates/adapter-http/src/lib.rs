//! The HTTP adapter: the web server in front of the request path (specs/018-server-runtime
//! contracts/http.md). It speaks HTTP/1.1 and HTTP/2 with `hyper`,
//! encrypted with `rustls` ([`Listening`]), asks
//! [`Answers`](application::serving::Answers) for each request on a blocking thread, as the index
//! and files are read without `async`, and keeps to [`Limits`] whatever a visitor sends. Every
//! request passes the ingress controller first, which goes by [`IngressRules`].
//!
//! What a visitor sends is never in telemetry, and what went wrong is never in an answer: an answer
//! holds a reference, which the log has too (docs/contributing/observability.md).

mod budget;
mod connection;
mod endpoint;
mod ingress;
mod media;
mod message;
mod notice;
mod page;
mod pages;
mod places;
mod plain;
mod range;
mod respond;
mod said;
mod server;
mod signals;
mod stream;
mod text;
mod tls;

pub use ingress::IngressRules;
pub use notice::Notices;
pub use places::{HandlerPlaces, TakenPlace};
pub use server::{BindError, Limits, Listening, Server, Stopped, Stopper};
pub use tls::ServingCertificates;
