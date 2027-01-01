//! The store file's format, version 2 (specs/088-one-key-file/data-model.md):
//!
//! ```text
//! "WHISPERSECRETS" (14) | version u16 BE | store ID (16) | key check (32) | nonce (24) | ciphertext + tag (16)
//! ```
//!
//! Version 1 has no store ID, and is otherwise the same. It is read and never written.
//!
//! The ciphertext is the body sealed with XChaCha20-Poly1305 under the protection key; every
//! byte before it is the associated data, so a change anywhere in the file is detected. The body
//! is a count (u32), then for each secret its environment (u16 length, text), name (u16 length,
//! text), time (i64 seconds, u32 nanoseconds), and value (u32 length, bytes); all big-endian.

use chacha20poly1305::aead::{Aead, Generate, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use domain::configuration::EnvironmentName;
use domain::secrets::{KeyCheck, ProtectionKey, SecretName, SecretValue, Secrets, StoreId};
use jiff::Timestamp;
use zeroize::Zeroizing;

/// The first bytes of every store.
const MAGIC: &[u8; 14] = b"WHISPERSECRETS";

/// The format version this release writes. It also reads version 1.
pub const VERSION: u16 = 2;

/// The length of the header: magic, version, store ID, key check, and nonce.
pub const HEADER: usize = MAGIC.len() + 2 + 16 + 32 + 24;

/// The first bytes of a store that [`header`] needs: the longest header, and a tag.
pub const START: u64 = 104;

/// The length of the authentication tag after the ciphertext.
const TAG: usize = 16;

/// Nanoseconds in a second.
const NANOSECONDS: i128 = 1_000_000_000;

/// The largest store: 1,024 values of 64 KiB, with room for names and the header.
pub const MAX_FILE: u64 = 80 * 1024 * 1024;

/// What can be wrong with a store's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatError {
    /// Not a store, or too short or long to be one.
    NotAStore,
    /// A version this release does not read.
    Version(u16),
    /// The key check does not match the key.
    WrongKey,
    /// The authentication tag does not match: the file was altered.
    Altered,
    /// Authentic, but the body does not describe a valid set; only a bug could write one.
    Malformed,
}

/// The header of a store.
pub struct Header {
    /// The store's ID; version 1 has none.
    pub id: Option<StoreId>,
    /// The check of the key the store is sealed with.
    pub check: KeyCheck,
    nonce: [u8; 24],
    length: usize,
}

/// Reads the header of `bytes`, of which the first [`START`] are enough.
///
/// # Errors
///
/// [`FormatError::NotAStore`] or [`FormatError::Version`].
pub fn header(bytes: &[u8]) -> Result<Header, FormatError> {
    let (version, rest) = bytes
        .strip_prefix(MAGIC)
        .and_then(|rest| rest.split_first_chunk::<2>())
        .ok_or(FormatError::NotAStore)?;
    let (id, rest) = match u16::from_be_bytes(*version) {
        1 => (None, Some(rest)),
        VERSION => rest
            .split_first_chunk::<16>()
            .map_or((None, None), |(id, rest)| {
                (Some(StoreId::from_bytes(*id)), Some(rest))
            }),
        0 => (None, None),
        newer => return Err(FormatError::Version(newer)),
    };
    rest.and_then(|rest| rest.split_first_chunk::<32>())
        .and_then(|(check, rest)| {
            rest.split_first_chunk::<24>()
                .filter(|(_, rest)| rest.len() >= TAG)
                .map(|(nonce, rest)| Header {
                    id,
                    check: KeyCheck::from_bytes(*check),
                    nonce: *nonce,
                    length: bytes.len() - rest.len(),
                })
        })
        .ok_or(FormatError::NotAStore)
}

