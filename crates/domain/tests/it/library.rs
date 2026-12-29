//! Providers of media, the sources of a site, and what visitors get (specs/037-media-references FR-016 to FR-022).

#![expect(clippy::unwrap_used, reason = "helpers of tests")]

use std::collections::BTreeMap;

use domain::configuration::{BaseAddress, InvalidValue};
use domain::extension::ShownText;
use domain::media::{
    AddressFault, AddressForm, AddressOf, Library, LibraryName, LibrarySource, LibrarySources,
    MediaHosts, MediaPlugin, MediaProvider, MediaReference, NotUsable, PictureSize, ProviderValues,
    Shown, SourceValue, Variant, Widths, WrittenVariants,
};
use domain::policy::ExtensionId;
use domain::setting::SettingName;

/// The address of a medium with the service of these tests.
const ADDRESS: &str = "https://{account}.photos.example/{name}";

/// What can be said of `text`.
fn about(text: &str) -> ShownText {
    ShownText::new(text, ShownText::DESCRIPTION).unwrap()
}

/// The names `all` of values.
fn names(all: &[&str]) -> Vec<SettingName> {
    all.iter()
        .map(|one| SettingName::new(one).unwrap())
        .collect()
}

/// The values `all` of a provider.
fn values(all: &[&str]) -> ProviderValues {
    let all = names(all).into_iter().map(|name| (name, about("A value")));
    ProviderValues::new(all.collect()).unwrap()
}

/// A provider with variants of its own and of the pictures of a site.
fn photos() -> MediaProvider {
    let variants = WrittenVariants {
        widths: Widths::new(&[320, 640, 1280]).unwrap(),
        address: "https://{account}.photos.example/w_{width}/{name}",
        local: Some("https://fetch.photos.example/{account}/w_{width}/{address}"),
    };
    MediaProvider::new(
        about("Photos"),
        values(&["account"]),
        ADDRESS,
        Some(variants),
    )
    .unwrap()
}

/// A provider with this `address` alone.
fn plain(address: &str, given: &[&str]) -> MediaProvider {
    MediaProvider::new(about("Files"), values(given), address, None).unwrap()
}

/// The plugin of `provider`, granted these `hosts`.
fn sound(provider: MediaProvider, hosts: &[&str]) -> MediaPlugin {
    MediaPlugin::Sound(Some(Box::new(provider)), MediaHosts::new(hosts).unwrap())
}

/// The source `name` of `plugin` with `given` values.
fn source(name: &str, plugin: &str, given: &[(&str, &str)]) -> (LibraryName, LibrarySource) {
    let given = given.iter().map(|(name, value)| {
        let name = SettingName::new(name).unwrap();
        (name, SourceValue::new(value).unwrap())
    });
    let plugin = ExtensionId::parse(plugin).unwrap();
    let values = given.collect();
    (
        LibraryName::new(name).unwrap(),
        LibrarySource { plugin, values },
    )
}

