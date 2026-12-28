//! Runs the suites of the certificate ports against the fakes, and against implementations that break
//! the contracts, which the suites must reject.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::certificates::{
    AuthorityError, CertificateAuthority, CertificateError, CertificateFiles, CertificateUse,
    Order, Proof,
};
use domain::certificate::{CertificateFacts, CertificatePair};
use domain::configuration::BaseAddress;
use domain::secrets::SecretValue;
use domain::serving_way::SiteHosts;
use jiff::Timestamp;
use testkit::conformance::{certificate_authority, certificate_files, certificate_use};
use testkit::fakes::{
    FakeCertificateAuthority, FakeCertificateFiles, FakeCertificateUse, fake_pair,
};

fn hosts(address: &str) -> SiteHosts {
    SiteHosts::new(&BaseAddress::parse(address).unwrap(), vec![])
}

fn second(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

fn pair(chain: &str, key: &str) -> CertificatePair {
    let key = SecretValue::new(key.as_bytes().to_vec()).unwrap();
    CertificatePair::new(chain.to_owned(), key).unwrap()
}

fn good() -> CertificatePair {
    fake_pair(&["a.test"], (second(100), second(200)), "Fake", "key").unwrap()
}

fn check_use(shown: &impl CertificateUse) -> Result<(), String> {
    let good = good();
    certificate_use::check(
        shown,
        &certificate_use::Samples {
            good: &good,
            mismatched: &pair(good.chain(), "another"),
            unreadable: &pair("nothing", "key"),
            hosts: &hosts("https://a.test/"),
            others: &hosts("https://b.test/"),
            now: second(150),
        },
    )
}

/// Accepts everything, and does nothing.
struct Careless;

impl CertificateUse for Careless {
    fn check(
        &self,
        _: &CertificatePair,
        _: &SiteHosts,
        _: Timestamp,
    ) -> Result<CertificateFacts, CertificateError> {
        let always = (Timestamp::MIN, Timestamp::MAX);
        Ok(CertificateFacts::new(vec![], String::new(), always.0, always.1).unwrap())
    }

    fn put_in_use(&self, _: &CertificatePair) -> Result<(), CertificateError> {
        Ok(())
    }

    fn lacks(&self, _: &SiteHosts) -> Option<String> {
        None
    }

    fn prove(&self, _: Proof) -> Result<(), CertificateError> {
        Err(CertificateError::KeyDoesNotFit)
    }

    fn withdraw(&self) {}
}

impl CertificateFiles for Careless {
    fn read(&self, _: &Path, _: &Path) -> Result<CertificatePair, CertificateError> {
        Ok(good())
    }
}

/// An authority that puts its certificate in use itself.
struct Hasty;

impl CertificateAuthority for Hasty {
    fn register(&self) -> Result<SecretValue, AuthorityError> {
        Ok(SecretValue::new(vec![1]).unwrap())
    }

    fn obtain(
        &self,
        _: &Order<'_>,
        proofs: &impl CertificateUse,
    ) -> Result<CertificatePair, AuthorityError> {
        proofs.put_in_use(&good()).unwrap();
        Ok(good())
    }

    fn advice(
        &self,
        _: &SecretValue,
        _: &CertificatePair,
    ) -> Result<Option<Timestamp>, AuthorityError> {
        Err(AuthorityError::TimedOut)
    }
}

#[test]
fn the_fake_that_shows_certificates_conforms() {
    let shown = FakeCertificateUse::default();
    assert_eq!(check_use(&shown), Ok(()));
    assert_eq!(shown.in_use().len(), 1);
    shown.refuse(Some(CertificateError::KeyDoesNotFit));
    assert_eq!(
        shown.put_in_use(&good()),
        Err(CertificateError::KeyDoesNotFit)
    );
    shown.refuse(None);
    assert_eq!(shown.put_in_use(&good()), Ok(()));
}

#[test]
fn the_fake_files_conform() {
    let files = FakeCertificateFiles::new(&good());
    let paths = (Path::new("chain"), Path::new("key"));
    let write = |chain: &str, key: &str| files.replace_texts(chain, key);
    assert_eq!(certificate_files::check(&files, paths, write), Ok(()));
    files.replace(&good());
    assert!(files.read(paths.0, paths.1).unwrap().is(&good()));
    files.fail(CertificateError::KeyDoesNotFit);
    let failed = files.read(paths.0, paths.1).map(drop);
    assert_eq!(failed, Err(CertificateError::KeyDoesNotFit));
}

#[test]
fn the_fake_authority_conforms() {
    let authority = FakeCertificateAuthority::default();
    let proofs = FakeCertificateUse::default();
    let names = ["a.test".to_owned()];
    assert_eq!(
        certificate_authority::check(&authority, &proofs, &names),
        Ok(())
    );
    assert_eq!(authority.asked().len(), 5);
    // One that cannot show its proofs gets nothing.
    let account = authority.register().unwrap();
    let order = Order {
        account: &account,
        names: &names,
        replaces: None,
        way: application::certificates::ProofWay::Tls,
    };
    assert!(authority.obtain(&order, &Careless).is_err());
    authority.fail(AuthorityError::TimedOut);
    assert!(matches!(
        authority.register(),
        Err(AuthorityError::TimedOut)
    ));
}

#[test]
fn the_suites_reject_what_breaks_the_contracts() {
    let use_ = check_use(&Careless).unwrap_err();
    assert!(
        use_.contains("KeyDoesNotFit") && use_.contains("Ended"),
        "{use_}"
    );
    let paths = (Path::new("chain"), Path::new("key"));
    let files = certificate_files::check(&Careless, paths, |_, _| {}).unwrap_err();
    assert!(files.contains("TooLarge"), "{files}");
    let proofs = FakeCertificateUse::default();
    let authority = certificate_authority::check(&Hasty, &proofs, &[]).unwrap_err();
    assert!(
        authority.contains("put in use") && authority.contains("advice"),
        "{authority}"
    );
}
