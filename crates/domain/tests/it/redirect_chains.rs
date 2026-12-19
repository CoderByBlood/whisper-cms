//! Chains of declared redirects (specs/015-redirects data-model.md `Redirects`, `RedirectError`;
//! research R6).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::address::Address;
use domain::configuration::BaseAddress;
use domain::redirect::{Declared, Destination, MAX_CHAIN, MAX_REDIRECTS, RedirectError, Redirects};
use proptest::prelude::*;

/// A redirect written `/from/ -> /to/`, or `/from/* -> /to/` for everything below.
fn redirect(text: &str) -> Declared {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let (from, to) = text.split_once(" -> ").unwrap();
    let below = from.ends_with('*');
    Declared::new(
        Declared::source(from.trim_end_matches('*'), &base).unwrap(),
        Destination::parse(to, &base).unwrap(),
        true,
        below,
    )
    .unwrap()
}

fn checked(texts: &[&str]) -> Result<Redirects, Vec<RedirectError>> {
    Redirects::new(true, texts.iter().copied().map(redirect).collect())
}

/// How many redirects `request` goes through, up to one more than `most`.
fn steps(redirects: &[Declared], request: &Address, most: usize) -> usize {
    let nearest = |at: &Address| {
        let key = at.key();
        redirects
            .iter()
            .filter(|redirect| redirect.covers(&key))
            .max_by_key(|redirect| redirect.from().segments().len())
    };
    let mut at = Some(request.clone());
    let mut count = 0;
    while let Some(request) = at.take() {
        if let Some(redirect) = nearest(&request).filter(|_| count <= most) {
            count += 1;
            if let Destination::Site { address, .. } = redirect.destination(&request, true) {
                at = Some(address);
            }
        }
    }
    count
}

#[test]
fn a_loop_is_refused_with_its_redirects() {
    let cases: [(&[&str], &[usize]); 5] = [
        (&["/a/ -> /b/", "/b/ -> /a/"], &[0, 1]),
        (
            &["/x/ -> /a/", "/a/ -> /b/", "/b/ -> /c/", "/c/ -> /A"],
            &[1, 2, 3],
        ),
        // Neither destination is the other's source.
        (&["/a/* -> /b/", "/b/x/ -> /a/x/"], &[0, 1]),
        (&["/a/* -> /b/", "/b/* -> /a/"], &[0, 1]),
        // Only below `/a/x/`, as that address itself is redirected elsewhere.
        (&["/a/* -> /b/", "/b/x/* -> /a/x/", "/a/x/ -> /c/"], &[0, 1]),
    ];
    for (redirects, expected) in cases {
        let errors = checked(redirects).unwrap_err();
        assert_eq!(errors.len(), 1, "{redirects:?}: {errors:?}");
        assert!(
            matches!(errors.as_slice(), [RedirectError::Loop(around)] if {
                let mut around = around.clone();
                around.sort_unstable();
                around == expected
            }),
            "{redirects:?}: {errors:?}"
        );
    }
    let two = checked(&["/a/ -> /b/", "/b/ -> /a/", "/c/ -> /d/", "/d/ -> /c/"]);
    assert_eq!(
        two,
        Err(vec![
            RedirectError::Loop(vec![0, 1]),
            RedirectError::Loop(vec![2, 3])
        ])
    );
}

#[test]
fn a_chain_that_grows_for_ever_is_refused() {
    assert_eq!(
        checked(&["/a/* -> /b/", "/b/* -> /a/c/"]),
        Err(vec![RedirectError::TooLong(0), RedirectError::TooLong(1)])
    );
}

#[test]
fn ten_redirects_may_follow_one_another() {
    let chain = |count: usize| -> Vec<Declared> {
        (0..count)
            .map(|at| redirect(&format!("/r{at}/ -> /r{}/", at + 1)))
            .collect()
    };
    assert!(Redirects::new(true, chain(MAX_CHAIN)).is_ok());
    assert_eq!(
        Redirects::new(true, chain(MAX_CHAIN + 1)),
        Err(vec![RedirectError::TooLong(0)])
    );
    // Its end is known before its start is reached.
    let backwards: Vec<Declared> = chain(MAX_CHAIN + 1).into_iter().rev().collect();
    assert_eq!(
        Redirects::new(true, backwards),
        Err(vec![RedirectError::TooLong(MAX_CHAIN)])
    );
}

