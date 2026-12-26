//! Installing a package: every outcome and error, and that nothing is placed after any of them
//! (specs/020-extension-packages research R9, R11).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::configuration::{Node, Position, ProblemCode, Value};
use application::extensions::{
    InstallError, InstallOutcome, Installation, Installed, NoticeCode, PlaceError, install_package,
};
use domain::repository::RepositoryPath;
use domain::template::TemplateName;
use testkit::fakes::{FakePackageFiles, FakePackagePlace, FakePolicyEngine};
use testkit::packages::Package;

use crate::child_theme::{CHILD, PLAIN};
use crate::support::packages::{FOLDER, Shop, all, extension, key, places, signed};
use crate::support::{abs, entry, policy_directory, policy_files, policy_set, table, text};

/// The top of the site repository.
fn top() -> &'static Path {
    Path::new(abs("/site/repository"))
}

fn gallery(version: &str) -> Package {
    signed(Package::plugin("acme/gallery", version))
}

fn place() -> RepositoryPath {
    RepositoryPath::new("extensions/acme/gallery").unwrap()
}

/// A site that trusts `acme` with the key number `seed`, with `offered` in the package's folder and
/// `present` installed.
fn site(seed: u8, offered: &Package, present: Option<&Package>) -> Shop {
    let files = offered.add_to(FakePackageFiles::default(), Path::new(FOLDER));
    let files = present.into_iter().fold(files, |files, package| {
        package.add_to(files, &top().join("extensions/acme/gallery"))
    });
    trusting(Shop::new(files), seed)
}

/// `shop` with the policy of a site that trusts `acme` with the key number `seed`.
fn trusting(mut shop: Shop, seed: u8) -> Shop {
    let keys = Value::Array(vec![node(text(&key(seed).to_string()))]);
    let acme = table(vec![entry(4, "keys", keys)]);
    let publishers = table(vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "kind", text("publishers")),
        entry(3, "publishers", table(vec![entry(3, "acme", acme)])),
    ]);
    shop.documents = policy_files(&policy_set().unwrap())
        .with_flat_documents()
        .with_file(
            &policy_directory().join("publishers.toml"),
            node(publishers),
        );
    shop
}

fn node(value: Value) -> Node {
    Node {
        position: Position::new(1, 1),
        value,
    }
}

fn install(
    shop: &Shop,
    working_copy: &FakePackagePlace,
    replace: bool,
) -> Result<Installed, InstallError> {
    install_package(
        &shop.ports(),
        &FakePolicyEngine::default(),
        working_copy,
        Installation {
            folder: Path::new(FOLDER),
            site: top(),
            replace,
        },
    )
}

/// A working copy with nothing in it, and what installing gives.
fn fresh(shop: &Shop) -> (FakePackagePlace, Result<Installed, InstallError>) {
    let working_copy = FakePackagePlace::default();
    let installed = install(shop, &working_copy, false);
    (working_copy, installed)
}

#[test]
fn a_package_is_placed_as_it_is() {
    let offered = gallery("1.0.0");
    let (working_copy, installed) = fresh(&site(1, &offered, None));
    let installed = installed.unwrap();
    assert_eq!(installed.outcome, InstallOutcome::Installed);
    assert_eq!(installed.place, place());
    assert_eq!(installed.package.manifest().version.to_string(), "1.0.0");
    assert!(!installed.recovered);
    assert_eq!(
        working_copy.package(&place()).as_ref(),
        Some(offered.files())
    );
}

#[test]
fn the_same_package_is_left_alone() {
    let offered = gallery("1.0.0");
    for replace in [false, true] {
        let working_copy = FakePackagePlace::default();
        let shop = site(1, &offered, Some(&offered));
        let installed = install(&shop, &working_copy, replace).unwrap();
        assert_eq!(installed.outcome, InstallOutcome::Unchanged);
        assert_eq!(working_copy.package(&place()), None, "nothing is written");
    }
}

