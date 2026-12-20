//! Keeping the certificate of `whisper serve` valid while it runs (specs/019-ingress-controller
//! research R21).

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use adapter_acme::{AcmeAuthority, Patience};
use adapter_http::ServingCertificates;
use adapter_secrets::{AnyKeySource, FileSecretsStore, PemFiles};
use adapter_telemetry::OtelMetrics;
use application::certificates::{
    CertificateError, Event, KeepAutomatic, KeepOwn, OpenError, Places, Step,
};
use domain::configuration::EnvironmentName;
use domain::serving_way::{CertificateSource, SiteHosts};
use jiff::Timestamp;

use crate::report::ExitStatus;
use crate::secret::secrets_status;
use crate::serve::Announcement;

/// The longest time between two steps, so that a clock that is set is noticed.
const AT_MOST: Duration = Duration::from_secs(30);

/// Keeps a certificate that the operator renews.
type Own = KeepOwn<PemFiles, ServingCertificates, OtelMetrics>;

/// Obtains and renews a certificate.
type Automatic =
    KeepAutomatic<AcmeAuthority, FileSecretsStore, AnyKeySource, ServingCertificates, OtelMetrics>;

/// What a certificate is for, and where one that was obtained is kept.
pub struct KeptFor {
    /// The names it must have.
    pub hosts: SiteHosts,
    /// Whether the server answers plain HTTP too, where an authority may look for proofs.
    pub http: bool,
    /// The environment that is served.
    pub environment: EnvironmentName,
    /// The secrets store.
    pub store: Arc<FileSecretsStore>,
    /// The key of the store.
    pub keys: Arc<AnyKeySource>,
}

/// Why a server cannot encrypt.
#[derive(Debug, thiserror::Error)]
pub enum NoCertificate {
    /// The operator's own cannot be used.
    #[error(transparent)]
    Own(#[from] CertificateError),
    /// What was obtained cannot be kept.
    #[error(transparent)]
    Open(#[from] OpenError),
}

impl NoCertificate {
    /// A short name that does not change.
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::Own(error) => match error {
                CertificateError::Unreadable { .. }
                | CertificateError::Io { .. }
                | CertificateError::TooLarge { .. } => "certificate_unreadable",
                CertificateError::KeyDoesNotFit => "certificate_key",
                CertificateError::NotCovered { .. } => "certificate_names",
                CertificateError::NotYetValid { .. } | CertificateError::Ended { .. } => {
                    "certificate_time"
                }
                CertificateError::KeyFileExposed { .. } => "key_file_exposed",
            },
            Self::Open(_) => "secrets",
        }
    }

    /// The status to exit with.
    pub const fn status(&self) -> ExitStatus {
        match self {
            Self::Own(_) => ExitStatus::InvalidConfiguration,
            Self::Open(OpenError::Secrets(error)) => secrets_status(error),
            Self::Open(OpenError::Kept(_)) => ExitStatus::InvalidInput,
        }
    }
}

/// Looks after the certificate of a server.
pub enum Keeper {
    /// The operator renews it.
    Own(Box<Own>),
    /// This server renews it.
    Automatic(Box<Automatic>),
}

impl Keeper {
    /// Puts the certificate from `source` in use, or finds that one must be obtained first, for which
    /// the server must listen. Asks nothing over the network.
    ///
    /// # Errors
    ///
    /// [`NoCertificate`], when there will be none without the operator.
    pub fn start(
        source: &CertificateSource,
        kept: KeptFor,
        certificates: &ServingCertificates,
        metrics: &OtelMetrics,
    ) -> Result<(Self, Step), NoCertificate> {
        let (shown, metrics) = (certificates.clone(), metrics.clone());
        let mut keeper = match source {
            CertificateSource::Own { chain, key } => Self::Own(Box::new(KeepOwn::new(
                (PemFiles, shown, metrics),
                (chain.clone(), key.clone()),
                kept.hosts,
            ))),
            CertificateSource::Automatic(settings) => {
                let address = settings.authority.as_str();
                let places = Places {
                    store: kept.store,
                    keys: kept.keys,
                    environment: kept.environment,
                    shown,
                };
                let authority = AcmeAuthority::new(settings, Patience::default());
                KeepAutomatic::open((authority, address), places, metrics, kept.hosts, kept.http)
                    .map(|keeper| Self::Automatic(Box::new(keeper)))?
            }
        };
        let step = keeper.step();
        step.happened
            .iter()
            .find_map(|event| match event {
                Event::FilesRefused(error) => Some(NoCertificate::Own(error.clone())),
                _ => None,
            })
            .map_or(Ok((keeper, step)), Err)
    }

    /// Does what is due now.
    fn step(&mut self) -> Step {
        match self {
            Self::Own(own) => own.step(Timestamp::now()),
            Self::Automatic(automatic) => automatic.step(&Timestamp::now),
        }
    }

    /// Does what is due from `next` on, on a thread of its own, until the process ends: nobody waits for
    /// an authority that is being asked. When the first certificate is in use, `waiting` tells it.
    pub fn keep(mut self, mut next: Timestamp, mut waiting: Option<Announcement>) {
        thread::spawn(move || {
            loop {
                let pause = Duration::try_from(next.duration_since(Timestamp::now()));
                thread::sleep(pause.unwrap_or_default().min(AT_MOST));
                let step = self.step();
                next = step.next;
                if let Some((announcement, facts)) = waiting
                    .take_if(|_| step.in_use.is_some())
                    .zip(step.in_use.as_ref())
                {
                    announcement.tell(Some(facts));
                }
            }
        });
    }
}
