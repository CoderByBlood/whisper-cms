//! Contract tests for `domain::policy::SigningKey` and `KeyFingerprint`
//! (specs/008-commit-signer-verification/data-model.md). The fixture keys were made with
//! `ssh-keygen`, and their fingerprints are what `ssh-keygen -l -E sha256` prints.

use base64ct::{Base64, Encoding as _};
use domain::configuration::InvalidValue;
use domain::policy::SigningKey;
use proptest::prelude::*;

const ED25519: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIC7pTlN1laDT6iFyPKIt8hD5lCF+l35ER6mNseZFEha0";
const P256: &str = concat!(
    "AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBNo0IoNIZC3seTVMxK",
    "giAN8PPNQjkek/RsEEB8xkvwCHGRvr4I28IccfKyiyC/fQSATdgj6W2X8rJV8h8jFjYYc=",
);
const P384: &str = concat!(
    "AAAAE2VjZHNhLXNoYTItbmlzdHAzODQAAAAIbmlzdHAzODQAAABhBNo8qkY/FNrfSZifrE",
    "TkfSVo04+VPG2NMmayEBULkEtrqta0vd0plfy/CgRb8xFOvjrnKeIKhvACL3p2ehJ5kHC2",
    "HGst636/8gl7kQGqCC1bctgiUvLfeQljaOVlXpasng==",
);
const P521: &str = concat!(
    "AAAAE2VjZHNhLXNoYTItbmlzdHA1MjEAAAAIbmlzdHA1MjEAAACFBAGtWpzTsjWyZ93ww1",
    "s0dP6ZyIOLW9+y+kuYoLK7UNaS4M2N9W9Td6N4ox0rnJWe5uFlh7NgDlim5Bl4Fbe7tD2Z",
    "PwHGRm2oMaDajJjaSr1E2a7CFjOBeuzE41jYwmiXL2vHDcBa9xTy00MC4vtZADqKIKFkds",
    "L9gCy2yXEP/ap0sep+GA==",
);
const RSA: &str = concat!(
    "AAAAB3NzaC1yc2EAAAADAQABAAABAQCjDRRdoDzC1PrzfGuWa7zei6yJCHCSlTpxnzVv+j",
    "dcEkxHUNzuKewRcLOBZcSMRk7wv1vrBCS2MTuWsL0VtgNDyPTZIpRH9pLJmD7yy89b0B5l",
    "b0XY2N3m/1kwnUnDa1A90oZTWGrXUirbrUXEp/evRLPaJy21mCGyHUY3sKlcr41gyjwVnU",
    "/iCropEg5PSzVxtLlfy639b3EPi0ZhUtLHB6rDS4m/jmRdwwdLrS1MF4mWGzdfrgV/Rn85",
    "S7D6+SIXlZXxy7BKEe6ZONA1l0uoFVrljXpBhYRrXAHA1ex7fjHRkNdm5G/c57ucMxH6yJ",
    "OsMN2BA61vPmhUOaJzFaR9",
);

/// The wire form of a key of the fields `fields`.
fn blob(fields: &[&[u8]]) -> Vec<u8> {
    fields.iter().fold(Vec::new(), |mut blob, field| {
        let length = u32::try_from(field.len()).unwrap_or(u32::MAX);
        blob.extend(length.to_be_bytes());
        blob.extend(*field);
        blob
    })
}

#[test]
fn every_accepted_type_parses_with_the_fingerprint_ssh_keygen_shows() -> Result<(), InvalidValue> {
    for (kind, data, fingerprint) in [
        (
            "ssh-ed25519",
            ED25519,
            "SHA256:OFQ/ueQbrVt02DGMQdRjRubNIMqML7xSQLKEWcTyb24",
        ),
        (
            "ecdsa-sha2-nistp256",
            P256,
            "SHA256:T76fH5UFuLZt5lPx/p+rZeEEv6IKAlHI2mdxSWh0h7Q",
        ),
        (
            "ecdsa-sha2-nistp384",
            P384,
            "SHA256:4gD3MFQaeTS252Pg9q46QaRlTeYnDP+ITr36zjAwFDw",
        ),
    ] {
        let key = SigningKey::parse(&format!("{kind} {data} ana laptop"))?;
        assert_eq!(key.kind(), kind);
        assert_eq!(key.fingerprint().to_string(), fingerprint);
        assert_eq!(key.to_string(), format!("{kind} {data}"));
        assert!(!format!("{key:?}").contains("laptop"));
        assert_eq!(SigningKey::from_blob(key.blob().to_vec())?, key);
        assert_eq!(SigningKey::parse(&format!("  {kind}  {data}\n"))?, key);
    }
    Ok(())
}

