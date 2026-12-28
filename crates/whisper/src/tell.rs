//! The thread that tells plugins what visitors find different (specs/039-live-content-updates research R13, R14).

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use adapter_config::{DocumentFrontMatter, TomlFiles};
use adapter_git::GixRepositories;
use adapter_index::SiteIndex;
use adapter_markup::Markdown;
use adapter_ops::FileTold;
use adapter_policy::CedarEngine;
use adapter_sandbox::WasmSandbox;
use adapter_signing::SshSignatures;
use adapter_telemetry::OtelMetrics;
use adapter_templates::Templates;
use adapter_wasm::WasmModules;
use application::content::Formats;
use application::index::{ContentIndex, IndexError};
use application::live::{Before, Published, Told, ToldStore as _, changes};
use application::repository::{GitError, SiteRepositories as _};
use application::serving::{Answers as _, Current as _, FormerSite, StartPorts, former_site};
use application::telemetry::{Label, Metrics as _, catalogue};
use domain::configuration::SiteDirectory;
use domain::repository::CommitId;
use jiff::Timestamp;

use crate::follow::{LiveSite, text, warn_of};
use crate::serve::{Bus, Index, Site};

/// What the thread needs.
pub struct Teller {
    /// What visitors get.
    pub site: LiveSite,
    /// Tells the plugins.
    pub events: Arc<Bus>,
    /// Where the site is.
    pub directory: SiteDirectory,
    /// Opens its repository.
    pub repositories: GixRepositories,
    /// It looks at the clock at least this often.
    pub minute: Duration,
    /// Counts.
    pub metrics: OtelMetrics,
}

/// What the plugins know: the site that they were told of last, at which moment.
struct Known {
    site: Arc<Site>,
    moment: Timestamp,
}

impl Teller {
    /// Tells what changed since the last start, and then what changes, until the process ends. Neither a visitor nor a
    /// commit waits for it: what changes meanwhile is told as one.
    pub fn start(self) {
        // What is served later is news.
        let site = self.site.now();
        thread::spawn(move || {
            let mut known = self.begin(site);
            loop {
                known = self.wait(&known);
            }
        });
    }

    /// Tells what `site` has that the state that is noted had not.
    fn begin(&self, site: Arc<Site>) -> Known {
        let moment = Timestamp::now();
        let state = &site.state;
        // It is there if a server ended while it compared.
        self.forget();
        let noted = self.note().read().unwrap_or_else(|error| {
            let reason = error.to_string();
            tracing::warn!(reason, "plugins are not told what changed before the start");
            None
        });
        // Nobody is told later of what came before a plugin did.
        let noted = noted.filter(|_| self.events.follows_content());
        match Before::of(noted, &state.environment, &state.commit) {
            Before::Nothing => {}
            Before::Same(earlier) => self.tell(&site.published(earlier), (&site, moment), true),
            Before::Other(commit, earlier) => {
                match self.former(&commit) {
                    Ok(former) => {
                        self.tell(
                            &former.published(&Markdown, earlier),
                            (&site, moment),
                            false,
                        );
                    }
                    Err(reason) => {
                        tracing::warn!(
                            %commit,
                            reason,
                            "plugins are not told what changed before the start"
                        );
                    }
                }
                self.forget();
            }
        }
        self.noted(Known { site, moment })
    }

    /// Waits until there may be something new, and tells it to those who have `known` what was before.
    fn wait(&self, known: &Known) -> Known {
        let next = known.site.index.next_change(known.moment).ok().flatten();
        let until = |next: Timestamp| next.duration_since(Timestamp::now());
        let pause = next
            .map(until)
            .map(|pause| Duration::try_from(pause).unwrap_or_default());
        // Not longer than this, as the clock can be set.
        let pause = pause.unwrap_or(self.minute).min(self.minute);
        self.site.wait(&known.site, Instant::now() + pause);
        let (site, moment) = (self.site.now(), Timestamp::now());
        let same = site.state.commit == known.site.state.commit;
        if same && next.is_none_or(|next| next > moment) {
            // The index may be another one, after it was tidied.
            return Known {
                site,
                moment: known.moment,
            };
        }
        if self.events.follows_content() {
            self.tell(&known.site.published(known.moment), (&site, moment), true);
        }
        self.noted(Known { site, moment })
    }

    /// Tells plugins what visitors find different in `site` at `moment` from `before`, which has the same configuration
    /// if they are `alike`.
    fn tell<I: ContentIndex>(
        &self,
        before: &Published<'_, I, Markdown>,
        (site, moment): (&Site, Timestamp),
        alike: bool,
    ) {
        let _span = tracing::info_span!("whisper.live.tell", commit = %site.state.commit).entered();
        let found = changes(before, &site.published(moment), alike);
        let count = found.as_ref().map_or(1, Vec::len);
        let outcome = found.as_ref().map_or("failed", |_| "told");
        let told: Result<usize, IndexError> =
            found.map(|changes| self.events.changed(&changes, &site.reading(None, moment)));
        if told == Ok(0) {
            return;
        }
        let told = told.map(|events| {
            tracing::info!(
                commit = %site.state.commit,
                items = count,
                events,
                "plugins were told of changed content"
            );
        });
        warn_of(told, "plugins are not told of changed content");
        let count = u64::try_from(count).unwrap_or(u64::MAX);
        let outcome = Label::new("outcome", outcome);
        self.metrics
            .add(&catalogue::LIVE_CHANGES_TOLD, count, &[outcome]);
    }

    /// Notes that what is `known` was told.
    fn noted(&self, known: Known) -> Known {
        let state = &known.site.state;
        let written = self.note().write(&Told {
            environment: state.environment.clone(),
            commit: state.commit.clone(),
            moment: known.moment,
        });
        warn_of(
            written,
            "plugins may be told the same again after a restart",
        );
        known
    }

    fn note(&self) -> FileTold {
        FileTold::new(self.directory.operations())
    }

    /// Where the content of a former commit is while it is compared.
    fn store(&self) -> SiteIndex {
        SiteIndex::new(self.directory.former_index())
    }

    /// Removes that content.
    fn forget(&self) {
        let removed = self.store().remove();
        warn_of(removed, "the content of a former commit stays for now");
    }

    /// The content of `commit`, with its own configuration.
    fn former(&self, commit: &CommitId) -> Result<FormerSite<Index>, String> {
        let path = self.directory.repository();
        let opened = self.repositories.open(&path);
        let repository = opened.and_then(|there| there.ok_or(GitError::NoRepository { path }));
        let ports = StartPorts {
            repositories: &self.repositories,
            verifier: &SshSignatures,
            files: &TomlFiles,
            engine: &CedarEngine,
            formats: Formats {
                front_matter: &DocumentFrontMatter,
                markup: &Markdown,
            },
            modules: &WasmModules::default(),
            sandbox: &WasmSandbox::default(),
            store: &self.store(),
            metrics: &self.metrics,
            templates: &Templates,
        };
        { repository.map_err(text) }
            .and_then(|repository| former_site(&ports, &repository, commit).map_err(text))
    }
}
