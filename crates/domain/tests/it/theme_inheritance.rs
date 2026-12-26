//! Contract tests of what a child theme and its parent are together (specs/033-child-themes data-model.md,
//! *Rules of resolving*, step 3; FR-005, FR-008 to FR-011).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;

use domain::address::RequestPath;
use domain::configuration::{BaseAddress, InvalidValue};
use domain::content::ContentKind;
use domain::extension::{Digest, FileList, PackagePath, ShownText};
use domain::menu::LocationName;
use domain::proposal::{AcceptanceRule, AcceptanceRules};
use domain::template::TemplateName;
use domain::theme::inheritance::{Merged, Origin, merge};
use domain::theme::{Assets, Locations, Offer, OfferedFor, Offers};
use proptest::prelude::*;

type Parts = BTreeMap<u8, u16>;

proptest! {
    #[test]
    fn each_part_is_the_childs_or_else_the_parents(
        child in any::<Parts>(),
        parent in any::<Parts>(),
    ) {
        let both = merge(child.clone(), parent.clone());
        for key in child.keys().chain(parent.keys()) {
            let expected = child
                .get(key)
                .map(|value| (value, Origin::Child))
                .or_else(|| parent.get(key).map(|value| (value, Origin::Parent)));
            prop_assert_eq!(both.get(key), expected);
        }
        let mut keys: Vec<_> = child.keys().chain(parent.keys()).collect();
        keys.sort();
        keys.dedup();
        prop_assert!(both.iter().map(|(key, _, _)| key).eq(keys.iter().copied()));
        prop_assert_eq!(both.len(), keys.len());
        prop_assert_eq!(both.is_empty(), keys.is_empty());
        let turned = merge(child.into_iter().rev(), parent.clone().into_iter().rev());
        prop_assert_eq!(&both, &turned);
        // A child that has nothing changes nothing.
        let none = merge([], parent.clone());
        prop_assert!(none.iter().map(|(key, value, _)| (key, value)).eq(&parent));
    }
}

#[test]
fn a_theme_without_a_parent_has_its_own_parts() {
    let alone = Merged::alone([("a", 1)]);
    assert_eq!(alone.get(&"a"), Some((&1, Origin::Child)));
    assert_eq!(Merged::<u8, u8>::default(), Merged::alone([]));
}

fn assets(files: &[(&str, &str)]) -> Assets {
    let files = files.iter().map(|(path, bytes)| {
        let digest = Digest::of(bytes.as_bytes());
        (PackagePath::new(path).unwrap(), digest)
    });
    Assets::of(&FileList::new(files.collect()).unwrap())
}

#[test]
fn an_asset_keeps_its_address_unless_the_child_has_another_file() {
    let parent = assets(&[("assets/site.css", "a"), ("assets/logo.svg", "b")]);
    let child = assets(&[("assets/logo.svg", "c"), ("assets/more.css", "d")]);
    let both = child.over(&parent);
    let (of_parent, of_child, of_both) = (
        parent.addresses("/"),
        child.addresses("/"),
        both.addresses("/"),
    );
    assert_eq!(of_both.get("site.css"), of_parent.get("site.css"));
    assert_eq!(of_both.get("logo.svg"), of_child.get("logo.svg"));
    assert_ne!(of_both.get("logo.svg"), of_parent.get("logo.svg"));
    assert_eq!(of_both.get("more.css"), of_child.get("more.css"));
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let origin = |path: &str| {
        let request = RequestPath::parse(path, &base).unwrap();
        both.at(&request)
            .map(|(path, _, origin)| (path.name().to_owned(), origin))
    };
    assert_eq!(
        [
            origin("/assets/site.css"),
            origin("/assets/logo.svg"),
            origin("/assets/none.css"),
        ],
        [
            Some(("site.css".to_owned(), Origin::Parent)),
            Some(("logo.svg".to_owned(), Origin::Child)),
            None,
        ]
    );
    let all: Vec<_> = both
        .iter()
        .map(|(path, origin)| (path.name().to_owned(), origin))
        .collect();
    let expected = [
        ("logo.svg", Origin::Child),
        ("more.css", Origin::Child),
        ("site.css", Origin::Parent),
    ];
    assert_eq!(
        all,
        expected.map(|(name, origin)| (name.to_owned(), origin))
    );
}

fn offers(names: impl IntoIterator<Item = String>, title: &str, kind: OfferedFor) -> Offers {
    let title = ShownText::new(title, ShownText::NAME).unwrap();
    let offer = Offer::new(title, [kind]).unwrap();
    let all = names
        .into_iter()
        .map(|name| (TemplateName::new(&name).unwrap(), offer.clone()));
    Offers::new(all.collect()).unwrap()
}