#[test]
fn a_security_key_ed25519_key_is_accepted() -> Result<(), InvalidValue> {
    let wire = blob(&[b"sk-ssh-ed25519@openssh.com", &[7; 32], b"ssh:"]);
    let key = SigningKey::from_blob(wire.clone())?;
    assert_eq!(key.kind(), "sk-ssh-ed25519@openssh.com");
    assert_eq!(key.blob(), wire);
    assert_eq!(SigningKey::parse(&key.to_string())?, key);
    Ok(())
}

#[test]
fn other_key_types_are_unsupported() {
    for text in [
        format!("ssh-rsa {RSA} ana"),
        format!("ecdsa-sha2-nistp521 {P521}"),
        "ssh-dss AAAAB3NzaC1kc3M=".to_owned(),
        format!("no-pty ssh-ed25519 {ED25519}"),
    ] {
        assert_eq!(
            SigningKey::parse(&text),
            Err(InvalidValue::UnsupportedKey),
            "{text}"
        );
    }
    assert_eq!(
        SigningKey::from_blob(blob(&[b"ssh-rsa", &[1], &[2]])),
        Err(InvalidValue::UnsupportedKey)
    );
    let message = InvalidValue::UnsupportedKey.to_string();
    for kind in SigningKey::KINDS {
        assert!(message.contains(kind), "{message}");
    }
}

#[test]
fn malformed_keys_are_invalid() {
    for text in [
        String::new(),
        "ssh-ed25519".to_owned(),
        ED25519.to_owned(),
        "ssh-ed25519 not*base64".to_owned(),
        format!("ssh-ed25519 {P256}"),
        format!("ssh-ed25519 {RSA}"),
        format!("ssh-ed25519 {ED25519}\nssh-ed25519 {ED25519}"),
        "ssh-ed25519 AAAA".to_owned(),
    ] {
        assert_eq!(
            SigningKey::parse(&text),
            Err(InvalidValue::InvalidKey),
            "{text}"
        );
    }
    let point = [4; 65];
    let compressed = [2; 65];
    for wire in [
        Vec::new(),
        vec![0, 0, 0, 9, 1],
        blob(&[b"ssh-ed25519"]),
        blob(&[b"ssh-ed25519", &[7; 31]]),
        blob(&[b"ssh-ed25519", &[7; 32], b"more"]),
        blob(&[b"sk-ssh-ed25519@openssh.com", &[7; 32]]),
        blob(&[b"sk-ssh-ed25519@openssh.com", &[7; 31], b"ssh:"]),
        blob(&[b"ecdsa-sha2-nistp256", b"nistp384", &point]),
        blob(&[b"ecdsa-sha2-nistp256", b"nistp256", &compressed]),
        blob(&[b"ecdsa-sha2-nistp384", b"nistp384", &point]),
    ] {
        assert_eq!(
            SigningKey::from_blob(wire.clone()),
            Err(InvalidValue::InvalidKey),
            "{wire:?}"
        );
    }
    assert!(
        !InvalidValue::InvalidKey
            .to_string()
            .contains(char::is_uppercase)
    );
}

proptest! {
    #[test]
    fn a_printed_key_parses_to_the_same_key(bytes in prop::array::uniform32(any::<u8>())) {
        let key = SigningKey::from_blob(blob(&[b"ssh-ed25519", &bytes]));
        let parsed = key.clone().and_then(|key| SigningKey::parse(&format!("{key} a comment")));
        prop_assert!(key.is_ok());
        prop_assert_eq!(&parsed, &key);
        let data = key.map(|key| Base64::encode_string(key.blob()));
        prop_assert_eq!(parsed.map(|key| Base64::encode_string(key.blob())), data);
    }

    #[test]
    fn arbitrary_text_never_panics(text in ".{0,80}", bytes in prop::collection::vec(any::<u8>(), 0..80)) {
        let _ = SigningKey::parse(&text);
        let _ = SigningKey::from_blob(bytes);
    }
}
