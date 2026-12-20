//! Contract tests of the test authority (specs/019-ingress-controller research R23): what a client of
//! RFC 8555 gets from it, so that tests of the real client can rely on it. The client here signs nothing,
//! which the authority says it does not check.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::thread;

use application::certificates::{CertificateUse as _, Proof};
use base64ct::{Base64UrlUnpadded, Encoding as _};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use testkit::acme::{AcmeServer, Fault, Ordered};
use testkit::fakes::FakeCertificateUse;
use testkit::http::{Connection, Reply};

/// A client with an account.
struct Client<'a> {
    server: &'a AcmeServer,
    directory: Value,
    account: String,
}

fn encode(value: &Value) -> String {
    Base64UrlUnpadded::encode_string(value.to_string().as_bytes())
}

/// The answer to `payload`, sent to `url` with `protected` beside it.
fn post(server: &AcmeServer, url: &str, protected: &Value, payload: &Value) -> Reply {
    let (host, path) = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
        .unwrap();
    let client = server
        .issuer()
        .client(rustls::ALL_VERSIONS, &["http/1.1"])
        .unwrap();
    let body = json!({ "protected": encode(protected), "payload": encode(payload) }).to_string();
    let mut connection =
        Connection::encrypted(host.parse().unwrap(), "127.0.0.1", &client).unwrap();
    let length = body.len();
    connection
        .send(&format!(
            "POST /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {length}\r\n\r\n{body}"
        ))
        .unwrap();
    connection.answer().unwrap()
}

fn read(reply: &Reply) -> Value {
    serde_json::from_slice(&reply.body).unwrap()
}

const KEY: [(&str, &str); 4] = [("crv", "P-256"), ("kty", "EC"), ("x", "a"), ("y", "b")];

/// What proves `token` with the key of every client here.
fn text(token: &str) -> String {
    let digest = Sha256::digest(r#"{"crv":"P-256","kty":"EC","x":"a","y":"b"}"#);
    format!("{token}.{}", Base64UrlUnpadded::encode_string(&digest))
}

impl<'a> Client<'a> {
    fn new(server: &'a AcmeServer) -> Self {
        let directory = read(&post(server, &server.address(), &json!({}), &json!({})));
        let url = directory["newAccount"].as_str().unwrap();
        let key: serde_json::Map<String, Value> = KEY
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.into()))
            .collect();
        let contact = json!({ "contact": ["mailto:me@example.com"] });
        let reply = post(server, url, &json!({ "jwk": key }), &contact);
        assert_eq!(reply.status, 201);
        let account = reply.header("location").unwrap().to_owned();
        Self {
            server,
            directory,
            account,
        }
    }

    fn post(&self, url: &str, payload: &Value) -> Reply {
        post(self.server, url, &json!({ "kid": self.account }), payload)
    }

    /// Orders a certificate for `names`.
    fn order(&self, names: &[&str]) -> Reply {
        let identifiers: Vec<Value> = names
            .iter()
            .map(|name| json!({ "type": "dns", "value": name }))
            .collect();
        let url = self.directory["newOrder"].as_str().unwrap();
        self.post(url, &json!({ "identifiers": identifiers }))
    }

    /// The challenge of `kind` for the only name of `order`, and what became of it when it was taken up
    /// after `prepare` had seen its token.
    fn take(&self, order: &Value, kind: &str, prepare: impl FnOnce(&str)) -> (String, Value) {
        let url = order["authorizations"][0].as_str().unwrap();
        let found = read(&self.post(url, &json!({})));
        assert_eq!(found["status"], "pending");
        let challenges = found["challenges"].as_array().unwrap();
        let challenge = challenges.iter().find(|c| c["type"] == kind).unwrap();
        prepare(challenge["token"].as_str().unwrap());
        self.post(challenge["url"].as_str().unwrap(), &json!({}));
        let after = read(&self.post(url, &json!({})));
        let error = after["challenges"][0]["error"]["detail"].clone();
        (after["status"].as_str().unwrap().to_owned(), error)
    }
}

/// A server on a port of this machine that answers one request with `body`.
fn answering(body: String) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let head: Vec<String> = (&mut reader)
            .lines()
            .map_while(Result::ok)
            .take_while(|line| !line.is_empty())
            .collect();
        assert!(head[0].starts_with("GET /.well-known/acme-challenge/token-"));
        let length = body.len();
        let answer = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n{body}");
        reader.get_mut().write_all(answer.as_bytes()).unwrap();
    });
    address
}

