//! Making another instance beside the present one, when a commit brings another configuration
//! (specs/040-blue-green-swaps research R5, R8).

use std::cell::Cell;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SendError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use adapter_http::ServingCertificates;
use adapter_index::SiteIndex;
use application::certificates::CertificateUse as _;
use application::extensions::RefusedPackage;
use application::live::{Failure, Step};
use application::serving::{
    Branches, IndexUse, StartError, StartStep, dropped, next_to_serve, samples, start_at, try_pages,
};
use application::visibility::Visitors;
use domain::configuration::SiteConfiguration;
use domain::policy::PolicySet;
use domain::repository::CommitId;
use domain::serving_way::ServingWay;
use jiff::Timestamp;

use crate::announce::{Voice, damage, warning_text, way_text};
use crate::follow::text;
use crate::instances::{Manned, tidy};
use crate::make::{Bus, Extensions, Site, Workshop};

/// What a new instance is made of.
pub struct Order {
    /// Makes it.
    pub workshop: Arc<Workshop>,
    /// The verified commit that brings another configuration.
    pub commit: CommitId,
    /// The commit that is trusted without a signature.
    pub trusted: CommitId,
    /// What runs the plugins of the present instance, which nothing of this changes.
    pub present: Arc<Bus>,
    /// Its site.
    pub site: Arc<Site>,
    /// Its index.
    pub content: Arc<SiteIndex>,
    /// The certificate in use.
    pub certificates: ServingCertificates,
}

/// An instance that is ready.
pub struct New {
    /// It, with its threads.
    pub manned: Manned,
    /// Its index.
    pub content: Arc<SiteIndex>,
    /// How that came to be.
    pub used: IndexUse,
    /// Decides about the commits that come next.
    pub policy: PolicySet,
}

/// What the thread that makes an instance says.
enum Said {
    /// It is at this step.
    At(Step),
    /// It is done.
    Done(Box<Result<New, Failure>>),
}

/// Makes instances, one at a time.
#[derive(Default)]
pub struct Maker {
    /// The thread of the last one, unless it said how that ended.
    last: Option<JoinHandle<()>>,
}

impl Maker {
    /// Whether one that took too long is still being made. Nothing comes of that.
    pub fn is_busy(&self) -> bool {
        self.last.as_ref().is_some_and(|last| !last.is_finished())
    }

    /// Makes the instance of `order`, on a thread of its own. It may take `at_most` so long. Blocks.
    pub fn make(&mut self, order: Order, at_most: Duration) -> Result<New, Failure> {
        let work = move |say: Sender<Said>| {
            let indexes = order.workshop.indexes();
            let made = order.make(&|step| drop(say.send(Said::At(step))));
            if made.is_err() {
                tidy(&indexes);
            }
            // Nobody waits any more.
            if let Err(SendError(Said::Done(made))) = say.send(Said::Done(Box::new(made)))
                && let Ok(new) = *made
            {
                new.give_up();
                tidy(&indexes);
            }
        };
        self.wait_for(work, at_most)
    }

    /// Has a thread do the `work`, and waits for what it says. A thread that ends without a result had a fault.
    fn wait_for(
        &mut self,
        work: impl FnOnce(Sender<Said>) + Send + 'static,
        at_most: Duration,
    ) -> Result<New, Failure> {
        let until = Instant::now() + at_most;
        let (say, said) = channel();
        self.last = Some(thread::spawn(move || work(say)));
        self.hear(&said, (until, at_most))
    }

    /// Waits for what the thread says until `until`, which is `at_most` so long.
    fn hear(
        &mut self,
        said: &Receiver<Said>,
        (until, at_most): (Instant, Duration),
    ) -> Result<New, Failure> {
        let mut step = Step::Repository;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let reason = match said.recv_timeout(left) {
                Ok(Said::At(next)) => {
                    step = next;
                    continue;
                }
                Ok(Said::Done(made)) => {
                    // The thread has nothing left to do, but may end only after the next commit is there.
                    self.last = None;
                    return *made;
                }
                Err(RecvTimeoutError::Timeout) => {
                    format!("it took longer than {} seconds", at_most.as_secs_f64())
                }
                Err(RecvTimeoutError::Disconnected) => {
                    "WhisperCMS has a fault, which the log tells more of".to_owned()
                }
            };
            return Err(Failure::new(step, reason, true));
        }
    }
}

