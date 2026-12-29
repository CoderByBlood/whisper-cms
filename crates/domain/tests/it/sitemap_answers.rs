//! Contract tests of what extensions are asked about a sitemap, and of what they answer
//! (specs/038-sitemaps-discovery contracts/host-interface.md, research R4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::content::{ContentKind, TaxonomySlug};
use domain::discovery::{Addition, Answered, AnsweredProblem, Entry, EntryKind, MAX_ENTRY_ADDRESS};

use domain::extension::{Capability, Event, EventLimits, EventName, HostInterface};
use jiff::Timestamp;
use proptest::prelude::*;
use serde_json::{Value, json};

const ORIGIN: &str = "https://example.com";

fn entry(kind: EntryKind, path: &str, changed: Option<&str>) -> Entry {
    let changed = changed.map(|changed| changed.parse().unwrap());
    Entry::new(kind, format!("{ORIGIN}{path}"), changed).unwrap()
}

fn read(event: &Event) -> Value {
    serde_json::from_str(event.data()).unwrap()
}

/// `count` entries, each with an address of `length` characters.
fn many(count: usize, length: usize) -> Vec<Entry> {
    let path = "/".to_owned() + &"a".repeat(length - ORIGIN.len() - 1);
    vec![entry(EntryKind::Added, &path, None); count]
}

fn field(answer: &Result<Answered, AnsweredProblem>) -> &'static str {
    match answer {
        Err(AnsweredProblem::Field { field, .. }) => field,
        _ => "none",
    }
}

#[test]
fn an_answer_to_the_other_question_decides_nothing() {
    let left = Answered::LeaveOut(vec![2]);
    assert_eq!(left.clone().left_out(), [2]);
    assert_eq!(left.added(), (vec![], false));
    let addition = Addition {
        address: "/shop/".to_owned(),
        changed: None,
    };
    let adds = Answered::Add {
        addresses: vec![addition.clone()],
        more: true,
    };
    assert_eq!(adds.clone().left_out(), [0; 0]);
    assert_eq!(adds.added(), (vec![addition], true));
}