#[test]
fn another_package_gives_way_only_when_told() {
    let older = Package::plugin("acme/gallery", "0.9.0").signed_for_fakes(&key(2));
    let damaged = gallery("1.0.0").with("module.wasm", b"");
    let version = |text: &str| Some(text.to_owned());
    for (offered, present, from) in [
        (gallery("1.1.0"), gallery("1.0.0"), version("1.0.0")),
        (gallery("1.0.0"), gallery("1.1.0"), version("1.1.0")),
        (gallery("1.0.0"), older, version("0.9.0")),
        (gallery("1.0.0"), damaged, None),
    ] {
        let shop = site(1, &offered, Some(&present));
        let (working_copy, refused) = fresh(&shop);
        let error = refused.unwrap_err();
        let InstallError::AlreadyInstalled {
            id,
            installed,
            offered: version,
        } = &error
        else {
            panic!("{error:?}");
        };
        assert_eq!(id.to_string(), "acme/gallery");
        assert_eq!(installed.as_ref().map(ToString::to_string), from);
        assert!(
            offered
                .text("extension.toml")
                .contains(&version.to_string())
        );
        let message = error.to_string();
        assert!(message.contains("--replace"), "{message}");
        assert!(
            message.contains(from.as_deref().unwrap_or("unknown")),
            "{message}"
        );
        assert_eq!(working_copy.package(&place()), None);
        let installed = install(&shop, &working_copy, true).unwrap();
        let InstallOutcome::Replaced { from: replaced } = installed.outcome else {
            panic!("{installed:?}");
        };
        assert_eq!(replaced.map(|version| version.to_string()), from);
        assert_eq!(
            working_copy.package(&place()).as_ref(),
            Some(offered.files())
        );
    }
}

#[test]
fn nothing_is_placed_after_a_failed_check() {
    let damaged = gallery("1.0.0").with("module.wasm", b"other");
    for (shop, path, code) in [
        (
            site(1, &damaged, None),
            "module.wasm",
            ProblemCode::ChangedFile,
        ),
        (
            site(2, &gallery("1.0.0"), None),
            "files.sha256.sig",
            ProblemCode::UntrustedKey,
        ),
    ] {
        let (working_copy, refused) = fresh(&shop);
        let Err(InstallError::Check(error)) = refused else {
            panic!("{refused:?}");
        };
        let found = places::<()>(Err(error));
        assert!(found.contains(&(path.to_owned(), code)), "{found:?}");
        assert_eq!(working_copy.package(&place()), None);
    }
}