/// What is told when the thread that makes an instance ends by a fault, for the self-test: nothing else brings one about.
pub fn told_of_a_fault() -> Option<Failure> {
    Maker::default()
        .wait_for(drop, Duration::from_mins(1))
        .err()
}

impl New {
    /// Ends it without a visitor.
    pub fn give_up(self) {
        self.manned.give_up();
    }
}

/// The failure of the steps of a start.
pub fn of_start(step: Step, error: StartError) -> Failure {
    let more = match &error {
        StartError::Damaged(report) => Some(damage(report)),
        _ => None,
    };
    let failure = Failure::of(step, error);
    Failure {
        reason: more.map_or(failure.reason, |more| one_line(&more)),
        ..failure
    }
}

/// `text` for the log.
fn one_line(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines.join("; ")
}

/// The step at which this `error` came, when the last that is known to have begun is `step`: the configuration is also read
/// to find the environments.
pub const fn failed_step(step: Step, error: &StartError) -> Step {
    match (step, error) {
        (Step::Repository, StartError::Configuration(_)) => Step::Configuration,
        _ => step,
    }
}

/// What a commit withdraws: warnings that say so, and whether the theme that its site names is among it.
pub type Withdrawn = (Vec<String>, bool);

/// What the commit of the `new` extensions, with its `policy` and its `site`, withdraws of the `old` ones.
///
/// # Errors
///
/// The first extension that is refused in it for another reason, and was not before.
pub fn withdrawn(
    old: &Extensions,
    (new, policy): (&Extensions, &PolicySet),
    site: &SiteConfiguration,
) -> Result<Withdrawn, Failure> {
    let dropped = dropped(old, (new, policy));
    if let Some(refused) = dropped.failed.first() {
        let (place, reason) = (&refused.place, &refused.reason);
        let reason = format!("`{place}` is refused, and was not before: {reason}");
        return Err(Failure {
            problems: Some(refused.problems.clone()),
            ..Failure::new(Step::Extensions, reason, false)
        });
    }
    let theme = site.theme().is_some_and(|theme| dropped.withdraws(theme));
    let warning = |refused: &&RefusedPackage| {
        let (place, reason) = (&refused.place, refused.reason);
        format!(
            "warning: `{place}` is no longer in force, as the policy of the site does not allow it any more \
             ({reason})\n"
        )
    };
    Ok((dropped.withdrawn.iter().map(warning).collect(), theme))
}

/// Nothing, unless the server cannot serve a `site` with this base address in the way that its settings say.
///
/// # Errors
///
/// Why it cannot.
pub fn has_way(workshop: &Workshop, site: &SiteConfiguration) -> Result<ServingWay, Failure> {
    ServingWay::of(workshop.settings.server(), site.base_address())
        .map_err(|problems| Failure::new(Step::Certificate, way_text(&problems), false))
}

/// The failure of a site whose `host` the certificate is not for.
pub fn not_covered(host: &str) -> Failure {
    let reason = format!(
        "the certificate is not for `{host}`; have your own issued for it too, or start the server again to obtain one"
    );
    Failure::new(Step::Certificate, reason, true)
}

/// Has the `new` site show one page of each kind that the `old` one shows, if there is one. Gives warnings of those that
/// neither shows.
///
/// # Errors
///
/// The first that only the old one shows.
pub fn shows(new: &Site, old: Option<&Site>) -> Result<Vec<String>, Failure> {
    let moment = Timestamp::now();
    let of = |site: &Site| samples(&Visitors::new(&site.index, moment), &site.site);
    let read = of(new).and_then(|ours| {
        let theirs = old.map_or(Ok(Vec::new()), of);
        theirs.map(|theirs| (ours, theirs))
    });
    let read = read.map_err(text).map_err(passing(Step::Pages));
    read.and_then(|(ours, theirs)| {
        let tried = try_pages((new, &ours), (old.unwrap_or(new), &theirs), moment);
        let warning = |unshown| format!("warning: {unshown}, and was not before either\n");
        tried
            .map(|neither| neither.into_iter().map(warning).collect())
            .map_err(|unshown| Failure::new(Step::Pages, unshown.to_string(), unshown.passing))
    })
}