#[test]
fn an_entry_says_what_it_leads_to() {
    let tags = TaxonomySlug::new("tags").unwrap();
    let changed = Some("2026-12-26T10:00:00Z");
    let entries = [
        entry(EntryKind::Front, "/", None),
        entry(
            EntryKind::Item(ContentKind::Post),
            "/2026/12/26/boats/",
            changed,
        ),
        entry(EntryKind::Listing(ContentKind::Post), "/blog/", None).with_items(2),
        entry(EntryKind::Term(tags), "/tag/sails/", None).with_items(1),
        entry(EntryKind::Author, "/author/ana/", None).with_items(3),
        entry(EntryKind::Added, "/say-%22x%22/\"\\", None),
    ];
    let (event, count) = Event::entries(&entries, ORIGIN);
    assert_eq!((event.name(), count), (EventName::SitemapEntries, 6));
    assert_eq!(event.cut(), [] as [String; 0]);
    assert_eq!(
        read(&event),
        json!({"entries": [
            {"kind": "front", "address": "/"},
            {"kind": "item", "type": "post", "address": "/2026/12/26/boats/",
             "changed": "2026-12-26T10:00:00Z"},
            {"kind": "listing", "type": "post", "address": "/blog/", "items": 2},
            {"kind": "term", "type": "tags", "address": "/tag/sails/", "items": 1},
            {"kind": "author", "address": "/author/ana/", "items": 3},
            {"kind": "added", "address": "/say-%22x%22/\"\\"},
        ]})
    );
    let additions = Event::additions(3);
    assert_eq!(additions.name(), EventName::SitemapAdditions);
    assert_eq!(additions.data(), r#"{"number":3}"#);
}

#[test]
fn a_question_has_at_most_20_entries_and_16_kib() {
    let (none, count) = Event::entries(&[], ORIGIN);
    assert_eq!((none.data(), count), (r#"{"entries":[]}"#, 0));
    let short = many(21, 100);
    assert_eq!(Event::entries(&short, ORIGIN).1, 20);
    assert_eq!(Event::entries(short.iter().take(3), ORIGIN).1, 3);
    let long = many(20, MAX_ENTRY_ADDRESS);
    let (event, count) = Event::entries(&long, ORIGIN);
    assert_eq!(count, 7);
    assert!(event.data().len() <= EventLimits::EVENT);
    // As full as it can be: one more byte, and the last entry waits for the next question.
    let fits = |length| Event::entries(&many(20, length), ORIGIN);
    let last = (100..MAX_ENTRY_ADDRESS)
        .rev()
        .find(|length| fits(*length).1 == 20);
    let (full, _) = fits(last.unwrap());
    let left = EventLimits::EVENT - full.data().len();
    assert!(left < 20);
    let with_last = |more: usize| {
        let mut entries = many(19, last.unwrap());
        entries.extend(many(1, last.unwrap() + more));
        Event::entries(&entries, ORIGIN)
    };
    let (full, count) = with_last(left);
    assert_eq!((full.data().len(), count), (EventLimits::EVENT, 20));
    assert_eq!(with_last(left + 1).1, 19);
}

#[test]
fn an_answer_names_entries_that_were_asked_about() {
    let about = |answer: &str| Answered::about_entries(answer.as_bytes(), 20);
    let out = |numbers: &[u8]| Ok(Answered::LeaveOut(numbers.to_vec()));
    assert_eq!(about(r#"{"leave_out":[]}"#), out(&[]));
    assert_eq!(about(r#"{"leave_out":[19,0]}"#), out(&[0, 19]));
    for wrong in [
        "{}",
        r#"{"leave_out":null}"#,
        r#"{"leave_out":1}"#,
        r#"{"leave_out":[20]}"#,
        r#"{"leave_out":[256]}"#,
        r#"{"leave_out":[-1]}"#,
        r#"{"leave_out":[1.5]}"#,
        r#"{"leave_out":["1"]}"#,
        r#"{"leave_out":[1,1]}"#,
    ] {
        assert_eq!(field(&about(wrong)), "leave_out", "{wrong}");
    }
    for not in ["", "[]", "1", "{", r#""leave_out""#] {
        assert_eq!(about(not), Err(AnsweredProblem::NotJson), "{not}");
    }
    let unknown = about(r#"{"leave_out":[],"why":"x"}"#);
    assert_eq!(unknown, Err(AnsweredProblem::UnknownField));
    let nothing = Answered::about_entries(br#"{"leave_out":[0]}"#, 0);
    assert_eq!(field(&nothing), "leave_out");
}

#[test]
fn an_answer_has_addresses_to_add() {
    let read = |answer: &str| Answered::additions(answer.as_bytes());
    let add = |address: &str, changed: Option<&str>| Addition {
        address: address.to_owned(),
        changed: changed.map(|changed| changed.parse::<Timestamp>().unwrap()),
    };
    let answer = r#"{"add":[{"address":"/shop/","changed":"2026-12-01T00:00:00Z"},
        {"address":"anything"},{"address":"/a/","changed":null}],"more":true}"#;
    let addresses = vec![
        add("/shop/", Some("2026-12-01T00:00:00Z")),
        add("anything", None),
        add("/a/", None),
    ];
    let more = true;
    assert_eq!(read(answer), Ok(Answered::Add { addresses, more }));
    let nothing = Answered::Add {
        addresses: Vec::new(),
        more: false,
    };
    assert_eq!(read(r#"{"add":[]}"#), Ok(nothing));
    for wrong in [
        "{}",
        r#"{"add":{}}"#,
        r#"{"add":["/shop/"]}"#,
        r#"{"add":[{}]}"#,
        r#"{"add":[{"address":1}]}"#,
        r#"{"add":[{"address":"/a/","changed":1}]}"#,
        r#"{"add":[{"address":"/a/","changed":"yesterday"}]}"#,
        r#"{"add":[{"address":"/a/","priority":1}]}"#,
    ] {
        assert_eq!(field(&read(wrong)), "add", "{wrong}");
    }
    assert_eq!(field(&read(r#"{"add":[],"more":1}"#)), "more");
    assert_eq!(read(r#"{"new":[]}"#), Err(AnsweredProblem::UnknownField));
}

#[test]
fn an_answer_adds_at_most_1_000_addresses() {
    let answer = |count: usize| {
        let address = "/".to_owned() + &"a".repeat(MAX_ENTRY_ADDRESS - 1);
        let changed = "2026-12-01T00:00:00Z";
        let one = json!({"address": address, "changed": changed});
        json!({"add": vec![one; count], "more": true}).to_string()
    };
    let full = answer(Answered::ADDRESSES);
    assert!(Answered::additions(full.as_bytes()).is_ok());
    let over = answer(Answered::ADDRESSES + 1);
    assert_eq!(field(&Answered::additions(over.as_bytes())), "add");
}

#[test]
fn an_answer_has_at_most_3_mib() {
    let padded = |length: usize| {
        let answer = r#"{"leave_out":[]}"#;
        answer.to_owned() + &" ".repeat(length - answer.len())
    };
    let about = |length| Answered::about_entries(padded(length).as_bytes(), 1);
    assert!(about(Answered::BYTES).is_ok());
    let over = about(Answered::BYTES + 1);
    assert_eq!(over, Err(AnsweredProblem::TooLarge));
    let problems = [
        AnsweredProblem::TooLarge,
        AnsweredProblem::NotJson,
        AnsweredProblem::UnknownField,
    ];
    for problem in problems {
        assert!(problem.to_string().contains("about the sitemap"));
    }
}

#[test]
fn both_kinds_of_extensions_may_answer_with_the_capability() {
    let call = HostInterface::FUNCTIONS
        .iter()
        .find(|one| one.module == "whispercms:sitemap")
        .unwrap();
    assert_eq!(call.capability, Some(Capability::GuideCrawlers));
    assert_eq!((call.only, call.name), (None, "answer"));
    let of_themes = EventName::OF_THEMES.map(EventName::needs);
    assert_eq!(of_themes, [Some(Capability::GuideCrawlers); 2]);
}

proptest! {
    /// Nothing that an extension writes stops the server, and what is taken is within the limits.
    #[test]
    fn any_bytes_are_read(
        bytes in prop::collection::vec(any::<u8>(), 0..200),
        text in r#"\{"(leave_out|add|more)":[\[\]\{\}0-9a-z",: /-]{0,40}\}"#,
        asked in 0_usize..=20,
    ) {
        for answer in [bytes.as_slice(), text.as_bytes()] {
            if let Ok(Answered::LeaveOut(numbers)) = Answered::about_entries(answer, asked) {
                prop_assert!(numbers.iter().all(|number| usize::from(*number) < asked));
                prop_assert!(numbers.is_sorted_by(|one, next| one < next));
            }
            let _ = Answered::additions(answer);
        }
    }

    /// Entries are asked about in their order, each once, whatever their addresses are.
    #[test]
    fn questions_have_every_entry_once(lengths in prop::collection::vec(30_usize..=2_047, 0..60)) {
        let entries: Vec<_> = lengths.iter().flat_map(|length| many(1, *length)).collect();
        let mut left = entries.as_slice();
        let mut seen = Vec::new();
        while !left.is_empty() {
            let (event, count) = Event::entries(left, ORIGIN);
            prop_assert!((1..=20).contains(&count) && event.data().len() <= EventLimits::EVENT);
            for one in read(&event)["entries"].as_array().unwrap() {
                seen.push(format!("{ORIGIN}{}", one["address"].as_str().unwrap()));
            }
            left = &left[count..];
        }
        let all: Vec<_> = entries.iter().map(|one| one.address().to_owned()).collect();
        prop_assert_eq!(seen, all);
    }
}
