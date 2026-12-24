//! Calls through the proxy of the server (research R5a; FR-034).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::{SocketAddr, TcpListener};
use std::time::{Duration, Instant};

use adapter_outbound::OutboundServices;
use application::configuration::OutboundProxy;
use domain::service::{CallFailure, WrittenKey};
use rustls::pki_types::CertificateDer;
use testkit::certificates::TestAuthority;
use testkit::proxy::{Proxying, TestProxy};
use testkit::service::{Answering, TestService};

use crate::support::{Attempted, Names, attempt, client_through, grant, proxy, result};

const NAME: &str = "api.mail.example";
const UNPROVABLE: &str = "proxy..example";
const GET: &str = r#""method":"GET","path":"/","seconds":2"#;

/// The same with more time: Windows takes two seconds to say that nobody listens at an address.
const PATIENT: &str = r#""method":"GET","path":"/","seconds":7"#;

/// A service that proves [`NAME`], and a proxy that leads there.
struct Scene {
    authority: TestAuthority,
    service: TestService,
    proxy: TestProxy,
}

impl Scene {
    fn new() -> Self {
        let authority = TestAuthority::new().unwrap();
        let pair = authority.valid(&[NAME]).unwrap();
        let service = TestService::start([Answering::Echo], Some(&pair)).unwrap();
        let proxy = TestProxy::start(None).unwrap();
        proxy.lead(&format!("{NAME}:443"), service.address());
        Self {
            authority,
            service,
            proxy,
        }
    }

    /// The proxy without a user, as the settings of the server name it.
    fn named(&self) -> OutboundProxy {
        proxy(&format!("http://{}", self.proxy.address()), "")
    }

