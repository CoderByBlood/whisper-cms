//! The threads that ask the remote what it has when the server starts, and that get new commits from it when its host
//! says that something was pushed (specs/039-live-content-updates research R10, R11).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use adapter_git::{GixRepositories, GixRepository};
use adapter_http::Notices;
use adapter_secrets::{AnyKeySource, FileSecretsStore};
use adapter_telemetry::OtelMetrics;
use application::live::{Event, Following};
use application::repository::{
    Fetched, GitError, SecretCredentials, SiteRepositories as _, ahead, fetch,
};
use application::telemetry::{Label, Metrics as _, catalogue};
use domain::configuration::{EnvironmentName, Environments, RepositorySource};
use domain::proof::ProofKey;

/// The remote of a site, and what is needed to get something from it.
pub struct Remote {
    /// Opens the site's own repository.
    pub repositories: GixRepositories,
    /// Where that is.
    pub path: PathBuf,
    /// Where the remote is.
    pub source: Option<RepositorySource>,
    /// Whose branches are fetched.
    pub environments: Environments,
    /// Whose token is given to the remote.
    pub environment: EnvironmentName,
    /// Where the token is.
    pub store: FileSecretsStore,
    /// What opens that.
    pub keys: AnyKeySource,
    /// Counts and times.
    pub metrics: OtelMetrics,
}

type Credentials<'a> = SecretCredentials<'a, FileSecretsStore, AnyKeySource, OtelMetrics>;

/// Notices on their way from the server to the thread: one at most, as many say no more.
pub struct Told {
    tell: SyncSender<()>,
    told: Receiver<()>,
}

impl Told {
    /// Notices that `key` proves, for the server, and where they arrive.
    pub fn by(key: ProofKey) -> (Notices, Self) {
        let (tell, told) = sync_channel(1);
        (Notices::new(key, tell.clone()), Self { tell, told })
    }
}

impl Remote {
    /// Asks once which commits the remote has that the site does not, and says so in the log. The site gets none of them,
    /// and nobody waits for the answer. Without a remote it asks nobody.
    pub fn ask(self: &Arc<Self>) {
        let remote = Arc::clone(self);
        if self.source.is_some() {
            thread::spawn(move || {
                remote.compare().unwrap_or_else(|error| {
                    let reason = error.to_string();
                    tracing::warn!(reason, "the remote could not be asked");
                });
            });
        }
    }

    fn compare(&self) -> Result<(), GitError> {
        let ahead = self.with(|repository, credentials| {
            ahead(
                repository,
                self.source.as_ref(),
                &self.environments,
                credentials,
            )
        })?;
        for (environment, commit) in &ahead {
            tracing::info!(
                %environment,
                %commit,
                "the remote has commits that are not here; `whisper pull` gets them"
            );
        }
        if ahead.is_empty() {
            tracing::info!("the remote has nothing new");
        }
        let value = if ahead.is_empty() { 0.0 } else { 1.0 };
        self.metrics.set(&catalogue::GIT_REMOTE_AHEAD, value, &[]);
        Ok(())
    }

    /// Fetches when something was `told`, until the process ends, and sends to `brought` what came. A pause after a
    /// failure is counted in times of this `minute`. A fetch in progress when the process ends leaves at most objects
    /// that nothing refers to.
    pub fn follow(self: Arc<Self>, told: Told, minute: Duration, brought: Sender<Fetched>) {
        thread::spawn(move || {
            // It holds the other end too, so there is always one.
            let Told { tell: _tell, told } = told;
            let mut following = Following::new(minute);
            loop {
                let next = following.next();
                let wait = next.map_or(Duration::MAX, |at| {
                    at.saturating_duration_since(Instant::now())
                });
                following = match told.recv_timeout(wait) {
                    Ok(()) => following.after(Event::Notice, Instant::now()),
                    Err(_) => self.fetch(following, &brought),
                };
            }
        });
    }

    /// Fetches, sends to `brought` what came, and says when to do so again.
    fn fetch(&self, following: Following, brought: &Sender<Fetched>) -> Following {
        let span = tracing::info_span!("whisper.git.fetch", outcome = tracing::field::Empty);
        let _entered = span.enter();
        let began = Instant::now();
        let fetched = self.get();
        let now = Instant::now();
        let outcome = fetched.as_ref().map_or_else(GitError::kind, |_| "fetched");
        span.record("outcome", outcome);
        let label = [Label::new("outcome", outcome)];
        self.metrics.add(&catalogue::GIT_FETCHES, 1, &label);
        let took = now.duration_since(began).as_secs_f64();
        self.metrics
            .record(&catalogue::GIT_FETCH_DURATION, took, &label);
        match fetched {
            Ok(fetched) => {
                let milliseconds = now.duration_since(began).as_millis();
                tracing::info!(milliseconds, "the remote was fetched after a notice");
                // The other end is there for as long as the process.
                let _ = brought.send(fetched);
                following.after(Event::Fetched, now)
            }
            Err(error) => {
                let following = following.after(Event::Failed, now);
                let reason = error.to_string();
                if let Some(at) = following.next() {
                    let next = at.duration_since(now).as_secs();
                    tracing::warn!(reason, next, "a fetch failed, and is tried again");
                } else {
                    tracing::error!(reason, "fetching is given up until the next notice");
                }
                following
            }
        }
    }

    /// Gets the commits of the remote's branches. No branch of the site moves.
    fn get(&self) -> Result<Fetched, GitError> {
        self.with(|repository, credentials| {
            fetch(
                repository,
                self.source.as_ref(),
                &self.environments,
                credentials,
            )
        })
    }

    /// Does `work` with the site's repository and what the remote may want to know.
    fn with<T>(
        &self,
        work: impl FnOnce(&GixRepository, &Credentials<'_>) -> Result<T, GitError>,
    ) -> Result<T, GitError> {
        let absent = || GitError::NoRepository {
            path: self.path.clone(),
        };
        let environment = Ok(self.environment.clone());
        let credentials =
            SecretCredentials::new(&self.store, &self.keys, &self.metrics, environment);
        { self.repositories.open(&self.path) }
            .and_then(|repository| repository.ok_or_else(absent))
            .and_then(|repository| work(&repository, &credentials))
    }
}
