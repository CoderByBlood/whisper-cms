//! The key of a service: how it is sent, and how it is found in what comes back
//! (specs/028-outbound-network research R9).

use std::fmt;

use base64ct::{Base64, Base64UrlUnpadded, Encoding};
use zeroize::Zeroizing;

use super::{KeyKind, ServiceAnswer};
use crate::REDACTED;
use crate::configuration::InvalidValue;
use crate::secrets::SecretValue;

/// The fewest bytes of a secret that is sent to a service. A shorter one would be found in answers by
/// chance.
const SHORTEST: usize = 8;

/// The key that a service wants, ready to be sent. It is wiped from memory when it is dropped, and no
/// text form shows it.
///
/// ```
/// use domain::secrets::SecretValue;
/// use domain::service::{KeyKind, ServiceKey};
///
/// let secret = SecretValue::new(b"open-sesame".to_vec())?;
/// let key = ServiceKey::new(&KeyKind::User("api".to_owned()), &secret)?;
/// assert_eq!((key.header(), key.value()), ("authorization", "Basic YXBpOm9wZW4tc2VzYW1l"));
/// assert_eq!(format!("{key:?}"), "[redacted]");
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
pub struct ServiceKey {
    header: String,
    value: Zeroizing<String>,
    /// The secret in every form in which it is looked for.
    forms: Vec<Zeroizing<Vec<u8>>>,
}

impl fmt::Debug for ServiceKey {
    /// Writes `[redacted]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

impl ServiceKey {
    /// The key that is `secret`, sent `by` a header.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for a secret of fewer than 8 bytes, and for one that is not visible
    /// ASCII with spaces only between its characters, such as one that ends with a line break.
    pub fn new(by: &KeyKind, secret: &SecretValue) -> Result<Self, InvalidValue> {
        let malformed = |reason| Err(InvalidValue::Malformed { reason });
        let bytes = secret.expose();
        if bytes.len() < SHORTEST {
            return malformed("must have at least 8 bytes to be the key of a service");
        }
        let text = std::str::from_utf8(bytes).unwrap_or_default();
        let right = text.trim() == text && text.bytes().all(|byte| matches!(byte, b' '..=b'~'));
        if text.is_empty() || !right {
            return malformed(
                "must have only visible ASCII characters, and no line break at its end, to be the \
                 key of a service",
            );
        }
        let value = match by {
            KeyKind::Bearer => format!("Bearer {text}"),
            KeyKind::Header(_) => text.to_owned(),
            KeyKind::User(name) => {
                let both = Zeroizing::new(format!("{name}:{text}"));
                let both = Zeroizing::new(Base64::encode_string(both.as_bytes()));
                format!("Basic {}", both.as_str())
            }
        };
        let mut forms = vec![Zeroizing::new(bytes.to_vec())];
        for before in 0..3 {
            forms.push(within::<Base64>(bytes, before));
            forms.push(within::<Base64UrlUnpadded>(bytes, before));
        }
        Ok(Self {
            header: by.header().to_owned(),
            value: Zeroizing::new(value),
            forms,
        })
    }

    /// The header that has it, in lower case.
    #[must_use]
    pub fn header(&self) -> &str {
        &self.header
    }

    /// The value of that header, for the adapter that sends it. Every call is a place where the key
    /// leaves this wrapper, which reviews look for.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Whether `answer` has the secret: as it is, or in base64, alone or with something around it, or
    /// either with characters written as `%2F`.
    #[must_use]
    pub fn is_in(&self, answer: &ServiceAnswer) -> bool {
        let headers = answer.headers().iter();
        let headers = headers.flat_map(|(name, value)| [name.as_bytes(), value.as_bytes()]);
        headers
            .chain([answer.content()])
            .any(|bytes| self.is_plainly_in(bytes) || self.is_plainly_in(&decoded(bytes)))
    }

    /// Whether `bytes` have one of the forms.
    fn is_plainly_in(&self, bytes: &[u8]) -> bool {
        let firsts = self.forms.iter().filter_map(|form| form.first().copied());
        let mut begins = [false; 256];
        for first in firsts {
            let begins = begins.get_mut(usize::from(first));
            let _ = begins.map(|begins| *begins = true);
        }
        let begins = |byte: u8| begins.get(usize::from(byte)).is_some_and(|begins| *begins);
        let places = bytes.iter().enumerate().filter(|(_, byte)| begins(**byte));
        places
            .filter_map(|(at, _)| bytes.get(at..))
            .any(|rest| self.forms.iter().any(|form| rest.starts_with(form)))
    }
}

/// The characters that `secret` has in base64 after as many bytes as `before` says, whatever these and
/// those after it are.
fn within<E: Encoding>(secret: &[u8], before: usize) -> Zeroizing<Vec<u8>> {
    let mut bytes = Zeroizing::new(vec![0; before]);
    bytes.extend_from_slice(secret);
    let text = Zeroizing::new(E::encode_string(&bytes));
    // A character has 6 bits. Those that have bits of others are left out.
    let own = (before * 8).div_ceil(6)..bytes.len() * 8 / 6;
    Zeroizing::new(text.as_bytes().get(own).unwrap_or_default().to_vec())
}

/// `bytes` with every `%2F` replaced by the byte that it stands for. Nothing if there is none.
fn decoded(bytes: &[u8]) -> Zeroizing<Vec<u8>> {
    let mut found = Zeroizing::new(Vec::new());
    if !bytes.contains(&b'%') {
        return found;
    }
    let digit = |byte: u8| {
        let digit = char::from(byte).to_digit(16)?;
        u8::try_from(digit).ok()
    };
    let mut rest = bytes;
    while let [first, more @ ..] = rest {
        let pair = match rest {
            [b'%', high, low, after @ ..] => digit(*high)
                .zip(digit(*low))
                .map(|(high, low)| (high * 16 + low, after)),
            _ => None,
        };
        let (byte, after) = pair.unwrap_or((*first, more));
        found.push(byte);
        rest = after;
    }
    found
}
