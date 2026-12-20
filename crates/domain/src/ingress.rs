//! What the ingress controller goes by: who a request comes from, how often they may ask, and
//! which other websites may read the answers (specs/019-ingress-controller). Pure values and
//! functions only.

mod cors;
mod rate;
mod visitor;

pub use cors::{CorsError, CorsRule, CorsRules, MAX_CORS_RULES, MAX_ORIGINS, Origin, Permission};
pub use rate::{MAX_REQUESTS, RateLimit};
pub use visitor::{MAX_NETWORKS, Network, TrustedProxies, Visitor, VisitorAddress};
