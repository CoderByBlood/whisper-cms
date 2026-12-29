//! What the sources of media of a site can do by its installed plugins and its policy, and what an owner is told of
//! them (specs/037-media-references research R8, contracts/library-api.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::configuration::Position;
use application::extensions::{
    CheckedSettings, InstalledExtensions, SettingMedium, check_installed,
};
use application::media::{list, review_library, site_library, unusable};
use domain::configuration::SiteConfiguration;
use domain::extension::{Capability, Need};
use domain::media::{Library, LibraryName, MediaHosts, MediaReference};
use domain::policy::{Grants, PolicySet};
use domain::proposal::ScriptSources;
use domain::service::ServiceGrants;
use testkit::fakes::FakePackageFiles;
use testkit::packages::Package;

use crate::history::{SITE, settings};
use crate::media_site::{Site, front};
use crate::support::packages::{Shop, extension, policy, signed};

const TOP: &str = "/site/extensions";

const HOST: &str = "regatta.photocloud.example";

/// A provider that loads without its grant if that is an optional `need`.
fn provider(id: &str, need: Need) -> Package {
    let media = "[media]\ndescription = \"x\"\naddress = \"https://{account}.photocloud.example/{name}\"\n\n\
        [media.values.account]\ndescription = \"x\"\n";
    let plugin = Package::plugin(id, "1.0.0").manifest_with("\"^0.3\"", "\"^0.3.14\"");
    plugin
        .requesting(Capability::ServeMedia, need)
        .stating(media)
}

/// The installed `packages`.
fn shop(packages: &[(&str, Package)]) -> Shop {
    let files = packages
        .iter()
        .fold(FakePackageFiles::default(), |files, (place, package)| {
            package.add_to(files, &Path::new(TOP).join(place))
        });
    Shop::new(files)
}

/// A policy that trusts `acme`, and grants each of `ids` the `hosts`.
fn granting(ids: &[&str], hosts: &[&str]) -> PolicySet {
    let grants = ids.iter().map(|id| {
        let hosts = MediaHosts::new(hosts).unwrap();
        Grants::with_media(
            extension(id),
            vec![Capability::ServeMedia],
            ScriptSources::default(),
            ServiceGrants::default(),
            hosts,
        )
        .unwrap()
    });
    policy(&[("acme", &[1])])
        .with_grants(grants.collect())
        .unwrap()
}

/// A site whose source `photos` is with `plugin`.
fn naming(plugin: &str) -> SiteConfiguration {
    settings(&format!(
        "{SITE}[library.photos]\nplugin = \"{plugin}\"\n[library.photos.values]\naccount = \"regatta\"\n"
    ))
}

/// What `photos` is of `site`: its hosts, or why it cannot be used.
fn found(shop: &Shop, policy: Option<&PolicySet>, plugin: &str) -> String {
    let library = site_library(&shop.ports(), Path::new(TOP), policy, &naming(plugin));
    let all: Vec<_> = library
        .sources()
        .map(|(_, _, hosts)| match hosts {
            Ok(hosts) => hosts.iter().cloned().collect::<Vec<_>>().join(" "),
            Err(why) => why.to_string(),
        })
        .collect();
    all.concat()
}

