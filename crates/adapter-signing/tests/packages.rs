//! `SshSignatures` against signatures of extension packages, as the `ssh-keygen` of this machine
//! makes them (specs/020-extension-packages/research.md R3).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::path::Path;
use std::process::Command;

use adapter_signing::SshSignatures;
use application::repository::{SignatureError, SignatureVerifier, SignedContent};
use domain::policy::SigningKey;
use testkit::conformance::signature_verifier::check;
use testkit::git::Signer;

const NAMESPACE: &str = "whispercms-extension";
const LIST: &[u8] =
    b"ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb  module.wasm\n";

/// Runs `ssh-keygen` with `arguments` in `folder`.
fn ssh_keygen(folder: &Path, arguments: &[&str]) {
    let output = Command::new("ssh-keygen")
        .args(arguments)
        .current_dir(folder)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{stderr}");
}

/// A new key of the type and size that `kind` names, and its signature of [`LIST`] by `ssh-keygen`.
fn signed(kind: &[&str]) -> (SigningKey, Vec<u8>) {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    ssh_keygen(folder, &[&["-q", "-N", "", "-f", "key"], kind].concat());
    fs::write(folder.join("files.sha256"), LIST).unwrap();
    ssh_keygen(
        folder,
        &["-Y", "sign", "-f", "key", "-n", NAMESPACE, "files.sha256"],
    );
    let key = fs::read_to_string(folder.join("key.pub")).unwrap();
    let signature = fs::read(folder.join("files.sha256.sig")).unwrap();
    (SigningKey::parse(&key).unwrap(), signature)
}

/// Checks that no byte of `signature` can be changed, left out, or added.
fn every_change_is_refused(signature: &[u8]) {
    let verify =
        |signature: &[u8]| SshSignatures.verify(SignedContent::ExtensionPackage, signature, LIST);
    for index in 0..signature.len() {
        let (before, after) = signature.split_at(index);
        let (byte, rest) = after.split_first().unwrap();
        for changed in [byte ^ 1, byte ^ 0x20, b'A', b'=', b'\n'] {
            if changed != *byte {
                assert!(
                    verify(&[before, &[changed], rest].concat()).is_err(),
                    "byte {index}"
                );
            }
        }
        assert!(
            verify(&[before, rest].concat()).is_err(),
            "without byte {index}"
        );
        for added in *b"\n A" {
            let longer = [before, &[added], after].concat();
            assert!(verify(&longer).is_err(), "before byte {index}");
        }
    }
    for end in [b"\n".as_slice(), b"\r\n", b"\0"] {
        assert!(verify(&[signature, end].concat()).is_err());
    }
}

#[test]
fn signatures_by_ssh_keygen_are_accepted_and_no_change_of_them() {
    for kind in [
        ["-t", "ed25519"].as_slice(),
        &["-t", "ecdsa", "-b", "256"],
        &["-t", "ecdsa", "-b", "384"],
    ] {
        let (key, signature) = signed(kind);
        check(
            &SshSignatures,
            SignedContent::ExtensionPackage,
            &key,
            LIST,
            &signature,
        )
        .unwrap();
        every_change_is_refused(&signature);
    }
}

#[test]
fn the_signature_of_a_security_key_is_accepted_and_no_change_of_it() {
    let (key, signature) = Signer::new(7)
        .unwrap()
        .sign_as_security_key(NAMESPACE, LIST)
        .unwrap();
    let signature = signature.as_bytes();
    check(
        &SshSignatures,
        SignedContent::ExtensionPackage,
        &key,
        LIST,
        signature,
    )
    .unwrap();
    every_change_is_refused(signature);
}

#[test]
fn a_signature_of_another_key_type_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    ssh_keygen(folder, &["-q", "-N", "", "-f", "key", "-t", "rsa"]);
    fs::write(folder.join("list"), LIST).unwrap();
    ssh_keygen(
        folder,
        &["-Y", "sign", "-f", "key", "-n", NAMESPACE, "list"],
    );
    let signature = fs::read(folder.join("list.sig")).unwrap();
    assert_eq!(
        SshSignatures.verify(SignedContent::ExtensionPackage, &signature, LIST),
        Err(SignatureError::Unsupported)
    );
}
