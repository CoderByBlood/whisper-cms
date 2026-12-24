//! Whether the plugins that listen to events of others fit those that emit them
//! (specs/081-plugin-events research R4, contracts/configuration.md, *Site checks*). The start of a
//! server, `whisper validate`, and an install decide alike.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use domain::extension::{Access, Capability, ExtensionKind, Manifest, Need, PackagePath};
use domain::plugin_event::{EventShape, LocalEventName, Mismatch, PluginEventName};
use domain::policy::{ExtensionId, PolicySet};

use super::contents::at;
use super::{CheckedPackage, InstalledExtensions, Notice, NoticeCode};
use crate::configuration::walk::suggestion;
use crate::configuration::{Problem, ProblemCode};

/// A subscription to an event of another plugin that does not fit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfit {
    /// The plugin that listens.
    pub subscriber: ExtensionId,
    /// The event, with the plugin that would emit it.
    pub event: PluginEventName,
    /// Whether the subscriber can do without it: if not, it is not loaded.
    pub need: Need,
    /// Everything that does not fit; never empty.
    pub why: Vec<Mismatch>,
    /// An event of the same plugin with a close name, if it has none of this name.
    pub close: Option<LocalEventName>,
}

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (needs, so) = match self.need {
            Need::Required => ("needs", "is not loaded"),
            Need::Optional => ("can use", "runs without it"),
        };
        let why: Vec<_> = self.why.iter().map(ToString::to_string).collect();
        write!(
            f,
            "the plugin `{}` {needs} the event `{}`, and {so}: {}",
            self.subscriber,
            self.event,
            why.join("; ")
        )
    }
}

impl Unfit {
    /// What can be done about it.
    #[must_use]
    pub fn help(&self) -> String {
        let emitter = self.event.emitter();
        match &self.close {
            Some(close) => format!("did you mean `{emitter}:{close}`?"),
            None if self.why.contains(&Mismatch::NoEmitter) => {
                format!("install `{emitter}`, and make sure that it has no problem of its own")
            }
            None => format!(
                "install versions of `{emitter}` and `{}` that fit each other",
                self.subscriber
            ),
        }
    }

    /// The problem that it is in the manifest `file` of the subscriber, which requires the event.
    pub(super) fn problem(&self, file: &Path) -> Problem {
        Problem::new(ProblemCode::EventsNotMatched, file, self.to_string())
            .setting(format!("listens.\"{}\"", self.event))
            .help(Some(self.help()))
    }

    /// The notice that it is where it keeps nothing from working.
    fn notice(&self, file: PathBuf) -> Notice {
        Notice {
            code: match self.need {
                Need::Required => NoticeCode::EventsNotMatched,
                Need::Optional => NoticeCode::EventsLeftOut,
            },
            file,
            message: self.to_string(),
            help: self.help(),
        }
    }
}

/// Which plugins can be loaded together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    /// Those that cannot, as an event that they require does not fit.
    pub without: BTreeSet<ExtensionId>,
    /// Every subscription that does not fit, in the order of the subscribers and the events.
    pub unfit: Vec<Unfit>,
}

/// Finds the greatest set of the plugins with these `manifests` in which every required subscription
/// fits: begins with all, and leaves out each that lacks an event, until none does. The order of
/// `manifests` changes nothing, and plugins that need each other stay together.
#[must_use]
pub fn settle<'a>(manifests: impl IntoIterator<Item = &'a Manifest>) -> Settled {
    let plugins = manifests
        .into_iter()
        .filter(|manifest| manifest.kind == ExtensionKind::Plugin);
    let mut left: BTreeMap<_, _> = plugins.map(|one| (one.id().clone(), one)).collect();
    let mut settled = Settled::default();
    loop {
        let found = left.values().flat_map(|one| unfit(one, &left));
        let found: Vec<_> = found.collect();
        let requires = found.iter().filter(|one| one.need == Need::Required);
        let lacking: BTreeSet<_> = requires.map(|one| one.subscriber.clone()).collect();
        if lacking.is_empty() {
            settled.unfit.extend(found);
            break;
        }
        let gone = |one: &Unfit| lacking.contains(&one.subscriber);
        settled.unfit.extend(found.into_iter().filter(gone));
        left.retain(|id, _| !lacking.contains(id));
        settled.without.extend(lacking);
    }
    let place = |one: &Unfit| (one.subscriber.clone(), one.event.clone());
    settled.unfit.sort_by_key(place);
    settled
}