#[test]
fn redirects_that_only_look_like_a_loop_are_accepted() {
    for redirects in [
        &["/a/* -> /b/", "/b/x/ -> /a/y/", "/b/y/ -> /c/"][..],
        &["/a/ -> /b/", "/b/c/ -> /a/"],
        &["/a/b/ -> /c/", "/c/* -> /a/"],
        &["/a/* -> https://other.example/", "/b/ -> /a/b/"],
        &["/a/* -> /b/", "/a/x/ -> /c/", "/b/x/ -> /a/x/"],
        &["/blog/* -> /", "/b/ -> /blog/"],
        &["/a/x/* -> /a/"],
        &[],
    ] {
        assert!(checked(redirects).is_ok(), "{redirects:?}");
    }
}

#[test]
fn two_redirects_from_one_address_are_refused() {
    assert_eq!(
        checked(&["/a/ -> /b/", "/c/ -> /d/", "/A/* -> /e/", "/C -> /f/"]),
        Err(vec![
            RedirectError::Duplicate {
                first: 0,
                second: 2
            },
            RedirectError::Duplicate {
                first: 1,
                second: 3
            }
        ])
    );
}

#[test]
fn a_site_declares_at_most_ten_thousand() {
    let many = |count: usize| -> Vec<Declared> {
        (0..count)
            .map(|at| redirect(&format!("/r{at}/ -> /to/{at}/")))
            .collect()
    };
    assert!(Redirects::new(true, many(MAX_REDIRECTS)).is_ok());
    assert_eq!(
        Redirects::new(true, many(MAX_REDIRECTS + 1)),
        Err(vec![RedirectError::TooMany])
    );
}

#[test]
fn errors_say_what_is_wrong() {
    for (error, part) in [
        (RedirectError::TooMany, "10000"),
        (
            RedirectError::Duplicate {
                first: 0,
                second: 1,
            },
            "same address",
        ),
        (RedirectError::Loop(vec![0]), "itself"),
        (RedirectError::TooLong(0), "more than 10"),
    ] {
        assert!(error.to_string().contains(part), "{error}");
    }
}

/// An address of one to `most` segments, each `a`, `b`, or `c`.
fn path(most: usize) -> impl Strategy<Value = Vec<&'static str>> {
    prop::collection::vec(prop::sample::select(vec!["a", "b", "c"]), 1..=most)
}

/// A set of redirects, some of which cover everything below when `below`.
fn set(below: bool) -> impl Strategy<Value = Vec<Declared>> {
    let one = (path(3), path(3), any::<bool>()).prop_filter_map("leads to itself", move |parts| {
        let (from, to, all) = parts;
        Declared::new(
            Address::new(from).ok()?,
            Destination::site(Address::new(to).ok()?),
            true,
            below && all,
        )
        .ok()
    });
    prop::collection::vec(one, 0..6).prop_map(|redirects| {
        redirects
            .into_iter()
            .map(|redirect| (redirect.from().key(), redirect))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into_values()
            .collect()
    })
}

proptest! {
    /// With accepted redirects every request ends, however it repeats itself.
    #[test]
    fn accepted_redirects_end(declared in set(true), requests in prop::collection::vec(path(12), 1..40)) {
        if Redirects::new(true, declared.clone()).is_ok() {
            for request in requests {
                let request = Address::new(request).unwrap();
                prop_assert!(steps(&declared, &request, 1000) <= 1000, "{request}");
            }
        }
    }

    /// Redirects are refused exactly when one's own address, or one below it, takes too long.
    #[test]
    fn refused_redirects_take_too_long(declared in set(true)) {
        let long = declared.iter().any(|redirect| {
            let from = redirect.from().segments();
            let below = from.iter().cloned().chain(["other".to_owned()]);
            [Some(redirect.from().clone()), redirect.below().then(|| Address::new(below).unwrap())]
                .iter()
                .flatten()
                .any(|request| steps(&declared, request, MAX_CHAIN) > MAX_CHAIN)
        });
        prop_assert_eq!(Redirects::new(true, declared.clone()).is_err(), long);
    }
}
