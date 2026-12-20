//! The conformance suite of the `CertificateAuthority` port.

use application::certificates::{CertificateAuthority, Order, ProofWay};

use super::verdict;
use crate::fakes::FakeCertificateUse;

/// Checks that `authority`, which can be asked and gives certificates for `names`, shows its proofs and
/// withdraws them, and never puts a certificate in use itself. `proofs` is what shows them.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(
    authority: &impl CertificateAuthority,
    proofs: &FakeCertificateUse,
    names: &[String],
) -> Result<(), String> {
    let account = authority.register();
    let obtained = account.as_ref().ok().and_then(|account| {
        let order = |way, replaces| Order {
            account,
            names,
            replaces,
            way,
        };
        let first = authority.obtain(&order(ProofWay::Tls, None), proofs).ok();
        let renewed = first.as_ref().and_then(|first| {
            let renew = order(ProofWay::Http, Some(first));
            authority.obtain(&renew, proofs).ok()
        });
        renewed.map(|renewed| authority.advice(account, &renewed).is_ok())
    });
    let another = authority
        .register()
        .ok()
        .zip(account.as_ref().ok())
        .is_some_and(|(one, other)| one.expose() != other.expose());
    verdict(
        "CertificateAuthority",
        [
            (account.is_ok(), "an account must be made"),
            (another, "each account must be another"),
            (
                obtained.is_some(),
                "a certificate must be obtained either way, and renewed",
            ),
            (
                obtained == Some(true),
                "advice must be given, or that there is none",
            ),
            (
                proofs.withdrawn() >= 2 && proofs.proof(|proof| proof.is_none()),
                "proofs must be withdrawn",
            ),
            (
                proofs.in_use().is_empty(),
                "nothing may be put in use by the authority",
            ),
        ],
    )
}
