//! Obtains certificates from an authority that speaks ACME (RFC 8555), such as Let's Encrypt
//! (specs/019-ingress-controller research R18). [`AcmeAuthority`] implements the `CertificateAuthority` port
//! of `application`, which decides when to ask.
//!
//! What identifies the server to the authority, and the keys of certificates, are in no error and in no log.

mod client;
mod order;
mod proof;
mod said;

use std::path::PathBuf;
use std::time::Duration;

use application::certificates::{AuthorityError, CertificateAuthority, CertificateUse, Order};
use application::configuration::OutboundProxy;
use domain::certificate::CertificatePair;
use domain::secrets::SecretValue;
use domain::serving_way::AutomaticCertificate;
use instant_acme::{
    Account, AccountBuilder, AccountCredentials, CertificateIdentifier, NewAccount,
};
use jiff::Timestamp;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use tokio::runtime::Builder;
use tokio::time::timeout;

use crate::client::Way;
use crate::said::{said, unusable};

/// How long to wait for the authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patience {
    /// For one exchange with it.
    pub exchange: Duration,
    /// For a certificate altogether.
    pub attempt: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            exchange: Duration::from_secs(30),
            attempt: Duration::from_mins(5),
        }
    }
}

/// An authority that speaks ACME.
#[derive(Clone, Debug)]
pub struct AcmeAuthority {
    address: String,
    contact: Option<String>,
    /// The only certificate that the authority's own may be signed with, for a private one.
    root: Option<PathBuf>,
    way: Way,
    patience: Patience,
}

impl AcmeAuthority {
    /// The authority that `settings` names, whose terms the operator has accepted. It is reached through
    /// `proxy`, if there is one.
    #[must_use]
    pub fn new(
        settings: &AutomaticCertificate,
        proxy: Option<&OutboundProxy>,
        patience: Patience,
    ) -> Self {
        Self {
            address: settings.authority.as_str().to_owned(),
            contact: settings
                .contact
                .as_ref()
                .map(|contact| format!("mailto:{}", contact.as_str())),
            root: settings.authority_root.clone(),
            way: Way::new(settings.authority.as_str(), proxy),
            patience,
        }
    }

    /// Begins to speak with the authority.
    fn builder(&self) -> Result<AccountBuilder, AuthorityError> {
        self.way.builder(self.root.as_deref())
    }

    /// Does `work`, which has `time`, on a runtime of its own.
    fn run<T>(
        time: Duration,
        work: impl Future<Output = Result<T, AuthorityError>>,
    ) -> Result<T, AuthorityError> {
        Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()
            .ok_or(AuthorityError::TimedOut)
            .and_then(|runtime| {
                runtime
                    .block_on(async { timeout(time, work).await })
                    .unwrap_or(Err(AuthorityError::TimedOut))
            })
    }

    /// The account that `credentials` identify.
    async fn account(&self, credentials: &SecretValue) -> Result<Account, AuthorityError> {
        let credentials: AccountCredentials = serde_json::from_slice(credentials.expose())
            .map_err(|_| unusable("the stored account cannot be read"))?;
        let builder = self.builder()?;
        order::exchange(self.patience, builder.from_credentials(credentials))
            .await?
            .map_err(|error| said(&error))
    }
}

/// How the protocol names `pair`, if it can.
fn identifier(pair: &CertificatePair) -> Option<CertificateIdentifier<'static>> {
    CertificateDer::from_pem_slice(pair.chain().as_bytes())
        .ok()
        .and_then(|certificate| CertificateIdentifier::try_from(&certificate).ok())
}

impl CertificateAuthority for AcmeAuthority {
    fn register(&self) -> Result<SecretValue, AuthorityError> {
        self.builder().and_then(|builder| {
            Self::run(self.patience.exchange, async {
                let contact: Vec<&str> = self.contact.iter().map(String::as_str).collect();
                let account = NewAccount {
                    contact: &contact,
                    terms_of_service_agreed: true,
                    only_return_existing: false,
                };
                builder
                    .create(&account, self.address.clone(), None)
                    .await
                    .map_err(|error| said(&error))
                    .and_then(|(_, credentials)| {
                        serde_json::to_vec(&credentials)
                            .ok()
                            .and_then(|credentials| SecretValue::new(credentials).ok())
                            .ok_or(unusable("the account cannot be kept"))
                    })
            })
        })
    }

    fn obtain(
        &self,
        order: &Order<'_>,
        proofs: &impl CertificateUse,
    ) -> Result<CertificatePair, AuthorityError> {
        let obtained = Self::run(self.patience.attempt, async {
            let account = self.account(order.account).await?;
            order::obtain(&account, order, proofs, self.patience).await
        });
        proofs.withdraw();
        obtained
    }

    fn advice(
        &self,
        account: &SecretValue,
        pair: &CertificatePair,
    ) -> Result<Option<Timestamp>, AuthorityError> {
        let Some(identifier) = identifier(pair) else {
            return Ok(None);
        };
        Self::run(self.patience.attempt, async {
            let account = self.account(account).await?;
            let given = order::exchange(self.patience, account.renewal_info(&identifier)).await?;
            match given {
                Ok((advice, _)) => Ok(said::moment(&advice.suggested_window, pair)),
                Err(instant_acme::Error::Unsupported(_)) => Ok(None),
                Err(error) => Err(said(&error)),
            }
        })
    }
}
