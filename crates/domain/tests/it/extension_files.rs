//! Contract tests for the files of an extension package: their names, the list of them, and its
//! fingerprint (specs/020-extension-packages/data-model.md).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use domain::configuration::InvalidValue;
use domain::extension::{Digest, FileList, FileListError, FileRole, PackageLimits, PackagePath};
use proptest::prelude::*;

/// The list of the files `(path, content)`.
fn list(files: &[(&str, &str)]) -> FileList {
    let entries = files
        .iter()
        .map(|(path, content)| {
            (
                PackagePath::new(path).unwrap(),
                Digest::of(content.as_bytes()),
            )
        })
        .collect();
    FileList::new(entries).unwrap()
}

#[test]
fn a_path_says_what_its_file_is_for() {
    for (path, role) in [
        ("extension.toml", Some(FileRole::Manifest)),
        ("module.wasm", Some(FileRole::Module)),
        ("files.sha256", Some(FileRole::List)),
        ("files.sha256.sig", Some(FileRole::Signature)),
        ("templates/a/post.html", Some(FileRole::Template)),
        ("assets/Site_1-b.css", Some(FileRole::Asset)),
        ("assets", None),
        ("README", None),
        ("Extension.toml", None),
        ("other/module.wasm", None),
    ] {
        let path = PackagePath::new(path).unwrap();
        assert_eq!(path.role(), role, "{path}");
    }
    assert_eq!(
        PackagePath::new("assets/Site.CSS").unwrap().folded(),
        "assets/site.css"
    );
}

#[test]
fn names_that_some_platform_cannot_hold_are_refused() {
    for path in [
        "/a",
        "a/",
        "a//b",
        "a b",
        "a\\b",
        "a:b",
        "ä",
        "a\n",
        "a\u{1b}[2J",
        ".a",
        "a.",
        "a/..",
        ".",
        "con",
        "NUL.txt",
        "assets/Com1.css",
        "lpt0",
        "aux.tar.gz",
        "prn",
    ] {
        assert!(
            matches!(
                PackagePath::new(path),
                Err(InvalidValue::PackagePath { .. })
            ),
            "{path:?}"
        );
    }
    for path in ["com", "com10", "console", "lpt-1", "nul1", "a.con", "a..b"] {
        assert!(PackagePath::new(path).is_ok(), "{path}");
    }
    assert_eq!(PackagePath::new(""), Err(InvalidValue::Empty));
}

#[test]
fn paths_are_bounded_in_length_and_depth() {
    let (long, longer) = ("a".repeat(200), "a".repeat(201));
    assert!(PackagePath::new(&long).is_ok());
    assert_eq!(
        PackagePath::new(&longer),
        Err(InvalidValue::TooLong {
            max: 200,
            found: 201
        })
    );
    assert!(PackagePath::new("1/2/3/4/5/6/7/8").is_ok());
    assert_eq!(
        PackagePath::new("1/2/3/4/5/6/7/8/9"),
        Err(InvalidValue::TooDeep { max: 8 })
    );
}

#[test]
fn a_list_has_one_text_and_the_fingerprint_is_its_digest() {
    let files = list(&[("module.wasm", "b"), ("extension.toml", "a")]);
    // As `shasum -a 256` writes them.
    assert_eq!(
        files.text(),
        "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb  extension.toml\n\
         3e23e8160039594a33894f6564e1b1348bbd7a0088d42c4acb73eeaed59c009d  module.wasm\n"
    );
    assert_eq!(
        files.fingerprint().to_string(),
        format!("sha256:{}", Digest::of(files.text().as_bytes()))
    );
    assert_eq!(files.len(), 2);
    assert!(!files.is_empty());
    let module = PackagePath::new("module.wasm").unwrap();
    assert_eq!(files.digest(&module), Some(&Digest::of(b"b")));
    assert_eq!(files.digest(&PackagePath::new("other").unwrap()), None);
    assert_eq!(files.iter().count(), 2);
    assert!(FileList::parse(b"").unwrap().is_empty());
}

