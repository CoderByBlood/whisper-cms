//! A certificate authority for tests: the protocol of RFC 8555, and the renewal information of RFC 9773, as
//! far as a server uses them, over HTTPS on a loopback port. It can be told to refuse, to be slow, to answer
//! nonsense, and to give short lifetimes. It does not check signatures.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use application::certificates::Proof;
use base64ct::{Base64UrlUnpadded, Encoding};
use jiff::{SignedDuration, Timestamp};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, DigitallySignedStruct, ServerConfig, ServerConnection, SignatureScheme,
    StreamOwned,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::certificates::TestAuthority;
use crate::fakes::FakeCertificateUse;
use crate::http::Connection;

/// What to do with the requests for an address instead of answering them.
#[derive(Clone, Debug)]
pub enum Fault {
    /// Refuse them with a status, a kind of problem (RFC 8555, section 6.7), and a reason.
    Refuse(u16, &'static str, &'static str),
    /// Answer with this text.
    Say(&'static str),
    /// Answer after this time.
    Wait(Duration),
}

/// Where a host name leads.
#[derive(Clone, Debug)]
enum Place {
    Server(SocketAddr, Option<SocketAddr>),
    Fake(Arc<FakeCertificateUse>),
}

/// What was ordered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ordered {
    /// The host names.
    pub names: Vec<String>,
    /// The certificate it replaces, as the protocol names it.
    pub replaces: Option<String>,
    /// The ways in which host names were proved, or not, in order.
    pub proved: Vec<(String, bool)>,
}

/// One order.
#[derive(Debug)]
struct Order {
    thumbprint: String,
    ordered: Ordered,
    /// For each name: why it was not proved, once it was looked for.
    looked: Vec<Option<Result<(), String>>>,
    certificate: Option<String>,
}

/// What the authority knows.
#[derive(Debug)]
struct Known {
    lifetime: SignedDuration,
    ways: Vec<&'static str>,
    advice: Option<(Timestamp, Timestamp)>,
    /// For each, how many more requests are answered as they should be.
    faults: Vec<(&'static str, usize, Fault)>,
    places: HashMap<String, Place>,
    /// The thumbprints of the accounts' keys, and their contacts.
    accounts: Vec<(String, Value)>,
    forgotten: usize,
    /// The kind of problem with which orders that replace a certificate are refused.
    refuses: Option<&'static str>,
    orders: Vec<Order>,
}

/// What every connection's thread shares.
#[derive(Debug)]
struct Shared {
    address: SocketAddr,
    issuer: TestAuthority,
    known: Mutex<Known>,
}

/// A running authority. It stops when dropped.
#[derive(Debug)]
pub struct AcmeServer {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    accepting: Option<JoinHandle<()>>,
}

impl AcmeServer {
    /// Starts an authority that gives certificates for 90 days and knows no host yet; `None` when the
    /// system gives no port or no keys.
    #[must_use]
    pub fn start() -> Option<Self> {
        TestAuthority::new()
            .zip(TcpListener::bind("127.0.0.1:0").ok())
            .and_then(|(issuer, listener)| {
                let address = listener.local_addr().ok();
                address
                    .zip(encryption(&issuer))
                    .map(|(address, config)| (issuer, listener, address, config))
            })
            .map(|(issuer, listener, address, config)| {
                let shared = Arc::new(Shared {
                    address,
                    issuer,
                    known: Mutex::new(Known {
                        lifetime: SignedDuration::from_hours(90 * 24),
                        ways: vec!["http-01", "tls-alpn-01"],
                        advice: None,
                        faults: Vec::new(),
                        places: HashMap::new(),
                        accounts: Vec::new(),
                        forgotten: 0,
                        refuses: None,
                        orders: Vec::new(),
                    }),
                });
                let stop = Arc::new(AtomicBool::new(false));
                let accepting = {
                    let (shared, stop) = (Arc::clone(&shared), Arc::clone(&stop));
                    thread::spawn(move || accept(&listener, &config, &shared, &stop))
                };
                Self {
                    shared,
                    stop,
                    accepting: Some(accepting),
                }
            })
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.shared.known()
    }

    /// The address of its directory, where clients begin.
    #[must_use]
    pub fn address(&self) -> String {
        format!("https://{}/directory", self.shared.address)
    }

    /// The certificate that signs its own and those it gives, in PEM.
    #[must_use]
    pub fn root(&self) -> &str {
        self.shared.issuer.pem()
    }

    /// The authority that signs the certificates.
    #[must_use]
    pub fn issuer(&self) -> &TestAuthority {
        &self.shared.issuer
    }

