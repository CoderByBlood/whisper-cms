//! Checking a proof, in two steps: first what can be judged without the message, so that a message
//! whose sender is not believed is not even read, and then the message.

use std::fmt;

use base64ct::{Base64, Encoding as _};
use hmac::digest::CtOutput;
use hmac::{Hmac, KeyInit as _, Mac as _};
use jiff::Timestamp;
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use super::{Form, ProofKind};
use crate::REDACTED;
use crate::configuration::InvalidValue;
use crate::endpoint::Endpoint;
use crate::secrets::SecretValue;

/// HMAC-SHA256.
pub(super) type Signing = Hmac<Sha256>;

/// The most seconds between the time in a signature and the moment at which it is checked, in either
/// direction.
const AROUND: u64 = 300;

/// How a secret of Standard Webhooks and of Stripe begins.
const WHSEC: &str = "whsec_";

/// Why a request has no right proof. It is for the log and for metrics, and never for the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum Unproven {
    /// A header is not there.
    #[error("the request has no proof")]
    Missing,
    /// A header is not written as the form says.
    #[error("the proof is not written as it should be")]
    Malformed,
    /// A header is there more than once.
    #[error("the request has a proof twice")]
    Repeated,
    /// It was signed more than 5 minutes ago, or is from the future.
    #[error("the message was signed more than 5 minutes before or after now")]
    Time,
    /// It was not made with the secret, or for another message.
    #[error("the proof does not fit the message and the secret")]
    Wrong,
}

impl Unproven {
    /// Every reason there is.
    pub const ALL: [Self; 5] = [
        Self::Missing,
        Self::Malformed,
        Self::Repeated,
        Self::Time,
        Self::Wrong,
    ];

    /// The name in metrics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Malformed => "malformed",
            Self::Repeated => "repeated",
            Self::Time => "time",
            Self::Wrong => "wrong",
        }
    }
}

/// A message whose sender is known, or whose endpoint wants no proof. It is made only by
/// [`Pending::finish`] and [`Proven::needless`].
///
/// ```compile_fail
/// let _ = domain::proof::Proven(b"anything".to_vec());
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proven<M>(M);

impl<M> Proven<M> {
    /// The `message` to an `endpoint` that needs no proof, or `None` when it needs one.
    #[must_use]
    pub fn needless(endpoint: &Endpoint, message: M) -> Option<Self> {
        endpoint.proof().is_none().then_some(Self(message))
    }

    /// The message.
    #[must_use]
    pub const fn message(&self) -> &M {
        &self.0
    }

    /// The message itself.
    #[must_use]
    pub fn into_message(self) -> M {
        self.0
    }
}

/// A secret, ready to check the proofs of an endpoint with. It is wiped from memory when it is
/// dropped, and no text form shows it.
pub struct ProofKey {
    pub(super) by: ProofKind,
    /// The secret as it was set, which only a token is.
    pub(super) secret: Zeroizing<Vec<u8>>,
    pub(super) signing: Signing,
}

impl fmt::Debug for ProofKey {
    /// Writes `[redacted]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

/// What is left to check once the message is there.
#[derive(Debug)]
pub struct Pending(Rest);

/// The rest of a check.
enum Rest {
    /// None: the caller gave the token.
    Nothing,
    /// The message has to be signed with one of the signatures. What is signed before it is already
    /// in the first.
    Message(Signing, Vec<CtOutput<Signing>>),
}

impl fmt::Debug for Rest {
    /// Writes `[redacted]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

impl ProofKey {
    /// The key for proofs `by` a secret.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for a secret that cannot be one of this kind: for
    /// [`Form::StandardWebhooks`] it must be base64 of 24 to 64 bytes, with or without `whsec_` before
    /// it, and for a token visible ASCII characters. The error does not have the secret.
    pub fn new(by: &ProofKind, secret: &SecretValue) -> Result<Self, InvalidValue> {
        let secret = Zeroizing::new(secret.expose().to_vec());
        let signing = match by {
            ProofKind::Signature(Form::StandardWebhooks) => {
                let text = std::str::from_utf8(&secret).unwrap_or_default();
                let written = text.strip_prefix(WHSEC).unwrap_or(text);
                let key = Base64::decode_vec(written).map(Zeroizing::new).ok();
                let key = key.filter(|key| (24..=64).contains(&key.len()));
                let key = key.ok_or(InvalidValue::Malformed {
                    reason: "must be `whsec_` and then base64 of 24 to 64 bytes",
                })?;
                signing(&key)
            }
            ProofKind::Signature(_) => signing(&secret),
            ProofKind::Token(_) if secret.iter().all(u8::is_ascii_graphic) => signing(&secret),
            ProofKind::Token(_) => {
                return Err(InvalidValue::Malformed {
                    reason: "must be visible ASCII characters without spaces, as it is sent in a \
                             header",
                });
            }
        };
        Ok(Self {
            by: by.clone(),
            secret,
            signing,
        })
    }