#[test]
fn a_source_is_as_usable_as_its_plugin() {
    let damaged = signed(provider("acme/damaged", Need::Required)).with("module.wasm", b"changed");
    let shop = shop(&[
        (
            "acme/photocloud",
            signed(provider("acme/photocloud", Need::Required)),
        ),
        (
            "acme/asking",
            signed(provider("acme/asking", Need::Optional)),
        ),
        ("acme/plain", signed(Package::plugin("acme/plain", "1.0.0"))),
        ("acme/unsigned", provider("acme/unsigned", Need::Required)),
        ("acme/damaged", damaged),
        (
            "other/photocloud",
            signed(provider("other/photocloud", Need::Required)),
        ),
    ]);
    let all = [
        "acme/photocloud",
        "acme/unsigned",
        "acme/damaged",
        "other/photocloud",
    ];
    let granted = granting(&all, &[HOST]);
    let elsewhere = granting(&all, &["other.example"]);
    for (plugin, policy, expected) in [
        ("acme/photocloud", Some(&granted), HOST),
        ("acme/gone", Some(&granted), "the plugin is not installed"),
        ("acme/unsigned", Some(&granted), "the plugin cannot be used"),
        ("acme/damaged", Some(&granted), "the plugin cannot be used"),
        (
            "other/photocloud",
            Some(&granted),
            "the plugin cannot be used",
        ),
        ("acme/plain", Some(&granted), "the plugin provides no media"),
        (
            "acme/asking",
            Some(&granted),
            "the policy does not grant `serve-media`",
        ),
        (
            "acme/photocloud",
            Some(&elsewhere),
            "the policy does not grant the host `regatta.photocloud.example` in `media`",
        ),
        (
            "acme/photocloud",
            None,
            "the policy does not grant `serve-media`",
        ),
    ] {
        assert_eq!(found(&shop, policy, plugin), expected, "{plugin}");
    }
}

/// A plugin that needs its grant is refused without it, as any plugin is, and the source says what to grant.
#[test]
fn a_plugin_that_needs_the_grant_names_it() {
    let package = signed(provider("acme/photocloud", Need::Required));
    let shop = shop(&[("acme/photocloud", package)]);
    let trusting = policy(&[("acme", &[1])]);
    assert_eq!(
        found(&shop, Some(&trusting), "acme/photocloud"),
        "the policy does not grant `serve-media`"
    );
}

/// A site without a library does not pay for it, and one with two sources of a plugin checks that one once.
#[test]
fn only_plugins_that_a_source_names_are_read() {
    let all = || {
        shop(&[
            (
                "acme/photocloud",
                signed(provider("acme/photocloud", Need::Required)),
            ),
            ("acme/other", signed(provider("acme/other", Need::Required))),
        ])
    };
    let read = |site: &SiteConfiguration| {
        let shop = all();
        let granted = granting(&["acme/photocloud"], &[HOST]);
        let library = site_library(&shop.ports(), Path::new(TOP), Some(&granted), site);
        (library.sources().count(), shop.files.reads())
    };
    let (sources, reads) = read(&settings(SITE));
    assert_eq!((sources, reads.len()), (0, 0));
    let (_, once) = read(&naming("acme/photocloud"));
    assert!(
        once.iter()
            .all(|path| path.0.starts_with("/site/extensions/acme/photocloud"))
    );
    let second = "[library.archive]\nplugin = \"acme/photocloud\"\n";
    let first = "[library.photos]\nplugin = \"acme/photocloud\"\n";
    let (sources, twice) = read(&settings(&format!("{SITE}{first}{second}")));
    assert_eq!((sources, twice), (2, once));
}

/// The names of the sources of `text`, all of the plugin `acme/photocloud`.
fn sources(text: &str) -> SiteConfiguration {
    let all = text.split(' ').map(|name| {
        format!("[library.{name}]\nplugin = \"acme/photocloud\"\n[library.{name}.values]\naccount = \"{name}\"\n")
    });
    settings(&format!("{SITE}{}", all.collect::<String>()))
}

