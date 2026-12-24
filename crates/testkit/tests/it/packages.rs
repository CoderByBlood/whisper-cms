//! The packages that tests are built from (specs/020-extension-packages).

use std::path::Path;

use application::configuration::{Node, Value};
use application::extensions::PackageFiles;
use application::repository::{SignatureVerifier, SignedContent};
use domain::extension::FileList;
use testkit::fakes::{FakePackageFiles, FakeSignatures};
use testkit::git::Signer;
use testkit::packages::{Package, document, manifest, modules};

#[test]
fn a_package_is_sealed_and_signed() {
    let signer = Signer::new(1).unwrap();
    let package = Package::theme("acme/plain", "1.0.0")
        .signed(&signer)
        .unwrap();
    let list = FileList::parse(package.text("files.sha256").as_bytes()).unwrap();
    assert_eq!(list.len(), 4);
    assert!(package.text("files.sha256.sig").starts_with("-----BEGIN"));
    let package = package.with("bad name", b"").signed_for_fakes(signer.key());
    let signature = package.text("files.sha256.sig");
    assert_eq!(
        FakeSignatures.verify(
            SignedContent::ExtensionPackage,
            signature.as_bytes(),
            list.text().as_bytes()
        ),
        Ok(signer.key().clone())
    );
    assert_eq!(package.text("no such file"), "");
}

#[test]
fn a_package_is_the_same_in_memory_and_on_disk() {
    let package = Package::theme("acme/plain", "1.0.0")
        .without("assets/css/site.css")
        .manifest_with("1.0.0", "2.0.0");
    let folder = tempfile::tempdir().unwrap();
    package.write(folder.path()).unwrap();
    let fake = package.add_to(FakePackageFiles::default(), Path::new("/p"));
    assert_eq!(package.files().len(), 3);
    for (path, bytes) in package.files() {
        assert_eq!(&std::fs::read(folder.path().join(path)).unwrap(), bytes);
        assert_eq!(
            fake.read(&Path::new("/p").join(path), u64::MAX).as_ref(),
            Ok(bytes)
        );
    }
    assert!(package.text("extension.toml").contains("2.0.0"));
}

/// The value at `keys` in `node`, with its line and column.
fn find<'n>(node: &'n Node, keys: &[&str]) -> Option<&'n Node> {
    keys.iter().try_fold(node, |node, name| match &node.value {
        Value::Table(entries) => entries
            .iter()
            .find(|(key, _)| key.name == *name)
            .map(|(_, node)| node),
        _ => None,
    })
}

#[test]
fn a_document_has_the_values_at_their_places() {
    let text = format!(
        "{}# a comment\n[agents]\nscopes = true\n[events]\n[a.b]\nx = 1\n[a.c]\ny = \"z\"\n",
        manifest("a/b", "1.0.0", "plugin")
    );
    let root = document(&text);
    let found = |keys: &[&str]| {
        find(&root, keys).map(|node| (node.value.clone(), node.position.line, node.position.column))
    };
    assert_eq!(found(&["schema"]), Some((Value::Integer(1), 1, 10)));
    assert_eq!(
        found(&["id"]),
        Some((Value::String("a/b".to_owned()), 2, 6))
    );
    assert_eq!(
        found(&["agents", "scopes"]),
        Some((Value::Boolean(true), 8, 10))
    );
    assert_eq!(found(&["events"]), Some((Value::Table(Vec::new()), 9, 1)));
    assert_eq!(found(&["a", "b", "x"]), Some((Value::Integer(1), 11, 5)));
    assert_eq!(
        found(&["a", "c", "y"]),
        Some((Value::String("z".to_owned()), 13, 5))
    );
    assert_eq!(found(&["id", "x"]), None);
}

#[test]
fn modules_have_the_size_and_shape_asked_for() {
    assert_eq!(modules::number(300), [0xac, 2]);
    assert!(modules::small().len() < 2_200);
    assert!(modules::answering(&["{}"], &["", "{}"]).starts_with(b"\0asm"));
    let routed = Package::theme("a/b", "1.0.0").routing(&["GET post", "GET fallback"], b"m");
    assert!(
        routed
            .text("extension.toml")
            .contains("routes = [\"GET post\", \"GET fallback\"]\n")
    );
    assert_eq!(routed.text("module.wasm"), "m");
    let size = modules::ordinary(1 << 20).len();
    assert!((1 << 20..(1 << 20) + 2_100).contains(&size), "{size}");
    let size = modules::greedy(1 << 20, 100, 100).len();
    assert!((1_000_000..=1 << 20).contains(&size), "{size}");
    let theme = modules::greedy_theme(1 << 20, 100, 100, "handler").len();
    assert!((1_000_000..=1 << 20).contains(&theme), "{theme}");
    assert!(modules::ordinary_theme(100).len() < modules::ordinary(100).len() + 40);
    assert!(modules::component() != modules::module(&[]));
    assert!(modules::types(300) != modules::exports(300));
    assert!(modules::branch_tables(2, 3, 4).len() < 100);
}

/// As a manifest with a mistake may have it.
#[test]
fn a_document_may_have_names_in_quotes_and_tables_in_a_line() {
    let whole = document("[a.\"b.c:d\"]\nx = { y = \"z\", n = 1 }\n\"e.f\" = {}");
    let Value::Table(top) = &whole.value else {
        panic!("{whole:?}")
    };
    let mut found = Vec::new();
    let mut open: Vec<_> = top.iter().collect();
    while let Some((key, node)) = open.pop() {
        found.push((key.name.as_str(), key.position.column, node.position.column));
        if let Value::Table(inner) = &node.value {
            open.extend(inner.iter().rev());
        }
    }
    assert_eq!(
        found,
        [
            ("a", 1, 1),
            ("b.c:d", 1, 1),
            ("x", 1, 5),
            ("y", 7, 11),
            ("n", 16, 20),
            ("e.f", 1, 9),
        ]
    );
}

#[test]
fn what_is_below_a_value_is_left_out_of_a_document() {
    assert_eq!(document("a = 1\n[a]\nb = 2"), document("a = 1"));
}
