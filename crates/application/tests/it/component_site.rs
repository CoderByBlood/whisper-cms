//! The components of a site are those of its sound and trusted plugins
//! (specs/036-content-components research R6, contracts/library-api.md).

use std::path::Path;

use application::components::{components_of, site_components};
use application::extensions::check_installed;
use domain::component::Components;
use testkit::fakes::FakePackageFiles;
use testkit::packages::Package;

use crate::support::packages::{Shop, policy, signed};

const TOP: &str = "/site/extensions";

/// A plugin with the component `notice`.
fn with_notice(id: &str) -> Package {
    let notice = "[components.notice]\ndescription = \"x\"\nform = \"<p>x</p>\"\n";
    let plugin = Package::plugin(id, "1.0.0").manifest_with("\"^0.3\"", "\"^0.3.13\"");
    plugin.stating(notice)
}

fn shop(packages: &[(&str, Package)]) -> Shop {
    let none = FakePackageFiles::default().with_file(&Path::new(TOP).join("stray"), "x");
    let files = packages.iter().fold(none, |files, (place, package)| {
        package.add_to(files, &Path::new(TOP).join(place))
    });
    Shop::new(files)
}

/// The tags of `shop`, whose policy trusts `acme`. A server has the same.
fn tags(shop: &Shop) -> Vec<String> {
    let acme = policy(&[("acme", &[1])]);
    let found = site_components(&shop.ports(), Path::new(TOP), Some(&acme));
    let loaded = check_installed(&shop.ports(), Path::new(TOP), Some(&acme));
    assert_eq!(components_of(&loaded.loaded), found);
    found.tags().map(ToString::to_string).collect()
}

#[test]
fn a_site_has_the_components_of_its_sound_and_trusted_plugins() {
    let damaged = signed(with_notice("acme/damaged")).with("module.wasm", b"changed");
    let shop = shop(&[
        ("acme/shop", signed(with_notice("acme/shop"))),
        ("acme/plain", signed(Package::plugin("acme/plain", "1.0.0"))),
        ("acme/unsigned", with_notice("acme/unsigned")),
        ("acme/damaged", damaged),
        ("other/shop", signed(with_notice("other/shop"))),
    ]);
    assert_eq!(tags(&shop), ["acme-shop-notice"]);
}

/// A site without components does not pay for them (research R6).
#[test]
fn nothing_but_manifests_is_read_where_none_has_components() {
    let missing = FakePackageFiles::default();
    assert_eq!(tags(&Shop::new(missing)), Vec::<String>::new());
    let shop = shop(&[
        ("acme/plain", signed(Package::plugin("acme/plain", "1.0.0"))),
        ("acme/theme", signed(Package::theme("acme/theme", "1.0.0"))),
        (
            "acme/broken",
            Package::plugin("acme/broken", "1.0.0").with("extension.toml", b"x"),
        ),
    ]);
    let found = site_components(&shop.ports(), Path::new(TOP), None);
    assert_eq!(&found, Components::NONE);
    let read = shop.files.reads();
    let read: Vec<_> = read
        .iter()
        .map(|(path, _)| path.to_string_lossy().replace('\\', "/"))
        .collect();
    assert_eq!(
        read,
        [
            "/site/extensions/acme/broken/extension.toml",
            "/site/extensions/acme/plain/extension.toml",
            "/site/extensions/acme/theme/extension.toml",
        ]
    );
}
