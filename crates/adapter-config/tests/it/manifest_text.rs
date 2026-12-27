//! The text of a manifest that a build writes reads back as the same manifest, with the parser of
//! `extension.toml` (specs/024-extension-sdk/contracts/library-api.md).

use std::collections::BTreeSet;
use std::path::Path;

use adapter_config::TomlFiles;
use application::extensions::parse_manifest;
use domain::extension::{
    Capability, EventName, ExtensionKind, ExtensionVersion, HomePage, HostRequirement, Manifest,
    Need, ShownText,
};
use domain::policy::ExtensionId;
use domain::template::TemplateLanguage;
use domain::theme::{Route, Routes};
use proptest::prelude::*;
use proptest::sample::subsequence;

/// Text that a manifest shows, with the characters that a string of TOML escapes.
fn shown(max: usize) -> impl Strategy<Value = Option<ShownText>> {
    proptest::option::of(
        "[a-zA-Z0-9 \"\\\\'#=\\[\\]{}éü✓-]{1,40}".prop_filter_map("not shown text", move |text| {
            ShownText::new(&text, max).ok()
        }),
    )
}

fn version() -> impl Strategy<Value = ExtensionVersion> {
    (
        0..50_u32,
        0..50_u32,
        0..50_u32,
        proptest::option::of("[a-z][a-z0-9]{0,4}"),
        proptest::option::of("[a-z0-9]{1,5}"),
    )
        .prop_filter_map("not a version", |(major, minor, patch, pre, build)| {
            let pre = pre.map_or_else(String::new, |pre| format!("-{pre}"));
            let build = build.map_or_else(String::new, |build| format!("+{build}"));
            ExtensionVersion::parse(&format!("{major}.{minor}.{patch}{pre}{build}")).ok()
        })
}

fn manifest() -> impl Strategy<Value = Manifest> {
    let ranges: &'static [&str] = &[
        "^0.3",
        ">=0.3, <0.5",
        "~0.3.1",
        "=0.3.0",
        "0.3",
        "*",
        ">0.2.9",
    ];
    (
        ("[a-z][a-z0-9-]{0,8}", "[a-z][a-z0-9-]{0,8}"),
        version(),
        any::<bool>(),
        proptest::sample::select(ranges),
        (
            shown(ShownText::NAME),
            shown(ShownText::DESCRIPTION),
            shown(ShownText::LICENSE),
        ),
        proptest::option::of("[a-z0-9/\"?=&]{0,12}"),
        subsequence(EventName::ALL.to_vec(), 0..=EventName::ALL.len()),
        (
            proptest::option::of(any::<bool>()),
            any::<bool>(),
            any::<bool>(),
        ),
    )
        .prop_filter_map(
            "not a manifest",
            |((publisher, name), version, theme, host, texts, page, events, choices)| {
                let (log, observe, jinja) = choices;
                let kind = if theme {
                    ExtensionKind::Theme
                } else {
                    ExtensionKind::Plugin
                };
                let id = ExtensionId::parse(&format!("{publisher}/{name}")).ok()?;
                let host = HostRequirement::parse(host).ok()?;
                let mut manifest = Manifest::new(id, version, kind, host).ok()?;
                (manifest.name, manifest.description, manifest.license) = texts;
                manifest.homepage = page
                    .and_then(|page| HomePage::parse(&format!("https://example.com/{page}")).ok());
                let need = |optional| {
                    if optional {
                        Need::Optional
                    } else {
                        Need::Required
                    }
                };
                if let Some(optional) = log {
                    manifest
                        .capabilities
                        .insert(Capability::Log, need(optional));
                }
                if theme {
                    manifest.template_language = jinja.then_some(TemplateLanguage::Jinja);
                    let routes = ["GET fallback", "GET item:a-b", "GET /Caf\u{e9}/{name}/"];
                    let routes = routes.into_iter().filter_map(|one| Route::parse(one).ok());
                    manifest.routes = Routes::new(routes.collect()).ok();
                } else {
                    manifest.events = events.into_iter().collect::<BTreeSet<_>>();
                    let needed = manifest.events.iter().filter_map(|event| event.needs());
                    let needed = needed.map(|capability| (capability, need(observe)));
                    manifest.capabilities.extend(needed);
                }
                Some(manifest)
            },
        )
}