#[test]
fn a_source_that_changes_between_check_and_copy_is_not_placed() {
    let mut shop = site(1, &gallery("1.0.0"), None);
    let module = Path::new(FOLDER).join("module.wasm");
    shop.files = shop.files.changing(&module, "changed");
    let (working_copy, refused) = fresh(&shop);
    let Err(InstallError::Check(error)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(error.code(), ProblemCode::ChangedFile);
    assert_eq!(working_copy.package(&place()), None);
}

#[test]
fn an_interrupted_install_is_put_right_first() {
    let shop = site(1, &gallery("1.0.0"), None);
    let other = RepositoryPath::new("extensions/acme/other").unwrap();
    let files = gallery("3.0.0").files().clone();
    let working_copy = FakePackagePlace::default().interrupted(&other, files.clone());
    let installed = install(&shop, &working_copy, false).unwrap();
    assert!(installed.recovered);
    assert_eq!(working_copy.package(&other), Some(files));
    assert!(working_copy.package(&place()).is_some());
}

#[test]
fn another_install_at_work_is_not_disturbed() {
    let shop = site(1, &gallery("1.0.0"), None);
    let error = install(&shop, &FakePackagePlace::busy(), false).unwrap_err();
    assert_eq!(error, InstallError::Place(PlaceError::Busy));
    assert!(error.to_string().contains("another install"));
}

#[test]
fn a_site_without_a_valid_policy_installs_nothing() {
    let shop = Shop::with(&gallery("1.0.0"));
    let (_, refused) = fresh(&shop);
    let error = refused.unwrap_err();
    assert!(matches!(error, InstallError::Policy(_)));
    assert!(error.to_string().contains("the policy of the site"));
}

#[test]
fn a_package_of_the_site_itself_is_not_installed_again() {
    let shop = site(1, &gallery("1.0.0"), None);
    let folder = top().join("extensions/acme/gallery");
    let refused = install_package(
        &shop.ports(),
        &FakePolicyEngine::default(),
        &FakePackagePlace::default(),
        Installation {
            folder: &folder,
            site: top(),
            replace: true,
        },
    );
    assert_eq!(refused, Err(InstallError::InsideSite));
}

/// A site with `present` installed, in which `offered` is to be installed.
fn with_themes(offered: &Package, present: &[(&str, Package)]) -> Shop {
    let files = offered.add_to(FakePackageFiles::default(), Path::new(FOLDER));
    let files = present.iter().fold(files, |files, (id, package)| {
        let folder = top().join("extensions").join(id);
        signed(package.clone()).add_to(files, &folder)
    });
    trusting(Shop::new(files), 1)
}

/// The parent in the version `version`, with `more` at the end of its manifest.
fn plain(version: &str, more: &str) -> Package {
    let plain = Package::theme(PLAIN, version).manifest_with("\"^0.3\"", "\"^0.3.9\"");
    plain.stating(more)
}

/// The child, which works with the versions `versions` of the parent, with `more` at the end of its manifest.
fn harbour(versions: &str, more: &str) -> Package {
    Package::child(CHILD, "0.1.0", (PLAIN, versions)).stating(more)
}

const TEXT: &str = "type = \"text\"\n[capabilities.read-settings]\nneed = \"optional\"\n";

/// specs/033-child-themes FR-026, research R10: the new parent is refused while the child does not fit it.
#[test]
fn a_parent_that_an_installed_child_does_not_fit_is_not_installed() {
    let accent = format!("[settings.accent]\n{TEXT}");
    let including = harbour("*", "").with("templates/a.html", b"{% include \"part\" %}");
    let cases = [
        // Another version than the child works with.
        (
            harbour("^1", ""),
            plain("2.0.0", ""),
            ProblemCode::ParentVersion,
        ),
        // A setting is gone.
        (
            harbour("*", "[defaults]\naccent = \"red\"\n"),
            plain("1.1.0", ""),
            ProblemCode::UnknownSetting,
        ),
        // One is there that the child has too.
        (
            harbour("*", &accent),
            plain("1.1.0", &accent),
            ProblemCode::SettingTaken,
        ),
        // A name differs only in capitals.
        (
            harbour("*", "").with("assets/a.css", b""),
            plain("1.1.0", "").with("assets/A.css", b""),
            ProblemCode::CaseDiffers,
        ),
        // A partial is gone, which the engine finds.
        (including, plain("1.1.0", ""), ProblemCode::TemplateMissing),
        // It has a parent itself.
        (
            harbour("*", ""),
            Package::child(PLAIN, "1.1.0", ("acme/grand", "^1")),
            ProblemCode::ParentHasParent,
        ),
        // It is no theme any more.
        (
            harbour("*", ""),
            Package::plugin(PLAIN, "1.1.0"),
            ProblemCode::ParentNotATheme,
        ),
    ];
    for (child, parent, code) in cases {
        for (before, replace) in [(None, false), (Some(plain("1.0.0", "")), true)] {
            let mut present = vec![(CHILD, child.clone())];
            present.extend(before.map(|before| (PLAIN, before)));
            let mut shop = with_themes(&signed(parent.clone()), &present);
            if code == ProblemCode::TemplateMissing {
                let a = TemplateName::new("a").unwrap();
                shop.templates = shop.templates.finding(&a, code, 1, 1);
            }
            let working_copy = FakePackagePlace::default();
            let error = install(&shop, &working_copy, replace).unwrap_err();
            let message = error.to_string();
            assert!(
                message.contains("`acme/harbour` would not work"),
                "{message}"
            );
            let InstallError::ChildDoesNotFit {
                children, problems, ..
            } = error
            else {
                panic!("{code}: {error:?}");
            };
            assert_eq!(children, [extension(CHILD)]);
            let [problem] = all(&problems).try_into().unwrap();
            assert_eq!(problem.code, code);
            let help = problem.help.as_deref().unwrap();
            assert!(help.ends_with("of `acme/harbour` that fits, or delete its folder"));
            assert_eq!(working_copy.package(&at("extensions/acme/plain")), None);
        }
    }
}

fn at(path: &str) -> RepositoryPath {
    RepositoryPath::new(path).unwrap()
}

#[test]
fn every_child_that_would_not_work_is_named() {
    let other = Package::child("acme/other", "1.0.0", (PLAIN, "^1"));
    let fitting = Package::child("acme/wide", "1.0.0", (PLAIN, "*"));
    let elsewhere = Package::child("acme/far", "1.0.0", ("acme/none", "^1"));
    let present = [
        (CHILD, harbour("^1", "")),
        ("acme/other", other),
        ("acme/wide", fitting),
        ("acme/far", elsewhere),
    ];
    let shop = with_themes(&signed(plain("2.0.0", "")), &present);
    let error = fresh(&shop).1.unwrap_err();
    let InstallError::ChildDoesNotFit {
        children, offered, ..
    } = error
    else {
        panic!("{error:?}");
    };
    assert_eq!(children, [CHILD, "acme/other"].map(extension));
    assert_eq!(offered, "acme/plain 2.0.0");
}

/// A child that changes after its check stops the install, as nobody knows whether it fits.
#[test]
fn a_child_that_changes_while_a_parent_is_installed_stops_it() {
    let own = harbour("*", "").with("templates/a.html", b"a");
    let mut shop = with_themes(&signed(plain("1.0.0", "")), &[(CHILD, own)]);
    let folder = top().join("extensions").join(CHILD);
    let path = folder.join("templates/a.html");
    let files = std::mem::take(&mut shop.files);
    shop.files = files.changing(&path, "changed");
    let (_, installed) = fresh(&shop);
    let error = installed.unwrap_err();
    assert!(matches!(error, InstallError::Check(_)), "{error:?}");
}

/// Both orders work when both are new.
#[test]
fn a_child_is_installed_before_its_parent_with_a_notice() {
    let child = signed(harbour("^2", ""));
    for (present, word) in [
        (Vec::new(), "not installed"),
        (vec![(PLAIN, plain("1.0.0", ""))], "1.0.0"),
    ] {
        let mut shop = with_themes(&child, &present);
        // The fake keeps what is placed apart, so the child is there already.
        let folder = top().join("extensions").join(CHILD);
        shop.files = child.add_to(std::mem::take(&mut shop.files), &folder);
        let installed = fresh(&shop).1.unwrap();
        let [notice] = installed.notices.try_into().unwrap();
        assert_eq!(notice.code, NoticeCode::ParentNeeded);
        assert!(notice.message.contains(word), "{}", notice.message);
        assert!(notice.help.contains("`acme/plain`"), "{}", notice.help);
    }
    // Then the parent fits.
    let present = [(CHILD, harbour("^2", "")), (PLAIN, plain("1.0.0", ""))];
    let shop = with_themes(&signed(plain("2.0.0", "")), &present);
    let installed = install(&shop, &FakePackagePlace::default(), true).unwrap();
    assert!(matches!(installed.outcome, InstallOutcome::Replaced { .. }));
    assert_eq!(installed.notices, []);
    // And a child that fits has nothing to say.
    let present = [(PLAIN, plain("2.0.0", "")), (CHILD, harbour("^2", ""))];
    let installed = fresh(&with_themes(&child, &present)).1.unwrap();
    assert_eq!(installed.outcome, InstallOutcome::Unchanged);
    assert_eq!(installed.notices, []);
}

#[test]
fn a_package_that_changes_while_its_children_are_checked_is_not_installed() {
    let offered = signed(plain("1.0.0", "").with("templates/b.html", b"b"));
    let mut shop = with_themes(&offered, &[(CHILD, harbour("^1", ""))]);
    let changing = Path::new(FOLDER).join("templates/b.html");
    shop.files = std::mem::take(&mut shop.files).changing(&changing, "changed");
    let (working_copy, installed) = fresh(&shop);
    let error = installed.unwrap_err();
    assert!(matches!(error, InstallError::Check(_)), "{error:?}");
    assert_eq!(working_copy.package(&at("extensions/acme/plain")), None);
}
