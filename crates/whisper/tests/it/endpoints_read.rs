//! Process tests of endpoints that visitors and programs read (specs/027-plugin-endpoints US5).

use testkit::packages::Package;
use testkit::packages::modules::{Handling, Said};

use crate::callers::{SHOP, call, endpoint, plugin};
use crate::proposals::site;
use crate::serving::Serving;
use crate::themes::{THEME, configuration};

const CALENDAR: &[u8] = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n";
const PICTURE: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0h9v9\"/></svg>";

/// A plugin with a calendar, a picture, and an address to which a payment provider sends customers
/// back. `away` leads to another website.
fn shop() -> Package {
    let tables = [
        endpoint("away", "GET", "away", ""),
        endpoint("back", "GET", "back", ""),
        endpoint("calendar", "GET", "events.ics", ""),
        endpoint("picture", "GET", "charts/{name}", ""),
    ];
    let kept = r#"{"status":200,"type":"image/svg+xml","headers":[["Cache-Control","public, max-age=60"]]}"#;
    plugin(
        "acme/shop",
        &tables.concat(),
        &[
            Handling::saying(r#"{"redirect":"https://example.org/"}"#, Said::Bytes(b"")),
            Handling::saying(r#"{"redirect":"/about/?paid=17"}"#, Said::Bytes(b"")),
            Handling::saying(
                r#"{"status":200,"type":"text/calendar"}"#,
                Said::Bytes(CALENDAR),
            ),
            Handling::saying(kept, Said::Bytes(PICTURE)),
        ],
    )
}

/// Scenarios 1, 2, and 4.
#[test]
fn a_calendar_and_a_picture_are_read_as_files_are() {
    let server = Serving::start(&site(&[("acme/shop", &shop())]), &[]);
    let calendar = format!("{SHOP}events.ics");
    let reply = server.get(&calendar);
    assert_eq!((reply.status, reply.body.as_slice()), (200, CALENDAR));
    let of = Some("text/calendar; charset=utf-8");
    assert_eq!(reply.header("content-type"), of);
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let head = call(server.address, "HEAD", &calendar, &[], b"");
    let length = CALENDAR.len().to_string();
    assert_eq!((head.status, head.header("content-type")), (200, of));
    assert_eq!(head.header("content-length"), Some(length.as_str()));

    let picture = format!("{SHOP}charts/sales.svg");
    let reply = server.get(&picture);
    assert_eq!((reply.status, reply.body.as_slice()), (200, PICTURE));
    let kept = Some("public, max-age=60");
    assert_eq!(reply.header("cache-control"), kept);
    let tag = reply.header("etag").unwrap_or_default();
    let again = call(
        server.address,
        "GET",
        &picture,
        &[("If-None-Match", tag)],
        b"",
    );
    assert_eq!((again.status, again.body.len()), (304, 0));
    assert_eq!(again.header("cache-control"), kept);
}

/// Scenario 3.
#[test]
fn a_visitor_is_sent_on_to_the_site_and_nowhere_else() {
    let server = Serving::start(&site(&[("acme/shop", &shop())]), &[]);
    let reply = server.get(&format!("{SHOP}back?order=17&token=hush"));
    assert_eq!(reply.status, 303);
    assert_eq!(reply.header("location"), Some("/about/?paid=17"));
    let reply = server.get(&format!("{SHOP}away"));
    assert_eq!((reply.status, reply.header("location")), (500, None));
    let log = server.log_with(&["an invocation of an extension failed"]);
    assert!(
        log.contains("leads away") || log.contains("on the site"),
        "{log}"
    );
    assert!(!log.contains("hush"), "{log}");
}

/// Scenario 5: a rule for the whole site holds here too.
#[test]
fn another_website_reads_an_endpoint_if_the_site_permits_it() {
    let site = site(&[("acme/shop", &shop())]);
    let rule = "\n[[cors]]\npath = \"/\"\norigins = [\"https://a.example\"]\n";
    let toml = configuration(Some(THEME)) + rule;
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    let server = Serving::start(&site, &[]);
    let calendar = format!("{SHOP}events.ics");
    let read = |origin| {
        let headers = [("Origin", origin)];
        let reply = call(server.address, "GET", &calendar, &headers, b"");
        let shared = reply.header("access-control-allow-origin");
        (reply.status, shared.map(ToOwned::to_owned))
    };
    let permitted = Some("https://a.example".to_owned());
    assert_eq!(read("https://a.example"), (200, permitted));
    assert_eq!(read("https://b.example"), (200, None));
}
