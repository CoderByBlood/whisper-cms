//! `whisper content list`: every post and page in the content index, with its status and whether
//! visitors see it at a moment (specs/011-publishing-states/contracts/whisper-cli.md).

use std::io::{self, Write};
use std::path::Path;

use adapter_config::TomlFiles;
use adapter_git::GixRepositories;
use adapter_index::{SiteIndex, SiteIndexes};
use application::configuration::load;
use application::content::SiteRules;
use application::menus::MenuError;
use application::regions::RegionError;
use application::repository::{GitError, SiteRepositories, SiteRepository};
use application::search::SiteSearchError;
use application::telemetry::Metrics;
use application::visibility::{ContentListing, ListError, ListedItem, RenderError, list_content};
use domain::configuration::{BaseAddress, InvalidValue, SiteConfiguration, TimeZoneName};
use domain::content::{ContentDate, ContentKind, ContentTypes, WrittenDate};
use jiff::Timestamp;

use crate::cli::{ContentKindArgs, InstanceArgs, ReportFormat};
use crate::component;
use crate::instance::{current_directory, overrides, settings_location};
use crate::rebuild_index::refuse_invalid;
use crate::report::ExitStatus;
use crate::repository::git_status;

/// A `--at` that is not a moment.
#[derive(Debug, thiserror::Error)]
#[error(
    "`--at {text}` is not a moment: it {reason}; use a day such as `2026-12-21`, a local date-time such as `2026-12-21T09:00`, or a date-time with an offset such as `2026-12-21T09:00:00+01:00`"
)]
struct BadMoment {
    text: String,
    reason: InvalidValue,
}