    /// Gives certificates that end after `lifetime`, of which a small part has passed.
    pub fn give(&self, lifetime: SignedDuration) {
        self.known().lifetime = lifetime;
    }

    /// Offers only these ways of proving a host.
    pub fn offer(&self, ways: &[&'static str]) {
        self.known().ways = ways.to_vec();
    }

    /// Advises to renew between these times; `None` to have no advice at all.
    pub fn advise(&self, window: Option<(Timestamp, Timestamp)>) {
        self.known().advice = window;
    }

    /// Does `fault` for every address that begins with `path`, until [`mend`](Self::mend).
    pub fn fail(&self, path: &'static str, fault: Fault) {
        self.fail_after(path, 0, fault);
    }

    /// As [`fail`](Self::fail), once it has answered `more` of those requests.
    pub fn fail_after(&self, path: &'static str, more: usize, fault: Fault) {
        self.known().faults.push((path, more, fault));
    }

    /// Answers as it should again.
    pub fn mend(&self) {
        self.known().faults.clear();
    }

    /// Refuses orders that name a certificate they replace, with this kind of problem.
    pub fn refuse_replacing(&self, kind: Option<&'static str>) {
        self.known().refuses = kind;
    }

    /// Forgets every account.
    pub fn forget_accounts(&self) {
        let mut known = self.known();
        known.forgotten = known.accounts.len();
    }

    /// From now on `host` leads to a server with these HTTPS and plain ports.
    pub fn lead(&self, host: &str, https: SocketAddr, plain: Option<SocketAddr>) {
        let place = Place::Server(https, plain);
        self.known().places.insert(host.to_owned(), place);
    }

    /// From now on `host` leads to a server that shows what `shown` was given.
    pub fn lead_to_fake(&self, host: &str, shown: &Arc<FakeCertificateUse>) {
        let place = Place::Fake(Arc::clone(shown));
        self.known().places.insert(host.to_owned(), place);
    }

    /// The contacts of the accounts, in order.
    #[must_use]
    pub fn accounts(&self) -> Vec<String> {
        let known = self.known();
        let contacts = known.accounts.iter();
        contacts.map(|(_, contact)| contact.to_string()).collect()
    }

    /// What was ordered so far.
    #[must_use]
    pub fn ordered(&self) -> Vec<Ordered> {
        let known = self.known();
        known.orders.iter().map(|o| o.ordered.clone()).collect()
    }
}

impl Drop for AcmeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.shared.address);
        let _ = self.accepting.take().map(JoinHandle::join);
    }
}

/// How the authority encrypts its own connections.
fn encryption(issuer: &TestAuthority) -> Option<Arc<ServerConfig>> {
    issuer.valid(&["127.0.0.1"]).and_then(|pair| {
        let chain = CertificateDer::pem_slice_iter(pair.chain().as_bytes())
            .filter_map(Result::ok)
            .collect();
        PrivateKeyDer::from_pem_slice(pair.key().expose())
            .ok()
            .zip(
                ServerConfig::builder_with_provider(Arc::new(default_provider()))
                    .with_safe_default_protocol_versions()
                    .ok(),
            )
            .and_then(|(key, builder)| {
                let builder = builder.with_no_client_auth();
                builder.with_single_cert(chain, key).ok().map(Arc::new)
            })
    })
}

fn accept(
    listener: &TcpListener,
    config: &Arc<ServerConfig>,
    shared: &Arc<Shared>,
    stop: &AtomicBool,
) {
    for stream in listener.incoming().filter_map(Result::ok) {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let shared = Arc::clone(shared);
        // The thread ends by itself.
        let _ = ServerConnection::new(Arc::clone(config)).map(|session| {
            thread::spawn(move || answer(StreamOwned::new(session, stream), &shared))
        });
    }
}

