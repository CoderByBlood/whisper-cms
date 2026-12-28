//! What a server that starts serves: the newest commit, or the one that it served last if the newest cannot be served
//! (specs/040-blue-green-swaps research R13).

use std::cell::Cell;

use adapter_index::{SiteIndex, SiteIndexes};
use adapter_ops::FileServed;
use application::index::{IndexError, RebuildError};
use application::live::{Failure, Step};
use application::repository::SecretCredentials;
use application::serving::{
    Branches, Earlier, IndexUse, Served, ServedStore as _, StartError, StartStep, may_return,
    start, start_at,
};
use domain::configuration::Environments;
use domain::repository::CommitId;
use serde_json::{Value, json};

use crate::announce::{Voice, refuse, refuse_start, warn};
use crate::certificate::own_lacks;
use crate::cli::ReportFormat;
use crate::follow::text;
use crate::instances::tidy;
use crate::make::{Begun, Extensions, Made, Workshop};
use crate::report::{ExitStatus, render};
use crate::repository::token_environment;
use crate::swap::{after, failed_step, has_way, not_covered, of_start, shows, withdrawn};
use crate::validate::problem_lines;

/// What is served from the start on.
pub struct Chosen {
    /// The instance.
    pub made: Made,
    /// Its index.
    pub content: SiteIndex,
    /// How that came to be.
    pub used: IndexUse,
    /// The newest commit, if it is not that one, and why.
    pub held: Option<Held>,
}

/// A commit that is not served, for this reason.
#[derive(Clone, Debug)]
pub struct Held {
    /// The commit.
    pub commit: CommitId,
    /// The reason.
    pub failure: Failure,
}

impl Held {
    /// The same as docs/schemas/serve.schema.json describes it.
    pub fn json(&self) -> Value {
        json!({
            "commit": self.commit.as_str(),
            "step": self.failure.step.as_str(),
            "reason": self.failure.reason,
        })
    }

    /// What the operator is told, while `served` is.
    fn text(&self, served: &CommitId) -> String {
        let Self { commit, failure } = self;
        let problems = failure.problems.iter();
        let problems = problems.flat_map(|invalid| &invalid.files);
        let problems = problems.flat_map(|(_, problems)| problems.iter());
        let problems: String = problems.map(problem_lines).collect();
        format!(
            "{problems}warning: the newest commit {commit} is not served: {}\n  = help: {served} is served, as \
             before; correct the newest in another commit, and check that with `whisper validate`\n",
            failure.reason
        )
    }
}

/// Where the server notes what it serves.
pub fn note(workshop: &Workshop) -> FileServed {
    FileServed::new(workshop.directory().operations())
}

/// What was noted, if it can be read.
fn noted(workshop: &Workshop) -> Option<Served> {
    note(workshop).read().unwrap_or_else(|error| {
        warn(&format!(
            "warning: which commit was served last is not known: {error}\n"
        ));
        None
    })
}

/// Makes an instance of the newest commit, or of the one that was served last, and says how it goes. What nobody uses is
/// removed.
pub fn choose(format: ReportFormat, workshop: &Workshop) -> Result<Chosen, ExitStatus> {
    let indexes = workshop.indexes();
    let noted = noted(workshop);
    // One that cannot be used is no loss: it is built again.
    let present = indexes.present().ok().flatten();
    let content = written(format, present.map_or_else(|| indexes.beside(None), Ok))?;
    let voice = Voice::Starting(format);
    let step = Cell::new(Step::Repository);
    let chosen = match newest(workshop, &content, &voice, &step) {
        Ok((begun, used)) => {
            let made = finish(format, workshop, begun, (&content, &voice))?;
            let newest = Chosen {
                made,
                content,
                used,
                held: None,
            };
            let commit = &newest.made.site.state.commit;
            if noted.as_ref().is_some_and(|noted| noted.commit == *commit) {
                newest
            } else {
                compare(workshop, &indexes, newest, noted.as_ref())
            }
        }
        Err(error) => {
            let earlier = noted.filter(|_| error.leaves_the_earlier());
            let earlier = earlier.and_then(|noted| earlier_of(workshop, &content, &noted));
            let Some(earlier) = earlier else {
                return Err(refuse_start(format, &error));
            };
            let step = failed_step(step.get(), &error);
            let held = Held {
                commit: earlier.newest.clone(),
                failure: of_start(step, *error),
            };
            warn(&held.text(&earlier.served.commit));
            let again = again(workshop, &content, earlier, &voice);
            // That it cannot be served either was said.
            let (begun, used) = again.map_err(|error| refuse_start(format, &error))?;
            let made = finish(format, workshop, begun, (&content, &voice))?;
            Chosen {
                made,
                content,
                used,
                held: Some(held),
            }
        }
    };
    written(format, indexes.take(&chosen.content))?;
    tidy(&indexes);
    Ok(chosen)
}

/// What was `done` with the indexes of the site.
fn written<T>(format: ReportFormat, done: Result<T, IndexError>) -> Result<T, ExitStatus> {
    done.map_err(|error| refuse_start(format, &StartError::Index(RebuildError::from(error))))
}