#[test]
fn a_list_names_each_file_once_and_never_itself() {
    let entry = |path: &str| (PackagePath::new(path).unwrap(), Digest::of(b""));
    assert_eq!(
        FileList::new(vec![entry("b"), entry("a"), entry("b")]),
        Err(FileListError::Duplicate {
            path: PackagePath::new("b").unwrap()
        })
    );
    for path in ["files.sha256", "files.sha256.sig"] {
        let refused = FileListError::NotListable {
            path: PackagePath::new(path).unwrap(),
        };
        assert_eq!(FileList::new(vec![entry(path)]), Err(refused.clone()));
        let text = format!("{}  {path}\n", Digest::of(b""));
        assert_eq!(FileList::parse(text.as_bytes()), Err(refused));
    }
    let many = |count: usize| {
        (0..count)
            .map(|i| entry(&format!("assets/{i:05}")))
            .collect::<Vec<_>>()
    };
    let full = FileList::new(many(PackageLimits::FILES)).unwrap();
    assert_eq!(FileList::parse(full.text().as_bytes()), Ok(full.clone()));
    assert_eq!(
        FileList::new(many(PackageLimits::FILES + 1)),
        Err(FileListError::TooMany)
    );
    let one_more = format!("{}{}  b\n", full.text(), Digest::of(b""));
    assert_eq!(
        FileList::parse(one_more.as_bytes()),
        Err(FileListError::TooMany)
    );
}

#[test]
fn any_other_text_is_refused_with_its_line() {
    let digest = Digest::of(b"").to_string();
    let good = format!("{digest}  b\n");
    for (second, part) in [
        (format!("{digest}  c"), "line feed"),
        (format!("{digest}  c\r\n"), "name"),
        (format!("{digest} c\n"), "two spaces"),
        (format!("{digest} *c\n"), "two spaces"),
        (format!("{digest}   c\n"), "name"),
        (format!("{}  c\n", digest.to_uppercase()), "small letters"),
        (format!("{}  c\n", digest.replace('e', "g")), "hexadecimal"),
        (format!("a{digest}  c\n"), "64"),
        (format!("{digest}00  c\n"), "64"),
        ("ab  c\n".to_owned(), "64"),
        (format!("{digest}  ../c\n"), "name"),
        (format!("{digest}  b\n"), "order"),
        (format!("{digest}  a\n"), "order"),
        ("\n".to_owned(), "two spaces"),
    ] {
        let text = format!("{good}{second}");
        let refused = FileList::parse(text.as_bytes());
        assert!(
            matches!(&refused, Err(FileListError::Line { line: 2, reason }) if reason.contains(part)),
            "{second:?}: {refused:?}"
        );
    }
    assert_eq!(
        FileList::parse(&[0xff, b'\n']).map_err(|error| error.to_string()),
        Err("the line is not text".to_owned())
    );
}

proptest! {
    #[test]
    fn no_changed_byte_gives_the_same_list(
        names in prop::collection::btree_set("[a-z]{1,6}(/[a-z0-9]{1,4}){0,2}", 1..6),
        at in any::<prop::sample::Index>(),
        change in 1_u8..,
    ) {
        let entries = names
            .iter()
            .filter_map(|name| PackagePath::new(name).ok())
            .map(|path| { let digest = Digest::of(path.as_str().as_bytes()); (path, digest) })
            .collect();
        let list = FileList::new(entries);
        prop_assert!(list.is_ok());
        if let Ok(list) = list {
            let mut text = list.text().into_bytes();
            prop_assert_eq!(FileList::parse(&text), Ok(list.clone()));
            prop_assume!(!text.is_empty());
            let index = at.index(text.len());
            if let Some(byte) = text.get_mut(index) {
                *byte ^= change;
            }
            if let Ok(other) = FileList::parse(&text) {
                prop_assert_eq!(other.text().into_bytes(), text);
                prop_assert_ne!(other.fingerprint(), list.fingerprint());
            }
        }
    }
}
