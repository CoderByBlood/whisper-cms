//! Contract tests of obtaining certificates (specs/019-ingress-controller FR-033, FR-034, FR-037, research
//! R18), against a test authority that looks for the proofs where they are shown.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::Arc;
use std::time::{Duration, Instant};

use adapter_acme::{AcmeAuthority, Patience};
use application::certificates::{
    AuthorityError, CertificateAuthority, CertificateError, Order, ProofWay,
};
use domain::certificate::CertificatePair;
use domain::secrets::SecretValue;
use domain::serving_way::{AuthorityAddress, AutomaticCertificate, ContactAddress};
use jiff::{SignedDuration, Timestamp};
use tempfile::TempDir;
use testkit::acme::{AcmeServer, Fault};
use testkit::conformance::certificate_authority::check;
use testkit::fakes::FakeCertificateUse;

const HOSTS: [&str; 2] = ["example.com", "www.example.com"];

/// A challenge that the authority has not looked at yet.
const PENDING: &str =
    r#"{"type":"tls-alpn-01","url":"https://127.0.0.1/","token":"t","status":"pending"}"#;

/// An authority, and a server that it can look at.
struct Scene {
    authority: AcmeServer,
    proofs: Arc<FakeCertificateUse>,
    directory: TempDir,
    patience: Patience,
}

impl Scene {
    fn new() -> Self {
        let authority = AcmeServer::start().unwrap();
        let proofs = Arc::new(FakeCertificateUse::default());
        for host in HOSTS {
            authority.lead_to_fake(host, &proofs);
        }
        let directory = TempDir::new().unwrap();
        std::fs::write(directory.path().join("root.pem"), authority.root()).unwrap();
        Self {
            authority,
            proofs,
            directory,
            patience: Patience::default(),
        }
    }

    fn settings(&self) -> AutomaticCertificate {
        AutomaticCertificate {
            contact: ContactAddress::parse("me@example.com").ok(),
            authority: AuthorityAddress::parse(&self.authority.address()).unwrap(),
            authority_root: Some(self.directory.path().join("root.pem")),
        }
    }

    fn client(&self) -> AcmeAuthority {
        AcmeAuthority::new(&self.settings(), None, self.patience)
    }

    fn obtain(
        &self,
        account: &SecretValue,
        way: ProofWay,
        replaces: Option<&CertificatePair>,
    ) -> Result<CertificatePair, AuthorityError> {
        let names = HOSTS.map(str::to_owned);
        let order = Order {
            account,
            names: &names,
            replaces,
            way,
        };
        let obtained = self.client().obtain(&order, &*self.proofs);
        assert!(self.proofs.proof(|proof| proof.is_none()), "{obtained:?}");
        obtained
    }

    /// What a first attempt gives.
    fn first(&self, way: ProofWay) -> Result<CertificatePair, AuthorityError> {
        self.client()
            .register()
            .and_then(|account| self.obtain(&account, way, None))
    }
}

