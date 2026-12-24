//! Services: programs of others that a plugin calls (specs/028-outbound-network/data-model.md). What a
//! manifest declares of them, what a site grants, what a call and its outcome are, and when a service
//! that fails is left alone. Everything here is pure: moments and addresses are given, and making a
//! call is the use case `application::extensions::outbound`.

mod address;
mod answer;
mod breaker;
mod call;
mod declared;
mod grant;
mod host;
mod key;
mod outcome;

pub use address::is_public;
pub use answer::{ServiceAnswer, ServiceAnswerLimits};
pub use breaker::{Attempt, Breaker, Turn};
pub use call::{CallRefusal, ServiceCall, ServiceCallLimits, ServiceMethod};
pub use declared::{
    KeyKind, KeyNeed, Service, ServiceChange, ServiceField, ServiceProblem, Services, WrittenKey,
    WrittenService, WrittenUser,
};
pub use grant::{ServiceGrant, ServiceGrants};
pub use host::{HostName, ServiceHost};
pub use key::ServiceKey;
pub use outcome::{CallFailure, Outcome};
