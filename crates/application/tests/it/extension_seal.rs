//! Sealing a package: what is written, and that nothing is with any problem
//! (specs/020-extension-packages research R3).

use std::path::Path;

use application::configuration::ProblemCode;
use application::extensions::{CheckError, SealError, SealOutcome, Sealed, seal_package};
use domain::extension::FileList;
use testkit::fakes::{FakePackageSeal, FakeSignatures};
use testkit::packages::Package;

use crate::support::packages::{FOLDER, Shop, key, places, signed};

/// Seals `package`, and gives what was written as well.
fn seal(package: &Package) -> (Result<Sealed, SealError>, Option<Vec<u8>>) {
    let writer = FakePackageSeal::default();
    let sealed = seal_package(&Shop::with(package).ports(), &writer, Path::new(FOLDER));
    let written = writer.file(&Path::new(FOLDER).join("files.sha256"));
    (sealed, written)
}

#[test]
fn the_list_is_written_unless_its_signature_is_there() {
    let plain = Package::theme("acme/plain", "1.0.0");
    let list = plain.clone().sealed().text("files.sha256").into_bytes();
    let commit = FakeSignatures::sign(&key(1), &list);
    for (package, outcome) in [
        (plain.clone(), SealOutcome::Sealed),
        (plain.clone().sealed(), SealOutcome::Sealed),
        (signed(plain.clone()), SealOutcome::AlreadySigned),
        (
            signed(plain.clone()).with("files.sha256", b"damaged"),
            SealOutcome::SignatureRemoved,
        ),
        (
            signed(plain.clone().with("assets/old", b"")).without("assets/old"),
            SealOutcome::SignatureRemoved,
        ),
        (
            plain.sealed().with("files.sha256.sig", &commit),
            SealOutcome::SignatureRemoved,
        ),
    ] {
        let (sealed, written) = seal(&package);
        let sealed = sealed.unwrap();
        assert_eq!(sealed.outcome, outcome);
        assert_eq!(Ok(&sealed.list), FileList::parse(&list).as_ref());
        let expected = (outcome != SealOutcome::AlreadySigned).then(|| list.clone());
        assert_eq!(written, expected, "{outcome:?}");
    }
}

#[test]
fn a_folder_that_is_not_there_is_not_sealed() {
    let shop = Shop::with(&Package::plugin("acme/plain", "1.0.0"));
    let nowhere = Path::new("/nowhere");
    let sealed = seal_package(&shop.ports(), &FakePackageSeal::default(), nowhere);
    assert_eq!(sealed, Err(SealError::Check(CheckError::NotFound)));
}

#[test]
fn nothing_is_written_with_any_problem() {
    let plain = Package::plugin("acme/plain", "1.0.0");
    for (package, path, code) in [
        (
            plain.clone().without("module.wasm"),
            "module.wasm",
            ProblemCode::MissingFile,
        ),
        (
            plain.clone().with("module.wasm", b"no"),
            "module.wasm",
            ProblemCode::BadModule,
        ),
        (
            plain.clone().manifest_with("1.0.0", "1"),
            "extension.toml",
            ProblemCode::InvalidValue,
        ),
        (
            plain.manifest_with("^0.3", "^3"),
            "extension.toml",
            ProblemCode::IncompatibleHost,
        ),
    ] {
        let (sealed, written) = seal(&package);
        let Err(SealError::Check(error)) = sealed else {
            panic!("{sealed:?}");
        };
        assert_eq!(places::<()>(Err(error)), [(path.to_owned(), code)]);
        assert_eq!(written, None);
    }
}

#[test]
fn a_list_that_cannot_be_written_is_an_error() {
    let shop = Shop::with(&Package::plugin("acme/plain", "1.0.0"));
    let sealed = seal_package(
        &shop.ports(),
        &FakePackageSeal::failing(),
        Path::new(FOLDER),
    );
    assert!(matches!(&sealed, Err(SealError::Write(_))));
    assert!(sealed.unwrap_err().to_string().contains("disk is full"));
}

#[test]
fn a_child_theme_is_sealed_without_a_module() {
    let child = Package::child("acme/harbour", "0.1.0", ("acme/plain", "^1"));
    let child = child.with("templates/footer.html", b"footer");
    let (sealed, written) = seal(&child);
    assert_eq!(sealed.unwrap().outcome, SealOutcome::Sealed);
    let list = child.clone().sealed().text("files.sha256");
    assert_eq!(written, Some(list.into_bytes()));
    let (refused, written) = seal(&child.with("module.wasm", b"code"));
    let Err(SealError::Check(error)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!((error.code(), written), (ProblemCode::ChildWithCode, None));
}
