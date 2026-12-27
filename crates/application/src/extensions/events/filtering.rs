//! Asking themes and plugins about the sitemap (specs/038-sitemaps-discovery research R4).

use std::time::Duration;

use domain::discovery::Answered as Decision;
use domain::endpoint::EndpointTable;
use domain::extension::{Ending, Event, EventName, ExtensionKind, InvocationLimits};
use domain::policy::ExtensionId;

use super::{Calling, EventBus, Hearing, Told, outcome};
use crate::extensions::outbound::{NoPlace, Origin, ServiceCaller};
use crate::extensions::{Call, ExtensionStates, Invocation, Judged, Reading, Sandbox};
use crate::proposals::{Collected, InsertionMarkup, KeptSnippets};
use crate::telemetry::Metrics;

/// Why an extension gave no answer about the sitemap that can be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unanswered {
    /// What went wrong. It has nothing of the answer.
    pub reason: String,
    /// Whether the question took more work or time than an extension may use, so that it may answer a smaller one.
    pub too_much: bool,
}

impl From<String> for Unanswered {
    fn from(reason: String) -> Self {
        Self {
            reason,
            too_much: false,
        }
    }
}

/// What runs the handlers that decide about the sitemap of a site.
pub trait Filtering {
    /// The extensions that handle `event`: the plugins in their order, and the theme last, as it is the
    /// owner's choice for how the site looks as a whole.
    fn filters(&self, event: EventName) -> Vec<ExtensionId>;

    /// What `extension` answers to `event`, which is about so many `entries`. It finds content in `reading`.
    ///
    /// # Errors
    ///
    /// [`Unanswered`].
    fn filter(
        &self,
        extension: &ExtensionId,
        event: &Event,
        entries: usize,
        reading: &impl Reading,
    ) -> Result<Decision, Unanswered>;

    /// The endpoints that are registered.
    fn endpoint_table(&self) -> &EndpointTable;
}

impl<S, T, M, X, K, C, V> Filtering for EventBus<S, T, M, X, K, C, V>
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    K: KeptSnippets,
    V: ServiceCaller,
{
    fn filters(&self, event: EventName) -> Vec<ExtensionId> {
        if self.filtering.is_none() {
            return Vec::new();
        }
        let mut filters = self.subscriptions.handlers(event).to_vec();
        filters.sort_by_key(|id| {
            let kind = self.loaded(id).map(|(_, one)| one.package.manifest().kind);
            kind == Some(ExtensionKind::Theme)
        });
        filters
    }

    fn filter(
        &self,
        extension: &ExtensionId,
        event: &Event,
        entries: usize,
        reading: &impl Reading,
    ) -> Result<Decision, Unanswered> {
        let found = self.filtering.as_ref().zip(self.loaded(extension));
        let (sandbox, extension) =
            found.ok_or_else(|| "it is not asked about the sitemap".to_owned())?;
        let name = event.name().as_str();
        let told = Told { name, label: name };
        let InvocationLimits { work, time, .. } = InvocationLimits::STANDARD;
        let call = Call::event(event.clone(), work, time);
        let calling = Calling {
            call: &call,
            message: &[],
            ended: None,
        };
        loop {
            let mut hearing = Hearing {
                sandbox,
                reading: (reading, true),
                origin: Origin::first(false),
                path: "",
                made: true,
                collected: &mut Collected::default(),
                time: None,
                trace: None,
            };
            let judge = |result: &Invocation| decision(event.name(), result, entries);
            let around = (&mut hearing, &mut NoPlace);
            let (judged, _) = self.call(told, extension, &calling, around, judge);
            self.handled(told, outcome(&judged));
            return match judged {
                Judged::Done(decision) => Ok(decision),
                Judged::Failed(ending) => Err(unanswered(&ending)),
                Judged::Quarantined { .. } => {
                    let reason = "it is in quarantine, as it failed again and again";
                    Err(reason.to_owned().into())
                }
                // There was no place for it, which is nobody's fault.
                Judged::Busy => {
                    std::thread::sleep(AGAIN);
                    continue;
                }
            };
        }
    }

    fn endpoint_table(&self) -> &EndpointTable {
        self.registered.table()
    }
}

/// How long to wait when there was no place for a handler.
const AGAIN: Duration = Duration::from_millis(10);

/// What a handler of `event`, which is about so many `entries`, decided, of which the sandbox gave `result`.
/// One that says nothing leaves all as it is.
pub(in crate::extensions) fn decision(
    event: EventName,
    result: &Invocation,
    entries: usize,
) -> Result<Decision, String> {
    let Some(answer) = &result.answer else {
        return Ok(Decision::LeaveOut(Vec::new()));
    };
    let decision = if event == EventName::SitemapAdditions {
        Decision::additions(answer)
    } else {
        Decision::about_entries(answer, entries)
    };
    decision.map_err(|problem| problem.to_string())
}

/// Why there is no answer of a handler that failed and ended so.
pub(in crate::extensions) fn unanswered(ending: &Ending) -> Unanswered {
    let reason = match ending {
        Ending::Fault { reason } | Ending::BadAnswer { reason } => reason.clone(),
        ending => format!("it {ending}"),
    };
    Unanswered {
        reason,
        too_much: matches!(ending, Ending::OutOfWork | Ending::OutOfTime),
    }
}
