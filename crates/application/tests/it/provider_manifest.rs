//! Contract tests of `[media]` in the manifest of a plugin (specs/037-media-references contracts/configuration.md,
//! *A provider*).

use application::configuration::{Problem, ProblemCode};
use domain::extension::{Capability, Need};
use domain::media::MediaProvider;
use testkit::packages::Package;

use crate::support::packages::{Shop, problems, signed};

/// A provider with everything that one can have.
const WHOLE: &str = "[media]\ndescription = \"Photos\"\naddress = \"https://{account}.a.example/{name}\"\n\
    [media.variants]\nwidths = [320, 640]\naddress = \"https://{account}.a.example/{width}/{name}\"\n\
    [media.local]\naddress = \"https://a.example/{width}/{address}\"\n\
    [media.values.account]\ndescription = \"Your account\"\n";

/// What is told of `package` with `more` in its manifest.
fn told(package: Package, host: &str, more: &str) -> Vec<Problem> {
    let package = package.manifest_with("\"^0.3\"", host).stating(more);
    let checked = Shop::with(&signed(package)).check(None, None);
    checked.map_or_else(|refused| problems(Err::<(), _>(refused)), |_| Vec::new())
}

/// A plugin that asks to serve media.
fn plugin() -> Package {
    Package::plugin("acme/photocloud", "1.0.0").requesting(Capability::ServeMedia, Need::Required)
}

/// The setting, code, and message of each problem of a plugin with `more`.
fn of(more: &str) -> Vec<(String, ProblemCode, String)> {
    let told = told(plugin(), "\"^0.3.14\"", more).into_iter();
    told.map(|one| {
        assert!(one.position.is_some(), "{one:?}");
        (one.setting.unwrap_or_default(), one.code, one.message)
    })
    .collect()
}

#[test]
fn a_plugin_provides_media() {
    let package = plugin().manifest_with("\"^0.3\"", "\"^0.3.14\"");
    let good = Shop::with(&signed(package.stating(WHOLE)))
        .check(None, None)
        .unwrap();
    let media: &MediaProvider = good.manifest().media.as_ref().unwrap();
    assert_eq!(media.description().as_str(), "Photos");
    let hosts: Vec<_> = media.hosts().into_iter().collect();
    assert_eq!(hosts, ["a.example", "{account}.a.example"]);
    assert_eq!(media.widths(), [320, 640]);
    // A provider needs no variants, and no values.
    let least = "[media]\ndescription = \"x\"\naddress = \"https://a.example/{name}\"\n";
    assert_eq!(of(least), []);
}

#[test]
fn media_need_the_host_interface_and_the_capability_and_a_plugin() {
    let old = told(plugin(), "\"^0.3.13\"", WHOLE);
    let old: Vec<_> = old
        .iter()
        .map(|one| (one.code, one.help.as_deref()))
        .collect();
    let help = "write `host_interface = \"^0.3.14\"`";
    assert_eq!(old, [(ProblemCode::IncompatibleHost, Some(help))]);
    let bare = Package::plugin("acme/photocloud", "1.0.0");
    let unasked = told(bare, "\"^0.3.14\"", WHOLE);
    let unasked: Vec<_> = unasked.iter().map(|one| one.code).collect();
    assert_eq!(unasked, [ProblemCode::CapabilityNotRequested]);
    let nothing: Vec<_> = of("").into_iter().map(|one| one.1).collect();
    assert_eq!(nothing, [ProblemCode::InvalidValue]);
    let theme = Package::theme("acme/plain", "1.0.0");
    let theme = told(
        theme.requesting(Capability::ServeMedia, Need::Required),
        "\"^0.3.14\"",
        WHOLE,
    );
    let why = "a theme has `[media]`, which only plugins have";
    assert!(theme.iter().any(|one| one.message == why), "{theme:?}");
}

/// Each mistake alone, at its setting.
#[test]
fn every_problem_of_a_provider_is_told_at_its_place() {
    let (value, typed) = (ProblemCode::InvalidValue, ProblemCode::WrongType);
    let (missing, unknown) = (ProblemCode::MissingSetting, ProblemCode::UnknownSetting);
    let address = ProblemCode::MediaAddress;
    let own = "address = \"https://{account}.a.example/{name}\"";
    let variant = "address = \"https://{account}.a.example/{width}/{name}\"\n";
    let widths = "widths = [320, 640]\n";
    let local = "address = \"https://a.example/{width}/{address}\"\n";
    let about = "description = \"Photos\"\n";
    for (old, new, setting, code) in [
        (about, "", "media.description", missing),
        (about, "description = \"\"\n", "media.description", value),
        (about, "description = 1\n", "media.description", typed),
        (own, "", "media.address", missing),
        (own, "address = 1", "media.address", typed),
        (
            own,
            "address = \"http://a.example/{name}\"",
            "media.address",
            address,
        ),
        (
            own,
            "address = \"https://a.example/\"",
            "media.address",
            address,
        ),
        (
            own,
            "address = \"https://a.example/{name}/{zone}\"",
            "media.address",
            address,
        ),
        (
            about,
            "description = \"x\"\nextra = 1\n",
            "media.extra",
            unknown,
        ),
        (widths, "", "media.variants.address", missing),
        (widths, "widths = 320\n", "media.variants.widths", typed),
        (
            widths,
            "widths = [640, 320]\n",
            "media.variants.widths",
            value,
        ),
        (widths, "widths = [\"a\"]\n", "media.variants.widths", value),
        (variant, "", "media.variants.widths", missing),
        (
            variant,
            "address = \"https://a.example/{name}\"\n",
            "media.variants.address",
            address,
        ),
        (
            local,
            "address = \"https://a.example/{name}\"\n",
            "media.local.address",
            address,
        ),
        (local, "address = [1]\n", "media.local.address", typed),
        (
            "description = \"Your account\"\n",
            "",
            "media.values.\"account\".description",
            missing,
        ),
        (
            "description = \"Your account\"\n",
            "description = \"x\"\ndefault = \"x\"\n",
            "media.values.\"account\".default",
            unknown,
        ),
    ] {
        let changed = WHOLE.replacen(old, new, 1);
        assert_ne!(changed, WHOLE, "{old}");
        let found = of(&changed);
        let first = found
            .first()
            .map(|(setting, code, _)| (setting.as_str(), *code));
        assert_eq!(first, Some((setting, code)), "{new}: {found:?}");
    }
    // One that has variants only for the pictures of the site lacks the others.
    let only = "[media]\ndescription = \"x\"\naddress = \"https://a.example/{name}\"\n[media.local]\n\
        address = \"https://a.example/{width}/{address}\"\n";
    let found = of(only);
    assert_eq!(
        found[0].2,
        "`media.local.address` needs `media.variants.widths` too"
    );
}

/// The character of an address, and the name that was meant.
#[test]
fn a_wrong_address_says_where_and_what_was_meant() {
    let of = |name: &str| {
        let changed = WHOLE.replacen(
            "{account}.a.example/{name}",
            &format!("a.example/{{name}}{{{name}}}"),
            1,
        );
        let told = told(plugin(), "\"^0.3.14\"", &changed);
        (told[0].message.clone(), told[0].help.clone().unwrap())
    };
    let (message, help) = of("acount");
    assert!(
        message.starts_with("`media.address`, character 25: "),
        "{message}"
    );
    assert_eq!(help, "did you mean `{account}`?");
    assert_eq!(of("zone").1, "declare it in `[media.values.zone]`");
}