#[test]
fn an_order_leads_to_a_certificate_once_its_host_is_proved() {
    let server = AcmeServer::start().unwrap();
    let client = Client::new(&server);
    let shown = Arc::new(FakeCertificateUse::default());
    server.lead_to_fake("example.com", &shown);

    let reply = client.order(&["example.com"]);
    assert_eq!(reply.status, 201);
    let order = read(&reply);
    assert_eq!(order["status"], "pending");
    let (status, error) = client.take(&order, "http-01", |token| {
        let proof = Proof::Http {
            token: token.to_owned(),
            text: text(token),
        };
        shown.prove(proof).unwrap();
    });
    assert_eq!((status.as_str(), error), ("valid", Value::Null));
    let place = reply.header("location").unwrap();
    assert_eq!(read(&client.post(place, &json!({})))["status"], "ready");

    let finalize = order["finalize"].as_str().unwrap();
    server.give(jiff::SignedDuration::from_secs(60));
    let nonsense = json!({ "csr": "AAAA" });
    assert_eq!(client.post(finalize, &nonsense).status, 400);
    let key = rcgen::KeyPair::generate().unwrap();
    let params = rcgen::CertificateParams::new(vec!["example.com".to_owned()]).unwrap();
    let request = params.serialize_request(&key).unwrap();
    let request = Base64UrlUnpadded::encode_string(request.der());
    let done = read(&client.post(finalize, &json!({ "csr": request })));
    assert_eq!(done["status"], "valid");
    let chain = client.post(done["certificate"].as_str().unwrap(), &json!({}));
    assert_eq!(chain.text().matches("BEGIN CERTIFICATE").count(), 2);
    assert!(chain.text().ends_with(server.root()));

    let expected = Ordered {
        names: vec!["example.com".to_owned()],
        replaces: None,
        proved: vec![("http-01".to_owned(), true)],
    };
    assert_eq!(server.ordered(), [expected]);
    assert_eq!(server.accounts(), [r#"["mailto:me@example.com"]"#]);
}

#[test]
fn a_host_is_looked_for_where_it_leads() {
    let server = AcmeServer::start().unwrap();
    let client = Client::new(&server);
    let nobody: SocketAddr = "127.0.0.1:1".parse().unwrap();
    for (kind, plain, status, says) in [
        ("http-01", Some(answering(text("token-0-0"))), "valid", None),
        (
            "http-01",
            Some(answering("no".to_owned())),
            "invalid",
            Some("another text"),
        ),
        ("http-01", None, "invalid", Some("connection refused")),
        ("http-01", Some(nobody), "invalid", Some("refused")),
        ("tls-alpn-01", None, "invalid", Some("refused")),
    ] {
        server.lead("example.com", nobody, plain);
        let order = read(&client.order(&["example.com"]));
        let (found, error) = client.take(&order, kind, |_| {});
        assert_eq!(found, status);
        assert!(
            says.is_none_or(|says| error.as_str().unwrap().contains(says)),
            "{error}"
        );
    }
    // Another server than the one that was ordered for, and a host that leads nowhere.
    let another = AcmeServer::start().unwrap();
    server.lead("example.com", address(&another), None);
    let order = read(&client.order(&["example.com"]));
    let (found, error) = client.take(&order, "tls-alpn-01", |_| {});
    assert_eq!(found, "invalid", "{error}");
    let order = read(&client.order(&["nowhere.example"]));
    let (_, error) = client.take(&order, "http-01", |_| {});
    assert_eq!(error, "no such host");
    let shown = Arc::new(FakeCertificateUse::default());
    server.lead_to_fake("example.com", &shown);
    let order = read(&client.order(&["example.com"]));
    let (_, error) = client.take(&order, "http-01", |_| {});
    assert_eq!(error, "no proof is shown");
}

fn address(server: &AcmeServer) -> SocketAddr {
    let directory = server.address();
    let rest = directory.strip_prefix("https://").unwrap();
    rest.split('/').next().unwrap().parse().unwrap()
}

#[test]
fn what_is_not_there_is_a_problem_and_what_it_is_told_to_do_it_does() {
    let server = AcmeServer::start().unwrap();
    let client = Client::new(&server);
    let base = server.address().replace("directory", "");
    for path in ["order/9", "authorization/9/0", "certificate/9", "renewal/x"] {
        let reply = client.post(&format!("{base}{path}"), &json!({}));
        assert_eq!(reply.status, 404, "{path}");
    }
    let reply = client.post(&format!("{base}challenge/9/0/http-01"), &json!({}));
    assert_eq!(reply.status, 200);
    let reply = client.post(&format!("{base}nonce"), &json!({}));
    assert!(reply.header("replay-nonce").is_some());

    server.fail_after("/order", 1, Fault::Say("what?"));
    assert_eq!(client.order(&["a.example"]).status, 201);
    assert_eq!(client.order(&["a.example"]).text(), "what?");
    server.mend();
    server.forget_accounts();
    let reply = client.order(&["a.example"]);
    let kind = read(&reply)["type"].clone();
    assert_eq!(kind, "urn:ietf:params:acme:error:accountDoesNotExist");
}
