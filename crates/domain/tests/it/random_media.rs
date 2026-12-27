//! Random references and declarations are refused or lead to a host that the site grants
//! (specs/037-media-references SC-007). Where an address leads is asked of a reader of addresses that works as
//! browsers do.

#![expect(clippy::unwrap_used, reason = "helpers of tests")]

use std::collections::BTreeMap;

use domain::configuration::BaseAddress;
use domain::extension::ShownText;
use domain::media::{
    Library, LibraryName, LibrarySource, LibrarySources, MediaHosts, MediaPlugin, MediaProvider,
    MediaReference, ProviderValues, Shown, SourceValue, Widths, WrittenVariants,
};
use domain::policy::ExtensionId;
use domain::setting::SettingName;
use url::Url;

/// What random addresses and references are put together from.
const PIECES: [&str; 40] = [
    "https://",
    "http://",
    "//",
    "/",
    "\\",
    "a.example",
    "evil.example",
    "{name}",
    "{account}",
    "{width}",
    "{address}",
    "@",
    ":",
    ":80",
    "#",
    "?",
    "&",
    "=",
    "%2e",
    "%2F",
    "%",
    "..",
    ".",
    "a",
    "é",
    " ",
    "\"",
    "<",
    ">",
    "'",
    "\u{0}",
    "\n",
    "{",
    "}",
    "library:photos/",
    "library:",
    "javascript:",
    "media/",
    "x.jpg",
    "-",
];

/// Numbers that look random and are the same for the same seed.
struct Numbers(u64);

impl Numbers {
    /// One of `count` numbers from 0.
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        usize::try_from((mixed ^ (mixed >> 31)) % count as u64).unwrap()
    }

    /// One of `all`.
    fn one_of(&mut self, all: &[&'static str]) -> &'static str {
        all.get(self.below(all.len())).copied().unwrap()
    }

    /// Up to `most` pieces, one after the other.
    fn text(&mut self, most: usize) -> String {
        let count = self.below(most + 1);
        let pieces = (0..count).map(|_| self.one_of(&PIECES));
        pieces.collect()
    }

    /// An address for a declaration that begins as it must more often than not, with `needed` in it.
    fn address(&mut self, needed: &str) -> String {
        let begins = [
            "https://a.example/",
            "https://{account}.example/",
            "https://",
            "",
        ];
        let begin = self.one_of(&begins);
        let (before, after) = (self.text(2), self.text(2));
        format!("{begin}{before}{needed}{after}")
    }
}

/// The hosts that the site of these tests grants.
const GRANTED: [&str; 2] = ["a.example", "b.example"];

/// The library of a site whose provider declares random addresses, if these are allowed.
fn library(numbers: &mut Numbers) -> Option<Library> {
    let about = || ShownText::new("Photos", ShownText::DESCRIPTION).unwrap();
    let account = SettingName::new("account").unwrap();
    let values = ProviderValues::new([(account.clone(), about())].into()).unwrap();
    let (variant, local) = (
        numbers.address("{width}/{name}"),
        numbers.address("{width}/{address}"),
    );
    let variants = WrittenVariants {
        widths: Widths::new(&[320, 640]).unwrap(),
        address: &variant,
        local: Some(&local),
    };
    let variants = (numbers.below(2) == 0).then_some(variants);
    let provider =
        MediaProvider::new(about(), values, &numbers.address("{name}"), variants).ok()?;
    let given = numbers.one_of(&["a", "b", "..", ".", "a.example", "x_y", "-"]);
    let plugin = ExtensionId::parse("acme/photos").unwrap();
    let source = LibrarySource {
        plugin: plugin.clone(),
        values: BTreeMap::from([(account, SourceValue::new(given).unwrap())]),
    };
    let name = LibraryName::new("photos").unwrap();
    let sources = LibrarySources::new([(name.clone(), source)].into(), Some(name)).unwrap();
    let hosts = MediaHosts::new(&GRANTED).unwrap();
    let plugin = [(plugin, MediaPlugin::Sound(Some(Box::new(provider)), hosts))];
    Some(Library::new(&sources, &plugin.into()))
}

/// Checks that `shown` for `reference` leads to a host that is granted, or to the site itself.
fn check(reference: &MediaReference, shown: &Shown, seed: u64) {
    let site = Url::parse("https://example.com/blog/").unwrap();
    let variants = shown.variants.iter().map(|one| (&one.address, true));
    for (address, variant) in variants.chain([(&shown.address, false)]) {
        let leads = site.join(address).unwrap();
        let known = !matches!(reference, MediaReference::Address(_));
        let host = leads.host_str().unwrap();
        if variant || matches!(reference, MediaReference::Library(..)) {
            assert!(GRANTED.contains(&host), "{seed}: {address}");
            assert!(
                leads.port().is_none() && leads.fragment().is_none(),
                "{seed}: {address}"
            );
        } else if known {
            assert_eq!(host, "example.com", "{seed}: {address}");
            assert!(
                leads.path().starts_with("/blog/media/"),
                "{seed}: {address}"
            );
        }
        assert_eq!(leads.scheme(), "https", "{seed}: {address}");
        assert!(
            leads.username().is_empty() && leads.password().is_none(),
            "{seed}: {address}"
        );
        if known {
            // What is neither markup nor changed by browsers.
            let marks = |c: char| c.is_control() || c.is_whitespace() || "<>\"'\\".contains(c);
            assert!(!address.contains(marks), "{seed}: {address}");
            assert!(
                leads.as_str().ends_with(address.as_str()),
                "{seed}: {address} is {leads}"
            );
        }
    }
}

/// Checks `count` references and declarations from the seed `first` on. How many of them led somewhere.
pub fn lead(first: u64, count: u64) -> u64 {
    let base = BaseAddress::parse("https://example.com/blog/").unwrap();
    let mut led = 0;
    for seed in first..first + count {
        let mut numbers = Numbers(seed);
        let library = library(&mut numbers).unwrap_or_default();
        let begin = numbers.one_of(&["library:photos/", ""]);
        let reference = format!("{begin}{}", numbers.text(4));
        let Ok(reference) = MediaReference::parse(&reference) else {
            continue;
        };
        if let Some(shown) = library.shown(&reference, None, &base) {
            check(&reference, &shown, seed);
            led += u64::from(matches!(reference, MediaReference::Library(..)));
        }
    }
    led
}

#[test]
fn a_random_reference_is_refused_or_leads_where_the_site_allows() {
    let led = lead(0, 20_000);
    // Neither is an exception.
    assert!((200..15_000).contains(&led), "{led}");
}