/// Opens `bytes` with `key`: checks the header, the key check, and the authentication tag, then
/// reads the body. The decrypted body is wiped once read.
///
/// # Errors
///
/// A [`FormatError`]; nothing is returned unless the whole file is authentic and valid.
pub fn open(bytes: &[u8], key: &ProtectionKey) -> Result<Secrets, FormatError> {
    let header = header(bytes)?;
    if !header.check.matches(key) {
        return Err(FormatError::WrongKey);
    }
    let (associated, ciphertext) = bytes.split_at(header.length);
    let body = cipher(key)
        .decrypt(
            &XNonce::from(header.nonce),
            Payload {
                msg: ciphertext,
                aad: associated,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| FormatError::Altered)?;
    decode(&body).ok_or(FormatError::Malformed)
}

/// Seals `secrets` of the store `id` with `key` and a new random nonce.
#[must_use]
pub fn seal(id: StoreId, secrets: &Secrets, key: &ProtectionKey) -> Vec<u8> {
    let nonce = XNonce::generate();
    let mut file = Vec::with_capacity(HEADER + body_length(secrets) + TAG);
    file.extend_from_slice(MAGIC);
    file.extend_from_slice(&VERSION.to_be_bytes());
    file.extend_from_slice(id.as_bytes());
    file.extend_from_slice(key.check().as_bytes());
    file.extend_from_slice(&nonce);
    let body = encode(secrets);
    // Encryption fails only for messages far longer than a store may be.
    let sealed = cipher(key)
        .encrypt(
            &nonce,
            Payload {
                msg: &body,
                aad: &file,
            },
        )
        .unwrap_or_default();
    file.extend_from_slice(&sealed);
    file
}

/// The cipher for `key`.
fn cipher(key: &ProtectionKey) -> XChaCha20Poly1305 {
    // The key's bytes go only into the cipher, which wipes them when dropped (its `zeroize`
    // feature is on).
    XChaCha20Poly1305::new(&(*key.expose()).into())
}

/// The length of the body of `secrets`, so it is written into a buffer that never grows (and so
/// never leaves a copy behind).
fn body_length(secrets: &Secrets) -> usize {
    4 + secrets
        .entries()
        .map(|(record, value)| {
            2 + record.environment.as_str().len()
                + 2
                + record.name.as_str().len()
                + 8
                + 4
                + 4
                // Only the length, to size the buffer.
                + value.expose().len()
        })
        .sum::<usize>()
}

/// The body of `secrets`, wiped when dropped. Lengths fit their fields: names are at most 128
/// characters, values at most 64 KiB, and a set at most 1,024 secrets.
fn encode(secrets: &Secrets) -> Zeroizing<Vec<u8>> {
    let mut body = Zeroizing::new(Vec::with_capacity(body_length(secrets)));
    body.extend_from_slice(
        &u32::try_from(secrets.len())
            .unwrap_or(u32::MAX)
            .to_be_bytes(),
    );
    for (record, value) in secrets.entries() {
        let environment = record.environment.as_str().as_bytes();
        let name = record.name.as_str().as_bytes();
        body.extend_from_slice(
            &u16::try_from(environment.len())
                .unwrap_or(u16::MAX)
                .to_be_bytes(),
        );
        body.extend_from_slice(environment);
        body.extend_from_slice(&u16::try_from(name.len()).unwrap_or(u16::MAX).to_be_bytes());
        body.extend_from_slice(name);
        // Whole seconds rounded down and the nanoseconds after them, so neither is negative.
        let nanoseconds = record.changed.as_nanosecond();
        let seconds = i64::try_from(nanoseconds.div_euclid(NANOSECONDS)).unwrap_or(0);
        let after = u32::try_from(nanoseconds.rem_euclid(NANOSECONDS)).unwrap_or(0);
        body.extend_from_slice(&seconds.to_be_bytes());
        body.extend_from_slice(&after.to_be_bytes());
        // The value goes into the body, which is sealed before it leaves this module and is wiped
        // when dropped.
        let value = value.expose();
        body.extend_from_slice(&u32::try_from(value.len()).unwrap_or(u32::MAX).to_be_bytes());
        body.extend_from_slice(value);
    }
    body
}

/// The set a body describes, or `None` when it describes no valid set. Every name and environment
/// goes through the domain's checks, so an authentic but malformed body is never trusted.
fn decode(body: &[u8]) -> Option<Secrets> {
    let (count, mut rest) = body.split_first_chunk::<4>()?;
    let mut secrets = Secrets::default();
    for _ in 0..u32::from_be_bytes(*count) {
        let (environment, after) = text(rest)?;
        let (name, after) = text(after)?;
        let (seconds, after) = after.split_first_chunk::<8>()?;
        let (nanoseconds, after) = after.split_first_chunk::<4>()?;
        let (length, after) = after.split_first_chunk::<4>()?;
        let (value, after) = after
            .split_at_checked(usize::try_from(u32::from_be_bytes(*length)).unwrap_or(usize::MAX))?;
        let changed = Timestamp::new(
            i64::from_be_bytes(*seconds),
            i32::try_from(u32::from_be_bytes(*nanoseconds)).ok()?,
        )
        .ok()?;
        secrets
            .set(
                EnvironmentName::new(environment).ok()?,
                SecretName::new(name).ok()?,
                SecretValue::new(value.to_vec()).ok()?,
                changed,
            )
            .ok()?;
        rest = after;
    }
    rest.is_empty().then_some(secrets)
}

/// A text field: a u16 length and UTF-8 bytes.
fn text(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let (length, rest) = bytes.split_first_chunk::<2>()?;
    let (text, rest) = rest.split_at_checked(usize::from(u16::from_be_bytes(*length)))?;
    std::str::from_utf8(text).ok().map(|text| (text, rest))
}