/// Does the steps of a start on the newest commit, with its index in `content`. The `step` is the one that it is at.
fn newest(
    workshop: &Workshop,
    content: &SiteIndex,
    voice: &Voice,
    step: &Cell<Step>,
) -> Result<(Begun, IndexUse), Box<StartError>> {
    let settings = &workshop.settings;
    let (store, keys) = workshop.secrets();
    let named = settings.server().environment.as_ref();
    let mut used = IndexUse::Built;
    let credentials = |environments: Option<&Environments>| {
        SecretCredentials::new(
            &store,
            &keys,
            &workshop.metrics,
            token_environment(named, environments),
        )
    };
    let begun = start(&workshop.ports(content), settings, credentials, |done| {
        watch(&done, &mut used);
        step.set(after(&done).unwrap_or(step.get()));
        voice.step(&done);
    });
    begun.map(|begun| (begun, used)).map_err(Box::new)
}

/// Keeps how the index was `used`, if that is what is `done`.
const fn watch<L, T>(done: &StartStep<'_, L, T>, used: &mut IndexUse) {
    if let StartStep::Content { index, .. } = done {
        *used = *index;
    }
}

/// Makes the instance that `begun` is, or says why not.
fn finish(
    format: ReportFormat,
    workshop: &Workshop,
    begun: Begun,
    (content, voice): (&SiteIndex, &Voice),
) -> Result<Made, ExitStatus> {
    workshop
        .finish(begun, (content, None), voice)
        .map_err(|error| {
            // The repository was read a moment ago, so it is the folder that cannot be used.
            refuse(format, "unwritable", &render(&error), &error.to_string());
            ExitStatus::CannotCreate
        })
}

/// What can be served instead of the newest commit: what was `noted`, if its branch still has it.
fn earlier_of(workshop: &Workshop, content: &SiteIndex, noted: &Served) -> Option<Earlier> {
    let settings = &workshop.settings;
    let named = settings.server().environment.as_ref();
    let opened = workshop.repository().ok().zip(settings.trusted_commit());
    opened.and_then(|(repository, trusted)| {
        let earlier = may_return(&workshop.ports(content), &repository, noted, named, trusted);
        // Then the newest is what the operator hears of.
        earlier.ok().flatten()
    })
}

/// Does the steps of a start on the `earlier` commit.
fn again(
    workshop: &Workshop,
    content: &SiteIndex,
    earlier: Earlier,
    voice: &Voice,
) -> Result<(Begun, IndexUse), Box<StartError>> {
    let trusted = workshop.settings.trusted_commit();
    let mut used = IndexUse::Built;
    let repository = { workshop.repository() }
        .map_err(StartError::Git)
        .map_err(Box::new);
    let begun = repository.and_then(|repository| {
        let of = (
            &repository,
            &earlier.environments,
            trusted,
            Branches::Settled,
        );
        let begun = start_at(&workshop.ports(content), of, earlier.served, |done| {
            watch(&done, &mut used);
            voice.step(&done);
        });
        begun.map_err(Box::new)
    });
    begun.map(|begun| (begun, used))
}

/// The `newest` one, unless what was `noted`, if anything was, shows a page or has an extension that it has not. The noted
/// one is made only if the newest has something wrong.
fn compare(
    workshop: &Workshop,
    indexes: &SiteIndexes,
    newest: Chosen,
    noted: Option<&Served>,
) -> Chosen {
    if fits(workshop, &newest.made, None).is_ok_and(|warnings| warnings.is_empty()) {
        return newest;
    }
    let earlier = noted.and_then(|noted| earlier_of(workshop, &newest.content, noted));
    let other = earlier.and_then(|earlier| {
        let voice = Voice::Running(earlier.served.commit.clone());
        let commit = earlier.newest.clone();
        let made = { indexes.following(&newest.content) }
            .map_err(text)
            .and_then(|content| {
                let begun = again(workshop, &content, earlier, &voice).map_err(text);
                let made = begun.and_then(|(begun, used)| {
                    let made = workshop
                        .finish(begun, (&content, None), &voice)
                        .map_err(text);
                    made.map(|made| (made, used))
                });
                made.map(|(made, used)| (made, used, content))
            });
        made.ok().map(|made| (commit, made))
    });
    let old = other.as_ref().map(|(_, (made, ..))| made);
    match (fits(workshop, &newest.made, old), other) {
        (Err(failure), Some((commit, (made, used, content)))) => {
            let held = Held { commit, failure };
            warn(&held.text(&made.site.state.commit));
            Chosen {
                made,
                content,
                used,
                held: Some(held),
            }
        }
        (found, _) => {
            for warning in found.unwrap_or_default() {
                warn(&warning);
            }
            newest
        }
    }
}

/// Whether the `new` instance can be served, has every extension, and shows every kind of page, as far as the `old` one can,
/// has, and shows. Gives warnings of the pages that neither shows.
fn fits(workshop: &Workshop, new: &Made, old: Option<&Made>) -> Result<Vec<String>, Failure> {
    let way = |made: &Made| {
        let way = has_way(workshop, &made.site.site)?;
        own_lacks(&way).map_or(Ok(()), |host| Err(not_covered(&host)))
    };
    // An old one that cannot be served either is no help.
    if let Err(failure) = way(new)
        && old.is_none_or(|old| way(old).is_ok())
    {
        return Err(failure);
    }
    let none = Extensions::default();
    let extensions = old.map_or(&none, |old| old.events.extensions());
    let ours = (new.events.extensions(), &new.policy);
    let (mut warnings, no_theme) = withdrawn(extensions, ours, &new.site.site)?;
    if !no_theme {
        warnings.extend(shows(&new.site, old.map(|old| &old.site))?);
    }
    Ok(warnings)
}