    /// What comes of a call to `host` through `through`. The machine itself finds no name but those of
    /// `known`.
    fn call(&self, through: &OutboundProxy, host: &str, known: &[&'static str]) -> Attempted {
        let client = client_through(Some(through), &self.authority, Names::here(known));
        let ready = attempt(&grant(host, false, true), None, PATIENT, b"");
        result(&client, ready)
    }
}

#[test]
fn a_service_is_reached_through_the_proxy_which_sees_nothing() {
    let scene = Scene::new();
    let names = Names::default();
    let client = client_through(Some(&scene.named()), &scene.authority, names.clone());
    let key = WrittenKey {
        bearer: Some("mail"),
        ..WrittenKey::default()
    };
    let key = Some((key, "made-up-secret"));
    let more = r#""method":"POST","path":"/v1/send?to=anna","seconds":7"#;
    let ready = attempt(&grant(NAME, false, true), key, more, b"hello anna");
    let answer = result(&client, ready).unwrap();
    assert_eq!(answer.content(), b"POST /v1/send?to=anna\nhello anna");
    // The proxy looks the name up, not this machine.
    assert_eq!(names.asked.lock().unwrap().len(), 0);
    assert_eq!(scene.proxy.asked(), [format!("{NAME}:443")]);
    let received = scene.service.received();
    assert_eq!(received[0].header("host"), [NAME]);
    assert_eq!(
        received[0].header("authorization"),
        ["Bearer made-up-secret"]
    );
    assert_eq!(received[0].header("proxy-authorization").len(), 0);
    let seen = scene.proxy.seen();
    assert!(seen.len() > 100);
    for hidden in ["made-up-secret", "/v1/send", "hello anna"] {
        let found = seen
            .windows(hidden.len())
            .any(|one| one == hidden.as_bytes());
        assert!(!found, "{hidden}");
    }
}

#[test]
fn a_proxy_that_asks_for_a_password_gets_it() {
    let scene = Scene::new();
    scene.proxy.ask_for("whisper", "p@ss:wörd");
    let with = |user: &str| proxy(&format!("http://{user}{}", scene.proxy.address()), "");
    let status = |user: &str| {
        let answer = scene.call(&with(user), NAME, &[]);
        answer.map(|answer| answer.status())
    };
    assert_eq!(status("whisper:p%40ss%3Aw%C3%B6rd@"), Ok(200));
    assert_eq!(status(""), Err(CallFailure::NoProxy));
    assert_eq!(status("whisper:another@"), Err(CallFailure::NoProxy));
    assert_eq!(scene.service.received().len(), 1);
}

/// The proxy proves its own name, also when it is an address.
#[test]
fn a_proxy_can_be_reached_encrypted() {
    let mut scene = Scene::new();
    let pair = scene.authority.valid(&["proxy.example", "127.0.0.1"]);
    scene.proxy = TestProxy::start(pair.as_ref()).unwrap();
    scene
        .proxy
        .lead(&format!("{NAME}:443"), scene.service.address());
    let port = scene.proxy.address().port();
    let known = ["proxy.example", "another.example"];
    let status = |host: &str| {
        let through = proxy(&format!("https://{host}:{port}"), "");
        let answer = scene.call(&through, NAME, &known);
        answer.map(|answer| answer.status())
    };
    assert_eq!(status("proxy.example"), Ok(200));
    assert_eq!(status("127.0.0.1"), Ok(200));
    assert_eq!(status("another.example"), Err(CallFailure::NoProxy));
}

#[test]
fn some_hosts_are_reached_around_the_proxy() {
    let scene = Scene::new();
    let address = format!("http://{}", scene.proxy.address());
    // A name that leads to this machine is refused only when this machine looks it up.
    let refused = Err(CallFailure::NotPermitted);
    for direct in [
        "mail.example",
        ".mail.example",
        NAME,
        "a.example, mail.example",
        "*",
    ] {
        let answer = scene.call(&proxy(&address, direct), NAME, &[NAME]);
        assert_eq!(answer, refused, "{direct}");
    }
    assert_eq!(scene.proxy.asked().len(), 0);
    for direct in ["", "ail.example", "other.example", "10.0.0.0/8"] {
        let answer = scene.call(&proxy(&address, direct), NAME, &[NAME]);
        assert_eq!(answer.unwrap().status(), 200, "{direct}");
    }
    assert_eq!(scene.proxy.asked().len(), 4);

    // What the site calls internal never goes through it.
    let internal = TestService::start([Answering::Echo], None).unwrap();
    let host = format!("printer.example:{}", internal.address().port());
    let names = Names::here(&["printer.example"]);
    let client = client_through(Some(&scene.named()), &scene.authority, names);
    let ready = attempt(&grant(&host, true, false), None, GET, b"");
    assert_eq!(result(&client, ready).unwrap().status(), 200);
    assert_eq!(scene.proxy.asked().len(), 4);
}

/// Nothing goes around a proxy that does not do its work.
#[test]
fn a_proxy_that_opens_no_tunnel_ends_the_call() {
    let scene = Scene::new();
    let no_proxy = Err(CallFailure::NoProxy);
    scene.proxy.change(Proxying::Refuse("403 Forbidden"));
    assert_eq!(scene.call(&scene.named(), NAME, &[NAME]), no_proxy);
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = nobody.local_addr().unwrap();
    drop(nobody);
    for address in [
        format!("http://{address}"),
        "http://unknown.example:3128".to_owned(),
        "socks5://127.0.0.1:1080".to_owned(),
        // A service is no proxy.
        format!("http://{}", scene.service.address()),
    ] {
        let answer = scene.call(&proxy(&address, ""), NAME, &[NAME]);
        assert_eq!(answer, no_proxy, "{address}");
    }
    // One that cannot reach the service itself ends the connection.
    scene.proxy.change(Proxying::Tunnel);
    scene.proxy.lead(&format!("{NAME}:443"), address);
    assert_eq!(scene.call(&scene.named(), NAME, &[NAME]), no_proxy);
    assert_eq!(scene.service.received().len(), 0);
}

#[test]
fn a_silent_proxy_is_waited_for_as_long_as_the_call_has() {
    let scene = Scene::new();
    scene.proxy.change(Proxying::Silent);
    let client = client_through(Some(&scene.named()), &scene.authority, Names::default());
    let began = Instant::now();
    let ready = attempt(&grant(NAME, false, true), None, GET, b"");
    let timed_out = Err(CallFailure::TimedOut { sent: false });
    assert_eq!(result(&client, ready), timed_out);
    assert!(began.elapsed() < Duration::from_secs(5));
    // And not longer than a proxy may take.
    let more = r#""method":"GET","path":"/","seconds":30"#;
    let ready = attempt(&grant(NAME, false, true), None, more, b"");
    assert_eq!(result(&client, ready), Err(CallFailure::NoProxy));
    assert!(began.elapsed() < Duration::from_secs(20));
}

/// The service proves its name, whatever the proxy leads to.
#[test]
fn a_proxy_that_leads_elsewhere_gets_nothing() {
    let scene = Scene::new();
    let pair = scene.authority.valid(&["other.example"]).unwrap();
    let other = TestService::start([Answering::Echo], Some(&pair)).unwrap();
    let to = |address: SocketAddr| scene.proxy.lead(&format!("{NAME}:443"), address);
    to(other.address());
    let answer = scene.call(&scene.named(), NAME, &[]);
    assert_eq!(answer, Err(CallFailure::BadCertificate));
    assert_eq!(other.received().len(), 0);
    // Another port is named as it is.
    let host = format!("{NAME}:8443");
    scene.proxy.lead(&host, other.address());
    let answer = scene.call(&scene.named(), &host, &[]);
    assert_eq!(answer, Err(CallFailure::BadCertificate));
    assert_eq!(scene.proxy.asked(), [format!("{NAME}:443"), host]);
}

/// Without certificates to trust, no proxy is asked for anything.
#[test]
fn a_client_without_certificates_asks_no_proxy() {
    let scene = Scene::new();
    let garbage = CertificateDer::from(b"no certificate".to_vec());
    let through = scene.named();
    let client = OutboundServices::with_lookup(Some(&through), vec![garbage], Names::default());
    let ready = attempt(&grant(NAME, false, true), None, GET, b"");
    assert_eq!(result(&client, ready), Err(CallFailure::BadCertificate));
    assert_eq!(scene.proxy.asked().len(), 0);
}

#[test]
fn the_debug_text_of_a_client_has_no_password() {
    let scene = Scene::new();
    let through = proxy("http://whisper:open-sesame@proxy.example:3128", "");
    let client = client_through(Some(&through), &scene.authority, Names::default());
    let text = format!("{client:?}");
    assert!(text.contains("Encryption"), "{text}");
    assert!(!text.contains("open-sesame"), "{text}");
}

/// A proxy whose name cannot be in any certificate proves nothing.
#[test]
fn a_proxy_without_a_provable_name_is_not_asked() {
    let scene = Scene::new();
    let port = scene.proxy.address().port();
    let through = proxy(&format!("https://{UNPROVABLE}:{port}"), "");
    let answer = scene.call(&through, NAME, &[UNPROVABLE]);
    assert_eq!(answer, Err(CallFailure::NoProxy));
    // It is connected to, and hears nothing.
    assert!(scene.proxy.asked().iter().all(String::is_empty));
}
