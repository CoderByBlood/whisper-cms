//! The conformance suite of the `CertificateFiles` port.

use std::path::Path;

use application::certificates::{CertificateError, CertificateFiles};
use domain::certificate::{CertificatePair, MAX_CHAIN, MAX_KEY};

use super::verdict;

/// Checks that `files` gives the two files as they are. `write` puts two texts where the chain and the key
/// are read, with rights that the implementation accepts, and gives their paths.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check<'a>(
    files: &impl CertificateFiles,
    (chain, key): (&'a Path, &'a Path),
    write: impl Fn(&str, &str),
) -> Result<(), String> {
    let read = |chain_text: &str, key_text: &str| {
        write(chain_text, key_text);
        files.read(chain, key)
    };
    let same = |read: Result<CertificatePair, CertificateError>, chain: &str, key: &str| {
        read.is_ok_and(|pair| pair.chain() == chain && pair.key().expose() == key.as_bytes())
    };
    let (most_chain, most_key) = ("c".repeat(MAX_CHAIN), "k".repeat(MAX_KEY));
    let large = |read: Result<CertificatePair, CertificateError>, expected: &Path| matches!(read, Err(CertificateError::TooLarge { path }) if path == expected);
    let unreadable = |read| matches!(read, Err(CertificateError::Unreadable { .. }));
    verdict(
        "CertificateFiles",
        [
            (
                same(read("CHAIN\n", "KEY\n"), "CHAIN\n", "KEY\n"),
                "both files must be given as they are",
            ),
            (
                same(read("other", "KEY\n"), "other", "KEY\n"),
                "a replaced file must be read again",
            ),
            (
                same(read(&most_chain, &most_key), &most_chain, &most_key),
                "files of the most allowed size must be read",
            ),
            (
                large(read(&format!("{most_chain}c"), "KEY"), chain)
                    && large(read("CHAIN", &format!("{most_key}k")), key),
                "a larger file must be TooLarge, and named",
            ),
            (
                unreadable(read("", "KEY")) && unreadable(read("CHAIN", "")),
                "an empty file must be Unreadable",
            ),
        ],
    )
}
