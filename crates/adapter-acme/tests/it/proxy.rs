//! Contract tests of obtaining certificates through the proxy of the server (specs/028-outbound-network
//! FR-035, research R5b).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;
use std::sync::Arc;

use adapter_acme::{AcmeAuthority, Patience};
use application::certificates::{AuthorityError, CertificateAuthority};
use application::configuration::{OutboundProxy, outbound_proxy};
use domain::configuration::OutboundSettings;
use domain::secrets::SecretValue;
use domain::serving_way::{AuthorityAddress, AutomaticCertificate};
use tempfile::TempDir;
use testkit::acme::AcmeServer;
use testkit::certificates::TestAuthority;
use testkit::conformance::certificate_authority::check;
use testkit::fakes::FakeCertificateUse;
use testkit::proxy::{Proxying, TestProxy};

/// The proxy at `address`, as `HTTPS_PROXY` names it, and `direct`, as `NO_PROXY` does.
fn named(address: &str, direct: &str) -> OutboundProxy {
    let variable = |name: &str| match name {
        "HTTPS_PROXY" => Some(address.into()),
        "NO_PROXY" => Some(direct.into()),
        _ => None,
    };
    let password = |_: &_| Ok(SecretValue::new(b"unused".to_vec()).unwrap());
    outbound_proxy(&OutboundSettings::Variables, variable, password)
        .0
        .unwrap()
}

/// An authority, and a proxy that leads there.
struct Scene {
    authority: AcmeServer,
    proxy: TestProxy,
    directory: TempDir,
}

impl Scene {
    fn new() -> Self {
        let authority = AcmeServer::start().unwrap();
        let directory = TempDir::new().unwrap();
        std::fs::write(directory.path().join("root.pem"), authority.root()).unwrap();
        Self {
            authority,
            proxy: TestProxy::start(None).unwrap(),
            directory,
        }
    }

    fn root(&self) -> PathBuf {
        self.directory.path().join("root.pem")
    }

    fn client(&self, root: Option<PathBuf>, proxy: &OutboundProxy) -> AcmeAuthority {
        let settings = AutomaticCertificate {
            contact: None,
            authority: AuthorityAddress::parse(&self.authority.address()).unwrap(),
            authority_root: root,
        };
        AcmeAuthority::new(&settings, Some(proxy), Patience::default())
    }

    /// Why no account can be made through the proxy at `address`.
    fn refused(&self, address: &str) -> AuthorityError {
        let client = self.client(Some(self.root()), &named(address, ""));
        client.register().unwrap_err()
    }
}

#[test]
fn a_certificate_is_obtained_through_the_proxy() {
    let scene = Scene::new();
    scene.proxy.ask_for("whisper", "p@ss");
    let proofs = Arc::new(FakeCertificateUse::default());
    let names = ["example.com".to_owned()];
    scene.authority.lead_to_fake(&names[0], &proofs);
    let address = format!("http://whisper:p%40ss@{}", scene.proxy.address());
    let client = scene.client(Some(scene.root()), &named(&address, ""));
    assert_eq!(check(&client, &proofs, &names), Ok(()));
    let host = scene.authority.address();
    let host = host.trim_start_matches("https://").split('/').next();
    let asked = scene.proxy.asked();
    assert_ne!(asked.len(), 0);
    assert!(asked.iter().all(|one| Some(one.as_str()) == host));
    let seen = scene.proxy.seen();
    assert!(!seen.windows(9).any(|one| one == b"new-nonce"));
}

/// What is in the own network can be named.
#[test]
fn an_authority_can_be_reached_around_the_proxy() {
    let scene = Scene::new();
    let address = format!("http://{}", scene.proxy.address());
    for direct in ["127.0.0.0/8", "example.com, 127.0.0.1"] {
        let client = scene.client(Some(scene.root()), &named(&address, direct));
        assert!(client.register().is_ok(), "{direct}");
    }
    assert_eq!(scene.proxy.asked().len(), 0);
}

#[test]
fn a_proxy_that_does_not_lead_there_is_told_apart_from_the_authority() {
    let scene = Scene::new();
    let reason = |address: &str| {
        let error = scene.refused(address);
        assert_eq!(error.kind(), "proxy", "{error}");
        assert!(!error.to_string().contains("hunter2"), "{error}");
        error.to_string()
    };
    let there = scene.proxy.address();
    scene.proxy.ask_for("whisper", "another");
    let error = reason(&format!("http://whisper:hunter2@{there}"));
    assert!(error.contains("authorization required"), "{error}");
    scene.proxy.change(Proxying::Refuse("403 Forbidden"));
    let error = reason(&format!("http://{there}"));
    assert!(error.contains("unsuccessful"), "{error}");
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let nowhere = nobody.local_addr().unwrap();
    drop(nobody);
    let error = reason(&format!("http://{nowhere}"));
    assert!(error.contains("underlying connection"), "{error}");
    let error = reason("socks5://127.0.0.1:1080");
    assert!(error.contains("cannot be used"), "{error}");
    // A proxy with a certificate that nobody trusts is not told the password.
    let pair = TestAuthority::new().unwrap().valid(&["127.0.0.1"]);
    let encrypted = TestProxy::start(pair.as_ref()).unwrap();
    reason(&format!("https://whisper:hunter2@{}", encrypted.address()));
    assert_eq!(encrypted.asked().len(), 0);
    assert_eq!(scene.authority.accounts().len(), 0);
}

/// The certificate that counts is the authority's, whatever the proxy leads to.
#[test]
fn the_authority_proves_its_name_through_the_proxy_too() {
    let scene = Scene::new();
    let through = named(&format!("http://{}", scene.proxy.address()), "");
    // Without a root of its own, it is one that everyone trusts, and this one nobody does.
    let another = scene.directory.path().join("another.pem");
    std::fs::write(&another, AcmeServer::start().unwrap().root()).unwrap();
    for root in [None, Some(another)] {
        let error = scene.client(root, &through).register().unwrap_err();
        assert_eq!(error.kind(), "unreachable", "{error}");
    }
    let broken = scene.directory.path().join("broken.pem");
    std::fs::write(&broken, "no certificate").unwrap();
    let error = scene.client(Some(broken), &through).register().unwrap_err();
    assert!(
        error.to_string().contains("its root certificate"),
        "{error}"
    );
    assert_eq!(scene.authority.accounts().len(), 0);
}