#[test]
fn an_owner_is_told_what_cannot_be_used_and_what_is_not_used() {
    let package = signed(provider("acme/photocloud", Need::Required));
    let shop = shop(&[("acme/photocloud", package)]);
    let hosts = ["photos.photocloud.example", "spare.photocloud.example"];
    let granted = granting(&["acme/photocloud"], &hosts);
    let configuration = sources("photos podcasts spare unseen");
    let library = site_library(
        &shop.ports(),
        Path::new(TOP),
        Some(&granted),
        &configuration,
    );
    let first = front(
        "attachments = [\"library:photos/a.pdf\", \"library:podcasts/a.mp3\"]",
        "",
    );
    let second = front("excerpt = \"A\"", "[A](library:podcasts/b.mp3)");
    let content = Site::new(&[
        ("content/posts/a.md", &first),
        ("content/posts/b.md", &second),
    ])
    .naming(&["photos", "podcasts"])
    .check();
    assert_eq!(content.invalid, None);

    let listed: Vec<_> = list(&library, &content)
        .into_iter()
        .map(|one| {
            (
                one.name.to_string(),
                one.hosts.is_ok(),
                one.files,
                one.places.join(" "),
            )
        })
        .collect();
    let places = "content/posts/a.md:2:1 content/posts/b.md:7:1";
    assert_eq!(
        listed,
        [
            (
                "photos".to_owned(),
                true,
                1,
                "content/posts/a.md:2:1".to_owned()
            ),
            ("podcasts".to_owned(), false, 2, places.to_owned()),
            ("spare".to_owned(), true, 0, String::new()),
            ("unseen".to_owned(), false, 0, String::new()),
        ]
    );

    let installed = InstalledExtensions::default();
    let notices: Vec<_> = review_library(Path::new("site.toml"), &library, &content, &installed)
        .into_iter()
        .map(|one| format!("{} {} | {}", one.code, one.message, one.help))
        .collect();
    let grant = "if visitors may load from there; until then its pictures are shown as their texts";
    assert_eq!(
        notices,
        [
            format!(
                "library-not-usable the library `podcasts` cannot be used, as the policy does not grant the host \
                 `podcasts.photocloud.example` in `media`; 2 files use it: content/posts/a.md:2:1, content/posts/b.md:7:1 | add \
                 `podcasts.photocloud.example` to `media` of `[grants.\"acme/photocloud\"]` in `policy/grants.toml` {grant}"
            ),
            "library-not-used nothing uses the library `spare` | reference a medium as `library:spare/…`, or delete \
             `[library.spare]`"
                .to_owned(),
            format!(
                "library-not-usable the library `unseen` cannot be used, as the policy does not grant the host \
                 `unseen.photocloud.example` in `media` | add `unseen.photocloud.example` to `media` of \
                 `[grants.\"acme/photocloud\"]` in `policy/grants.toml` {grant}"
            ),
        ]
    );

    let used = [(LibraryName::new("podcasts").unwrap(), 2)].into();
    let told: Vec<_> = unusable(&library, &used)
        .into_iter()
        .map(|one| format!("{} {}", one.source, one.files))
        .collect();
    assert_eq!(told, ["podcasts 2", "unseen 0"]);
}

/// Each reason has its own advice.
#[test]
fn each_reason_says_what_to_do() {
    let shop = shop(&[
        (
            "acme/photocloud",
            signed(provider("acme/photocloud", Need::Optional)),
        ),
        ("acme/plain", signed(Package::plugin("acme/plain", "1.0.0"))),
        ("acme/unsigned", provider("acme/unsigned", Need::Required)),
    ]);
    let granted = granting(&["acme/photocloud"], &[HOST]);
    let trusting = policy(&[("acme", &[1])]);
    let content = Site::new(&[]).check();
    let help = |plugin: &str, values: &str, policy: &PolicySet| {
        let text = format!(
            "{SITE}[library.photos]\nplugin = \"{plugin}\"\n[library.photos.values]\n{values}"
        );
        let library: Library = site_library(
            &shop.ports(),
            Path::new(TOP),
            Some(policy),
            &settings(&text),
        );
        let installed = InstalledExtensions::default();
        let notices = review_library(Path::new("site.toml"), &library, &content, &installed);
        let help: String = notices.into_iter().map(|one| one.help).collect();
        help.split_once("; until").unwrap().0.to_owned()
    };
    let regatta = "account = \"regatta\"\n";
    for (plugin, values, policy, expected) in [
        (
            "acme/gone",
            regatta,
            &granted,
            "install `acme/gone` with `whisper extension install`",
        ),
        (
            "acme/unsigned",
            regatta,
            &granted,
            "solve the problems of `acme/unsigned`",
        ),
        (
            "acme/plain",
            regatta,
            &granted,
            "name a plugin that provides media",
        ),
        (
            "acme/photocloud",
            regatta,
            &trusting,
            "add `serve-media` to `capabilities` of `[grants.\"acme/photocloud\"]` in `policy/grants.toml`, and its \
             hosts as `media`",
        ),
        (
            "acme/photocloud",
            "",
            &granted,
            "add `account` to `values` of `[library.photos]`",
        ),
        (
            "acme/photocloud",
            "account = \"regatta\"\nzone = \"a\"\n",
            &granted,
            "take `zone` out of `values` of `[library.photos]`",
        ),
        (
            "acme/photocloud",
            "account = \"-a\"\n",
            &granted,
            "correct `values` of `[library.photos]`",
        ),
    ] {
        assert_eq!(help(plugin, values, policy), expected, "{plugin} {values}");
    }
}

