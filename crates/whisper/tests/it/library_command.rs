//! Process tests of `whisper library list`, and of what other commands tell of sources of media
//! (specs/037-media-references contracts/whisper-cli.md).

use std::process::Output;

use domain::extension::Need;
use serde_json::{Value, json};

use crate::components::{add, commit_texts};
use crate::library::{grant, install, name, provider};
use crate::process::text;
use crate::searching::post;
use crate::serve_stop::{CTRL_C, serving, terminal};
use crate::site_repository::{ONE, Site, assert_status};
use crate::type_list::conforms;

const CLOUD: &str = "acme/photocloud";

/// A site with two sources, of which the policy does not grant the second, and one that nothing uses.
fn site() -> Site {
    let site = Site::new(ONE);
    let posts = [
        (
            "one",
            "",
            "![A](library:photos/a.jpg) ![B](library:photos/b.jpg)\n",
        ),
        (
            "two",
            "featured_image: { file: \"library:photos/c.jpg\", alt: C }\n",
            "[D](library:podcasts/d.mp3)\n",
        ),
    ];
    let posts = posts.map(|(name, fields, body)| {
        (
            format!("content/posts/{name}.md"),
            post(1, name, fields, body),
        )
    });
    commit_texts(&site, &posts);
    install(&site, CLOUD, "photocloud.example");
    let sound = provider("acme/sound", "1.0.0", "sound.example", Need::Optional);
    add(&site, "acme/sound", sound);
    grant(
        &site,
        &[(
            CLOUD,
            &["regatta.photocloud.example", "spare.photocloud.example"],
        )],
    );
    let sources = [
        ("photos", CLOUD, "regatta"),
        ("podcasts", "acme/sound", "regatta"),
        ("spare", CLOUD, "spare"),
    ];
    name(&site, &sources, "");
    assert_status(&site.pull(&[]), 0);
    site
}

fn list(site: &Site, args: &[&str]) -> Output {
    site.whisper(&[&["library", "list"], args].concat(), &[], None)
}

#[test]
fn every_source_is_listed_with_its_hosts_or_why_it_cannot_be_used() {
    let site = site();
    let shown = list(&site, &[]);
    assert_status(&shown, 0);
    let expected = "\
photos    acme/photocloud, from regatta.photocloud.example; used in 2 items
podcasts  acme/sound cannot be used: the policy does not grant `serve-media`; used in 1 item
spare     acme/photocloud, from spare.photocloud.example; used nowhere
";
    assert_eq!(text(&shown.stdout), expected);
    let output = list(&site, &["--format", "json"]);
    assert_status(&output, 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema = include_str!("../../../../docs/schemas/library-list.schema.json");
    let schema: Value = serde_json::from_str(schema).unwrap();
    conforms(&schema, &schema, &report, "$");
    assert_eq!(
        report["sources"][1],
        json!({
            "name": "podcasts",
            "plugin": "acme/sound",
            "hosts": null,
            "not_usable": "the policy does not grant `serve-media`",
            "items": 1,
            "places": ["content/posts/two.md:8:1"],
        })
    );
    assert_eq!(report["sources"][0]["places"].as_array().unwrap().len(), 3);
}

#[test]
fn a_site_without_a_library_says_so_and_an_invalid_one_is_refused() {
    let site = Site::new(ONE);
    assert_status(&site.pull(&[]), 0);
    let shown = list(&site, &[]);
    assert_status(&shown, 0);
    assert_eq!(text(&shown.stdout), "the site has no library\n");
    let wrong = crate::library::naming(&[("Photos", CLOUD, "regatta")], "");
    std::fs::write(site.repository().join("site.toml"), wrong).unwrap();
    let refused = list(&site, &[]);
    assert_status(&refused, 78);
    assert!(text(&refused.stderr).contains("library.Photos"));
}

/// `validate` has a notice for each, and the site is valid; `rebuild-index` tells of the one that cannot be used.
#[test]
fn validate_and_rebuild_index_tell_of_sources_that_cannot_be_used() {
    let site = site();
    let output = site.whisper(&["validate"], &[], None);
    assert_status(&output, 0);
    let told = text(&output.stderr);
    for part in [
        "library-not-usable",
        "the library `podcasts` cannot be used, as the policy does not grant `serve-media`; 1 file uses it: content/posts/two.md:8:1",
        "library-not-used",
        "nothing uses the library `spare`",
    ] {
        assert!(told.contains(part), "`{part}` in {told}");
    }
    assert!(!told.contains("`photos`"), "{told}");
    let output = site.whisper(&["rebuild-index"], &[], None);
    assert_status(&output, 0);
    let built = text(&output.stdout);
    let line = "media of a library cannot be shown: `podcasts`, which 1 item uses, as the policy does not grant `serve-media`";
    assert!(built.contains(line), "{built}");
    let output = site.whisper(&["rebuild-index", "--format", "json"], &[], None);
    let built: Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected = json!([{
        "name": "podcasts",
        "reason": "the policy does not grant `serve-media`",
        "items": 1,
    }]);
    assert_eq!(built["library_not_usable"], expected);
}

/// A server that starts says which media visitors do not get.
#[test]
fn a_server_tells_of_sources_that_cannot_be_used() {
    let site = site();
    let third = post(1, "three", "", "[E](library:podcasts/e.mp3)\n");
    commit_texts(&site, &[("content/posts/three.md".to_owned(), third)]);
    let sources = [
        ("photos", CLOUD, "regatta"),
        ("podcasts", "acme/sound", "regatta"),
        ("sounds", "acme/sound", "regatta"),
    ];
    name(&site, &sources, "");
    assert_status(&site.pull(&[]), 0);
    let output = site.whisper(&["rebuild-index"], &[], None);
    assert_status(&output, 0);
    let built = text(&output.stdout);
    let why = "as the policy does not grant `serve-media`";
    for told in [
        format!("cannot be shown: `podcasts`, which 2 items use, {why}"),
        format!("cannot be shown: `sounds`, {why}"),
    ] {
        assert!(built.contains(&told), "{told}: {built}");
    }
    let mut server = terminal(&site, &[]);
    serving(&mut server);
    server.type_keys(CTRL_C);
    let (succeeded, shown) = server.finish();
    assert!(succeeded, "{shown}");
    let told = shown.matches("warning: media of a library cannot be shown");
    assert_eq!(told.count(), 2, "{shown}");
}

/// An owner sees what a provider is before they install it.
#[test]
fn the_reports_on_a_plugin_say_which_media_it_provides() {
    let shop = crate::extensions::Shop::new();
    let signer = crate::extensions::acme();
    shop.trust(&crate::extensions::publishers(&[("acme", &signer)]));
    let package = provider(CLOUD, "1.0.0", "photocloud.example", Need::Required)
        .signed(&signer)
        .unwrap();
    let folder = shop.offer("photocloud", &package);
    let (told, _) = shop.run(&["validate", &folder], 0);
    let media = "provides media\n  Media at photocloud.example\n  from {account}.photocloud.example; pictures 320, 640 pixels wide\n";
    assert!(told.contains(media), "{told}");
    let report = shop.report(&["validate", &folder], 0);
    let expected = json!({
        "description": "Media at photocloud.example",
        "hosts": ["{account}.photocloud.example"],
        "widths": [320, 640],
    });
    assert!(
        report.to_string().contains(&expected.to_string()),
        "{report}"
    );
}
