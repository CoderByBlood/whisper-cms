//! `whisper redirect list`: every redirect of the site, and where it leads at a moment
//! (specs/015-redirects/contracts/whisper-cli.md).

use application::content::SiteRules;
use application::telemetry::Metrics;
use application::visibility::{ListedRedirect, RedirectReport, list_redirects};
use domain::configuration::BaseAddress;
use serde_json::{Map, Value, json};

use crate::cli::ContentListArgs;
use crate::content_list::{Refusal, listed};
use crate::report::ExitStatus;

/// `whisper redirect list`.
pub fn run(args: &ContentListArgs, metrics: &impl Metrics) -> ExitStatus {
    listed(
        &args.instance,
        args.at.as_deref(),
        args.format,
        metrics,
        |store, commit, (site, components), moment| {
            list_redirects(
                store,
                commit,
                SiteRules::of(site).with_components(components),
                moment,
            )
            .map(|report| (report, site.base_address().clone()))
            .map_err(Refusal::from)
        },
        |(report, base), _| human(report, base),
        |(report, base)| report_json(report, base),
    )
}

/// Whether `redirect` is for good, in a word.
const fn duration(redirect: &ListedRedirect) -> &'static str {
    if redirect.permanent {
        "permanent"
    } else {
        "temporary"
    }
}

/// The path `redirect` leads from, as `site.toml` writes it, with `*` for everything below.
fn path(redirect: &ListedRedirect, base: &BaseAddress) -> String {
    let origin = base.as_str().len() - base.path().len();
    let from = redirect.from.written(base);
    let below = if redirect.below { "*" } else { "" };
    format!("{}{below}", from.get(origin..).unwrap_or_default())
}

/// The human report: a line for each redirect, its first three columns aligned.
fn human(report: &RedirectReport, base: &BaseAddress) -> String {
    if report.redirects.is_empty() {
        return "no redirects\n".to_owned();
    }
    let paths: Vec<String> = report
        .redirects
        .iter()
        .map(|redirect| path(redirect, base))
        .collect();
    let width = paths
        .iter()
        .map(|path| path.chars().count())
        .max()
        .unwrap_or_default();
    report
        .redirects
        .iter()
        .zip(&paths)
        .map(|(redirect, path)| {
            let to = redirect.to.as_ref().map(|to| to.written(base));
            let nowhere = (!redirect.leads).then(|| "(leads nowhere)".to_owned());
            let since = redirect
                .since
                .as_ref()
                .map(|since| format!("since {}", since.short()));
            let rest: Vec<String> = to.into_iter().chain(nowhere).chain(since).collect();
            format!(
                "{path:width$}  {:9}  {}  {}\n",
                redirect.reason.as_str(),
                duration(redirect),
                rest.join("  ")
            )
        })
        .collect::<Vec<_>>()
        .concat()
}

/// The JSON report, as docs/schemas/redirect-list.schema.json describes it.
fn report_json(report: &RedirectReport, base: &BaseAddress) -> Value {
    let redirects: Vec<Value> = report
        .redirects
        .iter()
        .map(|redirect| {
            let mut fields = Map::new();
            fields.insert("from".to_owned(), json!(redirect.from.written(base)));
            fields.insert("reason".to_owned(), json!(redirect.reason.as_str()));
            fields.insert("permanent".to_owned(), json!(redirect.permanent));
            fields.insert("below".to_owned(), json!(redirect.below));
            fields.insert("leads".to_owned(), json!(redirect.leads));
            if let Some(to) = &redirect.to {
                fields.insert("to".to_owned(), json!(to.written(base)));
            }
            if let Some(since) = &redirect.since {
                fields.insert("since".to_owned(), json!(since.as_str()));
            }
            Value::Object(fields)
        })
        .collect();
    json!({
        "outcome": "listed",
        "commit": report.commit.as_str(),
        "moment": report.moment.to_string(),
        "redirects": redirects,
    })
}
