//! Process tests of endpoints that need a proof (specs/027-plugin-endpoints US2).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;

use domain::endpoint::{Endpoint, WrittenEndpoint, WrittenProof};
use domain::proof::{Form, ProofKey, ProofKind};
use domain::secrets::SecretValue;
use jiff::{SignedDuration, Timestamp};
use testkit::http::Reply;
use testkit::packages::Package;
use testkit::packages::modules::{Handling, Said};

use crate::callers::{SHOP, call, endpoint, plugin, store};
use crate::proposals::site;
use crate::serving::Serving;
use crate::site_repository::{ONE, TWO};
use crate::themes::{THEME, configuration};

/// Base64 of 24 bytes, which fits every form.
const SECRET: &str = "c2VjcmV0c2VjcmV0c2VjcmV0c2VjcmV0";
const NAME: &str = "plugin.acme.shop.signing";
const MESSAGE: &[u8] = b"order 17 was paid";

/// Every form of proof: the endpoint's name and path, and what its manifest says.
const FORMS: [(&str, &str); 7] = [
    ("bearer", "token = \"Authorization\""),
    ("github", "signature = \"github\""),
    ("shopify", "signature = \"shopify\""),
    ("slack", "signature = \"slack\""),
    ("standard", "signature = \"standard-webhooks\""),
    ("stripe", "signature = \"stripe\""),
    ("token", "token = \"X-Gitlab-Token\""),
];

/// How the endpoint `name` is proven to.
fn kind(name: &str) -> ProofKind {
    let token = |header| {
        let written = WrittenEndpoint {
            method: Some("POST"),
            path: Some("a"),
            proof: Some(WrittenProof {
                signature: None,
                token: Some(header),
                secret: Some("a"),
            }),
            ..WrittenEndpoint::default()
        };
        let endpoint = Endpoint::read(&written).unwrap();
        endpoint.proof().unwrap().by.clone()
    };
    match name {
        "bearer" => token("Authorization"),
        "token" => token("X-Gitlab-Token"),
        "github" => ProofKind::Signature(Form::Github),
        "shopify" => ProofKind::Signature(Form::Shopify),
        "slack" => ProofKind::Signature(Form::Slack),
        "stripe" => ProofKind::Signature(Form::Stripe),
        _ => ProofKind::Signature(Form::StandardWebhooks),
    }
}

/// A plugin with an endpoint for each of [`FORMS`], which gives back what it is told.
fn shop() -> Package {
    let tables = FORMS.map(|(name, by)| {
        let more = format!("proof = {{ {by}, secret = \"signing\" }}");
        endpoint(name, "POST", name, &more)
    });
    let told = Handling::saying(r#"{"status":200,"type":"application/json"}"#, Said::Request);
    plugin("acme/shop", &tables.concat(), &[told; 7])
}

/// The headers that prove `message` to the endpoint `name` with `secret` at `moment`.
pub fn signed(
    name: &str,
    secret: &str,
    message: &[u8],
    moment: Timestamp,
) -> Vec<(String, String)> {
    let secret = SecretValue::new(secret.as_bytes().to_vec()).unwrap();
    let key = ProofKey::new(&kind(name), &secret).unwrap();
    key.sign(message, "m_1", moment)
}

/// Sends [`MESSAGE`] to the endpoint `name`, proven with `secret` for `signed` at `moment`.
fn send(address: SocketAddr, name: &str, secret: &str, signed: &[u8], moment: Timestamp) -> Reply {
    let headers = self::signed(name, secret, signed, moment);
    let headers: Vec<_> = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    call(address, "POST", &format!("{SHOP}{name}"), &headers, MESSAGE)
}

/// Everything of `reply` that a caller sees but the moment.
pub fn seen(reply: &Reply) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let headers = reply.headers.iter();
    let headers = headers.filter(|(name, _)| name != "date").cloned();
    (reply.status, headers.collect(), reply.body.clone())
}

