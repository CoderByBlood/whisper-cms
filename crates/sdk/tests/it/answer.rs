//! What the handler of an endpoint answers, and what the host would refuse
//! (specs/027-plugin-endpoints contracts/sdk.md).

use whispercms::{Answer, ContentType, EndpointHeader};

#[test]
fn every_type_and_header_has_its_own_name() {
    let types = ContentType::ALL.map(ContentType::as_str);
    assert_eq!(
        types[..4],
        [
            "text/plain",
            "text/csv",
            "text/calendar",
            "application/json"
        ]
    );
    assert_eq!(
        types[4..8],
        [
            "application/problem+json",
            "application/feed+json",
            "application/rss+xml",
            "application/atom+xml",
        ]
    );
    assert_eq!(
        types[8..],
        [
            "image/svg+xml",
            "image/png",
            "image/jpeg",
            "image/gif",
            "image/webp",
            "image/avif",
        ]
    );
    let headers = EndpointHeader::ALL.map(EndpointHeader::as_str);
    let names = [
        "cache-control",
        "content-language",
        "retry-after",
        "vary",
        "x-robots-tag",
    ];
    assert_eq!(headers, names);
}

#[test]
fn each_way_to_make_an_answer_is_one_that_the_host_sends() {
    let pixel = [0x89, b'P', b'N', b'G'];
    for (short, long) in [
        (Answer::json("{}"), Answer::content(ContentType::Json, "{}")),
        (Answer::text("a"), Answer::content(ContentType::Text, "a")),
        (
            Answer::calendar("a"),
            Answer::content(ContentType::Calendar, "a"),
        ),
        (
            Answer::svg("<svg/>"),
            Answer::content(ContentType::Svg, "<svg/>"),
        ),
        (Answer::status(200), Answer::status(410).with_status(200)),
        (
            Answer::text("a").cache_for(60),
            Answer::text("a")
                .with_header(EndpointHeader::CacheControl, "no-store")
                .with_header(EndpointHeader::CacheControl, "public, max-age=60"),
        ),
        (
            Answer::redirect("/thanks/"),
            Answer::redirect("/thanks/").with_status(303),
        ),
        (
            Answer::content(ContentType::Png, pixel),
            Answer::content(ContentType::Png, pixel.to_vec()),
        ),
    ] {
        assert_eq!(short, long);
        assert_eq!(short.check(), Ok(()), "{short:?}");
    }
    for status in [200, 201, 202, 204, 400, 403, 404, 409, 410, 422, 429, 503] {
        assert_eq!(Answer::status(status).check(), Ok(()));
    }
    for status in [301, 302, 303] {
        assert_eq!(Answer::redirect("/").with_status(status).check(), Ok(()));
    }
}

#[test]
fn a_test_is_told_what_the_host_would_refuse() {
    let large = vec![b'a'; (1 << 20) + 1];
    let header = |value| Answer::status(200).with_header(EndpointHeader::Vary, value);
    for (answer, why) in [
        (Answer::status(500), "a status"),
        (Answer::status(301), "a status"),
        (Answer::redirect("/").with_status(200), "a status"),
        (Answer::redirect("thanks"), "address of the site"),
        (Answer::redirect("//example.org/"), "address of the site"),
        (Answer::text("a").with_status(204), "204"),
        (Answer::content(ContentType::Text, large.clone()), "1 MiB"),
        (Answer::content(ContentType::Json, [0xff]), "UTF-8"),
        (header(""), "header"),
        (header(" a"), "header"),
        (header("a\nb"), "header"),
    ] {
        let found = answer.check();
        assert!(
            found.is_err_and(|found| found.contains(why)),
            "{why}: {found:?}"
        );
    }
    let most = Answer::content(ContentType::Png, &large[1..]);
    assert_eq!(most.check(), Ok(()));
}