/// A source that only a setting of an extension uses, or the pictures of the site, is used.
#[test]
fn a_source_can_be_used_by_the_pictures_of_the_site() {
    let package = signed(provider("acme/photocloud", Need::Required));
    let shop = shop(&[("acme/photocloud", package)]);
    let granted = granting(&["acme/photocloud"], &[HOST]);
    let text = format!(
        "{SITE}[media]\nvariants = \"photos\"\n[library.photos]\nplugin = \"acme/photocloud\"\n[library.photos.values]\naccount = \"regatta\"\n"
    );
    let library = site_library(
        &shop.ports(),
        Path::new(TOP),
        Some(&granted),
        &settings(&text),
    );
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(&granted));
    let content = Site::new(&[]).check();
    let notices = review_library(Path::new("site.toml"), &library, &content, &installed);
    assert_eq!(notices, []);
}

/// A medium of a library that a pattern has is a use of it, at its place in the pattern.
#[test]
fn a_pattern_uses_a_library_too() {
    let content = Site::new(&[(
        "content/patterns/hours.md",
        "Open.\n\n[A](library:photos/a.pdf)\n",
    )])
    .naming(&["photos"])
    .check();
    assert_eq!(content.invalid, None);
    let uses = content.from_library.iter();
    let uses: Vec<_> = uses
        .map(|one| format!("{} {}", one.source, one.place()))
        .collect();
    assert_eq!(uses, ["photos content/patterns/hours.md:3:1"]);
}

/// One file is one, and a source that only a setting of an extension names is used.
#[test]
fn a_library_is_told_with_the_one_file_or_setting_that_uses_it() {
    let package = signed(provider("acme/photocloud", Need::Required));
    let shop = shop(&[("acme/photocloud", package)]);
    let granted = granting(&["acme/photocloud"], &["spare.photocloud.example"]);
    let configuration = sources("photos spare");
    let ports = shop.ports();
    let library = site_library(&ports, Path::new(TOP), Some(&granted), &configuration);
    let text = front("excerpt = \"A\"", "[A](library:photos/a.pdf)");
    let content = Site::new(&[("content/posts/a.md", &text)])
        .naming(&["photos"])
        .check();
    let messages = |media: Vec<SettingMedium>| -> Vec<String> {
        let settings = CheckedSettings {
            media,
            ..CheckedSettings::default()
        };
        let installed = InstalledExtensions {
            settings: vec![settings],
            ..InstalledExtensions::default()
        };
        let notices = review_library(Path::new("site.toml"), &library, &content, &installed);
        notices.into_iter().map(|one| one.message).collect()
    };
    let both = messages(Vec::new());
    assert!(
        both[0].ends_with("; 1 file uses it: content/posts/a.md:7:1"),
        "{both:?}"
    );
    assert_eq!(both[1..], ["nothing uses the library `spare`"]);
    let logo = SettingMedium {
        file: "settings/acme/shop/settings.toml".into(),
        setting: "logo".to_owned(),
        position: Position::new(3, 8),
        reference: MediaReference::parse("library:spare/a.svg").unwrap(),
    };
    // What a site set is not in a log.
    let shown = format!("{logo:?}");
    assert!(
        shown.contains("\"logo\"") && shown.contains("settings.toml"),
        "{shown}"
    );
    assert!(!shown.contains("a.svg"), "{shown}");
    assert_eq!(messages(vec![logo]), both[..1]);
}