/// An answer: its status, its headers, and its body.
struct Said(u16, Vec<(&'static str, String)>, String);

impl Said {
    fn json(status: u16, value: &Value) -> Self {
        Self(status, Vec::new(), value.to_string())
    }

    fn with(mut self, name: &'static str, value: String) -> Self {
        self.1.push((name, value));
        self
    }

    fn problem(status: u16, kind: &str, detail: &str) -> Self {
        let kind = format!("urn:ietf:params:acme:error:{kind}");
        Self::json(
            status,
            &json!({ "type": kind, "detail": detail, "status": status }),
        )
    }
}

/// Answers one request and closes the connection.
fn answer(stream: StreamOwned<ServerConnection, TcpStream>, shared: &Shared) {
    let mut reader = BufReader::new(stream);
    let mut head = (&mut reader)
        .lines()
        .map_while(Result::ok)
        .take_while(|line| !line.is_empty());
    let path = head
        .next()
        .and_then(|line| line.split(' ').nth(1).map(str::to_owned))
        .unwrap_or_default();
    let length = head
        .filter_map(|line| {
            line.split_once(':')
                .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        })
        .last()
        .unwrap_or_default();
    let mut body = vec![0; length];
    let body = reader.read_exact(&mut body).map(|()| body);
    let request = serde_json::from_slice(&body.unwrap_or_default()).unwrap_or_default();
    let Said(status, headers, body) = shared.answer(&path, &request);
    let headers: Vec<String> = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect();
    let length = body.len();
    let text = format!(
        "HTTP/1.1 {status} Said\r\nReplay-Nonce: nonce\r\nConnection: close\r\n\
         Content-Length: {length}\r\n{}\r\n{body}",
        headers.concat()
    );
    let stream = reader.get_mut();
    let _ = stream
        .write_all(text.as_bytes())
        .and_then(|()| stream.flush());
    stream.conn.send_close_notify();
    let _ = stream.flush();
}

/// The part `name` of a signed request, which is JSON in base64.
fn part(request: &Value, name: &str) -> Value {
    request[name]
        .as_str()
        .and_then(|text| Base64UrlUnpadded::decode_vec(text).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

impl Shared {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn url(&self, path: &str) -> String {
        format!("https://{}{path}", self.address)
    }

    fn answer(&self, path: &str, request: &Value) -> Said {
        let mut faults = self.known().faults.clone();
        faults.retain(|(from, more, _)| path.starts_with(from) && *more == 0);
        self.known()
            .faults
            .iter_mut()
            .filter(|(from, ..)| path.starts_with(from))
            .for_each(|(_, more, _)| *more = more.saturating_sub(1));
        for (.., fault) in &faults {
            match fault {
                Fault::Refuse(status, kind, detail) => {
                    return Said::problem(*status, kind, detail);
                }
                Fault::Say(text) => return Said(200, Vec::new(), (*text).to_owned()),
                Fault::Wait(time) => thread::sleep(*time),
            }
        }
        let (protected, payload) = (part(request, "protected"), part(request, "payload"));
        let mut parts = path.split('/').skip(1);
        let kind = parts.next().unwrap_or_default();
        let mut number = || parts.next().and_then(|part| part.parse::<usize>().ok());
        match (kind, number(), number()) {
            ("directory", ..) => self.directory(),
            ("account", ..) => self.account(&protected, &payload),
            ("order", None, _) => self.order(&protected, &payload),
            ("order", Some(order), _) => self.state(200, order),
            ("authorization", Some(order), Some(name)) => self.authorization(order, name),
            ("challenge", Some(order), Some(name)) => self.challenge(order, name, path),
            ("finalize", Some(order), _) => self.finalize(order, &payload),
            ("certificate", Some(order), _) => self.certificate(order),
            ("renewal", ..) => self.renewal(),
            // A number to use once, which every answer has.
            _ => Said(200, Vec::new(), String::new()),
        }
    }

    fn directory(&self) -> Said {
        let advises = self.known().advice.is_some();
        let directory = json!({
            "newNonce": self.url("/nonce"),
            "newAccount": self.url("/account"),
            "newOrder": self.url("/order"),
            "renewalInfo": advises.then(|| self.url("/renewal")),
        });
        Said::json(200, &directory)
    }

    fn account(&self, protected: &Value, payload: &Value) -> Said {
        // The fingerprint of a key is made from its parts in the order of the alphabet (RFC 7638), in
        // which these come.
        let key = &protected["jwk"];
        let parts = ["crv", "kty", "x", "y"].map(|name| format!("\"{name}\":{}", key[name]));
        let digest = Sha256::digest(format!("{{{}}}", parts.join(",")));
        let thumbprint = Base64UrlUnpadded::encode_string(&digest);
        let mut known = self.known();
        known
            .accounts
            .push((thumbprint, payload["contact"].clone()));
        let path = format!("/account/{}", known.accounts.len());
        Said::json(201, &json!({ "status": "valid" })).with("Location", self.url(&path))
    }

    fn order(&self, protected: &Value, payload: &Value) -> Said {
        let mut known = self.known();
        let account = protected["kid"]
            .as_str()
            .and_then(|kid| kid.rsplit('/').next())
            .and_then(|number| number.parse::<usize>().ok())
            .filter(|number| *number > known.forgotten)
            .and_then(|number| known.accounts.get(number.saturating_sub(1)))
            .map(|(thumbprint, _)| thumbprint.clone());
        let Some(thumbprint) = account else {
            return Said::problem(400, "accountDoesNotExist", "no such account");
        };
        if let Some(kind) = known.refuses.filter(|_| payload["replaces"].is_string()) {
            return Said::problem(409, kind, "not this certificate");
        }
        let names: Vec<String> = payload["identifiers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|identifier| identifier["value"].as_str().map(str::to_owned))
            .collect();
        let looked = vec![None; names.len()];
        known.orders.push(Order {
            thumbprint,
            ordered: Ordered {
                names,
                replaces: payload["replaces"].as_str().map(str::to_owned),
                proved: Vec::new(),
            },
            looked,
            certificate: None,
        });
        let order = known.orders.len().saturating_sub(1);
        drop(known);
        self.state(201, order)
            .with("Location", self.url(&format!("/order/{order}")))
    }

    fn state(&self, status: u16, number: usize) -> Said {
        let known = self.known();
        let Some(order) = known.orders.get(number) else {
            return Said::problem(404, "malformed", "no such order");
        };
        let state = if order.certificate.is_some() {
            "valid"
        } else if order.looked.iter().all(|l| matches!(l, Some(Ok(())))) {
            "ready"
        } else {
            "pending"
        };
        let identifiers: Vec<Value> = order
            .ordered
            .names
            .iter()
            .map(|name| json!({ "type": "dns", "value": name }))
            .collect();
        let authorizations: Vec<String> = (0..identifiers.len())
            .map(|name| self.url(&format!("/authorization/{number}/{name}")))
            .collect();
        let value = json!({
            "status": state,
            "identifiers": identifiers,
            "authorizations": authorizations,
            "finalize": self.url(&format!("/finalize/{number}")),
            "certificate": order
                .certificate
                .as_ref()
                .map(|_| self.url(&format!("/certificate/{number}"))),
            "replaces": order.ordered.replaces,
        });
        Said::json(status, &value)
    }

    fn authorization(&self, number: usize, name: usize) -> Said {
        let known = self.known();
        let found = known
            .orders
            .get(number)
            .and_then(|order| order.ordered.names.get(name).zip(order.looked.get(name)));
        let Some((host, looked)) = found else {
            return Said::problem(404, "malformed", "no such authorization");
        };
        let (state, error) = match looked {
            None => ("pending", None),
            Some(Ok(())) => ("valid", None),
            Some(Err(reason)) => ("invalid", Some(json!({ "detail": reason }))),
        };
        let challenges: Vec<Value> = known
            .ways
            .iter()
            .map(|way| {
                json!({
                    "type": way,
                    "url": self.url(&format!("/challenge/{number}/{name}/{way}")),
                    "token": token(number, name),
                    "status": state,
                    "error": error,
                })
            })
            .collect();
        let identifier = json!({ "type": "dns", "value": host });
        let value = json!({ "identifier": identifier, "status": state, "challenges": challenges });
        Said::json(200, &value)
    }

    /// Looks for the proof at once.
    fn challenge(&self, number: usize, name: usize, path: &str) -> Said {
        let way = path.rsplit('/').next().unwrap_or_default().to_owned();
        let found = {
            let known = self.known();
            known.orders.get(number).and_then(|order| {
                let host = order.ordered.names.get(name).cloned();
                host.map(|host| {
                    let place = known.places.get(&host).cloned();
                    (host, place, order.thumbprint.clone())
                })
            })
        };
        let token = token(number, name);
        let looked = found.map(|(host, place, thumbprint)| {
            let text = format!("{token}.{thumbprint}");
            place
                .ok_or_else(|| "no such host".to_owned())
                .and_then(|place| look(&place, &host, &way, &token, &text))
        });
        let mut known = self.known();
        if let Some((order, looked)) = known.orders.get_mut(number).zip(looked) {
            order.ordered.proved.push((way.clone(), looked.is_ok()));
            order
                .looked
                .iter_mut()
                .skip(name)
                .take(1)
                .for_each(|place| *place = Some(looked.clone()));
        }
        let url = self.url(path);
        Said::json(
            200,
            &json!({ "type": way, "url": url, "token": token, "status": "processing" }),
        )
    }

    fn finalize(&self, number: usize, payload: &Value) -> Said {
        let request = payload["csr"]
            .as_str()
            .and_then(|text| Base64UrlUnpadded::decode_vec(text).ok())
            .unwrap_or_default();
        let lifetime = self.known().lifetime;
        let now = Timestamp::now();
        let begin = now.checked_sub(lifetime / 100).unwrap_or(now);
        let end = now.checked_add(lifetime).unwrap_or(now);
        let Some(certificate) = self.issuer.sign(&request, (begin, end)) else {
            return Said::problem(400, "badCSR", "no request");
        };
        self.known()
            .orders
            .iter_mut()
            .skip(number)
            .take(1)
            .for_each(|order| order.certificate = Some(certificate.clone()));
        self.state(200, number)
    }

    fn certificate(&self, number: usize) -> Said {
        let known = self.known();
        let order = known.orders.get(number);
        order
            .and_then(|order| order.certificate.clone())
            .map_or_else(
                || Said::problem(404, "malformed", "no such certificate"),
                |certificate| Said(200, Vec::new(), certificate),
            )
    }

    fn renewal(&self) -> Said {
        self.known().advice.map_or_else(
            || Said::problem(404, "malformed", "no advice"),
            |(start, end)| {
                let window = json!({ "start": start.to_string(), "end": end.to_string() });
                Said::json(200, &json!({ "suggestedWindow": window }))
                    .with("Retry-After", "21600".to_owned())
            },
        )
    }
}

/// The token of one host name of an order.
fn token(order: usize, name: usize) -> String {
    format!("token-{order}-{name}")
}

/// Looks for the proof of `host` in one `way`, as the authority of a browser would.
fn look(place: &Place, host: &str, way: &str, token: &str, text: &str) -> Result<(), String> {
    match (place, way) {
        (Place::Server(https, _), "tls-alpn-01") => {
            greet(*https, host).and_then(|certificate| proves(&certificate, host, text))
        }
        (Place::Server(_, Some(plain)), "http-01") => ask(*plain, host, token).and_then(|found| {
            (found == text)
                .then_some(())
                .ok_or_else(|| "another text".into())
        }),
        (Place::Fake(shown), _) => shown.proof(|proof| match proof {
            Some(Proof::Tls { host: named, pair }) if named == host && way == "tls-alpn-01" => {
                CertificateDer::from_pem_slice(pair.chain().as_bytes())
                    .ok()
                    .ok_or("no certificate is shown".to_owned())
                    .and_then(|certificate| proves(&certificate, host, text))
            }
            Some(Proof::Http {
                token: named,
                text: found,
            }) if named == token && found == text && way == "http-01" => Ok(()),
            _ => Err("no proof is shown".to_owned()),
        }),
        _ => Err("connection refused".to_owned()),
    }
}

/// Whether `certificate` is for `host` and has the digest of `text` in its mark (RFC 8737).
fn proves(certificate: &CertificateDer<'_>, host: &str, text: &str) -> Result<(), String> {
    let has = |bytes: &[u8]| {
        certificate
            .windows(bytes.len())
            .any(|window| window == bytes)
    };
    // An octet string of 32 bytes.
    let mark = [&[4, 32], Sha256::digest(text).as_slice()].concat();
    (has(host.as_bytes()) && has(&mark))
        .then_some(())
        .ok_or_else(|| "the certificate is no proof".to_owned())
}

/// The text at the address of `token` on the plain port.
fn ask(plain: SocketAddr, host: &str, token: &str) -> Result<String, String> {
    Connection::open(plain)
        .and_then(|mut connection| {
            connection
                .send(&format!(
                    "GET /.well-known/acme-challenge/{token} HTTP/1.1\r\nHost: {host}\r\n\r\n"
                ))
                .and_then(|()| connection.answer())
        })
        .map(|reply| reply.text())
        .map_err(|error| error.to_string())
}

/// The certificate that a server shows to an authority which asks for `host`.
fn greet(https: SocketAddr, host: &str) -> Result<CertificateDer<'static>, String> {
    let config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .ok()
        .map(|builder| {
            let mut config = builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(AnyCertificate))
                .with_no_client_auth();
            config.alpn_protocols = vec![b"acme-tls/1".to_vec()];
            Arc::new(config)
        });
    config
        .ok_or("this system cannot encrypt".to_owned())
        .and_then(|config| {
            Connection::encrypted(https, host, &config)
                .map_err(|error| error.to_string())
                .and_then(|connection| {
                    let session = connection.session();
                    let shown = session.and_then(|session| session.peer_certificates());
                    let first = shown.and_then(|shown| shown.first().cloned());
                    first.ok_or("no certificate is shown".to_owned())
                })
        })
}

/// Takes every certificate: a proof is signed by the server itself.
#[derive(Debug)]
struct AnyCertificate;

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.verify_tls12_signature(message, certificate, signed)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}