/// The subscriptions of `subscriber` that do not fit what is `left`.
fn unfit(subscriber: &Manifest, left: &BTreeMap<ExtensionId, &Manifest>) -> Vec<Unfit> {
    let listens = subscriber.listens.iter();
    listens
        .filter_map(|(event, subscription)| {
            let emitter = left.get(event.emitter());
            let why = fit(event, &subscription.shape, emitter.copied()).err()?;
            let names = emitter.into_iter().flat_map(|one| one.emits.keys());
            let close = why
                .contains(&Mismatch::NoEvent)
                .then(|| suggestion(event.event().as_str(), names.map(LocalEventName::as_str)))
                .flatten();
            Some(Unfit {
                subscriber: subscriber.id().clone(),
                event: event.clone(),
                need: subscription.need,
                why,
                close: close.and_then(|name| LocalEventName::new(name).ok()),
            })
        })
        .collect()
}

/// Whether `emitter` declares `event` with what `shape` uses of it.
fn fit(
    event: &PluginEventName,
    shape: &EventShape,
    emitter: Option<&Manifest>,
) -> Result<(), Vec<Mismatch>> {
    let emitter = emitter.ok_or_else(|| vec![Mismatch::NoEmitter])?;
    let declared = emitter.emits.get(event.event());
    let declared = declared.ok_or_else(|| vec![Mismatch::NoEvent])?;
    shape.fits(&declared.shape)
}

/// Compares the packages `installed` below `top`, the site's folder `extensions`, that a server
/// would load by `policy`: the problems are required events that do not fit, for which it would not
/// load the subscriber.
#[must_use]
pub fn review_events(
    installed: &InstalledExtensions,
    top: &Path,
    policy: &PolicySet,
) -> (Vec<Problem>, Vec<Notice>) {
    let site = Site::of(installed, top, policy);
    let (required, optional): (Vec<_>, Vec<_>) = site
        .settled
        .unfit
        .iter()
        .partition(|one| one.need == Need::Required);
    let problems = required
        .iter()
        .map(|one| one.problem(&site.file(&one.subscriber)));
    let left_out = optional
        .iter()
        .map(|one| one.notice(site.file(&one.subscriber)));
    let unsent = site.never_emitted().map(|(_, notice)| notice);
    let unobserved = site.not_observed().map(|(_, notice)| notice);
    let notices = left_out.chain(unsent).chain(unobserved);
    (problems.collect(), notices.collect())
}

/// What there is to say about the events between the plugin `id`, which was just `installed`, and the
/// others: those it listens to, and those of its own that others listen to. Whether they fit is said of
/// plugins that lack a grant too, as most do when they are installed. Nothing of this keeps it from being
/// installed, so that plugins can be installed in any order.
pub(super) fn events_of_installed(
    installed: &InstalledExtensions,
    top: &Path,
    policy: &PolicySet,
    id: &ExtensionId,
) -> Vec<Notice> {
    let site = Site::of(installed, top, policy);
    let all = settle(installed.loaded.iter().map(CheckedPackage::manifest));
    let unfit = all.unfit.iter().map(|one| {
        let between = [&one.subscriber, one.event.emitter()];
        (between, one.notice(site.file(&one.subscriber)))
    });
    let unsent = site
        .never_emitted()
        .map(|((one, event), notice)| ([one, event.emitter()], notice));
    let unobserved = site
        .not_observed()
        .map(|(one, notice)| ([one, one], notice));
    let all = unfit.chain(unsent).chain(unobserved);
    all.filter(|(between, _)| between.contains(&id))
        .map(|(_, notice)| notice)
        .collect()
}

