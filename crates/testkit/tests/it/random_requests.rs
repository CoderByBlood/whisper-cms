//! Nothing of a visitor's cookies, credentials, or address reaches an extension
//! (specs/022-event-bus-phases SC-005).

use domain::extension::{Event, REQUEST_HEADERS};
use testkit::random_requests::{FORBIDDEN_HEADERS, request};

/// The event of the request of `seed`, and what must not be in it.
fn received(seed: u64) -> (String, Vec<String>, Vec<String>) {
    let request = request(seed);
    let event = Event::request(
        request.method,
        &request.path,
        request.query.as_deref(),
        None,
        &request.headers(),
    );
    (
        event.data().to_owned(),
        request.secrets.clone(),
        request.forbidden(),
    )
}

#[test]
fn of_ten_thousand_random_requests_none_passes_a_cookie_a_credential_or_an_address() {
    none_passes_a_cookie_a_credential_or_an_address(10_000);
}

#[test]
fn a_request_is_the_same_for_the_same_seed_and_holds_what_it_says() {
    assert_eq!(request(7), request(7));
    assert_ne!(request(7), request(8));
    let requests: Vec<_> = (0..1_000).map(request).collect();
    let mixed = |one: &str| one.chars().any(|c| c.is_ascii_uppercase());
    assert!(requests.iter().any(|one| one.query.is_none()));
    assert!(requests.iter().any(|one| one.method == "HEAD"));
    for one in &requests {
        assert!(!one.secrets.is_empty() && one.secrets.len() <= 4);
        assert_eq!(one.forbidden().len(), one.secrets.len());
        let allowed = one
            .headers
            .iter()
            .filter(|(name, _)| REQUEST_HEADERS.contains(&name.to_ascii_lowercase().as_str()));
        for (_, value) in allowed {
            assert!(value.iter().all(u8::is_ascii_lowercase));
        }
    }
    let names = requests.iter().flat_map(|one| &one.headers);
    assert!(names.clone().any(|(name, _)| mixed(name)));
    let passed = requests.iter().map(|one| {
        Event::request(
            one.method,
            &one.path,
            one.query.as_deref(),
            None,
            &one.headers(),
        )
    });
    assert!(
        passed
            .into_iter()
            .any(|event| event.data().contains("\"user-agent\":"))
    );
}

/// Of `requests` random requests, none passes a cookie, a credential, or an address.
pub fn none_passes_a_cookie_a_credential_or_an_address(requests: u64) {
    let mut forbidden = std::collections::BTreeSet::new();
    for seed in 0..requests {
        let (data, secrets, names) = received(seed);
        for secret in &secrets {
            assert!(!data.contains(secret.as_str()), "{seed}: {data}");
        }
        for name in names {
            assert!(!data.contains(&format!("\"{name}\"")), "{seed}: {data}");
            forbidden.insert(name);
        }
    }
    // Every forbidden header was tried, and so were unknown ones.
    for name in FORBIDDEN_HEADERS {
        assert!(forbidden.contains(name), "{name}");
    }
    assert!(forbidden.len() > FORBIDDEN_HEADERS.len());
}
