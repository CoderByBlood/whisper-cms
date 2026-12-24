//! Endpoints: addresses at which a plugin itself answers requests
//! (specs/027-plugin-endpoints/data-model.md). What a manifest declares of them, whose an address
//! is, what a handler gets, and what it may answer. Everything here is pure; calling a handler is
//! the use case `application::extensions`. Who sent a message is in [`proof`](crate::proof).

mod answer;
mod declared;
pub(crate) mod name;
mod path;
mod request;
mod table;

pub use answer::{
    ContentType, ENDPOINT_HEADERS, EndpointAnswer, EndpointAnswerLimits, EndpointAnswerProblem,
    EndpointHeader, Sent,
};
pub use declared::{
    Conflict, Endpoint, EndpointChange, EndpointField, EndpointMethod, EndpointProblem, Endpoints,
    MessageLimit, WrittenEndpoint, WrittenProof,
};
pub use name::{EndpointName, HeaderName, SeenHeader};
pub use path::EndpointPath;
pub use request::EndpointRequest;
pub use table::{EndpointTable, Found, Lookup};