proptest! {
    #[test]
    fn a_written_manifest_reads_back_as_the_same(manifest in manifest()) {
        let text = manifest.to_toml();
        let read = parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes());
        prop_assert_eq!(read.as_ref().ok(), Some(&manifest), "{}\n{:?}", text, read);
    }
}

/// Components with every key, and forms with what TOML escapes (specs/036-content-components).
#[test]
fn a_written_manifest_with_components_reads_back_as_the_same() {
    let head = "schema = 1\nid = \"acme/shop\"\nversion = \"1.0.0\"\nkind = \"plugin\"\nhost_interface = \"^0.3.13\"\n";
    let values = "[components.a.values.b]\ntype = \"date\"\ndescription = \"x\"\nrequired = true\nmin = 2020-01-01T00:00:00Z\n\
                  [components.a.values.c]\ntype = \"choice\"\nvalues = [\"x\", \"y\"]\ndefault = \"y\"\n";
    for form in [
        "'''\n<p>{{ b }}\n\"{{ c }}\"</p>\n'''",
        "'''<p>{{ b }}{{ c }}</p>'''",
        "\"\\n<p>\\t{{ b }}{{ c }}</p>'''\\n\"",
        "\"<p>{{ b }}\\r\\n{{ c }}</p>'\"",
        "\"<p>{{ b }}</p>\\n{{ c }}'\"",
    ] {
        let table =
            format!("{head}[components.a]\ndescription = \"\\\"x\\\"\"\nform = {form}\n{values}");
        let read =
            |text: &str| parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes());
        let first = read(&table).unwrap();
        assert_eq!(first.components.all().len(), 1);
        let written = first.to_toml();
        assert_eq!(read(&written).as_ref(), Ok(&first), "{written}");
    }
}

/// Rules for crawlers, alone and by name (specs/038-sitemaps-discovery).
#[test]
fn a_written_manifest_with_rules_for_crawlers_reads_back_as_the_same() {
    let head = "schema = 1\nid = \"acme/seo\"\nversion = \"1.0.0\"\nkind = \"plugin\"\nhost_interface = \"^0.3.15\"\n\
                [capabilities.guide-crawlers]\nneed = \"required\"\n";
    let read =
        |text: &str| parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes());
    let all = "[discovery]\ndisallow = [\"/a\\\"b\\\\\", \"/*.pdf$\"]\n";
    let named = "[discovery.crawlers.GPTBot]\ndisallow = [\"/\"]\n[discovery.crawlers.x-y_z]\ndisallow = [\"/z/\"]\n";
    for more in [all.to_owned(), named.to_owned(), format!("{all}{named}")] {
        let first = read(&format!("{head}{more}")).unwrap();
        assert!(!first.crawlers.is_empty());
        let written = first.to_toml();
        assert_eq!(read(&written).as_ref(), Ok(&first), "{written}");
    }
}

/// A provider with every key (specs/037-media-references).
#[test]
fn a_written_manifest_with_media_reads_back_as_the_same() {
    let head = "schema = 1\nid = \"acme/shop\"\nversion = \"1.0.0\"\nkind = \"plugin\"\nhost_interface = \"^0.3.14\"\n\
                [capabilities.serve-media]\nneed = \"required\"\n";
    let least = "[media]\ndescription = \"\\\"Photos\\\"\"\naddress = \"https://a.example/{name}?a=1&b=2\"\n";
    let variants =
        "[media.variants]\nwidths = [16, 8192]\naddress = \"https://a.example/{width}/{name}\"\n";
    let local = "[media.local]\naddress = \"https://a.example/{width}/{address}\"\n";
    let values = "[media.values.account]\ndescription = \"\\\"x\\\"\"\n[media.values.zone]\ndescription = \"y\"\n";
    let read =
        |text: &str| parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes());
    for more in [
        String::new(),
        variants.to_owned(),
        format!("{variants}{local}{values}"),
    ] {
        let first = read(&format!("{head}{least}{more}")).unwrap();
        assert!(first.media.is_some());
        let written = first.to_toml();
        assert_eq!(read(&written).as_ref(), Ok(&first), "{written}");
    }
}