/// The failure at `step` for a reason that can pass.
fn passing(step: Step) -> impl FnOnce(String) -> Failure {
    move |reason| Failure::new(step, reason, true)
}

/// The step that follows once `done` is.
pub const fn after<L, T>(done: &StartStep<'_, L, T>) -> Option<Step> {
    match done {
        StartStep::Repository { .. } => Some(Step::Integrity),
        StartStep::Integrity => Some(Step::Configuration),
        StartStep::Configuration => Some(Step::Extensions),
        StartStep::Theme { .. } => Some(Step::Content),
        StartStep::Extensions(_) | StartStep::Content { .. } | StartStep::Warning(_) => None,
    }
}

impl Order {
    /// Does each step, which it says before.
    fn make(self, say: &impl Fn(Step)) -> Result<New, Failure> {
        let workshop = &self.workshop;
        let indexes = workshop.indexes();
        // What is not to be built again is brought to the commit. A copy that cannot be made is no loss.
        let content = { indexes.following(&self.content) }
            .map_err(text)
            .map_err(passing(Step::Content))?;
        let ports = workshop.ports(&content);
        let repository = { workshop.repository() }
            .map_err(StartError::Git)
            .map_err(Box::new);
        let (environment, environments) =
            (&self.site.state.environment, self.site.site.environments());
        let branch = environments.branch(environment.as_str());
        let present = (environment, branch);
        let next = repository.and_then(|repository| {
            let next = next_to_serve(&ports, &repository, present, &self.commit, &self.trusted);
            next.map(|next| (repository, next)).map_err(Box::new)
        });
        let (repository, (served, environments, warning)) =
            next.map_err(|error| of_start(failed_step(Step::Repository, &error), *error))?;
        let voice = Voice::Running(served.commit.clone());
        if let Some(warning) = &warning {
            voice.warn(&warning_text(warning));
        }
        let step = Cell::new(Step::Repository);
        let go_to = |next| {
            step.set(next);
            say(next);
        };
        let mut used = IndexUse::Built;
        let of = (
            &repository,
            &environments,
            Some(&self.trusted),
            Branches::Followed,
        );
        let begun = start_at(&ports, of, served, |done| {
            voice.step(&done);
            if let StartStep::Content { index, .. } = done {
                used = index;
            }
            after(&done).into_iter().for_each(go_to);
        })
        .map_err(|error| of_start(step.get(), error))?;
        let extensions = (&begun.extensions, &begun.policy.set);
        let (gone, no_theme) = withdrawn(self.present.extensions(), extensions, &begun.site)?;
        let own = workshop.settings.server();
        go_to(Step::Certificate);
        let way = has_way(workshop, &begun.site)?;
        // Without another host, a certificate that is still to come is no reason to wait.
        let host = |site: &SiteConfiguration| site.base_address().host().to_owned();
        if let ServingWay::Encrypted { hosts, .. } = &way
            && host(&begun.site) != host(&self.site.site)
            && let Some(host) = self.certificates.lacks(hosts)
        {
            return Err(not_covered(&host));
        }
        let made = workshop.finish(begun, (&content, Some(&self.site)), &voice);
        let made = made.map_err(text).map_err(passing(Step::Content));
        made.and_then(|made| {
            go_to(Step::Started);
            let hosts = own.additional_hosts.clone();
            let mut manned = Manned::new((made.site, made.events), &content, hosts);
            go_to(Step::Sitemap);
            let reason = "the sitemap cannot be written; the log says why";
            let written = manned.write_sitemap().then_some(()).ok_or(reason);
            let written = written.map_err(text).map_err(passing(Step::Sitemap));
            let shown = written.and_then(|()| {
                go_to(Step::Pages);
                // Without its theme the site has the built-in pages, which is what the commit is for.
                if no_theme {
                    Ok(Vec::new())
                } else {
                    shows(&manned.live().present(), Some(&self.site))
                }
            });
            match shown {
                Ok(warnings) => {
                    { gone.iter().chain(&warnings) }.for_each(|warning| voice.warn(warning));
                }
                Err(failure) => {
                    manned.give_up();
                    return Err(failure);
                }
            }
            Ok(New {
                manned,
                content: Arc::new(content),
                used,
                policy: made.policy,
            })
        })
    }
}
