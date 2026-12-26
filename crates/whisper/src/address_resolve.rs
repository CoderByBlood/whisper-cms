//! `whisper address resolve`: what an address names for visitors at a moment
//! (specs/014-permalinks-url-resolution/contracts/whisper-cli.md).

use application::content::SiteRules;
use application::telemetry::Metrics;
use application::visibility::{AddressReport, resolve_address};
use domain::address::{Paged, Resolution, Target};
use domain::configuration::BaseAddress;
use domain::content::ContentKind;
use domain::feed::FeedFormat;

use crate::cli::AddressResolveArgs;
use crate::content_list::{Refusal, listed};
use crate::report::ExitStatus;

/// The months, for the human report of a date archive.
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `whisper address resolve`.
pub fn run(args: &AddressResolveArgs, metrics: &impl Metrics) -> ExitStatus {
    listed(
        &args.instance,
        args.at.as_deref(),
        args.format,
        metrics,
        |store, commit, (site, components), moment| {
            resolve_address(
                store,
                commit,
                SiteRules::of(site).with_components(components),
                &args.address,
                moment,
            )
            .map(|report| (report, site.base_address().clone()))
            .map_err(Refusal::from)
        },
        |(report, base), _| human(report, base),
        |(report, base)| json(report, base),
    )
}

/// An item of `kind`, in words: `post`, `page`, or its type's slug.
fn item_kind(kind: &ContentKind) -> &str {
    match kind {
        ContentKind::Post => "post",
        ContentKind::Page => "page",
        ContentKind::Custom(_) => kind.folder(),
    }
}

/// `target`, in words.
fn described(target: &Paged) -> String {
    let named = named(&target.target);
    if target.page.get() == 1 {
        named
    } else {
        format!("{named}, page {}", target.page.get())
    }
}

/// `target`, in words, without its page.
fn named(target: &Target) -> String {
    match target {
        Target::Item(id) => format!("{} {}", item_kind(&id.kind()), id.path().as_str()),
        Target::Term(term) => {
            let taxonomy = match term.taxonomy().as_str() {
                "categories" => "category",
                "tags" => "tag",
                other => other,
            };
            format!("{taxonomy} {}", term.path().as_str())
        }
        Target::Search => "search".to_owned(),
        Target::Listing(kind) => format!("listing of {}", kind.folder()),
        Target::Date { kind, date } => {
            let month = date
                .month()
                .and_then(|month| usize::try_from(month).ok())
                .and_then(|month| MONTHS.get(month.wrapping_sub(1)));
            let period = match (date.day(), month) {
                (Some(day), Some(month)) => format!("{day} {month} {}", date.year()),
                (_, Some(month)) => format!("{month} {}", date.year()),
                _ => date.year().to_string(),
            };
            format!("{} of {period}", kind.folder())
        }
        Target::Author { kind, name } => format!("{} by {}", kind.folder(), name.as_str()),
        Target::Feed(feed) => {
            let format = match feed.format {
                FeedFormat::Rss => "RSS",
                FeedFormat::Atom => "Atom",
            };
            format!("{format} feed of {}", named(&feed.of.page()))
        }
    }
}

/// The human report.
fn human(report: &AddressReport, base: &BaseAddress) -> String {
    match &report.resolution {
        Resolution::Found { target, address } => {
            format!("found  {}  {}\n", described(target), address.written(base))
        }
        Resolution::Redirect {
            to,
            target,
            permanent,
            reason,
        } => {
            let named = target
                .as_ref()
                .map_or_else(String::new, |target| format!("{}  ", described(target)));
            format!(
                "redirect  {}, {}  {named}{}\n",
                reason.as_str(),
                if *permanent { "permanent" } else { "temporary" },
                to.written(base)
            )
        }
        Resolution::NotFound => "not found\n".to_owned(),
    }
}

/// `target`, as docs/schemas/address-resolution.schema.json describes it.
fn target_json(target: &Target) -> serde_json::Value {
    match target {
        Target::Item(id) => serde_json::json!({
            "type": "item", "kind": id.kind().folder(), "path": id.path().as_str(),
        }),
        Target::Term(term) => serde_json::json!({
            "type": "term", "taxonomy": term.taxonomy().as_str(), "path": term.path().as_str(),
        }),
        Target::Search => serde_json::json!({ "type": "search" }),
        Target::Feed(feed) => serde_json::json!({
            "type": "feed", "format": feed.format.as_str(), "of": target_json(&feed.of.page()),
        }),
        Target::Listing(kind) => serde_json::json!({ "type": "listing", "kind": kind.folder() }),
        Target::Date { kind, date } => serde_json::Value::Object(
            [
                ("type", Some("date".into())),
                ("kind", Some(kind.folder().into())),
                ("year", Some(date.year().into())),
                ("month", date.month().map(Into::into)),
                ("day", date.day().map(Into::into)),
            ]
            .into_iter()
            .filter_map(|(name, part)| part.map(|part| (name.to_owned(), part)))
            .collect(),
        ),
        Target::Author { kind, name } => serde_json::json!({
            "type": "author", "kind": kind.folder(), "name": name.as_str(),
        }),
    }
}

/// The JSON report, as docs/schemas/address-resolution.schema.json describes it.
fn json(report: &AddressReport, base: &BaseAddress) -> serde_json::Value {
    let mut fields = serde_json::Map::new();
    fields.insert("commit".to_owned(), report.commit.as_str().into());
    fields.insert("moment".to_owned(), report.moment.to_string().into());
    let (outcome, named, address) = match &report.resolution {
        Resolution::Found { target, address } => {
            ("found", Some(target), Some(address.written(base)))
        }
        Resolution::Redirect {
            to,
            target,
            permanent,
            reason,
        } => {
            fields.insert("reason".to_owned(), reason.as_str().into());
            fields.insert("permanent".to_owned(), (*permanent).into());
            ("redirect", target.as_ref(), Some(to.written(base)))
        }
        Resolution::NotFound => ("not_found", None, None),
    };
    fields.insert("outcome".to_owned(), outcome.into());
    if let Some(target) = named {
        fields.insert("target".to_owned(), target_json(&target.target));
        fields.insert("page".to_owned(), target.page.get().into());
    }
    if let Some(address) = address {
        fields.insert("address".to_owned(), address.into());
    }
    serde_json::Value::Object(fields)
}