#[test]
fn an_authority_that_speaks_acme_conforms_to_the_port() {
    let scene = Scene::new();
    let names = HOSTS.map(str::to_owned);
    // Every browser knows keys on the curve P-256.
    let pair = scene.first(ProofWay::Tls).unwrap();
    let key = rcgen::KeyPair::from_pem(std::str::from_utf8(pair.key().expose()).unwrap()).unwrap();
    assert_eq!(key.algorithm(), &rcgen::PKCS_ECDSA_P256_SHA256);

    assert_eq!(check(&scene.client(), &scene.proofs, &names), Ok(()));
    assert_eq!(
        scene.authority.accounts()[0],
        r#"["mailto:me@example.com"]"#
    );
    let proved = scene.authority.ordered();
    let ways = |order: usize| {
        let proved = proved[order].proved.iter();
        proved.map(|(way, _)| way.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(ways(1), ["tls-alpn-01"; 2]);
    assert_eq!(ways(2), ["http-01"; 2]);
}

#[test]
fn a_renewal_names_the_certificate_that_it_replaces() {
    let scene = Scene::new();
    let now = Timestamp::now();
    let hours = |hours| now + SignedDuration::from_hours(hours);
    scene.authority.advise(Some((hours(1), hours(2))));
    let account = scene.client().register().unwrap();
    let first = scene.obtain(&account, ProofWay::Tls, None).unwrap();
    let second = scene.obtain(&account, ProofWay::Tls, Some(&first)).unwrap();
    assert!(!first.is(&second));
    let ordered = scene.authority.ordered();
    assert_eq!(ordered.len(), 2);
    assert_eq!(ordered[0].replaces, None);
    let replaced = ordered[1].replaces.as_ref().unwrap();
    assert_eq!(replaced.split('.').count(), 2, "{replaced}");
    assert_eq!(ordered[0].names, HOSTS);

    // The moment is within what the authority advises, and the same each time.
    let advice = || scene.client().advice(&account, &second).unwrap().unwrap();
    assert!((hours(1)..=hours(2)).contains(&advice()), "{}", advice());
    assert_eq!(advice(), advice());
    // It has none for what it did not give.
    let strange = testkit::fakes::fake_pair(&["a"], (now, hours(1)), "a", "key").unwrap();
    assert_eq!(scene.client().advice(&account, &strange), Ok(None));
    scene.authority.advise(None);
    assert_eq!(scene.client().advice(&account, &second), Ok(None));
}

#[test]
fn an_authority_that_does_not_take_what_is_replaced_is_asked_without_it() {
    for kind in [Some("alreadyReplaced"), Some("malformed"), None] {
        let scene = Scene::new();
        let account = scene.client().register().unwrap();
        let first = scene.obtain(&account, ProofWay::Tls, None).unwrap();
        if let Some(kind) = kind {
            scene
                .authority
                .advise(Some((Timestamp::MIN, Timestamp::now())));
            scene.authority.refuse_replacing(Some(kind));
        }
        assert!(scene.obtain(&account, ProofWay::Tls, Some(&first)).is_ok());
        assert_eq!(scene.authority.ordered()[1].replaces, None);
    }
    // What is wrong otherwise is not asked for twice.
    let scene = Scene::new();
    let account = scene.client().register().unwrap();
    let first = scene.obtain(&account, ProofWay::Tls, None).unwrap();
    scene
        .authority
        .advise(Some((Timestamp::MIN, Timestamp::now())));
    scene.authority.refuse_replacing(Some("rateLimited"));
    let refused = scene.obtain(&account, ProofWay::Tls, Some(&first));
    assert!(matches!(refused, Err(AuthorityError::Refused { .. })));
    assert_eq!(scene.authority.ordered().len(), 1);
}

#[test]
fn a_host_that_leads_elsewhere_is_named_with_what_the_authority_saw() {
    let scene = Scene::new();
    // Nobody listens there.
    let nowhere = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .unwrap();
    scene.authority.lead("www.example.com", nowhere, None);
    for way in [ProofWay::Tls, ProofWay::Http] {
        let error = scene.first(way).unwrap_err();
        assert!(
            matches!(&error, AuthorityError::Unproved { host, reason }
                if host == "www.example.com" && reason.contains("refused")),
            "{error}"
        );
    }
}

#[test]
fn an_authority_without_a_way_that_the_server_has_is_told() {
    let scene = Scene::new();
    scene.authority.offer(&["dns-01", "http-01"]);
    let error = scene.first(ProofWay::Tls).unwrap_err();
    let host = "example.com".to_owned();
    assert_eq!(error, AuthorityError::NoWay { host });
    assert!(scene.first(ProofWay::Http).is_ok());
}

#[test]
fn refusals_have_the_reason_and_the_time() {
    let scene = Scene::new();
    let limited =
        "too many certificates already issued, retry after 2026-12-31 20:05:00 UTC: see x";
    for (path, detail, not_before) in [
        ("/order", limited, Some("2026-12-31T20:05:00Z")),
        ("/order", "policy forbids\u{1b}[2J this name", None),
        ("/order", "retry after a while", None),
        ("/account", "no more accounts", None),
        ("/challenge", "no", None),
        ("/order/", "no", None),
        ("/finalize", "no", None),
        ("/certificate", "no", None),
    ] {
        let fault = Fault::Refuse(429, "rateLimited", detail);
        scene.authority.fail(path, fault);
        let error = scene.first(ProofWay::Tls).unwrap_err();
        let reason = detail.replace('\u{1b}', "");
        let not_before = not_before.map(|time| time.parse().unwrap());
        assert_eq!(error, AuthorityError::Refused { reason, not_before });
        scene.authority.mend();
    }
    // After the proof was shown, when the server looks whether it was seen.
    let no = Fault::Refuse(500, "serverInternal", "no");
    scene.authority.fail_after("/authorization", 1, no.clone());
    scene.authority.fail("/challenge", Fault::Say(PENDING));
    let error = scene.first(ProofWay::Tls).unwrap_err();
    assert!(matches!(error, AuthorityError::Refused { .. }), "{error}");
    scene.authority.mend();

    let account = scene.client().register().unwrap();
    scene
        .authority
        .advise(Some((Timestamp::MIN, Timestamp::now())));
    scene.authority.fail("/renewal", no);
    let pair = scene.authority.issuer().valid(&HOSTS).unwrap();
    let advice = scene.client().advice(&account, &pair);
    assert!(
        matches!(advice, Err(AuthorityError::Invalid { .. })),
        "{advice:?}"
    );
    scene.authority.mend();
    scene.authority.forget_accounts();
    let error = scene.obtain(&account, ProofWay::Tls, None).unwrap_err();
    assert_eq!(error, AuthorityError::UnknownAccount);
}

#[test]
fn answers_that_make_no_sense_are_invalid() {
    let scene = Scene::new();
    for (path, text) in [
        ("/directory", "<html>"),
        ("/order", "{}"),
        ("/authorization", "[]"),
        ("/certificate", ""),
    ] {
        scene.authority.fail(path, Fault::Say(text));
        let error = scene.first(ProofWay::Tls).unwrap_err();
        assert!(
            matches!(error, AuthorityError::Invalid { .. }),
            "{path}: {error}"
        );
        scene.authority.mend();
    }
    let account = scene.client().register().unwrap();
    let pair = scene.obtain(&account, ProofWay::Tls, None).unwrap();
    scene
        .authority
        .advise(Some((Timestamp::MIN, Timestamp::now())));
    for (path, replaces) in [("/directory", None), ("/order", Some(&pair))] {
        scene.authority.fail(path, Fault::Say("<html>"));
        let error = scene.obtain(&account, ProofWay::Tls, replaces).unwrap_err();
        assert!(
            matches!(error, AuthorityError::Invalid { .. }),
            "{path}: {error}"
        );
        scene.authority.mend();
    }
    // An error without a reason, and an authorization that has ended.
    for (path, text, expected) in [
        (
            "/authorization",
            r#"{"identifier":{"type":"dns","value":"example.com"},"status":"expired","challenges":[]}"#,
            "it does not say why",
        ),
        (
            "/order/0",
            r#"{"status":"invalid","authorizations":[],"finalize":"https://127.0.0.1/"}"#,
            "it declared the order invalid",
        ),
    ] {
        let scene = Scene::new();
        scene.authority.fail(path, Fault::Say(text));
        let error = scene.first(ProofWay::Tls).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn names_that_no_certificate_can_have_are_not_asked_for() {
    let scene = Scene::new();
    let account = scene.client().register().unwrap();
    let order = Order {
        account: &account,
        names: &["b\u{fc}cher.example".to_owned()],
        replaces: None,
        way: ProofWay::Tls,
    };
    let error = scene.client().obtain(&order, &*scene.proofs).unwrap_err();
    assert!(matches!(error, AuthorityError::Invalid { .. }), "{error}");
    assert_eq!(scene.authority.ordered().len(), 0);
}

#[test]
fn a_proof_that_cannot_be_shown_ends_the_attempt() {
    let scene = Scene::new();
    scene.proofs.refuse(Some(CertificateError::KeyDoesNotFit));
    let error = scene.first(ProofWay::Tls).unwrap_err();
    assert!(matches!(error, AuthorityError::Invalid { .. }), "{error}");
}

#[test]
fn an_authority_that_cannot_be_reached_is_told_apart_from_a_slow_one() {
    let mut scene = Scene::new();
    let account = scene.client().register().unwrap();
    scene.patience = Patience {
        exchange: Duration::from_millis(500),
        attempt: Duration::from_secs(5),
    };
    let late = Fault::Wait(Duration::from_secs(3));
    for path in [
        "/directory",
        "/order",
        "/authorization",
        "/challenge",
        "/finalize",
    ] {
        scene.authority.fail(path, late.clone());
        let started = Instant::now();
        let error = scene.obtain(&account, ProofWay::Tls, None).unwrap_err();
        assert_eq!(error, AuthorityError::TimedOut, "{path}");
        assert!(started.elapsed() < Duration::from_secs(30));
        scene.authority.mend();
    }
    // When it looks again whether the proof was seen, and when it names what is replaced.
    scene.authority.fail("/challenge", Fault::Say(PENDING));
    scene
        .authority
        .fail_after("/authorization", 1, late.clone());
    let error = scene.obtain(&account, ProofWay::Tls, None).unwrap_err();
    assert_eq!(error, AuthorityError::TimedOut);
    scene.authority.mend();
    scene
        .authority
        .advise(Some((Timestamp::MIN, Timestamp::now())));
    scene.authority.fail("/order", late.clone());
    let pair = scene.authority.issuer().valid(&HOSTS).unwrap();
    let error = scene
        .obtain(&account, ProofWay::Tls, Some(&pair))
        .unwrap_err();
    assert_eq!(error, AuthorityError::TimedOut);
    scene.authority.mend();
    scene.authority.fail("/renewal", late.clone());
    let advice = scene.client().advice(&account, &pair);
    assert_eq!(advice, Err(AuthorityError::TimedOut));
    scene.authority.mend();
    scene.authority.fail("/directory", late);
    let pair = scene.authority.issuer().valid(&HOSTS).unwrap();
    let error = scene.client().register().unwrap_err();
    assert_eq!(error, AuthorityError::TimedOut);
    let advice = scene.client().advice(&account, &pair);
    assert_eq!(advice, Err(AuthorityError::TimedOut));

    // The whole attempt has a limit too.
    scene.authority.mend();
    scene.patience = Patience {
        exchange: Duration::from_secs(30),
        attempt: Duration::from_millis(100),
    };
    scene
        .authority
        .fail("/order", Fault::Wait(Duration::from_secs(1)));
    let error = scene.obtain(&account, ProofWay::Tls, None).unwrap_err();
    assert_eq!(error, AuthorityError::TimedOut);

    let gone = Scene::new();
    let client = gone.client();
    drop(gone.authority);
    let error = client.register().unwrap_err();
    assert!(
        matches!(error, AuthorityError::Unreachable { .. }),
        "{error}"
    );
}

#[test]
fn only_the_given_root_is_trusted() {
    let scene = Scene::new();
    let root = |text: &str| {
        let path = scene.directory.path().join("another.pem");
        std::fs::write(&path, text).unwrap();
        AcmeAuthority::new(
            &AutomaticCertificate {
                authority_root: Some(path),
                ..scene.settings()
            },
            None,
            Patience::default(),
        )
    };
    let another = AcmeServer::start().unwrap();
    let error = root(another.root()).register().unwrap_err();
    assert!(
        matches!(&error, AuthorityError::Unreachable { reason } if reason.contains("certificate")),
        "{error}"
    );
    let account = scene.client().register().unwrap();
    let pair = scene.authority.issuer().valid(&HOSTS).unwrap();
    let broken = root("no certificate");
    for error in [
        broken.register().unwrap_err(),
        broken.advice(&account, &pair).unwrap_err(),
    ] {
        assert!(
            error.to_string().contains("its root certificate"),
            "{error}"
        );
    }
    // Without a root of its own, it is one that everyone trusts, and this one nobody does.
    let everyone = AcmeAuthority::new(
        &AutomaticCertificate {
            authority_root: None,
            contact: None,
            ..scene.settings()
        },
        None,
        Patience::default(),
    );
    let error = everyone.register().unwrap_err();
    assert!(
        matches!(error, AuthorityError::Unreachable { .. }),
        "{error}"
    );
    assert_eq!(scene.authority.accounts().len(), 1);
}

#[test]
fn nothing_that_is_told_holds_the_account() {
    let scene = Scene::new();
    let account = scene.client().register().unwrap();
    let secret = String::from_utf8(account.expose().to_vec()).unwrap();
    let key = serde_json::from_str::<serde_json::Value>(&secret).unwrap()["key_pkcs8"]
        .as_str()
        .unwrap()
        .to_owned();
    let damaged = SecretValue::new(secret.replace('{', "[").into_bytes()).unwrap();
    let error = scene.obtain(&damaged, ProofWay::Tls, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the certificate authority's answer cannot be used: the stored account cannot be read"
    );
    scene
        .authority
        .fail("/order", Fault::Refuse(500, "serverInternal", "no"));
    let error = scene.obtain(&account, ProofWay::Tls, None).unwrap_err();
    assert!(!format!("{error} {error:?} {:?}", scene.client()).contains(&key));
}