    /// Checks what can be checked of a request's `headers` at `moment`, before its message is read.
    ///
    /// ```
    /// use domain::configuration::InvalidValue;
    /// use domain::proof::{Form, ProofKey, ProofKind, Unproven};
    /// use domain::secrets::SecretValue;
    /// use jiff::Timestamp;
    ///
    /// let secret = SecretValue::new(b"It's a Secret to Everybody".to_vec())?;
    /// let key = ProofKey::new(&ProofKind::Signature(Form::Github), &secret)?;
    /// let signature = "sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";
    /// let headers = [("X-Hub-Signature-256", signature.as_bytes())];
    /// let now = Timestamp::UNIX_EPOCH;
    /// let check = |message| key.begin(&headers, now).and_then(|pending| pending.finish(message));
    /// assert!(check("Hello, World!").is_ok());
    /// assert_eq!(check("Hello, World?").err(), Some(Unproven::Wrong));
    /// # Ok::<(), InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Every [`Unproven`]; [`Unproven::Wrong`] only for a token.
    pub fn begin(&self, headers: &[(&str, &[u8])], moment: Timestamp) -> Result<Pending, Unproven> {
        let one = |name: &str| one(headers, &[name]);
        let message = |before: &[&str], given: Vec<CtOutput<Signing>>| {
            let mut signing = self.signing.clone();
            for part in before {
                signing.update(part.as_bytes());
            }
            Pending(Rest::Message(signing, given))
        };
        match &self.by {
            ProofKind::Token(header) => self.token(one(header.as_str())?, header.as_str()),
            ProofKind::Signature(Form::Github) => {
                let given = one("x-hub-signature-256")?.strip_prefix("sha256=");
                Ok(message(
                    &[],
                    vec![given.and_then(hex).ok_or(Unproven::Malformed)?],
                ))
            }
            ProofKind::Signature(Form::Forgejo) => {
                let given = hex(one("x-forgejo-signature")?).ok_or(Unproven::Malformed)?;
                Ok(message(&[], vec![given]))
            }
            ProofKind::Signature(Form::Shopify) => {
                let names = ["x-shopify-hmac-sha256", "shopify-hmac-sha256"];
                let given = base64(self::one(headers, &names)?).ok_or(Unproven::Malformed)?;
                Ok(message(&[], vec![given]))
            }
            ProofKind::Signature(Form::Stripe) => {
                let (time, given) = stripe(one("stripe-signature")?).ok_or(Unproven::Malformed)?;
                near(time, moment)?;
                Ok(message(&[time, "."], given))
            }
            ProofKind::Signature(Form::Slack) => {
                let given = one("x-slack-signature")?.strip_prefix("v0=").and_then(hex);
                let time = one("x-slack-request-timestamp")?;
                let given = given.ok_or(Unproven::Malformed)?;
                near(time, moment)?;
                Ok(message(&["v0:", time, ":"], vec![given]))
            }
            ProofKind::Signature(Form::StandardWebhooks) => {
                let id = one("webhook-id")?;
                let time = one("webhook-timestamp")?;
                let given = one("webhook-signature")?;
                let given = given.split(' ').filter_map(|one| one.strip_prefix("v1,"));
                let given: Option<Vec<_>> = given.map(base64).collect();
                let given = given.filter(|given| !given.is_empty() && !id.is_empty());
                let given = given.ok_or(Unproven::Malformed)?;
                near(time, moment)?;
                Ok(message(&[id, ".", time, "."], given))
            }
        }
    }

    /// Checks the token in the value `given` of `header`. Signatures of both are compared, so that the
    /// time it takes says nothing about the secret, not even its length.
    fn token(&self, given: &str, header: &str) -> Result<Pending, Unproven> {
        let token = if header == "authorization" {
            let (scheme, token) = given.split_once(' ').ok_or(Unproven::Malformed)?;
            let bearer = scheme.eq_ignore_ascii_case("bearer");
            bearer
                .then(|| token.trim_start())
                .ok_or(Unproven::Malformed)?
        } else {
            given
        };
        let signed = |text: &[u8]| self.signing.clone().chain_update(text).finalize();
        if signed(token.as_bytes()) == signed(&self.secret) {
            Ok(Pending(Rest::Nothing))
        } else {
            Err(Unproven::Wrong)
        }
    }
}

impl Pending {
    /// Takes the next `piece` of a message that nobody keeps. All pieces, one after the other, are the message.
    pub fn read(&mut self, piece: &[u8]) {
        if let Rest::Message(signing, _) = &mut self.0 {
            signing.update(piece);
        }
    }

