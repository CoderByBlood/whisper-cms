//! Making a plugin that provides media, in each language, from the starter to a page of a site
//! (specs/037-media-references US6, FR-029 to FR-031).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::fs;

use domain::extension::{Capability, Need};
use serde_json::json;
use testkit::packages::Package;

use crate::components::commit_texts;
use crate::extension_load::{commit, told};
use crate::extensions::{Shop, acme, publishers};
use crate::library::naming;
use crate::sdk_serve::signed;
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::{ONE, Site};
use crate::starter::{build, provider_project};

/// What the starter says of its media.
const TOLD: &str = "provides media\n  Media with the service at media.example\n  \
                    from {account}.media.example; pictures 320, 640, 1280 pixels wide\n";

/// A new project of `language`, unchanged: it builds, its tests pass, each report says what it provides and which
/// grants it needs, and on a site that names it, visitors load a picture from the service.
fn provides(language: &str) {
    let shop = Shop::new();
    shop.trust(&publishers(&[("fixtures", &acme())]));
    let folder = provider_project(&shop, language);
    let module = build(&shop, &folder);
    assert!(module.len() <= 256 << 10, "{language}");
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("2 tests, 0 failed\n"), "{tested}");
    let package = folder.join("package");
    shop.run(&["seal", &arg(&package)], 0);
    let list = fs::read(package.join("files.sha256")).unwrap();
    let signature = acme().sign("whispercms-extension", &list).unwrap();
    fs::write(package.join("files.sha256.sig"), signature).unwrap();

    let (valid, _) = shop.run(&["validate", &arg(&package)], 0);
    assert!(valid.contains(TOLD), "{language}: {valid}");
    let report = shop.report(&["validate", &arg(&package)], 0);
    let media = json!({
        "description": "Media with the service at media.example",
        "hosts": ["{account}.media.example"],
        "widths": [320, 640, 1280],
    });
    assert_eq!(report["extension"]["media"], media, "{language}: {report}");
    let (installed, _) = shop.run(&["install", &arg(&package), "--site", "site/repository"], 0);
    assert!(installed.contains(TOLD), "{language}: {installed}");
    let named = format!(
        "    [library.photos]\n    plugin = \"fixtures/cloud-{language}\"\n    \
         # account: The name of your account, as in the address of your pictures\n    values = {{ account = \"…\" }}\n"
    );
    let granted = "capabilities = [\"serve-media\"]\n  \
                   # Write what your site gives in `site.toml` in place of each name in braces.\n  \
                   media = [\"{account}.media.example\"]\n";
    assert!(installed.contains(granted), "{language}: {installed}");
    for text in [&valid, &installed] {
        assert!(text.contains(&named), "{language}: {text}");
    }

    let id = format!("fixtures/cloud-{language}");
    let site = Site::new(ONE);
    commit(&site, &id, &signed(&package));
    let grants = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"{id}\"]\ncapabilities = [\"serve-media\"]\n\
         media = [\"regatta.media.example\"]\n"
    );
    let page = "---\ntitle: Boats\nauthor: ana\nstatus: published\n---\n![A boat](library:photos/2026/boat.jpg)\n";
    commit_texts(
        &site,
        &[
            (
                "policy/publishers.toml".to_owned(),
                publishers(&[("fixtures", &acme())]),
            ),
            ("policy/grants.toml".to_owned(), grants),
            (
                "site.toml".to_owned(),
                naming(&[("photos", &id, "regatta")], ""),
            ),
            ("content/pages/boats.md".to_owned(), page.to_owned()),
        ],
    );
    let (started, _) = told(&site);
    assert!(
        started.contains(&format!("{id} {TOLD}")),
        "{language}: {started}"
    );
    let server = Serving::start(&site, &[]);
    let loaded = &server.report["extensions"]["loaded"][0];
    assert_eq!(loaded["media"], media, "{language}: {loaded}");
    let shown = server.get("/boats/").text();
    let picture = "<img src=\"https://regatta.media.example/2026/boat.jpg\" alt=\"A boat\" \
                   srcset=\"https://regatta.media.example/w320/2026/boat.jpg 320w, ";
    assert!(shown.contains(picture), "{language}: {shown}");
}

#[test]
fn a_new_rust_provider_builds_tests_and_shows_media_unchanged() {
    provides("rust");
}

#[test]
fn a_new_assemblyscript_provider_builds_tests_and_shows_media_unchanged() {
    provides("assemblyscript");
}

#[test]
fn a_theme_provides_no_media() {
    let shop = Shop::new();
    let new = ["new", "p", "--id", "acme/p", "--media"];
    let theme = [&new[..], &["--kind", "theme", "--language", "rust"]].concat();
    let refused = shop.report(&theme, 2);
    assert_eq!(refused["reason"], "invalid-value");
    assert_eq!(
        refused["message"],
        "--media: a theme provides no media; leave out --kind theme"
    );
    let child = shop.output(&[&new[..], &["--parent", "acme/q"]].concat());
    assert_eq!(child.status.code(), Some(2));
    assert!(!shop.work().join("p").exists());
}

/// FR-030: a mistake in the declaration is told at its place, and nothing is built.
#[test]
fn a_mistake_in_the_addresses_is_told_when_it_is_built() {
    let shop = Shop::new();
    for (language, settings, at) in [
        (
            "rust",
            "Cargo.toml",
            "package.metadata.whispercms.media.address",
        ),
        ("assemblyscript", "package.json", "whispercms.media.address"),
    ] {
        let folder = shop.work().join(language);
        let new = [
            "new",
            language,
            "--id",
            "acme/p",
            "--media",
            "--language",
            language,
        ];
        shop.run(&new, 0);
        let path = folder.join(settings);
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace("example/{name}\"", "example/{nme}\"")).unwrap();
        let output = shop.output(&["build", &arg(&folder)]);
        let told = String::from_utf8_lossy(&output.stderr);
        assert_ne!(output.status.code(), Some(0), "{language}: {told}");
        for part in [at, "{nme}", "{name}"] {
            assert!(told.contains(part), "{language}, {part}: {told}");
        }
        assert!(!folder.join("package").exists());
    }
}

/// A provider that asks for nothing and has no variants needs no value.
#[test]
fn a_provider_without_values_is_named_by_two_lines() {
    let shop = Shop::new();
    let media = "[media]\ndescription = \"Sounds\"\naddress = \"https://sound.example/{name}\"\n";
    let package = Package::plugin("acme/sound", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.14\"")
        .requesting(Capability::ServeMedia, Need::Required)
        .stating(media);
    let folder = shop.offer("sound", &package.signed(&acme()).unwrap());
    let (told, _) = shop.run(&["validate", &folder], 0);
    let expected = "provides media\n  Sounds\n  from sound.example\n  To use them, add this to site.toml, under a name \
                    of your own choice, and write `library:photos/` and the name of a medium in content:\n    \
                    [library.photos]\n    plugin = \"acme/sound\"\n";
    assert!(told.ends_with(expected), "{told}");
}
