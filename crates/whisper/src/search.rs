//! `whisper search`: what visitors find on the search page at a moment
//! (specs/030-site-search/contracts/whisper-cli.md). The only place that prints words of a search: those
//! that its caller typed.

use application::search::{FoundItem, SearchReport, SiteQuestion, search_site};
use application::telemetry::Metrics;
use domain::configuration::{BaseAddress, TimeZoneName};
use domain::content::ContentKind;
use domain::search::Typed;

use crate::cli::SearchArgs;
use crate::content_list::{Refusal, in_zone, kind_named, listed};
use crate::report::ExitStatus;

/// `whisper search`.
pub fn run(args: &SearchArgs, metrics: &impl Metrics) -> ExitStatus {
    let typed = Typed::new(&args.words.join(" "));
    listed(
        &args.list.instance,
        args.list.at.as_deref(),
        args.list.format,
        metrics,
        |store, commit, (site, components), moment| {
            let named = args.kinds.iter();
            let kinds: Result<Vec<ContentKind>, Refusal> = named
                .map(|text| kind_named(text, site.content_types()))
                .collect();
            kinds.and_then(|mut kinds| {
                kinds.sort_unstable();
                kinds.dedup();
                let question = SiteQuestion {
                    typed: &typed,
                    kinds: &kinds,
                    limit: args.limit,
                };
                search_site(
                    store,
                    commit,
                    (site, components),
                    moment,
                    &question,
                    metrics,
                )
                .map(|report| (report, site.base_address().clone()))
                .map_err(Refusal::from)
            })
        },
        |(report, base), zone| human(report, base, zone),
        |(report, base)| json(report, base),
    )
}

/// The address of `found` written under `base`, if it has one.
fn written(found: &FoundItem, base: &BaseAddress) -> Option<String> {
    found.address.as_ref().map(|address| address.written(base))
}

/// The human report.
fn human(report: &SearchReport, base: &BaseAddress, zone: &TimeZoneName) -> String {
    let commit = report.commit.as_str();
    let results = if report.total == 1 {
        "result"
    } else {
        "results"
    };
    let mut text = format!(
        "at {}, commit {}\n\n{} {results}\n",
        in_zone(report.moment, zone),
        commit.get(..12).unwrap_or(commit),
        report.total
    );
    text.extend((1..).zip(&report.items).map(|(place, found)| {
        let title = found.item.details().title.as_str();
        // Everything that visitors see has one.
        let address = written(found, base).unwrap_or_default();
        format!("{place:>5}  {title}\n       {address}\n")
    }));
    if !report.ignored.is_empty() {
        text.push_str("\nnot looked for, as they are very common or too many: ");
        text.push_str(&report.ignored.join(", "));
        text.push('\n');
    }
    text
}

/// The JSON report.
fn json(report: &SearchReport, base: &BaseAddress) -> serde_json::Value {
    let items = report.items.iter().map(|found| {
        serde_json::json!({
            "kind": found.item.id().kind().folder(),
            "path": found.item.id().path().as_str(),
            "title": found.item.details().title.as_str(),
            "address": written(found, base),
            "date": found.item.details().dates.date().as_ref().map(ToString::to_string),
            "score": found.score.get(),
        })
    });
    serde_json::json!({
        "outcome": "searched",
        "commit": report.commit.as_str(),
        "moment": report.moment.to_string(),
        "total": report.total,
        "items": items.collect::<Vec<_>>(),
        "ignored": report.ignored,
    })
}