/// The plugins of a site that have all that they require of the policy, and how they fit.
struct Site<'a> {
    top: &'a Path,
    policy: &'a PolicySet,
    manifests: Vec<&'a Manifest>,
    settled: Settled,
}

impl<'a> Site<'a> {
    fn of(installed: &'a InstalledExtensions, top: &'a Path, policy: &'a PolicySet) -> Self {
        let manifests = installed.loaded.iter().map(CheckedPackage::manifest);
        let manifests: Vec<_> = manifests
            .filter(|one| Access::decide(&one.capabilities, &policy.granted(one.id())).is_ok())
            .collect();
        Self {
            top,
            policy,
            settled: settle(manifests.iter().copied()),
            manifests,
        }
    }

    /// The manifest of the package `id`.
    fn file(&self, id: &ExtensionId) -> PathBuf {
        let folder = self.top.join(id.publisher().as_str());
        at(&folder.join(id.name().as_str()), PackagePath::MANIFEST)
    }

    /// The subscriptions that fit, and never get anything, as the emitter may not emit.
    fn never_emitted(
        &self,
    ) -> impl Iterator<Item = ((&'a ExtensionId, &'a PluginEventName), Notice)> {
        let silent = self.manifests.iter().filter(|one| {
            let granted = self.policy.granted(one.id());
            !one.emits.is_empty() && !granted.contains(&Capability::EmitEvents)
        });
        let silent: BTreeSet<_> = silent.map(|one| one.id()).collect();
        let listens = self.manifests.iter().flat_map(|one| {
            let events = one.listens.keys();
            events.map(|event| (one.id(), event))
        });
        listens.filter_map(move |(id, event)| {
            let emitter = event.emitter();
            let fits = |one: &Unfit| one.subscriber != *id || one.event != *event;
            (silent.contains(emitter) && self.settled.unfit.iter().all(fits)).then(|| {
                let notice = Notice {
                    code: NoticeCode::NeverEmitted,
                    file: self.file(id),
                    message: format!(
                        "the plugin `{id}` listens to `{event}`, which is never sent, as the policy \
                         does not grant `{emitter}` the capability `{}`",
                        Capability::EmitEvents
                    ),
                    help: format!(
                        "add `{}` to `[grants.\"{emitter}\"]` in the policy, if you want to allow \
                         it",
                        Capability::EmitEvents
                    ),
                };
                ((id, event), notice)
            })
        })
    }

    /// The plugins that hear nothing of requests.
    fn not_observed(&self) -> impl Iterator<Item = (&'a ExtensionId, Notice)> {
        let all = self.manifests.iter();
        all.filter_map(|one| {
            let notice = requests_not_observed(one, &self.file(one.id()), Some(self.policy));
            notice.map(|notice| (one.id(), notice))
        })
    }
}

/// The notice that the plugin of `manifest`, which is in `file`, hears nothing of what others emit
/// during visitors' requests: it listens to them, and `policy` does not grant it `observe-requests`,
/// or, without a policy, it does not request that.
#[must_use]
pub fn requests_not_observed(
    manifest: &Manifest,
    file: &Path,
    policy: Option<&PolicySet>,
) -> Option<Notice> {
    let (id, needed) = (manifest.id(), Capability::ObserveRequests);
    let requested = manifest.capabilities.contains_key(&needed);
    let granted = policy.is_none_or(|policy| policy.granted(id).contains(&needed));
    if manifest.listens.is_empty() || (requested && granted) {
        return None;
    }
    let (why, help) = if requested {
        (
            "the policy does not grant it",
            format!("add it to `[grants.\"{id}\"]` in the policy, if you want to allow it"),
        )
    } else {
        (
            "it does not request it",
            "request it in the manifest, if the plugin is to be told of more".to_owned(),
        )
    };
    Some(Notice {
        code: NoticeCode::RequestsNotObserved,
        file: file.to_owned(),
        message: format!(
            "the plugin `{id}` gets from other plugins only what they send while the server starts \
             or stops: the rest is about visitors' requests and needs `{needed}`, and {why}"
        ),
        help,
    })
}
