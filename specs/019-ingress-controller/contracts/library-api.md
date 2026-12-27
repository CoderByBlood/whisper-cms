# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Each item is documented in rustdoc; this file fixes names, behaviour, and errors.

## `domain::ingress`

```rust
impl RateLimit {
    pub fn new(requests_per_minute: i64, burst: Option<i64>) -> Result<Self, InvalidValue>;
    pub const fn requests_per_minute(&self) -> u32;
    pub const fn burst(&self) -> u32;
    /// The next `full_at`, or how long to wait. Times are since any fixed moment.
    pub fn admit(&self, full_at: Duration, now: Duration) -> Result<Duration, Duration>;
}
impl VisitorAddress { pub fn of(address: IpAddr) -> Self; }
/// One address or network, shown as it is written. Each is parsed by itself, so that every problem of a list is reported.
impl Network { pub fn parse(value: &str) -> Result<Self, InvalidValue>; }
impl TrustedProxies {
    pub fn new(networks: Vec<Network>) -> Result<Self, InvalidValue>;
    pub fn networks(&self) -> &[Network];
    pub fn trusts(&self, address: IpAddr) -> bool;
    pub fn visitor(&self, peer: IpAddr, forwarded: &[&str]) -> Visitor;
}
pub enum Visitor { Known(VisitorAddress), Unknown }
impl Origin { pub fn parse(value: &str) -> Result<Self, InvalidValue>; pub fn as_str(&self) -> &str; }
impl CorsRules {
    pub fn new(rules: Vec<CorsRule>) -> Result<Self, Vec<CorsError>>;
    pub fn is_empty(&self) -> bool;
    pub fn iter(&self) -> impl Iterator<Item = &CorsRule>;
    pub fn of(&self, address: &Address) -> Option<&CorsRule>;
}
/// Positions in the list that was given.
pub enum CorsError { TooMany, NoOrigin, Duplicate { first: usize, second: usize } }
impl CorsRule {
    /// The path of a rule, which a redirect's `from` may not be when it is the home address.
    pub fn parse_path(text: &str, base: &BaseAddress) -> Result<Address, InvalidValue>;
    pub const fn everyone(path: Address) -> Self;
    pub fn named(path: Address, origins: Vec<Origin>) -> Result<Self, Vec<CorsError>>;
    pub const fn path(&self) -> &Address;
    /// `None` when every website is permitted.
    pub fn origins(&self) -> Option<impl Iterator<Item = &Origin>>;
    pub fn permits(&self, origin: Option<&str>) -> Permission;
}
pub enum Permission { Everyone, This, No }
```

`SiteConfiguration` gains `rate_limit() -> Option<RateLimit>`, `cors() -> &CorsRules`, `with_rate_limit`, and `with_cors`.
`ServerSettings` gains `trusted_proxies: TrustedProxies`, and `InvalidValue` gains `BadPath { reason }`, for the path of a CORS rule.

## `domain`: ways of serving and certificates

```rust
impl HostName { pub fn parse(value: &str) -> Result<Self, InvalidValue>; pub fn as_str(&self) -> &str; }
pub enum ServingWay {
    SameMachine { listen: LoopbackAddress },
    Encrypted { listen: SocketAddr, http_listen: Option<SocketAddr>, source: CertificateSource, hosts: SiteHosts },
    BehindProxy { listen: SocketAddr, proxies: TrustedProxies },
}
impl ServingWay { pub fn of(settings: &ServerSettings, base: &BaseAddress) -> Result<Self, Vec<WayProblem>>; }
impl SiteHosts { pub fn role(&self, host: &str) -> HostRole; pub fn names(&self) -> impl Iterator<Item = &str>; }
impl CertificateFacts { pub fn renew_from(&self) -> Timestamp; pub fn state(&self, now: Timestamp) -> CertificateState; }
impl Attempts {
    pub fn due(&self, facts: Option<&CertificateFacts>, advised: Option<Timestamp>, now: Timestamp) -> Due;
    pub fn failed(self, now: Timestamp, has_certificate: bool, told: Option<Timestamp>) -> Self;
}
pub enum Due { Now, At(Timestamp) }
```

`LoopbackAddress` can only be made from a loopback address. `application::configuration::check_serving_way(&LoadedConfiguration, settings_path)` gives the way, or the problems at their
places in the settings file, for `whisper validate` and `whisper serve`.

## `application::certificates`