/// The library of a site with `sources`, of which `variants` makes those of local pictures, and `plugins`.
fn library(
    sources: impl IntoIterator<Item = (LibraryName, LibrarySource)>,
    variants: Option<&str>,
    plugins: impl IntoIterator<Item = (&'static str, MediaPlugin)>,
) -> Library {
    let variants = variants.map(|name| LibraryName::new(name).unwrap());
    let sources = LibrarySources::new(sources.into_iter().collect(), variants).unwrap();
    let plugins = plugins.into_iter();
    let plugins = plugins.map(|(id, plugin)| (ExtensionId::parse(id).unwrap(), plugin));
    Library::new(&sources, &plugins.collect())
}

/// The hosts of the account `regatta`.
const HOSTS: [&str; 2] = ["regatta.photos.example", "fetch.photos.example"];

/// A site with the source `photos`, which also makes the variants of its own pictures.
fn regatta() -> Library {
    let photos_of = source("photos", "acme/photocloud", &[("account", "regatta")]);
    library(
        [photos_of],
        Some("photos"),
        [("acme/photocloud", sound(photos(), &HOSTS))],
    )
}

/// What a site at `https://example.com/blog/` shows for `reference`, a picture `width` wide if that is known.
fn shown(library: &Library, reference: &str, width: Option<u64>) -> Option<Shown> {
    let base = BaseAddress::parse("https://example.com/blog/").unwrap();
    let pixels = width.and_then(|width| PictureSize::new(width, 100));
    library.shown(&MediaReference::parse(reference).unwrap(), pixels, &base)
}

/// The widths of the variants of `shown`.
fn widths(shown: Option<Shown>) -> Vec<u16> {
    shown
        .unwrap()
        .variants
        .iter()
        .map(|one| one.width)
        .collect()
}

#[test]
fn an_address_has_its_places_and_is_kept_as_written() {
    for (of, text) in [
        (AddressOf::Medium, "https://media.example/{name}"),
        (
            AddressOf::Medium,
            "https://media.example/a%20b/{name}?key={account}&v=1",
        ),
        (
            AddressOf::Medium,
            "https://{account}.{account}.example/{account}/v{name}.x",
        ),
        (
            AddressOf::Variant,
            "https://media.example/w_{width},c_fill/{name}",
        ),
        (
            AddressOf::Local,
            "https://media.example/?w={width}&of={address}",
        ),
    ] {
        let form = AddressForm::parse(text, of, &names(&["account"])).unwrap();
        assert_eq!(form.as_str(), text);
    }
}

#[test]
fn an_address_says_its_host_and_what_it_needs() {
    let read = |text: &str| AddressForm::parse(text, AddressOf::Medium, &names(&["account"]));
    let form = read("https://{account}.photos.example/a/{name}").unwrap();
    assert_eq!(form.host(), "{account}.photos.example");
    // What ends a host may stand behind it.
    assert!(read("https://photos.example/@a:b/{name}").is_ok());
    let needs = |of: AddressOf| of.names().collect::<Vec<_>>();
    assert_eq!(needs(AddressOf::Medium), ["name"]);
    assert_eq!(needs(AddressOf::Variant), ["name", "width"]);
    assert_eq!(needs(AddressOf::Local), ["address", "width"]);
    let start = "https://photos.example/{name}";
    let long = |length: usize| start.to_owned() + &"a".repeat(length - start.len());
    assert!(read(&long(AddressForm::MAX)).is_ok());
    let problem = read(&long(AddressForm::MAX + 1)).unwrap_err();
    assert_eq!(problem.fault, AddressFault::TooLong);
}

#[test]
fn each_mistake_in_an_address_has_its_place() {
    let long = format!(
        "https://media.example/{}{{name}}",
        "a".repeat(AddressForm::MAX)
    );
    let unknown = |name: &str| AddressFault::Unknown(name.to_owned());
    for (text, column, fault) in [
        (long.as_str(), 2077, AddressFault::TooLong),
        ("http://media.example/{name}", 1, AddressFault::Scheme),
        ("HTTPS://media.example/{name}", 1, AddressFault::Scheme),
        ("", 1, AddressFault::Scheme),
        ("https://media.example", 22, AddressFault::Host),
        ("https:///{name}", 9, AddressFault::Host),
        ("https://Media.example/{name}", 9, AddressFault::Host),
        ("https://me_dia.example/{name}", 11, AddressFault::Host),
        ("https://127.0.0.1/{name}", 9, AddressFault::Host),
        ("https://a..example/{name}", 9, AddressFault::Host),
        ("https://me@media.example/{name}", 11, AddressFault::User),
        ("https://media.example:80/{name}", 22, AddressFault::Port),
        (
            "https://media.example/{name}#top",
            29,
            AddressFault::Fragment,
        ),
        (
            "https://media.example/ä b/{name}",
            23,
            AddressFault::Character,
        ),
        (
            "https://media.example/a b/{name}",
            24,
            AddressFault::Character,
        ),
        ("https://media.example/<{name}", 23, AddressFault::Character),
        (
            "https://media.example/\"{name}",
            23,
            AddressFault::Character,
        ),
        ("https://media.example/'{name}", 23, AddressFault::Character),
        (
            "https://media.example/\\{name}",
            23,
            AddressFault::Character,
        ),
        (
            "https://media.example/%2/{name}",
            23,
            AddressFault::Character,
        ),
        ("https://media.example/{name}%", 29, AddressFault::Character),
        ("https://media.example/{name", 23, AddressFault::Brace),
        ("https://media.example/}{name}", 23, AddressFault::Brace),
        ("https://media.example/../{name}", 9, AddressFault::Dots),
        (
            "https://media.example/a/%2E%2e/{name}",
            9,
            AddressFault::Dots,
        ),
        ("https://media.example/{name}/{nam}", 30, unknown("nam")),
        ("https://media.example/{}", 23, unknown("")),
        ("https://media.example/{width}/{name}", 23, unknown("width")),
        (
            "https://{name}.example/{name}",
            9,
            AddressFault::InHost("name"),
        ),
        (
            "https://media.example/{name}/{name}",
            30,
            AddressFault::Twice("name"),
        ),
        ("https://media.example/", 23, AddressFault::Lacks("name")),
    ] {
        let problem = AddressForm::parse(text, AddressOf::Medium, &[]).unwrap_err();
        assert_eq!((problem.column, &problem.fault), (column, &fault), "{text}");
        assert_eq!(problem.to_string(), fault.to_string());
        assert_ne!(fault.to_string(), "");
    }
    for (of, lacks) in [(AddressOf::Variant, "width"), (AddressOf::Local, "address")] {
        let text = "https://media.example/{name}";
        let problem = AddressForm::parse(text, of, &names(&["name"])).unwrap_err();
        assert_eq!(problem.fault, AddressFault::Lacks(lacks));
    }
}

#[test]
fn a_place_is_named_with_its_braces() {
    assert_eq!(
        AddressFault::Lacks("name").to_string(),
        "must have `{name}`"
    );
    let brace = "has a `{` or `}` without the other";
    assert_eq!(AddressFault::Brace.to_string(), brace);
}

#[test]
fn widths_rise_and_have_limits() {
    assert_eq!(Widths::new(&[16, 8192]).unwrap().all(), [16, 8192]);
    assert_eq!(Widths::new(&[]), Err(InvalidValue::TooFew { min: 1 }));
    let many: Vec<_> = (100..111).collect();
    assert_eq!(Widths::new(&many), Err(InvalidValue::TooMany { max: 10 }));
    for wrong in [
        &[15][..],
        &[8193],
        &[-1],
        &[70_000],
        &[320, 320],
        &[640, 320],
    ] {
        let error = Widths::new(wrong).unwrap_err();
        assert!(matches!(error, InvalidValue::Malformed { .. }), "{wrong:?}");
    }
}

#[test]
fn the_values_of_a_provider_have_limits() {
    let all = |names: Vec<String>| {
        let all = names
            .iter()
            .map(|name| (SettingName::new(name).unwrap(), about("A")));
        ProviderValues::new(all.collect())
    };
    let ten = || (0..10).map(|number| format!("v{number}"));
    assert_eq!(all(ten().collect()).unwrap().iter().count(), 10);
    let more = all(ten().chain(["w".to_owned()]).collect());
    assert_eq!(more, Err(InvalidValue::TooMany { max: 10 }));
    for taken in ["name", "width", "address"] {
        let error = all(vec![taken.to_owned()]).unwrap_err();
        assert!(matches!(error, InvalidValue::Malformed { .. }), "{taken}");
    }
}

#[test]
fn what_a_site_gives_for_a_value_is_plain() {
    let longest = "a".repeat(128);
    for right in ["regatta", "A-1_b.c", longest.as_str()] {
        assert_eq!(SourceValue::new(right).unwrap().as_str(), right);
    }
    let too_long = "a".repeat(129);
    for wrong in ["", "a/b", "a b", "ä", "a%2F", "{name}", too_long.as_str()] {
        assert!(SourceValue::new(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn a_provider_tells_the_first_mistake_of_each_address() {
    let variants = |address, local| WrittenVariants {
        widths: Widths::new(&[320]).unwrap(),
        address,
        local,
    };
    let right = "https://media.example/{width}/{name}";
    let all = |address, written| {
        let made = MediaProvider::new(about("Files"), values(&[]), address, Some(written));
        let problems = made.unwrap_err().into_iter();
        problems
            .map(|(of, problem)| (of, problem.fault))
            .collect::<Vec<_>>()
    };
    let (scheme, lacks) = (AddressFault::Scheme, AddressFault::Lacks("address"));
    assert_eq!(
        all("ftp:", variants("ftp:", Some("ftp:"))),
        [AddressOf::Medium, AddressOf::Variant, AddressOf::Local].map(|of| (of, scheme.clone()))
    );
    let whole = "https://media.example/{name}";
    let local = Some("https://media.example/{width}");
    assert_eq!(
        all(whole, variants(right, local)),
        [(AddressOf::Local, lacks)]
    );
}

#[test]
fn a_provider_says_what_it_is() {
    let photos = photos();
    assert_eq!(photos.description().as_str(), "Photos");
    assert_eq!(photos.address().as_str(), ADDRESS);
    assert_eq!(photos.widths(), [320, 640, 1280]);
    assert!(photos.variant().is_some() && photos.local().is_some());
    let plain = plain("https://media.example/{name}", &[]);
    assert!(plain.widths().is_empty() && plain.variant().is_none() && plain.local().is_none());
    assert_eq!(
        plain.to_toml(),
        "\n[media]\ndescription = \"Files\"\naddress = \"https://media.example/{name}\"\n"
    );
    assert_eq!(
        photos.to_toml(),
        r#"
[media]
description = "Photos"
address = "https://{account}.photos.example/{name}"

[media.variants]
widths = [320, 640, 1280]
address = "https://{account}.photos.example/w_{width}/{name}"

[media.local]
address = "https://fetch.photos.example/{account}/w_{width}/{address}"

[media.values.account]
description = "A value"
"#
    );
}

#[test]
fn hosts_are_names_each_once() {
    let hosts = MediaHosts::new(&["b.example", "A.example"]).unwrap();
    assert_eq!(hosts.iter().collect::<Vec<_>>(), ["a.example", "b.example"]);
    assert!(!hosts.is_empty() && MediaHosts::default().is_empty());
    let (at, error) = MediaHosts::new(&["a.example", "https://b.example"]).unwrap_err();
    assert!(at == 1 && matches!(error, InvalidValue::Malformed { .. }));
    let twice = MediaHosts::new(&["a.example", "A.example"]);
    assert_eq!(twice, Err((1, InvalidValue::Duplicate)));
    let many: Vec<_> = (0..21).map(|number| format!("a{number}.example")).collect();
    assert_eq!(
        MediaHosts::new(&many),
        Err((20, InvalidValue::TooMany { max: 20 }))
    );
}

#[test]
fn a_site_names_up_to_32_sources() {
    let some = |count: usize| {
        let all = (0..count).map(|number| source(&format!("s{number}"), "acme/a", &[]));
        LibrarySources::new(all.collect(), None)
    };
    assert_eq!(some(32).unwrap().iter().count(), 32);
    assert_eq!(some(33), Err(InvalidValue::TooMany { max: 32 }));
    assert!(some(0).unwrap().is_empty() && !some(1).unwrap().is_empty());
    let missing = LibrarySources::new(BTreeMap::new(), LibraryName::new("photos").ok());
    assert!(matches!(missing, Err(InvalidValue::Malformed { .. })));
}

#[test]
fn a_medium_of_a_source_has_its_address_and_variants() {
    let library = regatta();
    let soup = shown(&library, "library:photos/2026/pea soup.jpg", Some(1280)).unwrap();
    let at = "https://regatta.photos.example";
    assert_eq!(soup.address, format!("{at}/2026/pea%20soup.jpg"));
    let variant = |width| Variant {
        address: format!("{at}/w_{width}/2026/pea%20soup.jpg"),
        width,
    };
    assert_eq!(soup.variants, [variant(320), variant(640)]);
    assert_eq!(soup.pixels, PictureSize::new(1280, 100));
    // A name without an ending counts as a picture, and all widths are offered if its own is not known.
    assert_eq!(
        widths(shown(&library, "library:photos/a1b2", None)),
        [320, 640, 1280]
    );
}

#[test]
fn a_picture_of_the_site_gets_variants_of_the_source_that_makes_them() {
    let soup = shown(&regatta(), "2026/soup.jpg", Some(400)).unwrap();
    assert_eq!(soup.address, "/blog/media/2026/soup.jpg");
    let whole = "https%3A%2F%2Fexample.com%2Fblog%2Fmedia%2F2026%2Fsoup.jpg";
    let address = format!("https://fetch.photos.example/regatta/w_320/{whole}");
    assert_eq!(
        soup.variants,
        [Variant {
            address,
            width: 320
        }]
    );
}

#[test]
fn only_pictures_that_gain_from_them_have_variants() {
    let library = regatta();
    for name in ["a.svg", "a.gif", "a.apng", "a.mp3", "a.pdf", "a.mp4"] {
        assert!(widths(shown(&library, name, None)).is_empty(), "{name}");
        let kept = format!("library:photos/{name}");
        assert!(widths(shown(&library, &kept, None)).is_empty(), "{name}");
    }
    let elsewhere = shown(&library, "https://other.example/a.jpg", Some(900)).unwrap();
    assert_eq!(elsewhere.address, "https://other.example/a.jpg");
    assert!(elsewhere.variants.is_empty() && elsewhere.pixels.is_some());
    // A source without variants, and one that makes none of the site's own pictures.
    let files = || {
        sound(
            plain("https://files.example/{name}", &[]),
            &["files.example"],
        )
    };
    let library = library_of_files(files());
    assert_eq!(widths(shown(&library, "a.jpg", None)), Vec::<u16>::new());
    assert_eq!(
        widths(shown(&library, "library:files/a.jpg", None)),
        Vec::<u16>::new()
    );
}

/// A site with the source `files` of `plugin`, which should also make variants.
fn library_of_files(plugin: MediaPlugin) -> Library {
    let files = source("files", "acme/files", &[]);
    library([files], Some("files"), [("acme/files", plugin)])
}

#[test]
fn a_site_without_sources_has_its_own_media_only() {
    assert_eq!(*Library::NONE, Library::default());
    assert!(Library::NONE.is_empty());
    let own = shown(Library::NONE, "a b.jpg", Some(900)).unwrap();
    assert_eq!(
        (own.address.as_str(), own.variants.len()),
        ("/blog/media/a%20b.jpg", 0)
    );
    assert_eq!(shown(Library::NONE, "library:photos/a.jpg", None), None);
}

#[test]
fn each_reason_why_a_source_cannot_be_used_is_told() {
    let account = [("account", "regatta")];
    let given = |given: &[(&str, &str)], plugin: Option<MediaPlugin>| {
        let photos = source("photos", "acme/photocloud", given);
        let plugins = plugin.map(|plugin| ("acme/photocloud", plugin));
        let library = library([photos], Some("photos"), plugins);
        assert_eq!(shown(&library, "library:photos/a.jpg", None), None);
        assert_eq!(widths(shown(&library, "a.jpg", None)), Vec::<u16>::new());
        let reason = library
            .sources()
            .next()
            .and_then(|(.., source)| source.err().cloned());
        reason.unwrap()
    };
    let granted = |hosts: &[&str]| Some(sound(photos(), hosts));
    let dots = "https://media.example/{account}/{name}";
    let dots = sound(plain(dots, &["account"]), &["media.example"]);
    for (reason, expected, words) in [
        (
            given(&account, None),
            NotUsable::NotInstalled,
            "the plugin is not installed",
        ),
        (
            given(&account, Some(MediaPlugin::Refused)),
            NotUsable::Refused,
            "the plugin cannot be used",
        ),
        (
            given(
                &account,
                Some(MediaPlugin::Sound(None, MediaHosts::default())),
            ),
            NotUsable::NoProvider,
            "the plugin provides no media",
        ),
        (
            given(&account, granted(&[])),
            NotUsable::NotGranted,
            "the policy does not grant `serve-media`",
        ),
        (
            given(&account, granted(&HOSTS[..1])),
            NotUsable::HostNotGranted("fetch.photos.example".to_owned()),
            "the policy does not grant the host `fetch.photos.example` in `media`",
        ),
        (
            given(&[], granted(&HOSTS)),
            NotUsable::Lacks("account".to_owned()),
            "the value `account` is missing",
        ),
        (
            given(&[("acount", "regatta")], granted(&HOSTS)),
            NotUsable::Undeclared("acount".to_owned()),
            "the plugin has no value `acount`",
        ),
        (
            given(&[("account", "my_boat")], granted(&HOSTS)),
            NotUsable::NoHost("my_boat.photos.example".to_owned()),
            "the values make `my_boat.photos.example`, which is no host",
        ),
        (
            given(&[("account", "..")], Some(dots)),
            NotUsable::Dots,
            "the values make `.` or `..` a part of the address",
        ),
    ] {
        assert_eq!((&reason, reason.to_string().as_str()), (&expected, words));
    }
    let path = plain("https://media.example/{account}/{name}", &["account"]);
    let lacks = given(&[], Some(sound(path, &["media.example"])));
    assert_eq!(lacks, NotUsable::Lacks("account".to_owned()));
}

#[test]
fn two_sources_of_one_plugin_differ_and_their_order_does_not_matter() {
    let of = |account| source(account, "acme/photocloud", &[("account", account)]);
    let hosts = [
        "one.photos.example",
        "two.photos.example",
        "fetch.photos.example",
    ];
    let plugin = || [("acme/photocloud", sound(photos(), &hosts))];
    let both = library([of("one"), of("two")], None, plugin());
    assert_eq!(both, library([of("two"), of("one")], None, plugin()));
    for account in ["one", "two"] {
        let medium = shown(&both, &format!("library:{account}/a"), None).unwrap();
        assert_eq!(
            medium.address,
            format!("https://{account}.photos.example/a")
        );
        assert!(both.has(&LibraryName::new(account).unwrap()));
    }
    assert!(!both.has(&LibraryName::new("three").unwrap()) && both.variants().is_none());
    let told: Vec<_> = both.sources().collect();
    let hosts = told.iter().map(|(name, plugin, source)| {
        let hosts = source.as_ref().unwrap().iter().cloned().collect::<Vec<_>>();
        format!("{name} {plugin} {}", hosts.join(" "))
    });
    let expected = ["one", "two"]
        .map(|one| format!("{one} acme/photocloud fetch.photos.example {one}.photos.example"));
    assert_eq!(hosts.collect::<Vec<_>>(), expected);
}

#[test]
fn the_digest_changes_when_an_address_would() {
    let account = |account| source("photos", "acme/photocloud", &[("account", account)]);
    let hosts = [
        "regatta.photos.example",
        "other.photos.example",
        "fetch.photos.example",
    ];
    let base = |address| BaseAddress::parse(address).unwrap();
    let here = base("https://example.com/blog/");
    let at = |source, variants, plugin, base| {
        library([source], variants, [("acme/photocloud", plugin)]).digest(base)
    };
    let with = |source, variants, plugin| at(source, variants, plugin, &here);
    let photos_of = || sound(photos(), &hosts);
    let usual = with(account("regatta"), None, photos_of());
    // Another grant alone changes no address, and neither does another plugin with the same addresses.
    assert_eq!(
        usual,
        with(account("regatta"), None, sound(photos(), &HOSTS))
    );
    let other = source("photos", "acme/other", &[("account", "regatta")]);
    assert_eq!(
        usual,
        library([other], None, [("acme/other", photos_of())]).digest(&here)
    );
    let fewer = plain(ADDRESS, &["account"]);
    let all = [
        usual,
        with(account("regatta"), Some("photos"), photos_of()),
        with(account("other"), None, photos_of()),
        with(account("regatta"), None, sound(fewer, &hosts)),
        with(account("regatta"), None, sound(photos(), &HOSTS[..1])),
        Library::NONE.digest(&here),
    ];
    let different: std::collections::BTreeSet<_> = all.iter().collect();
    assert_eq!(different.len(), all.len());
    // A service that makes variants of the site's own pictures is told where they are; no other source is.
    let there = base("https://example.org/blog/");
    let moved = |variants| at(account("regatta"), variants, photos_of(), &there);
    assert_eq!(moved(None), all[0]);
    assert_ne!(moved(Some("photos")), all[1]);
    // Why a source cannot be used changes nothing.
    let refused = with(account("regatta"), None, MediaPlugin::Refused);
    assert_eq!(
        refused,
        with(account("regatta"), None, sound(photos(), &[]))
    );
}

/// contracts/sdk.md: a test of a plugin has a library whose hosts all count as granted.
#[test]
fn a_library_can_be_granted_all_that_its_provider_needs() {
    let made = |given: &[(&str, &str)]| {
        let (name, source) = source("test", "acme/photocloud", given);
        Library::granted(name, &source, &photos())
    };
    let library = made(&[("account", "regatta")]).unwrap();
    let hosts: Vec<_> = { library.sources() }
        .flat_map(|(_, _, hosts)| hosts.unwrap().iter().cloned())
        .collect();
    assert_eq!(hosts, ["fetch.photos.example", "regatta.photos.example"]);
    assert_eq!(
        widths(shown(&library, "library:test/a.jpg", Some(700))),
        [320, 640]
    );
    assert_eq!(widths(shown(&library, "a.jpg", Some(400))), [320]);
    assert_eq!(made(&[]), Err(NotUsable::Lacks("account".to_owned())));
    assert_eq!(
        made(&[("account", "a"), ("plan", "b")]),
        Err(NotUsable::Undeclared("plan".to_owned()))
    );
}