#[test]
fn offers_are_those_of_both_and_at_most_fifty() {
    let name = |text: &str| TemplateName::new(text).unwrap();
    let parent = offers(
        ["wide".to_owned(), "plain".to_owned()],
        "Old",
        OfferedFor::Post,
    );
    let child = offers(
        ["wide".to_owned(), "tall".to_owned()],
        "New",
        OfferedFor::Page,
    );
    let both = child.over(&parent).unwrap();
    assert!(both.has(&name("wide"), ContentKind::Page));
    assert!(!both.has(&name("wide"), ContentKind::Post));
    assert!(both.has(&name("plain"), ContentKind::Post));
    assert!(both.has(&name("tall"), ContentKind::Page));
    assert_eq!(Offers::default().over(&parent), Ok(parent.clone()));
    let many = |from: usize, to: usize| {
        offers(
            (from..to).map(|n| format!("t{n}")),
            "Many",
            OfferedFor::Post,
        )
    };
    // What both offer counts once.
    assert!(many(0, 30).over(&many(10, 50)).is_ok());
    assert_eq!(
        many(0, 30).over(&many(10, 51)),
        Err(InvalidValue::TooMany { max: 50 })
    );
}

/// specs/034-navigation-menus data-model.md, `theme::Locations`.
#[test]
fn locations_are_those_of_both_and_at_most_sixteen() {
    let locations = |names: Vec<String>, text: &str| {
        let text = ShownText::new(text, ShownText::DESCRIPTION).unwrap();
        let all = names.into_iter();
        let all = all.map(|name| (LocationName::new(&name).unwrap(), text.clone()));
        Locations::new(all.collect())
    };
    let named = |names: &[&str], text| {
        locations(names.iter().map(ToString::to_string).collect(), text).unwrap()
    };
    let parent = named(&["primary", "footer"], "Old");
    let both = named(&["primary", "side"], "New").over(&parent).unwrap();
    let told = both
        .all()
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()));
    let told: Vec<_> = told.collect();
    assert_eq!(
        told,
        [("footer", "Old"), ("primary", "New"), ("side", "New")]
    );
    assert!(both.has(&LocationName::primary()));
    assert!(!parent.has(&LocationName::new("side").unwrap()));
    assert_eq!(Locations::default().over(&parent), Ok(parent.clone()));
    let many =
        |from: usize, to: usize| locations((from..to).map(|n| format!("l{n}")).collect(), "x");
    let too_many = Err(InvalidValue::TooMany { max: 16 });
    assert_eq!(many(0, 17), too_many);
    // What both declare counts once.
    assert!(many(0, 10).unwrap().over(&many(5, 16).unwrap()).is_ok());
    assert_eq!(many(0, 10).unwrap().over(&many(5, 17).unwrap()), too_many);
}

#[test]
fn what_the_child_says_that_it_accepts_counts_before_what_the_parent_says() {
    for (child, parent, accepts) in [
        (None, None, true),
        (None, Some(true), true),
        (None, Some(false), false),
        (Some(true), None, true),
        (Some(true), Some(true), true),
        (Some(true), Some(false), true),
        (Some(false), None, false),
        (Some(false), Some(true), false),
        (Some(false), Some(false), false),
    ] {
        for rule in AcceptanceRule::ALL {
            let saying = |said: Option<bool>| AcceptanceRules::saying(said.map(|one| (*rule, one)));
            let both = saying(child).over(&saying(parent));
            assert_eq!(
                both.refused().next().is_none(),
                accepts,
                "{rule:?} {child:?} {parent:?}"
            );
            let said = child.or(parent).map(|one| (*rule, one));
            assert!(both.of_pages().eq(said));
        }
        for rule in AcceptanceRule::FEEDS {
            let saying = |said: Option<bool>| {
                AcceptanceRules::default().with_feeds(said.map(|one| (*rule, one)))
            };
            let both = saying(child).over(&saying(parent));
            let refuses = both.refused_in_feeds().next().is_some();
            assert_eq!(refuses, !accepts, "{rule:?} {child:?} {parent:?}");
        }
    }
    // What the child says about pages is for feeds too, unless one of them says something about these.
    let status = AcceptanceRule::Status;
    let child = AcceptanceRules::saying([(status, false)]);
    let parent = AcceptanceRules::default().with_feeds([(status, true)]);
    assert!(
        child
            .over(&AcceptanceRules::default())
            .refused_in_feeds()
            .eq([status])
    );
    assert_eq!(child.over(&parent).refused_in_feeds().count(), 0);
}
