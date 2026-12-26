//! Random children and parents, against a plain reading of the rules (specs/033-child-themes SC-004).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::extensions::{Operation, check_package};
use application::themes::{Parts, inherit};
use domain::proposal::AcceptanceRule;
use domain::theme::inheritance::Origin;
use testkit::fakes::FakePackageFiles;
use testkit::packages::Package;
use testkit::plain_inheritance::{PlainTheme, plain_theme, random_pair};

use crate::child_theme::{CHILD, PLAIN, TOP, child, parent};
use crate::support::packages::{Shop, signed};

/// `package` with the files of `theme`.
fn filled(package: Package, theme: &PlainTheme) -> Package {
    let files = theme.files.iter();
    files.fold(package, |package, (path, text)| {
        package.with(path, text.as_bytes())
    })
}

/// Compares the pair number `seed` with the plain reading, and gives whether it fits.
pub fn compare(seed: u64) -> bool {
    let (own, theirs) = random_pair(seed);
    let packages = [
        (CHILD, filled(child(&own.tables()), &own)),
        (
            PLAIN,
            filled(
                parent(&theirs.tables())
                    .without("templates/post.html")
                    .without("assets/css/site.css"),
                &theirs,
            ),
        ),
    ];
    let folder = |id: &str| Path::new(TOP).join(id);
    let files = packages.iter();
    let files = files.fold(FakePackageFiles::default(), |files, (id, package)| {
        signed(package.clone()).add_to(files, &folder(id))
    });
    let shop = Shop::new(files);
    let parts = packages.map(|(id, _)| {
        let folder = folder(id);
        let package = check_package(&shop.ports(), &folder, None, None, Operation::Load);
        Parts::read(&shop.files, &shop.documents, &folder, &package.unwrap()).unwrap()
    });
    let [one, other] = &parts;
    let theme = inherit(&shop.templates, one, other);
    let plain = plain_theme(&own, &theirs);
    assert_eq!(theme.is_ok(), plain.is_some(), "{seed}: {theme:?}");
    let Some((theme, plain)) = theme.ok().zip(plain) else {
        return false;
    };
    let is_own = |origin| origin == Origin::Child;
    let templates = theme.origins.iter();
    let templates = templates.map(|(name, (), origin)| (name.file(), is_own(origin)));
    let assets = theme.assets.iter();
    let assets = assets.map(|(path, origin)| (path.path().to_string(), is_own(origin)));
    let files: Vec<_> = assets.chain(templates).collect();
    let expected = plain.files.iter();
    let expected: Vec<_> = expected
        .map(|(path, (_, own))| (path.clone(), *own))
        .collect();
    assert_eq!(files, expected, "{seed}");
    let offers = theme.said.offers.all().iter().map(|(name, offer)| {
        let kinds: Vec<_> = offer.kinds().map(|kind| kind.to_string()).collect();
        (name.to_string(), kinds.concat())
    });
    assert!(offers.eq(plain.offers), "{seed}: {theme:?}");
    let mut refused: Vec<_> = theme.accepts.refused().map(AcceptanceRule::key).collect();
    refused.sort_unstable();
    assert!(refused.iter().eq(&plain.refused), "{seed}: {refused:?}");
    true
}

#[test]
fn random_pairs_are_what_the_rules_say() {
    let fit = (0..200).filter(|seed| compare(*seed)).count();
    assert!((50..180).contains(&fit), "{fit}");
}
