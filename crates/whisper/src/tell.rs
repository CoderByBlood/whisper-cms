//! The thread that tells plugins what visitors find different (specs/039-live-content-updates research R13, R14).

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use adapter_index::SiteIndex;
use adapter_markup::Markdown;
use adapter_ops::FileTold;
use application::index::{ContentIndex, IndexError};
use application::live::{Before, Published, Told, ToldStore as _, changes};
use application::serving::{Answers as _, Current as _, FormerSite, former_site};
use application::telemetry::{Label, Metrics as _, catalogue};
use domain::repository::CommitId;
use jiff::Timestamp;

use crate::follow::{LiveSite, text, warn_of};
use crate::instances::{Answering, Instances};
use crate::make::{Bus, Index, Site, Workshop};

/// What the thread needs.
pub struct Teller {
    /// What visitors get, and whose plugins are told.
    pub instances: Arc<Instances>,
    /// Reads what was served before the start.
    pub workshop: Arc<Workshop>,
    /// It looks at the clock at least this often.
    pub minute: Duration,
}

/// What the plugins of an instance know: the site that they were told of last, at which moment.
struct Known {
    /// Tells them.
    events: Arc<Bus>,
    /// What visitors get of that instance.
    live: LiveSite,
    site: Arc<Site>,
    moment: Timestamp,
}

impl Known {
    /// What those of `instance` know at this `moment`, if nothing is news to them. It keeps no instance from ending.
    fn of(instance: &Answering, moment: Timestamp) -> Self {
        Self {
            events: Arc::clone(instance.phases()),
            live: instance.answers().clone(),
            site: instance.answers().now(),
            moment,
        }
    }
}

impl Teller {
    /// Tells what changed since the last start, and then what changes, also with another instance, until the process ends.
    /// Neither a visitor nor a commit waits for it: what changes meanwhile is told as one.
    pub fn start(self) {
        // What is served later is news.
        let first = Known::of(&self.instances.live().present(), Timestamp::now());
        thread::spawn(move || {
            let mut known = self.begin(first);
            loop {
                let next = self.wait(&known);
                let former = !Arc::ptr_eq(&next.events, &known.events);
                known = next;
                if former {
                    // This may have been the last that held the content of the former instance.
                    self.forget();
                }
            }
        });
    }

    /// Tells what the `first` instance has that the state that is noted had not.
    fn begin(&self, first: Known) -> Known {
        let state = &first.site.state;
        let noted = self.note().read().unwrap_or_else(|error| {
            let reason = error.to_string();
            tracing::warn!(reason, "plugins are not told what changed before the start");
            None
        });
        // Nobody is told later of what came before a plugin did.
        let noted = noted.filter(|_| first.events.follows_content());
        match Before::of(noted, &state.environment, &state.commit) {
            Before::Nothing => {}
            Before::Same(earlier) => self.tell(&first.site.published(earlier), &first, true),
            Before::Other(commit, earlier) => {
                match self.former(&commit) {
                    Ok((_held, former)) => {
                        self.tell(&former.published(&Markdown, earlier), &first, false);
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
        self.noted(first)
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
        known.live.wait(&known.site, Instant::now() + pause);
        let now = Known::of(&self.instances.live().present(), Timestamp::now());
        let alike = Arc::ptr_eq(&now.events, &known.events);
        let same = alike && now.site.state.commit == known.site.state.commit;
        if same && next.is_none_or(|next| next > now.moment) {
            // The index may be another one, after it was tidied.
            return Known {
                moment: known.moment,
                ..now
            };
        }
        if now.events.follows_content() {
            // Another instance has another configuration.
            self.tell(&known.site.published(known.moment), &now, alike);
        }
        self.noted(now)
    }

    /// Tells plugins what visitors find different `now` from `before`, which has the same configuration if they are
    /// `alike`.
    fn tell<I: ContentIndex>(&self, before: &Published<'_, I, Markdown>, now: &Known, alike: bool) {
        let Known {
            events,
            site,
            moment,
            ..
        } = now;
        let _span = tracing::info_span!("whisper.live.tell", commit = %site.state.commit).entered();
        let found = changes(before, &site.published(*moment), alike);
        let count = found.as_ref().map_or(1, Vec::len);
        let outcome = found.as_ref().map_or("failed", |_| "told");
        let told: Result<usize, IndexError> =
            found.map(|changes| events.changed(&changes, &site.reading(None, *moment)));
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
        let metrics = &self.workshop.metrics;
        metrics.add(&catalogue::LIVE_CHANGES_TOLD, count, &[outcome]);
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
        FileTold::new(self.workshop.directory().operations())
    }

    /// Removes the content of a former commit, which nobody uses any more.
    fn forget(&self) {
        let removed = self.workshop.indexes().tidy();
        warn_of(removed, "the content of a former commit stays for now");
    }

    /// The content of `commit`, with its own configuration, and what keeps its folder there.
    fn former(&self, commit: &CommitId) -> Result<(SiteIndex, FormerSite<Index>), String> {
        let store = { self.workshop.indexes() }.beside(None).map_err(text);
        store.and_then(|store| {
            let repository = self.workshop.repository().map_err(text);
            let former = repository.and_then(|repository| {
                former_site(&self.workshop.ports(&store), &repository, commit).map_err(text)
            });
            former.map(|former| (store, former))
        })
    }
}