    /// Checks the message whose last piece was [read](Self::read).
    ///
    /// # Errors
    ///
    /// [`Unproven::Wrong`].
    pub fn end(self) -> Result<(), Unproven> {
        self.finish([]).map(|_| ())
    }

    /// Checks the `message`, whose sender is proven afterwards.
    ///
    /// # Errors
    ///
    /// [`Unproven::Wrong`].
    pub fn finish<M: AsRef<[u8]>>(self, message: M) -> Result<Proven<M>, Unproven> {
        if self.fits(message.as_ref()) {
            Ok(Proven(message))
        } else {
            Err(Unproven::Wrong)
        }
    }

    /// Whether the `message` has one of the signatures.
    fn fits(self, message: &[u8]) -> bool {
        match self.0 {
            Rest::Nothing => true,
            Rest::Message(signing, given) => {
                let right = signing.chain_update(message).finalize();
                given.contains(&right)
            }
        }
    }
}

/// What signs with `key`, of any length: as HMAC says, a long one is hashed, and what is left of the
/// first block is zero.
fn signing(key: &[u8]) -> Signing {
    let hashed: Zeroizing<[u8; 32]> = Zeroizing::new(Sha256::digest(key).into());
    let mut block = Zeroizing::new([0; 64]);
    let key = if key.len() > block.len() {
        hashed.as_slice()
    } else {
        key
    };
    block.iter_mut().zip(key).for_each(|(to, from)| *to = *from);
    Signing::new((&*block).into())
}

/// The value of the only header of `headers` that has one of `names`.
fn one<'a>(headers: &[(&str, &'a [u8])], names: &[&str]) -> Result<&'a str, Unproven> {
    let mut found = headers
        .iter()
        .filter(|(name, _)| names.iter().any(|wanted| wanted.eq_ignore_ascii_case(name)));
    let (_, value) = found.next().ok_or(Unproven::Missing)?;
    if found.next().is_some() {
        return Err(Unproven::Repeated);
    }
    std::str::from_utf8(value).or(Err(Unproven::Malformed))
}

/// Whether `time`, in seconds since 1970, is near `moment`.
fn near(time: &str, moment: Timestamp) -> Result<(), Unproven> {
    let digits = time.bytes().all(|byte| byte.is_ascii_digit());
    let time = time.parse::<i64>().ok().filter(|_| digits);
    let time = time.ok_or(Unproven::Malformed)?;
    if moment.as_second().abs_diff(time) > AROUND {
        Err(Unproven::Time)
    } else {
        Ok(())
    }
}

/// The time and the signatures of the value of `Stripe-Signature`: `t=<time>,v1=<signature>`, with as
/// many `v1` as there are secrets, and others that do not matter.
fn stripe(value: &str) -> Option<(&str, Vec<CtOutput<Signing>>)> {
    let parts = value.split(',').map(|part| part.split_once('='));
    let parts: Vec<(&str, &str)> = parts.collect::<Option<_>>()?;
    let of = |name: &'static str| {
        let parts = parts.iter().filter(move |(key, _)| *key == name);
        parts.map(|(_, value)| *value)
    };
    let mut times = of("t");
    let time = times.next().filter(|_| times.next().is_none())?;
    let given: Vec<_> = of("v1").map(hex).collect::<Option<_>>()?;
    (!given.is_empty()).then_some((time, given))
}

/// The signature that `text` is in hexadecimal digits.
fn hex(text: &str) -> Option<CtOutput<Signing>> {
    let mut bytes = [0; 32];
    if text.len() != 64 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    for (byte, digits) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
        let digit = |digit: &u8| char::from(*digit).to_digit(16);
        let value = digits
            .iter()
            .filter_map(digit)
            .fold(0, |all, one| all * 16 + one);
        *byte = u8::try_from(value).unwrap_or_default();
    }
    Some(CtOutput::new(bytes.into()))
}

/// The signature that `text` is in base64.
fn base64(text: &str) -> Option<CtOutput<Signing>> {
    let bytes = Base64::decode_vec(text).ok()?;
    let bytes: [u8; 32] = bytes.try_into().ok()?;
    Some(CtOutput::new(bytes.into()))
}
