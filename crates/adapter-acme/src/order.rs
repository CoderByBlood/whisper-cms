//! One order for a certificate, from the host names to the certificate.

use std::time::Duration;

use application::certificates::{AuthorityError, CertificateUse, Order};
use domain::certificate::CertificatePair;
use instant_acme::{
    Account, AuthorizationHandle, AuthorizationStatus, Authorizations, Error, Identifier, NewOrder,
    OrderStatus, RetryPolicy,
};
use tokio::time::{sleep, timeout};

use crate::said::{is, said, text, unusable};
use crate::{Patience, identifier, proof};

/// The time before looking again whether the authority is done, which doubles each time.
const AGAIN: Duration = Duration::from_millis(250);

/// The most time before looking again.
const AT_MOST: Duration = Duration::from_secs(10);

/// Waits for one exchange with the authority.
pub(crate) async fn exchange<T>(
    patience: Patience,
    exchange: impl Future<Output = T>,
) -> Result<T, AuthorityError> {
    timeout(patience.exchange, exchange)
        .await
        .map_err(|_| AuthorityError::TimedOut)
}

/// Obtains the certificate that `order` asks for. The time for all of it is the caller's to limit.
pub(crate) async fn obtain(
    account: &Account,
    order: &Order<'_>,
    proofs: &impl CertificateUse,
    patience: Patience,
) -> Result<CertificatePair, AuthorityError> {
    // Made first, as names that cannot be in a certificate need not be proved.
    let (request, key) =
        proof::request(order.names).ok_or(unusable("there is no certificate for these names"))?;
    let mut placed = place(account, order, patience).await?;
    // One name after the other, as one proof is shown at a time.
    for number in 0..order.names.len() {
        prove(&mut placed, number, order, proofs, patience).await?;
    }
    let retry = RetryPolicy::new()
        .initial_delay(AGAIN)
        .timeout(patience.attempt);
    let status = placed
        .poll_ready(&retry)
        .await
        .map_err(|error| said(&error))?;
    if status != OrderStatus::Ready {
        return Err(unusable("it declared the order invalid"));
    }
    exchange(patience, placed.finalize_csr(&request))
        .await?
        .map_err(|error| said(&error))?;
    let chain = placed.poll_certificate(&retry).await;
    chain.map_err(|error| said(&error)).and_then(|chain| {
        CertificatePair::new(chain, key)
            .map_err(|_| unusable("its certificate is empty or too large"))
    })
}

/// Places `order`, naming the certificate that it replaces if the authority takes that.
async fn place(
    account: &Account,
    order: &Order<'_>,
    patience: Patience,
) -> Result<instant_acme::Order, AuthorityError> {
    let names: Vec<Identifier> = order.names.iter().cloned().map(Identifier::Dns).collect();
    let new = NewOrder::new(&names);
    if let Some(replaced) = order.replaces.and_then(identifier) {
        let placed = exchange(patience, account.new_order(&new.replaces(replaced))).await?;
        match placed {
            Err(error) if is_about_the_replaced(&error) => {}
            placed => return placed.map_err(|error| said(&error)),
        }
    }
    exchange(patience, account.new_order(&NewOrder::new(&names)))
        .await?
        .map_err(|error| said(&error))
}

/// Whether an order that replaces a certificate failed for that, so that it may succeed without.
fn is_about_the_replaced(error: &Error) -> bool {
    match error {
        Error::Unsupported(_) | Error::Other(_) => true,
        Error::Api(problem) => is(problem, "alreadyReplaced") || is(problem, "malformed"),
        _ => false,
    }
}

/// Proves the host name at `number` of `placed` with `proofs`, unless the authority has seen it lately.
async fn prove(
    placed: &mut instant_acme::Order,
    number: usize,
    order: &Order<'_>,
    proofs: &impl CertificateUse,
    patience: Patience,
) -> Result<(), AuthorityError> {
    // Before the proof is shown, there is no pause yet.
    let mut pause = None;
    loop {
        let mut all = placed.authorizations();
        let mut authorization = nth(&mut all, number, patience).await?;
        let host = authorization.identifier().to_string();
        match (&authorization.status, pause) {
            (AuthorizationStatus::Valid, _) => return Ok(()),
            (AuthorizationStatus::Pending, None) => {
                let way = proof::challenge(order.way);
                let mut challenge = authorization
                    .challenge(way)
                    .ok_or_else(|| AuthorityError::NoWay { host: host.clone() })?;
                let text = challenge.key_authorization();
                proof::proof(order.way, &host, &challenge.token, &text)
                    .ok_or(unusable("no key could be made"))
                    .and_then(|proof| proofs.prove(proof).map_err(|e| unusable(&e.to_string())))?;
                exchange(patience, challenge.set_ready())
                    .await?
                    .map_err(|error| said(&error))?;
                pause = Some(AGAIN);
            }
            (AuthorizationStatus::Pending, Some(time)) => {
                sleep(time).await;
                pause = Some(time.saturating_mul(2).min(AT_MOST));
                let refreshed = exchange(patience, authorization.refresh()).await?;
                refreshed.map_err(|error| said(&error))?;
            }
            _ => {
                let reason = reason(&authorization);
                return Err(AuthorityError::Unproved { host, reason });
            }
        }
    }
}

/// The authorization at `number` of `all`. Those known already are not asked for again.
async fn nth<'a>(
    all: &'a mut Authorizations<'_>,
    number: usize,
    patience: Patience,
) -> Result<AuthorizationHandle<'a>, AuthorityError> {
    for _ in 0..number {
        let _ = exchange(patience, all.next()).await;
    }
    exchange(patience, all.next())
        .await
        .and_then(|found| found.ok_or(unusable("it forgot a host name")))
        .and_then(|found| found.map_err(|error| said(&error)))
}

/// Why a host name was not proved.
fn reason(authorization: &AuthorizationHandle<'_>) -> String {
    authorization
        .challenges
        .iter()
        .find_map(|challenge| challenge.error.as_ref().map(text))
        .unwrap_or_else(|| "it does not say why".to_owned())
}
