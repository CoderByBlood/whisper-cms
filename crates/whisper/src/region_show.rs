//! `whisper region show`: the regions of the site and its theme with their widgets, as visitors see them at a
//! moment, and why some are left out (specs/035-theme-regions-widgets/contracts/whisper-cli.md).

use std::path::Path;

use adapter_config::TomlFiles;
use adapter_markup::Markdown;
use adapter_policy::CedarEngine;
use adapter_wasm::WasmModules;
use application::extensions::{InstalledExtensions, check_installed};
use application::policy::load_policy;
use application::regions::{ListedRegion, ListedWidget, Seen, list_regions};
use application::telemetry::Metrics;
use domain::configuration::{SiteConfiguration, TimeZoneName};
use domain::extension::EXTENSIONS_DIRECTORY;
use domain::policy::PolicySet;
use domain::repository::CommitId;
use jiff::Timestamp;
use serde_json::{Value, json};

use crate::cli::RegionShowArgs;
use crate::content_list::{Refusal, in_zone, listed_beside};
use crate::extension::ports;
use crate::report::ExitStatus;

/// The regions of a site.
struct Shown {
    commit: CommitId,
    moment: Timestamp,
    regions: Vec<ListedRegion>,
    /// Whether the site names a theme.
    themed: bool,
}

/// What is installed in the repository at `folder`, and its policy if that is valid.
fn plugins(folder: &Path, metrics: &impl Metrics) -> (InstalledExtensions, Option<PolicySet>) {
    let policy = load_policy(&TomlFiles, &CedarEngine, metrics, folder).ok();
    let policy = policy.map(|policy| policy.set);
    let modules = WasmModules::default();
    let top = folder.join(EXTENSIONS_DIRECTORY);
    let installed = check_installed(&ports(&modules, metrics), &top, policy.as_ref());
    (installed, policy)
}

/// `whisper region show`.
pub fn run(args: &RegionShowArgs, metrics: &impl Metrics) -> ExitStatus {
    let only = args.name.as_deref();
    listed_beside(
        &args.list.instance,
        args.list.at.as_deref(),
        args.list.format,
        metrics,
        |folder, store, commit, site: &SiteConfiguration, moment| {
            let (installed, policy) = plugins(folder, metrics);
            let plugins = (&installed, policy.as_ref());
            let asked = (moment, only);
            list_regions(store, commit, site, plugins, &Markdown, asked)
                .map(|regions| Shown {
                    commit: commit.clone(),
                    moment,
                    regions,
                    themed: site.theme().is_some(),
                })
                .map_err(Refusal::from)
        },
        human,
        written,
    )
}

/// The human listing.
fn human(shown: &Shown, zone: &TimeZoneName) -> String {
    let start = format!("moment: {}\n", in_zone(shown.moment, zone));
    if shown.regions.is_empty() {
        return start + "\nthe site and its theme have no regions\n";
    }
    let regions = shown.regions.iter().map(|region| {
        let lacks = match (region.there, shown.themed) {
            (Some(false), true) => " (not in the theme)",
            (Some(false), false) => " (not on the built-in pages)",
            _ => "",
        };
        if region.widgets.is_empty() {
            return format!("\n{}{lacks}\n  (no widgets)\n", region.name);
        }
        let names: Vec<String> = region.widgets.iter().map(name).collect();
        let width = names.iter().map(String::len).max().unwrap_or_default();
        let lines = names.iter().zip(&region.widgets);
        let lines = lines.map(|(name, widget)| format!("  {name:<width$} {}\n", rest(widget)));
        let lines: Vec<_> = lines.collect();
        format!("\n{}{lacks}\n{}", region.name, lines.concat())
    });
    let regions: Vec<_> = regions.collect();
    start + &regions.concat()
}

/// What `widget` is, with `-` before it if visitors do not see it.
fn name(widget: &ListedWidget) -> String {
    let mark = if matches!(widget.seen, Seen::LeftOut(_)) {
        "- "
    } else {
        ""
    };
    format!("{mark}{}", widget.widget)
}

/// The title of `widget`, and what there is to say of it.
fn rest(widget: &ListedWidget) -> String {
    let said = match widget.seen {
        Seen::Now(None) => String::new(),
        Seen::Now(Some(count)) => {
            let what = match widget.widget.as_str() {
                "recent-posts" => "item",
                "categories" | "tag-cloud" => "term",
                "archives" => "period",
                _ => "link",
            };
            let more = if count == 1 { "" } else { "s" };
            format!("{count} {what}{more}")
        }
        Seen::EachPage => "given for each page".to_owned(),
        Seen::LeftOut(why) => format!("left out, {why}"),
    };
    match (&widget.title, said.as_str()) {
        (Some(title), "") => title.clone(),
        (Some(title), said) => format!("{title}: {said}"),
        (None, "") => "(no title)".to_owned(),
        // The title is the plugin's, if it gives one.
        (None, said) if widget.widget.contains(':') => said.to_owned(),
        (None, said) => format!("(no title): {said}"),
    }
}

/// The JSON listing.
fn written(shown: &Shown) -> Value {
    let regions = shown.regions.iter().map(|region| {
        let widgets = region.widgets.iter().map(|widget| {
            let (links, left_out) = match widget.seen {
                Seen::Now(links) => (links, None),
                Seen::EachPage => (None, None),
                Seen::LeftOut(why) => (None, Some(why.as_str())),
            };
            json!({
                "widget": widget.widget,
                "title": widget.title,
                "links": links,
                "each_page": widget.seen == Seen::EachPage,
                "left_out": left_out,
            })
        });
        json!({
            "name": region.name.as_str(),
            "there": region.there,
            "widgets": widgets.collect::<Vec<_>>(),
        })
    });
    json!({
        "outcome": "listed",
        "commit": shown.commit.as_str(),
        "moment": shown.moment.to_string(),
        "regions": regions.collect::<Vec<_>>(),
    })
}