/// Why the content could not be listed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Refusal {
    #[error("the site directory holds no repository; run `whisper init` or `whisper pull` first")]
    NoRepository,
    #[error("the repository has nothing checked out; run `whisper pull` first")]
    NothingCheckedOut,
    #[error(transparent)]
    Git(GitError),
    #[error(transparent)]
    List(#[from] ListError),
    #[error(transparent)]
    Render(#[from] RenderError),
    #[error(transparent)]
    Search(#[from] SiteSearchError),
    #[error("`--type {kind}` names no kind of this site; use {expected}")]
    UnknownKind { kind: String, expected: String },
    #[error(transparent)]
    Menu(#[from] MenuError),
    #[error(transparent)]
    Region(#[from] RegionError),
}

impl Refusal {
    /// The JSON `reason` of the refusal.
    const fn kind(&self) -> &'static str {
        match self {
            Self::NoRepository => "no_repository",
            Self::NothingCheckedOut => "nothing_checked_out",
            Self::Git(error) => error.kind(),
            Self::List(error)
            | Self::Menu(MenuError::List(error))
            | Self::Region(RegionError::List(error)) => error.kind(),
            Self::Render(error) => error.kind(),
            Self::Search(error) => error.kind(),
            Self::UnknownKind { .. } => "unknown_kind",
            Self::Menu(MenuError::Unknown { .. }) => "unknown-menu",
            Self::Region(RegionError::Unknown { .. }) => "unknown-region",
        }
    }

    /// The exit status of the refusal: a repository's error as `whisper pull` gives it, and any
    /// other from [`STATUSES`].
    fn status(&self) -> ExitStatus {
        match self {
            Self::Git(error) => git_status(error),
            other => STATUSES
                .iter()
                .find(|(kind, _)| *kind == other.kind())
                .map_or(ExitStatus::InvalidInput, |(_, status)| *status),
        }
    }
}

/// The exit status of each refusal that is not 65 (contracts/whisper-cli.md).
const STATUSES: [(&str, ExitStatus); 5] = [
    ("unknown-menu", ExitStatus::Failure),
    ("unknown-region", ExitStatus::Failure),
    ("no_repository", ExitStatus::NoInput),
    ("unknown_kind", ExitStatus::Usage),
    ("io", ExitStatus::Failure),
];

/// `whisper content list`.
pub fn run(args: &ContentKindArgs, metrics: &impl Metrics) -> ExitStatus {
    let only = args.kind.as_deref();
    listed(
        &args.list.instance,
        args.list.at.as_deref(),
        args.list.format,
        metrics,
        |store, commit, (site, rules), moment| {
            only.map(|text| kind_named(text, site.content_types()))
                .transpose()
                .and_then(|kind| {
                    list_content(store, commit, rules, moment, kind)
                        .map(|listing| (listing, site.base_address().clone()))
                        .map_err(Refusal::from)
                })
        },
        |(listing, base), zone| human(listing, base, zone, only),
        |(listing, base)| json(listing, base),
    )
}

/// The address of `item` written under `base`, if it has one.
fn written(item: &ListedItem, base: &BaseAddress) -> Option<String> {
    item.address.as_ref().map(|address| address.written(base))
}

/// The kind of `types` whose folder is `text`.
pub(crate) fn kind_named(text: &str, types: &ContentTypes) -> Result<ContentKind, Refusal> {
    types.kind_of(text).ok_or_else(|| {
        let names: Vec<String> = types
            .kinds()
            .map(|kind| format!("`{}`", kind.folder()))
            .collect();
        Refusal::UnknownKind {
            kind: text.to_owned(),
            expected: names.join(", "),
        }
    })
}

/// Lists what `list` gives for the site's index, as `human` or `json` writes it: the settings,
/// the moment, the order of work, the refusals, and their statuses are those of `whisper content
/// list`, for each command that lists the index.
pub(crate) fn listed<T>(
    instance: &InstanceArgs,
    at: Option<&str>,
    format: ReportFormat,
    metrics: &impl Metrics,
    list: impl FnOnce(
        &SiteIndex,
        &domain::repository::CommitId,
        (&SiteConfiguration, SiteRules<'_>),
        Timestamp,
    ) -> Result<T, Refusal>,
    human: impl FnOnce(&T, &TimeZoneName) -> String,
    json: impl FnOnce(&T) -> serde_json::Value,
) -> ExitStatus {
    listed_beside(
        instance,
        at,
        format,
        metrics,
        |_, store, commit, site, moment| list(store, commit, site, moment),
        human,
        json,
    )
}

/// The same, where `list` also gets the folder of the repository.
pub(crate) fn listed_beside<T>(
    instance: &InstanceArgs,
    at: Option<&str>,
    format: ReportFormat,
    metrics: &impl Metrics,
    list: impl FnOnce(
        &Path,
        &SiteIndex,
        &domain::repository::CommitId,
        (&SiteConfiguration, SiteRules<'_>),
        Timestamp,
    ) -> Result<T, Refusal>,
    human: impl FnOnce(&T, &TimeZoneName) -> String,
    json: impl FnOnce(&T) -> serde_json::Value,
) -> ExitStatus {
    let base = current_directory();
    let location = match settings_location(instance.settings.as_deref(), &base) {
        Ok(location) => location,
        Err(error) => return crate::fail(&error, ExitStatus::Usage),
    };
    let loaded = match load(&TomlFiles, metrics, &location, &overrides(instance, base)) {
        Ok(loaded) => loaded,
        Err(invalid) => return refuse_invalid(format, &invalid, "configuration"),
    };
    let zone = loaded.site.time_zone();
    let moment = match at.map(|text| moment(text, zone)) {
        None => Timestamp::now(),
        Some(Ok(moment)) => moment,
        Some(Err(error)) => return crate::fail(&error, ExitStatus::Usage),
    };
    let directory = loaded.settings.site_directory();
    let listed = checked_out(&directory.repository()).and_then(|commit| {
        let present = SiteIndexes::new(directory.index()).present();
        // Without one, the folder itself is none either, or that of an earlier version, which says so.
        let present = present.map_err(ListError::from).map_err(Refusal::from);
        present.and_then(|store| {
            let store = store.unwrap_or_else(|| SiteIndex::new(directory.index()));
            let offered = component::of_folder((&directory.repository(), &loaded.site), metrics);
            list(
                &directory.repository(),
                &store,
                &commit,
                (&loaded.site, offered.rules(&loaded.site)),
                moment,
            )
        })
    });
    match listed {
        Ok(listing) => {
            print(&match format {
                ReportFormat::Human => human(&listing, zone),
                ReportFormat::Json => format!("{}\n", json(&listing)),
            });
            ExitStatus::Success
        }
        Err(refusal) => refuse(format, &refusal),
    }
}

/// The instant `text` means in `zone`.
fn moment(text: &str, zone: &TimeZoneName) -> Result<Timestamp, BadMoment> {
    WrittenDate::parse(text)
        .and_then(|written| ContentDate::new(written, zone))
        .map(|date| date.instant())
        .map_err(|reason| BadMoment {
            text: text.to_owned(),
            reason,
        })
}

/// The commit the repository at `path` has checked out.
fn checked_out(path: &Path) -> Result<domain::repository::CommitId, Refusal> {
    GixRepositories::default()
        .open(path)
        .map_err(Refusal::Git)
        .and_then(|repository| repository.ok_or(Refusal::NoRepository))
        .and_then(|repository| repository.checked_out().map_err(Refusal::Git))
        .and_then(|held| held.ok_or(Refusal::NothingCheckedOut))
        .map(|held| held.commit)
}

fn print(text: &str) {
    let _ = io::stdout().write_all(text.as_bytes());
}

/// `moment` in `zone`, to the second, with its offset and the zone's name.
pub(crate) fn in_zone(moment: Timestamp, zone: &TimeZoneName) -> String {
    format!("{} [{}]", local(moment, zone), zone.as_str())
}

/// `moment` in `zone`, to the second, with its offset.
fn local(moment: Timestamp, zone: &TimeZoneName) -> String {
    let tz = jiff::tz::TimeZone::get(zone.as_str()).unwrap_or(jiff::tz::TimeZone::UTC);
    let local = moment.to_zoned_datetime(tz);
    local.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// The sections of `listing`: posts, pages, then each declared type, each named by its folder,
/// with whether its items are dated, and so may be sticky.
fn sections(listing: &ContentListing) -> Vec<(&str, bool, &[ListedItem])> {
    [
        ("posts", true, listing.posts.as_slice()),
        ("pages", false, listing.pages.as_slice()),
    ]
    .into_iter()
    .chain(listing.custom.iter().map(|listed| {
        (
            listed.kind.folder(),
            !listed.hierarchical,
            listed.items.as_slice(),
        )
    }))
    .collect()
}

/// The human listing: every section, or only the one `only` names.
fn human(
    listing: &ContentListing,
    base: &BaseAddress,
    zone: &TimeZoneName,
    only: Option<&str>,
) -> String {
    let commit = listing.commit.as_str();
    let date = |item: &ListedItem| {
        item.date
            .map_or_else(|| "-".to_owned(), |date| local(date.instant(), zone))
    };
    let shown: Vec<_> = sections(listing)
        .into_iter()
        .filter(|(name, _, _)| only.is_none_or(|only| only == *name))
        .collect();
    let width = shown
        .iter()
        .flat_map(|(_, _, items)| items.iter())
        .map(|item| date(item).chars().count())
        .max()
        .unwrap_or(1);
    let path_width = shown
        .iter()
        .flat_map(|(_, _, items)| items.iter())
        .map(|item| item.id.path().as_str().chars().count())
        .max()
        .unwrap_or(1);
    let line = |item: &ListedItem, sticky: Option<bool>| {
        let visible = if item.visible { "visible" } else { "hidden" };
        let sticky = sticky.map_or_else(String::new, |sticky| {
            format!("{:<6}  ", if sticky { "sticky" } else { "-" })
        });
        format!(
            "  {visible:<7}  {:<9}  {:<width$}  {sticky}{:<path_width$}  {}\n",
            item.status.as_str(),
            date(item),
            item.id.path().as_str(),
            written(item, base).unwrap_or_else(|| "(no address)".to_owned()),
        )
    };
    let mut text = format!(
        "at {}, commit {}\n",
        in_zone(listing.moment, zone),
        commit.get(..12).unwrap_or(commit)
    );
    for (name, dated, items) in shown {
        text.push('\n');
        text.push_str(name);
        text.push('\n');
        text.extend(
            items
                .iter()
                .map(|item| line(item, dated.then_some(item.sticky))),
        );
    }
    let next = listing
        .next_change
        .map_or_else(|| "none".to_owned(), |next| in_zone(next, zone));
    text + &format!("\nnext change: {next}\n")
}

/// The JSON listing.
fn json(listing: &ContentListing, base: &BaseAddress) -> serde_json::Value {
    let item = |item: &ListedItem, sticky: bool| {
        let mut value = serde_json::json!({
            "kind": item.id.kind().folder(),
            "path": item.id.path().as_str(),
            "status": item.status.as_str(),
            "date": item.date.map(|date| date.to_string()),
            "visible": item.visible,
            "address": written(item, base),
        });
        if let (true, Some(fields)) = (sticky, value.as_object_mut()) {
            fields.insert("sticky".to_owned(), serde_json::Value::Bool(item.sticky));
        }
        value
    };
    serde_json::json!({
        "outcome": "listed",
        "commit": listing.commit.as_str(),
        "moment": listing.moment.to_string(),
        "posts": listing.posts.iter().map(|post| item(post, true)).collect::<Vec<_>>(),
        "pages": listing.pages.iter().map(|page| item(page, false)).collect::<Vec<_>>(),
        "custom": listing
            .custom
            .iter()
            .map(|listed| {
                let items = listed
                    .items
                    .iter()
                    .map(|one| item(one, !listed.hierarchical))
                    .collect();
                (listed.kind.folder().to_owned(), serde_json::Value::Array(items))
            })
            .collect::<serde_json::Map<_, _>>(),
        "next_change": listing.next_change.map(|next| next.to_string()),
    })
}

/// Reports `refusal` and returns its status.
fn refuse(format: ReportFormat, refusal: &Refusal) -> ExitStatus {
    match format {
        ReportFormat::Human => {
            let _ = io::stderr().write_all(crate::report::render(refusal).as_bytes());
        }
        ReportFormat::Json => print(&format!(
            "{}\n",
            serde_json::json!({
                "outcome": "refused",
                "reason": refusal.kind(),
                "message": refusal.to_string(),
            })
        )),
    }
    refusal.status()
}
