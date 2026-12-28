//! The sitemap of the site of a test: the one extension is asked as a server asks it
//! (specs/038-sitemaps-discovery contracts/sdk.md, *Test files*). An address that it adds may be a page of its own
//! routes or one of its own endpoints, as nothing else is there.

use std::collections::BTreeSet;

use domain::content::ContentId;
use domain::discovery::{Answered, NotAdded};
use domain::endpoint::EndpointTable;
use domain::extension::trial::{Outcome, SitemapChanges, StepResult};
use domain::extension::{Event, EventName, InvocationLimits};
use domain::policy::ExtensionId;
use jiff::Timestamp;

use super::super::events::{decision, unanswered};
use super::super::outbound::Origin;
use super::super::{
    Call, ExtensionStates, Invocable, Invocation, InvokePorts, Judged, LookupRefusal, Reading,
    Sandbox, Unanswered,
};
use super::services::{Handled, Played, Script, add};
use super::{Running, TrialPorts, TrialSite, failed, request, result, unread};
use crate::content::{Asked, ShownItems, look_up_for_plugin};
use crate::discovery::{Pass, SitemapFilters, addable, decide};
use crate::index::{ContentIndex, IndexError};
use crate::markup::ContentMarkup;
use crate::places::{Alone, Places as _};
use crate::proposals::{Collector, InsertionMarkup, KeptSnippets};
use crate::serving::{AboutSite, RenderedItems};
use crate::shared::Shared;
use crate::telemetry::Metrics;
use crate::visibility::Visitors;

/// What an extension reads while it is asked about entries.
struct OfEntries<'a, E, I, K, P, M> {
    site: &'a TrialSite<'a, E, I, K, P>,
    metrics: &'a M,
    moment: Timestamp,
    /// The items that the entries lead to.
    items: &'a [Option<ContentId>],
}

impl<E, I, K, P, M> Reading for OfEntries<'_, E, I, K, P, M>
where
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    fn look_up(&self, lookup: &[u8], _: bool, asked: &mut Asked) -> Result<String, LookupRefusal> {
        // One handler after the other: no search ever waits.
        let places = Alone;
        let about = AboutSite::default();
        let now = (self.metrics, places.turn(), self.moment);
        let view = self.site.view(&about, now);
        look_up_for_plugin(&view, ShownItems::Entries(self.items), lookup, asked)
    }
}

/// The one extension, which is asked.
struct One<'a, S: Sandbox, T: ExtensionStates, M, X, N, E, I, K, P> {
    ports: &'a TrialPorts<'a, S, T, M, X, N>,
    extension: Invocable<'a, S::Module>,
    site: &'a TrialSite<'a, E, I, K, P>,
    run: &'a Running<'a, T>,
    endpoints: EndpointTable,
    /// What came of all questions so far.
    found: T::Shared<StepResult>,
}

impl<S, T, M, X, N, E, I, K, P> SitemapFilters for One<'_, S, T, M, X, N, E, I, K, P>
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
{
    fn asked(&self, event: EventName) -> Vec<ExtensionId> {
        let manifest = self.extension.manifest;
        let granted = self.extension.access.granted();
        let may = event.needs().is_none_or(|need| granted.contains(&need));
        let asked = manifest.events.contains(&event) && may;
        asked.then(|| manifest.id().clone()).into_iter().collect()
    }

    fn ask(
        &self,
        _: &ExtensionId,
        event: &Event,
        items: &[Option<ContentId>],
        at: Timestamp,
    ) -> Result<Answered, Unanswered> {
        let Invocable {
            manifest, access, ..
        } = self.extension;
        let invoke = InvokePorts {
            sandbox: self.ports.sandbox,
            states: self.run.states,
            metrics: self.ports.metrics,
        };
        let reading = OfEntries {
            site: self.site,
            metrics: self.ports.metrics,
            moment: at,
            items,
        };
        let limits = InvocationLimits::STANDARD;
        let handled = Handled {
            call: &Call::event(event.clone(), limits.work, limits.time),
            message: &[],
            outcome: None,
            origin: Origin::first(false),
            reading: (&reading, true),
            now: self.run.began.elapsed(),
        };
        let (proposing, sources) = (self.ports.proposing, access.scripts());
        let mut collector = Collector::new(proposing, sources, "", (true, 0), manifest);
        // Nobody may call a service then.
        let mut played = Played::<T::Shared<Script>>::new(manifest, access, self.run.trial, &[]);
        let judge = |ran: &Invocation| decision(event.name(), ran, items.len());
        let extension = &self.extension;
        let (judged, ran, _) = played.handle(&invoke, extension, &handled, &mut collector, judge);
        let answer = match judged {
            Judged::Done(answer) => Ok(answer),
            Judged::Failed(ending) => Err(unanswered(&ending)),
            // It ran then, or the step says why not.
            Judged::Busy | Judged::Quarantined { .. } => Err(String::new().into()),
        };
        // It is asked about fewer then.
        let fewer = |why: &Unanswered| why.too_much && items.len() > 1;
        if !answer.as_ref().is_err_and(fewer) {
            self.found.change(|found| add(found, result(ran.as_ref())));
        }
        answer
    }

    fn find(&self, address: &str, at: Timestamp) -> Result<Result<String, NotAdded>, IndexError> {
        let site = (self.site.index, self.site.site);
        let routes = self.extension.manifest.routes.as_ref();
        addable(address, site, at, (&self.endpoints, routes))
    }
}

/// What `extension` decides about the sitemap of `site` at `moment`.
pub(super) fn decided<S, T, M, X, N, E, I, K, P>(
    ports: &TrialPorts<'_, S, T, M, X, N>,
    extension: Invocable<'_, S::Module>,
    site: &TrialSite<'_, E, I, K, P>,
    run: &Running<'_, T>,
    moment: Timestamp,
) -> StepResult
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    N: KeptSnippets,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
{
    let endpoints = request::endpoints(&extension);
    let one = One {
        ports,
        extension,
        site,
        run,
        endpoints,
        found: StepResult::not_run(Outcome::Completed).into(),
    };
    let events = [EventName::SitemapEntries, EventName::SitemapAdditions];
    if events.iter().all(|event| one.asked(*event).is_empty()) {
        return StepResult::not_run(Outcome::NotSubscribed);
    }
    match changes(site, &one, moment) {
        Ok(changes) => StepResult {
            sitemap: Some(changes),
            ..one.found.change(|found| found.clone())
        },
        Err(error) => failed(&unread(&error)),
    }
}

/// What `filters` change of the sitemap of `site`.
fn changes<E, I: ContentIndex, K, P>(
    site: &TrialSite<'_, E, I, K, P>,
    filters: &impl SitemapFilters,
    moment: Timestamp,
) -> Result<SitemapChanges, IndexError> {
    let (index, configuration) = (site.index, site.site);
    let origin = configuration.base_address().origin();
    let path = |address: &str| address.strip_prefix(&origin).unwrap_or(address).to_owned();
    let decisions = decide((index, configuration), filters, moment, &|| true)?.unwrap_or_default();
    let mut leaves_out = BTreeSet::new();
    let mut left_out = decisions.left.of_each();
    Pass::new(Visitors::new(index, moment), configuration).run(&mut |_, found| {
        if left_out() {
            leaves_out.insert(path(found.entry.address()));
        }
        Ok(())
    })?;
    let added = decisions.added.iter();
    let by = decisions.by.into_values();
    Ok(SitemapChanges {
        adds: added.map(|entry| path(entry.address())).collect(),
        leaves_out,
        not_added: by.flat_map(|decided| decided.not_added).collect(),
    })
}
