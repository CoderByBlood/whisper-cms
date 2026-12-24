//! The plain port beside HTTPS: it sends everyone to the encrypted site, and shows a certificate
//! authority its proof (specs/019-ingress-controller contracts/http.md, The plain port).

use domain::configuration::BaseAddress;
use hyper::{Method, Request};

use crate::pages::{self, Page};
use crate::respond::Outcome;
use crate::tls::ServingCertificates;

/// Where an authority looks for a proof (RFC 8555), before the token.
const PROOFS: &str = "/.well-known/acme-challenge/";

/// The answer to `request`, which has passed every check.
pub(crate) fn answer<B>(
    request: &Request<B>,
    certificates: &ServingCertificates,
    base: &BaseAddress,
) -> (Outcome, Page) {
    let token = request.uri().path().strip_prefix(PROOFS);
    token
        .and_then(|token| certificates.text_of(token))
        .map_or_else(
            || (Outcome::ToHttps, to_site(request, base)),
            |text| (Outcome::Proof, pages::proof(text)),
        )
}

/// Sends the visitor to what they asked for at the address of the site, whatever host they named.
pub(crate) fn to_site<B>(request: &Request<B>, base: &BaseAddress) -> Page {
    let wanted = request.uri().path_and_query();
    let wanted = wanted.map_or("/", |wanted| wanted.as_str());
    let sent = !matches!(*request.method(), Method::GET | Method::HEAD);
    pages::moved(&format!("{}{wanted}", base.origin()), sent)
}
