//! The conformance suite of the `SignatureVerifier` port.

use application::repository::{SignatureError, SignatureVerifier, SignedContent};
use domain::policy::SigningKey;

use super::verdict;

/// Checks that `signature`, made by `key` over `payload` to sign `content`, gives that key, and gives it again;
/// that it is refused over any other content and for any other purpose; that a
/// package's is refused with white space around it; and that something that is no SSH signature is
/// unsupported, not merely bad.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(
    verifier: &impl SignatureVerifier,
    content: SignedContent,
    key: &SigningKey,
    payload: &[u8],
    signature: &[u8],
) -> Result<(), String> {
    let accepted = verifier.verify(content, signature, payload);
    let again = verifier.verify(content, signature, payload);
    let mut changed = payload.to_vec();
    changed.push(b'!');
    let other = match content {
        SignedContent::Commit => SignedContent::ExtensionPackage,
        SignedContent::ExtensionPackage => SignedContent::Commit,
    };
    let mut spaced = signature.to_vec();
    spaced.push(b'\n');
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
                verifier.verify(content, signature, &changed) == Err(SignatureError::Bad),
                "a signature over other content must be bad",
            ),
            (
                verifier.verify(other, signature, payload) == Err(SignatureError::Bad),
                "a signature for another purpose must be bad",
            ),
            (
                content == SignedContent::Commit
                    || verifier.verify(content, &spaced, payload) == Err(SignatureError::Bad),
                "the signature of a package must be exact",
            ),
            (
                verifier.verify(content, pgp, payload) == Err(SignatureError::Unsupported),
                "a signature that is not an SSH signature must be unsupported",
            ),
        ],
    )
}
