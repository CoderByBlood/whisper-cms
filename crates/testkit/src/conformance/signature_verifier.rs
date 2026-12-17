//! The conformance suite of the `SignatureVerifier` port.

use application::repository::{SignatureError, SignatureVerifier};
use domain::policy::SigningKey;

use super::verdict;

/// Checks that `signature`, made by `key` over `payload`, gives that key, and gives it again;
/// that it is refused over any other content; and that something that is no SSH signature is
/// unsupported, not merely bad.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(
    verifier: &impl SignatureVerifier,
    key: &SigningKey,
    payload: &[u8],
    signature: &[u8],
) -> Result<(), String> {
    let accepted = verifier.verify(signature, payload);
    let again = verifier.verify(signature, payload);
    let mut changed = payload.to_vec();
    changed.push(b'!');
    let pgp = b"-----BEGIN PGP SIGNATURE-----\n\niQ==\n-----END PGP SIGNATURE-----\n";
    verdict(
        "SignatureVerifier",
        [
            (
                accepted.as_ref() == Ok(key),
                "a valid signature must give the key that made it",
            ),
            (
                again == accepted,
                "verifying again must give the same result",
            ),
            (
                verifier.verify(signature, &changed) == Err(SignatureError::Bad),
                "a signature over other content must be bad",
            ),
            (
                verifier.verify(pgp, payload) == Err(SignatureError::Unsupported),
                "a signature that is not an SSH signature must be unsupported",
            ),
        ],
    )
}
