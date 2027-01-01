//! Of many random answers of an endpoint, none gets past the lists of what an endpoint may answer
//! (specs/027-plugin-endpoints SC-004).

use domain::address::RequestPath;
use domain::configuration::{BaseAddress, InvalidValue};
use domain::endpoint::{ContentType, ENDPOINT_HEADERS, EndpointAnswer, EndpointHeader};
use testkit::random_answers::endpoint_answer;

const STATUSES: [u16; 15] = [
    200, 201, 202, 204, 301, 302, 303, 400, 403, 404, 409, 410, 422, 429, 503,
];

/// How many of the answers with these numbers have content and how many lead to another address. What
/// is sent of each is on the lists, and as plain as a header has to be.
fn accepted(seeds: std::ops::Range<u64>) -> Result<(u64, u64), InvalidValue> {
    let base = BaseAddress::parse("https://example.com/blog/")?;
    let (mut contents, mut redirects) = (0, 0);
    for seed in seeds {
        let (head, content) = endpoint_answer(seed);
        let Ok(answer) = EndpointAnswer::parse(&head, content, &base) else {
            continue;
        };
        let proven = seed % 2 == 0;
        let sent = answer.sent(proven);
        assert!(STATUSES.contains(&sent.status), "{seed}: {}", sent.status);
        let value = |name: &str| {
            let mut all = sent.headers.iter().filter(|(one, _)| *one == name);
            let found = all.next().map(|(_, value)| value.as_str());
            assert!(all.next().is_none(), "{seed}: {name} twice");
            found
        };
        for (name, fixed) in ENDPOINT_HEADERS {
            assert_eq!(value(name), Some(fixed), "{seed}");
        }
        assert!(value("cache-control").is_some(), "{seed}");
        assert!(!proven || value("cache-control") == Some("no-store"));
        if let Some(of) = value("content-type") {
            contents += 1;
            let known = ContentType::ALL.iter().any(|known| known.sent() == of);
            assert!(known, "{seed}: {of}");
            let text = std::str::from_utf8(&sent.content).is_ok();
            assert!(text || !of.contains("charset"), "{seed}");
        } else {
            assert_eq!(sent.content, b"", "{seed}");
        }
        if let Some(to) = value("location") {
            redirects += 1;
            assert!((301..=303).contains(&sent.status), "{seed}");
            assert!(to == "/blog" || to.starts_with("/blog/"), "{seed}: {to}");
            assert!(RequestPath::parse(to, &base).is_ok(), "{seed}: {to}");
        }
        for (name, value) in &sent.headers {
            let own = ["content-type", "location"].contains(name);
            let fixed = ENDPOINT_HEADERS.iter().any(|(one, _)| one == name);
            assert!(
                own || fixed || EndpointHeader::NAMES.contains(name),
                "{seed}: {name}"
            );
            let plain = |byte: u8| byte.is_ascii_graphic() || byte == b' ';
            assert!(value.bytes().all(plain), "{seed}: {value:?}");
        }
    }
    Ok((contents, redirects))
}

#[test]
fn of_twenty_thousand_random_answers_none_gets_past_the_lists() {
    let (contents, redirects) = accepted(0..20_000).unwrap();
    // The answers are not all refused, or the test would show nothing.
    assert!(
        contents > 500 && redirects > 100,
        "{contents} and {redirects}"
    );
}

mod functional {
    use std::thread;

    #[test]
    fn of_a_million_random_answers_none_gets_past_the_lists() {
        let share: u64 = if cfg!(debug_assertions) {
            5_000
        } else {
            125_000
        };
        thread::scope(|scope| {
            for part in 0..8 {
                scope.spawn(move || super::accepted(part * share..(part + 1) * share).unwrap());
            }
        });
    }
}
