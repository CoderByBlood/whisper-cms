//! The `SignatureVerifier` conformance suite against the fake, and against verifiers that break a
//! rule, which the suite must reject (specs/008-commit-signer-verification/contracts/library-api.md).

use std::sync::atomic::{AtomicBool, Ordering};

use application::repository::{SignatureError, SignatureVerifier};
use domain::policy::SigningKey;
use testkit::conformance::signature_verifier::check;
use testkit::fakes::FakeSignatures;
use testkit::git::Signer;

const PAYLOAD: &[u8] = b"tree 1\n\nmessage\n";

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn key() -> SigningKey {
    Signer::new(1).unwrap().key().clone()
}

#[test]
fn the_fake_passes() {
    let key = key();
    let signature = FakeSignatures::sign(&key, PAYLOAD);
    assert_eq!(check(&FakeSignatures, &key, PAYLOAD, &signature), Ok(()));
}

#[test]
fn the_fake_refuses_a_signature_that_names_no_key() {
    for signature in [
        b"fake signature by \xff\n".as_slice(),
        b"fake signature by nobody",
        b"fake signature by nobody\ntree 1\n\nmessage\n",
    ] {
        assert_eq!(
            FakeSignatures.verify(signature, PAYLOAD),
            Err(SignatureError::Bad)
        );
    }
}

/// Accepts everything, every other time.
struct Careless {
    key: SigningKey,
    accepts: AtomicBool,
}

impl SignatureVerifier for Careless {
    fn verify(&self, _: &[u8], _: &[u8]) -> Result<SigningKey, SignatureError> {
        if self.accepts.fetch_xor(true, Ordering::Relaxed) {
            Ok(self.key.clone())
        } else {
            Err(SignatureError::Bad)
        }
    }
}

#[test]
fn the_suite_names_every_rule_that_fails() {
    let key = key();
    let careless = Careless {
        key: key.clone(),
        accepts: AtomicBool::new(false),
    };
    let error = check(&careless, &key, PAYLOAD, b"").unwrap_err();
    for rule in [
        "a valid signature must give the key",
        "verifying again must give the same result",
        "must be unsupported",
    ] {
        assert!(error.contains(rule), "{rule}: {error}");
    }
    careless.accepts.store(true, Ordering::Relaxed);
    let error = check(&careless, &key, PAYLOAD, b"").unwrap_err();
    assert!(error.contains("over other content must be bad"), "{error}");
}
