//! The packages that tests are built from (specs/020-extension-packages).

use std::path::Path;

use application::configuration::{Node, Value};
use application::extensions::PackageFiles;
use application::repository::{SignatureVerifier, SignedContent};
use domain::extension::{EntryPoint, FileList};
use testkit::fakes::{FakePackageFiles, FakeSignatures};
use testkit::git::Signer;
use testkit::packages::{Package, document, manifest, modules, settings};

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
    assert_eq!(document("a = [1]\n[a.b]\nc = 2"), document("a = [1]"));
}

/// What the reference tests and benchmarks of specs/029-extension-configuration measure.
#[test]
fn a_module_that_uses_settings_reads_as_many_as_it_is_told_to() {
    let names = settings::hundred();
    assert_eq!(names.len(), 100);
    let declared = document(&settings::texts(&names));
    assert!(find(&declared, &["settings", "setting_99", "default"]).is_some());
    let entries = [EntryPoint::Start, EntryPoint::Route];
    let [all, one, none] =
        [&names[..], &names[..1], &[]].map(|names| settings::using(names, &entries, "{}"));
    let handler = settings::using(&names, &[EntryPoint::Event], "");
    for module in [&all, &one, &none, &handler] {
        assert!(module.starts_with(b"\0asm"));
    }
    let imports = |module: &[u8]| {
        let name = b"whispercms:settings";
        module.windows(name.len()).any(|part| part == name)
    };
    assert_eq!(
        [&all, &one, &none].map(|one| imports(one)),
        [true, true, false]
    );
    assert!(all.len() > one.len());
}

/// As a settings file has them (specs/029-extension-configuration).
#[test]
fn a_document_may_have_dates_numbers_and_lists_of_tables() {
    let whole = document(
        "a = 2026-12-24T08:00:00Z\nb = -4.5\nc = [[1, 2], \"x, y\"]\n\
         d = [{ e = \"ä\", f = 1 }, { e = 2 }]\n\
         [[s.rates]]\nx = 1\n[s.rates.y]\nz = 1\n[[s.rates]]\nx = 2\n[a.b]\nx = 1",
    );
    let at = |keys: &[&str]| find(&whole, keys).map(|node| node.value.clone());
    let date = "2026-12-24T08:00:00Z".to_owned();
    assert_eq!(at(&["a"]), Some(Value::DateTime(date)));
    assert_eq!(at(&["b"]), Some(Value::Float(-4.5)));
    let items = |keys: &[&str]| match at(keys) {
        Some(Value::Array(items)) => items,
        other => panic!("{other:?}"),
    };
    let columns =
        |items: &[Node]| -> Vec<u32> { items.iter().map(|one| one.position.column).collect() };
    let lists = items(&["c"]);
    assert_eq!(columns(&lists), [6, 14]);
    assert_eq!(
        lists.last().unwrap().value,
        Value::String("x, y".to_owned())
    );
    let tables = items(&["d"]);
    assert_eq!(columns(&tables), [6, 26]);
    let f = find(&tables[0], &["f"]).unwrap();
    assert_eq!((&f.value, f.position.column), (&Value::Integer(1), 21));
    let rates = items(&["s", "rates"]);
    let x: Vec<_> = rates.iter().filter_map(|one| find(one, &["x"])).collect();
    assert_eq!(
        [&x[0].value, &x[1].value],
        [&Value::Integer(1), &Value::Integer(2)]
    );
    assert!(find(&rates[0], &["y", "z"]).is_some());
}
