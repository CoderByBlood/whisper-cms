//! Process tests of the keys of services (specs/028-outbound-network US3, SC-006).

use testkit::collector::TestCollector;
use testkit::packages::Package;
use testkit::packages::services::Calling;
use testkit::service::{Answering, TestService};

use crate::callers::store;
use crate::proposals::site;
use crate::services::{SENT, declared, head, plugin, received, service};
use crate::serving::{Serving, whisper};
use crate::site_repository::Site;

const NAME: &str = "plugin.acme.shop.mail";
const KEY: &str = "open-sesame-73912";

/// A shop that calls a service with a key, and then one without, when a page was sent.
struct Called {
    keyed: TestService,
    free: TestService,
    site: Site,
}

/// The site with it; `key` is how the manifest declares the key, and `answer` what the service says.
fn called(key: &str, answer: Answering) -> Called {
    let (keyed, first) = service(vec![answer]);
    let (free, second) = service(vec![Answering::Echo]);
    let heads = [&first, &second].map(|host| head(host, "GET", "/", ""));
    let calls = heads.each_ref().map(|head| (head.as_str(), &b""[..]));
    let calling = Calling {
        at_events: &[(SENT, &calls)],
        ..Calling::default()
    };
    let tables = declared(&first, &format!("key = {key}")) + &declared(&second, "");
    let shop: Package = plugin("acme/shop", &tables, &calling);
    let site = site(&[("acme/shop", &shop)]);
    Called { keyed, free, site }
}

/// Scenario 1 and SC-006: everything that comes out of the server is searched for the key.
#[test]
fn a_key_goes_to_its_service_and_nowhere_else() {
    let forms = [
        (
            "{ bearer = \"mail\" }",
            "authorization",
            "Bearer open-sesame-73912",
        ),
        (
            "{ header = \"X-Api-Key\", secret = \"mail\" }",
            "x-api-key",
            KEY,
        ),
        (
            "{ user = \"shop\", secret = \"mail\" }",
            "authorization",
            "Basic c2hvcDpvcGVuLXNlc2FtZS03MzkxMg==",
        ),
    ];
    for (key, header, value) in forms {
        let Called { keyed, free, site } = called(key, Answering::Echo);
        store(&site, NAME, "production", KEY);
        let collector = TestCollector::start().unwrap();
        let endpoint = collector.endpoint();
        let server = Serving::exporting(&site, &endpoint, &[]);
        assert_eq!(server.get("/about/").status, 200);
        let call = received(&keyed, 1);
        assert_eq!(
            call.first().map(|call| call.header(header)),
            Some(vec![value])
        );
        let other = received(&free, 1);
        let other = other.first().unwrap();
        assert_eq!(other.header(header), [""; 0]);
        let log = server.log_with(&["\\\"content\\\":6"]);
        let report = server.report.to_string();
        for _ in 0..100 {
            let spans = collector.received().spans;
            if spans.iter().any(|span| span.name == "whisper.service.call") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let traced = format!("{:?}", collector.received());
        assert!(traced.contains("whisper.service.call"), "{traced}");
        let validated = whisper(&site, &["validate", "--format", "json"], &[]);
        let validated = { validated }.output().unwrap();
        let validated = String::from_utf8_lossy(&validated.stdout).into_owned();
        let encoded = "c2hvcDpvcGVuLXNlc2FtZS03MzkxMg";
        for text in [&log, &report, &traced, &validated, &format!("{other:?}")] {
            assert!(!text.contains(KEY) && !text.contains(encoded), "{text}");
        }
    }
}

/// Scenario 2: without the key nothing leaves the server, and it says how to put that right.
#[test]
fn without_its_key_a_service_is_not_called() {
    let Called { keyed, free, site } = called("{ bearer = \"mail\" }", Answering::Echo);
    for (calls, secret, why) in [
        (1, None, "no secret `plugin.acme.shop.mail` is stored"),
        (2, Some("short"), ""),
    ] {
        if let Some(secret) = secret {
            store(&site, NAME, "production", secret);
        }
        let server = Serving::start(&site, &[]);
        assert_eq!(server.get("/about/").status, 200);
        let command = format!("whisper secret set {NAME} --environment production");
        let log = server.log_with(&[&command, "no-key"]);
        for part in [&command, why, "\\\"failure\\\":\\\"no-key\\\""] {
            assert!(log.contains(part), "{part}: {log}");
        }
        let services = &server.report["extensions"]["services"];
        let available = services.as_array().unwrap().iter();
        let available = available.filter(|one| one["available"] == true).count();
        assert_eq!(available, 1, "{services}");
        // The other service is called after the refusal, which a server that stops at once would not get to.
        assert_eq!(received(&free, calls).len(), calls);
    }
    assert_eq!(keyed.connections(), 0);
}

/// Scenario 3.
#[test]
fn a_service_that_gives_the_key_back_gives_nothing() {
    let content = format!("you sent {KEY}, thanks");
    let answer = Answering::with("200 OK", "", content.as_bytes());
    let Called { keyed, site, .. } = called("{ bearer = \"mail\" }", answer);
    store(&site, NAME, "production", KEY);
    let server = Serving::start(&site, &[]);
    let _ = server.get("/about/");
    let log = server.log_with(&["gave-key"]);
    assert!(log.contains("\\\"failure\\\":\\\"gave-key\\\""), "{log}");
    assert!(!log.contains(KEY) && !log.contains("you sent"), "{log}");
    // It is not asked again.
    assert_eq!(keyed.received().len(), 1);
}