```rust
/// Checks certificates and puts them in use. Adapter: `adapter-http`.
pub trait CertificateUse {
    /// Errors: `CertificateError::{Unreadable, KeyDoesNotFit, NotCovered { host }, NotYetValid { from, now }, Ended { at, now }}`
    fn check(&self, pair: &CertificatePair, hosts: &SiteHosts, now: Timestamp) -> Result<CertificateFacts, CertificateError>;
    /// Every handshake from then on uses `pair`; open connections go on. Nothing changes on an error.
    fn put_in_use(&self, pair: &CertificatePair) -> Result<(), CertificateError>;
    /// Answers the authority until `withdraw`. Errors: as `put_in_use`; then no proof is shown.
    fn prove(&self, proof: Proof) -> Result<(), CertificateError>;
    fn withdraw(&self);
}
/// Reads a certificate of one's own. Adapter: `adapter-secrets`.
pub trait CertificateFiles {
    /// Errors: `CertificateError::{Io, KeyFileExposed, TooLarge}`
    fn read(&self, chain: &Path, key: &Path) -> Result<CertificatePair, CertificateError>;
}
/// Asks a certificate authority. Adapter: `adapter-acme`.
pub trait CertificateAuthority {
    /// Makes an account, and gives what identifies it later.
    fn register(&self) -> Result<SecretValue, AuthorityError>;
    /// Errors: `AuthorityError::{Unreachable, TimedOut, Refused { reason, not_before }, UnknownAccount, Unproved { host, reason }, NoWay, Invalid}`
    fn obtain(&self, order: &Order<'_>, proofs: &impl CertificateUse) -> Result<CertificatePair, AuthorityError>;
    /// When the authority advises to renew; `None` when it does not say.
    fn advice(&self, account: &SecretValue, pair: &CertificatePair) -> Result<Option<Timestamp>, AuthorityError>;
}
pub struct Order<'a> { pub account: &'a SecretValue, pub names: &'a [String], pub replaces: Option<&'a CertificatePair>, pub way: ProofWay }
pub enum ProofWay { Tls, Http }
pub enum Proof { Tls { host: String, pair: CertificatePair }, Http { token: String, text: String } }

/// One's own certificate: reads the files, and takes new ones into use when they pass.
impl KeepOwn<F, U, M> { pub fn step(&mut self, now: Timestamp) -> Step; }
/// An automatic one. The first step uses what is kept, without the network; every other asks when something is due.
impl KeepAutomatic<A, S, K, U, M> {
    /// Errors: `OpenError`, when the secrets store, or its protection key, or what is kept there cannot be used.
    pub fn open(..) -> Result<Self, OpenError>;
    /// Can take minutes, so it reads the clock before and after.
    pub fn step(&mut self, clock: &impl Fn() -> Timestamp) -> Step;
}
pub struct Step { pub in_use: Option<CertificateFacts>, pub happened: Vec<Event>, pub next: Timestamp }
pub enum Event {
    InUse(CertificateFacts), FilesRefused(CertificateError), NotObtained { reason: String, next: Timestamp },
    NotStored { reason: String }, NotRenewed { ends: Timestamp, last_days: bool },
}
```

`adapter-acme`: `AcmeAuthority::new(&AutomaticCertificate, Patience)`, where `Patience { exchange, attempt }` is by default 30 seconds and 5 minutes.

- `obtain` returns within 5 minutes and always calls `withdraw` before it returns. It never changes what is in use.
- `obtain` is called only after the attempt was stored.
- `AuthorityError` and `Event` contain neither keys nor the account.
- `TrustedReader` gains `CertificateKeeper`; `SecretName` gains `automatic_certificate()`, which `set_secret` refuses from the command line.

Each port has a fake and a conformance suite in `testkit`. `testkit` gains an ACME authority over HTTPS on a loopback port, which can be told to refuse, to be slow, and to give short lifetimes.

## `adapter-http`

```rust
/// What the ingress controller goes by.
pub struct IngressRules {
    pub trusted_proxies: TrustedProxies,
    pub rate_limit: Option<RateLimit>,
    pub cors: CorsRules,
    pub base_address: BaseAddress,
}
/// Where the server listens, and what it does there.
pub enum Listening {
    SameMachine(LoopbackAddress),
    Encrypted { listen: SocketAddr, http: Option<SocketAddr>, hosts: SiteHosts, certificates: ServingCertificates },
    BehindProxy(SocketAddr),
}
/// Cheap to clone; every clone is the same one. Implements `CertificateUse`.
pub struct ServingCertificates;
impl Server {
    /// Binds every port, or none.
    pub fn bind(listening: Listening) -> Result<Self, BindError>;
    pub fn run<A, C, M>(self, limits: Limits, rules: IngressRules, answers: Arc<A>, clock: C, metrics: M) -> Stopped;
}
```

`Server::on` takes one listener that already listens, and serves the site there to this machine only. `Server::plain_address` gives the address of the plain port. On `SameMachine`, a peer that is not
on this machine is closed too, whatever the address. `Limits` gains `address_bytes` (8 KiB), `body_bytes` (1 MiB), `visitor_connections` (100), `visitors` (200,000), `forgetting` (1 minute), `handshake` (15 s),
`visitor_answers` (16), `visitor_unfinished` (200), and those of research R15: `streams`, `cancelled`, `own_resets`, `idle_bytes`, `unread`.

`run` behaves as contracts/http.md says. `Answers` is asked only for admitted requests that are not for the health address. The clock is
read only for those. 
## `whisper serve`

`certificate NAMES, by ISSUER, until DATE`, and then `serving URL fingerprint …`; while there is no certificate, `waiting for a certificate from DIRECTORY`. `ISSUER` is the whole distinguished name. Why an attempt failed, and when the
next is, goes to the log on stderr, as everything that happens while the server runs. JSON: `serving` gains `url`, `way` (`same_machine`, `own_certificate`, `automatic_certificate`, `behind_proxy`), and `certificate` (`names`, `issuer`,
`ends`) or `null`; it is written when the site is served. New reasons of `refused`: those of contracts/configuration.md, `certificate_unreadable`, `certificate_key`, `certificate_names`, `certificate_time`, `key_file_exposed`, and `secrets`. `CertificateError::refusal()` gives those of the operator's own certificate.
