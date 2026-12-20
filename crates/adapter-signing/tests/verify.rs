//! `SshSignatures` against the conformance suite, and against signatures made by other programs
//! (specs/008-commit-signer-verification/research.md R1, R11).
//!
//! `fixtures/commit` is a commit object made by `git commit`, and the signatures beside it were
//! made over it by `ssh-keygen -Y sign`, except `security-key.sig`, which was put together as a
//! security key would and then accepted by `ssh-keygen -Y check-novalidate`, and
//! `unknown-type.sig`, which is `ed25519.sig` with the key type's name changed.

use adapter_signing::SshSignatures;
use application::repository::{SignatureError, SignatureVerifier, SignedContent};
use domain::policy::SigningKey;
use testkit::conformance::signature_verifier::check;
use testkit::git::Signer;

const COMMIT: &[u8] = include_bytes!("fixtures/commit");
const ED25519: &[u8] = include_bytes!("fixtures/ed25519.sig");

#[test]
fn ssh_signatures_pass_the_conformance_suite() -> Result<(), String> {
    let signer = Signer::new(1)?;
    let signature = signer.sign("git", COMMIT)?;
    check(
        &SshSignatures,
        SignedContent::Commit,
        signer.key(),
        COMMIT,
        signature.as_bytes(),
    )
}

#[test]
fn signatures_by_ssh_keygen_give_the_key_of_the_public_key_file() -> Result<(), String> {
    for (public, signature) in [
        (include_str!("fixtures/ed25519.pub"), ED25519),
        (
            include_str!("fixtures/p256.pub"),
            include_bytes!("fixtures/p256.sig").as_slice(),
        ),
        (
            include_str!("fixtures/p384.pub"),
            include_bytes!("fixtures/p384.sig"),
        ),
        (
            include_str!("fixtures/security-key.pub"),
            include_bytes!("fixtures/security-key.sig"),
        ),
    ] {
        let key = SigningKey::parse(public).map_err(|error| error.to_string())?;
        check(
            &SshSignatures,
            SignedContent::Commit,
            &key,
            COMMIT,
            signature,
        )
        .map_err(|error| format!("{}: {error}", key.kind()))?;
    }
    Ok(())
}

#[test]
fn signatures_by_other_key_types_are_unsupported() {
    for signature in [
        include_bytes!("fixtures/rsa.sig").as_slice(),
        include_bytes!("fixtures/p521.sig"),
        include_bytes!("fixtures/unknown-type.sig"),
        b"",
        b"-----BEGIN SIGNED MESSAGE-----\nMIIB\n-----END SIGNED MESSAGE-----\n",
    ] {
        assert_eq!(
            SshSignatures.verify(SignedContent::Commit, signature, COMMIT),
            Err(SignatureError::Unsupported)
        );
    }
}

#[test]
fn a_signature_for_another_purpose_is_bad() {
    assert_eq!(
        SshSignatures.verify(
            SignedContent::Commit,
            include_bytes!("fixtures/other-namespace.sig"),
            COMMIT
        ),
        Err(SignatureError::Bad)
    );
}

#[test]
fn a_damaged_signature_never_gives_another_key() {
    assert_eq!(
        SshSignatures.verify(
            SignedContent::Commit,
            b"-----BEGIN SSH SIGNATURE-----\nnothing",
            COMMIT
        ),
        Err(SignatureError::Bad)
    );
    // Every byte between the armor lines, replaced by another valid character. The format version
    // is not part of what is signed, so a changed one may still verify, but only as the same key.
    let accepted = SshSignatures.verify(SignedContent::Commit, ED25519, COMMIT);
    let mut still_accepted = 0;
    let end = ED25519.len() - "-----END SSH SIGNATURE-----\n".len();
    for position in 30..end {
        let mut changed = ED25519.to_vec();
        for byte in changed.iter_mut().skip(position).take(1) {
            *byte = if *byte == b'A' { b'B' } else { b'A' };
        }
        let found = SshSignatures.verify(SignedContent::Commit, &changed, COMMIT);
        assert!(found.is_err() || found == accepted, "byte {position}");
        still_accepted += usize::from(found.is_ok());
    }
    assert!(still_accepted <= 2, "{still_accepted}");
}