/// Scenarios 1 to 4, for every form, and FR-031.
#[test]
fn only_a_right_proof_reaches_the_plugin() {
    let site = site(&[("acme/shop", &shop())]);
    store(&site, NAME, "production", SECRET);
    let server = Serving::start(&site, &[]);
    let now = Timestamp::now();
    let old = now - SignedDuration::from_mins(6);
    let other = "b3RoZXJvdGhlcm90aGVyb3RoZXJvdGhlcm90aGVy";
    let mut refused = Vec::new();
    for (name, _) in FORMS {
        let reply = send(server.address, name, SECRET, MESSAGE, now);
        assert_eq!(reply.status, 200, "{name}: {}", server.log());
        assert!(!reply.text().contains("signature"), "{}", reply.text());
        assert!(!reply.text().contains(SECRET), "{}", reply.text());
        assert_eq!(reply.header("cache-control"), Some("no-store"));
        refused.push(send(server.address, name, other, MESSAGE, now));
        let target = format!("{SHOP}{name}");
        refused.push(call(server.address, "POST", &target, &[], MESSAGE));
        if !["bearer", "token"].contains(&name) {
            refused.push(send(
                server.address,
                name,
                SECRET,
                b"order 18 was paid",
                now,
            ));
        }
        if ["slack", "standard", "stripe"].contains(&name) {
            refused.push(send(server.address, name, SECRET, MESSAGE, old));
        }
    }
    let first = seen(&refused[0]);
    assert_eq!(first.0, 401);
    for reply in &refused {
        assert_eq!(seen(reply), first);
    }
    let log = server.log_with(&["reason=\"wrong\"", "reason=\"missing\"", "reason=\"time\""]);
    for part in ["reason=\"wrong\"", "reason=\"missing\"", "reason=\"time\""] {
        assert!(log.contains(part), "{part}: {log}");
    }
    assert!(!log.contains(SECRET) && !log.contains(other), "{log}");
    // None of them is a failure of the plugin, which many would put into quarantine.
    assert!(
        !log.contains("an invocation of an extension failed"),
        "{log}"
    );
    let reply = send(server.address, "github", SECRET, MESSAGE, now);
    assert_eq!(reply.status, 200);
}

/// Scenario 5 and FR-032: a secret is that of one environment, and one that is not there is told of.
#[test]
fn an_endpoint_without_its_secret_is_not_available() {
    let site = site(&[("acme/shop", &shop())]);
    let server = Serving::start(&site, &[]);
    let command = format!("whisper secret set {NAME} --environment production");
    let log = server.log_with(&[&command]);
    assert!(log.contains(&command), "{log}");
    let target = format!("{SHOP}github");
    let reply = call(server.address, "POST", &target, &[], MESSAGE);
    assert_eq!(reply.status, 503);
    assert_eq!(server.get("/about/").status, 200);
    drop(server);
    // What does not fit the form is as good as nothing, and is not shown.
    store(&site, NAME, "production", "not base64");
    let server = Serving::start(&site, &[]);
    let log = server.log_with(&["the endpoint `standard`"]);
    assert!(
        log.contains("the endpoint `standard` of acme/shop is not available"),
        "{log}"
    );
    assert!(!log.contains("not base64"), "{log}");
    let now = Timestamp::now();
    assert_eq!(
        send(server.address, "standard", SECRET, MESSAGE, now).status,
        503
    );
    assert_eq!(
        send(server.address, "github", "not base64", MESSAGE, now).status,
        200
    );
}

/// FR-032: the secret of another environment is not used.
#[test]
fn the_secret_of_another_environment_is_no_secret() {
    let site = site(&[("acme/shop", &shop())]);
    let toml = configuration(Some(THEME)).replace(ONE, TWO);
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    store(&site, NAME, "staging", SECRET);
    let server = Serving::start(&site, &[]);
    let now = Timestamp::now();
    let reply = send(server.address, "github", SECRET, MESSAGE, now);
    assert_eq!(reply.status, 503, "{}", server.log());
}
