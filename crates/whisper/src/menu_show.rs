//! `whisper menu show`: the site's menus as visitors see them at a moment, and why some of their entries are left
//! out (specs/034-navigation-menus/contracts/whisper-cli.md).

use std::collections::BTreeSet;

use application::menus::{ListedEntry, ListedMenu, list_menus};
use application::telemetry::Metrics;
use domain::configuration::{SiteConfiguration, TimeZoneName};
use domain::menu::LocationName;
use domain::repository::CommitId;
use jiff::Timestamp;
use serde_json::{Value, json};

use crate::cli::MenuShowArgs;
use crate::content_list::{Refusal, in_zone, listed_beside};
use crate::report::ExitStatus;
use crate::theme_names::theme_of;

/// The menus of a site.
struct Shown {
    commit: CommitId,
    moment: Timestamp,
    menus: Vec<ListedMenu>,
    places: Places,
}

/// Where the site can show menus.
struct Places {
    /// The locations, and the regions for widgets; `None` if the site's theme cannot be read.
    has: Option<[BTreeSet<LocationName>; 2]>,
    /// What it is that has them.
    whose: &'static str,
}

impl Places {
    /// Those of the theme of `site`, which is in the repository at `folder`, or of the built-in pages.
    fn of(folder: &std::path::Path, site: &SiteConfiguration, metrics: &impl Metrics) -> Self {
        let Some(theme) = site.theme() else {
            return Self {
                has: Some([[LocationName::primary()].into(), BTreeSet::new()]),
                whose: "on the built-in pages",
            };
        };
        let theme = theme_of(folder, theme, metrics).ok();
        Self {
            has: theme.map(|theme| {
                let templates = theme.manifest.templates;
                let places = [templates.locations, templates.regions];
                places.map(|all| all.all().keys().cloned().collect())
            }),
            whose: "in the theme",
        }
    }

    /// Whether `location` is one of the locations, if that is known.
    fn has(&self, location: &LocationName) -> Option<bool> {
        self.has.as_ref().map(|[all, _]| all.contains(location))
    }

    /// Whether `region` is one of the regions, if that is known.
    fn has_region(&self, region: &LocationName) -> Option<bool> {
        self.has.as_ref().map(|[_, all]| all.contains(region))
    }

    /// What to tell of the place called `name`, which is `there` or not.
    fn told(&self, name: &str, there: Option<bool>) -> String {
        if there == Some(false) {
            format!("{name}: not {}", self.whose)
        } else {
            name.to_owned()
        }
    }
}

/// `whisper menu show`.
pub fn run(args: &MenuShowArgs, metrics: &impl Metrics) -> ExitStatus {
    listed_beside(
        &args.list.instance,
        args.list.at.as_deref(),
        args.list.format,
        metrics,
        |folder, store, commit, (site, components), moment| {
            list_menus(
                store,
                commit,
                (site, components),
                moment,
                args.name.as_deref(),
            )
            .map(|menus| Shown {
                commit: commit.clone(),
                moment,
                menus,
                places: Places::of(folder, site, metrics),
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
    if shown.menus.is_empty() {
        return start + "\nthe site has no menus\n";
    }
    let menus = shown.menus.iter().map(|menu| {
        let places = &shown.places;
        let locations = menu.locations.iter();
        let locations =
            locations.map(|location| places.told(location.as_str(), places.has(location)));
        let regions = menu
            .regions
            .iter()
            .map(|region| places.told(&format!("widget in {region}"), places.has_region(region)));
        let locations: Vec<_> = locations.chain(regions).collect();
        let locations = if locations.is_empty() {
            "shown nowhere".to_owned()
        } else {
            locations.join(", ")
        };
        let labels: Vec<String> = menu.entries.iter().map(label).collect();
        let width = labels.iter().map(|label| label.chars().count()).max();
        let width = width.unwrap_or_default();
        let lines = labels.iter().zip(&menu.entries);
        let lines = lines.map(|(label, entry)| {
            let line = format!("  {label:<width$}  {}", rest(entry));
            format!("{}\n", line.trim_end())
        });
        let lines: Vec<_> = lines.collect();
        format!("\n{} ({locations})\n{}", menu.name, lines.concat())
    });
    let menus: Vec<_> = menus.collect();
    start + &menus.concat()
}

/// The label of `entry`, below that of the entry above it, and with `-` before it if visitors do not see it.
fn label(entry: &ListedEntry) -> String {
    let indent = "  ".repeat(entry.place.steps().len().saturating_sub(1));
    let mark = if entry.left_out.is_some() { "- " } else { "" };
    let label = entry.label.as_deref().unwrap_or("(no label)");
    format!("{indent}{mark}{label}")
}

/// Where `entry` leads, and why visitors do not see it.
fn rest(entry: &ListedEntry) -> String {
    let leads_to = entry.leads_to.as_deref().unwrap_or_default();
    let Some(why) = entry.left_out else {
        return leads_to.to_owned();
    };
    let when = why.from().map_or_else(String::new, |moment| {
        format!("; visitors see it from {moment} on")
    });
    let colon = if leads_to.is_empty() { "" } else { ": " };
    format!("{leads_to}{colon}left out, {why}{when}")
}

/// The JSON listing.
fn written(shown: &Shown) -> Value {
    let menus = shown.menus.iter().map(|menu| {
        let locations = menu.locations.iter();
        let locations = locations.map(
            |location| json!({ "name": location.as_str(), "there": shown.places.has(location) }),
        );
        let regions = menu.regions.iter().map(
            |region| json!({ "name": region.as_str(), "there": shown.places.has_region(region) }),
        );
        let entries = menu.entries.iter().map(|entry| {
            let left_out = entry.left_out.map(|why| {
                json!({
                    "reason": why.as_str(),
                    "from": why.from().map(|moment| moment.to_string()),
                })
            });
            json!({
                "place": entry.place.to_string(),
                "level": entry.place.steps().len(),
                "label": entry.label,
                "leads_to": entry.leads_to,
                "left_out": left_out,
            })
        });
        json!({
            "name": menu.name.as_str(),
            "locations": locations.collect::<Vec<_>>(),
            "regions": regions.collect::<Vec<_>>(),
            "entries": entries.collect::<Vec<_>>(),
        })
    });
    json!({
        "outcome": "listed",
        "commit": shown.commit.as_str(),
        "moment": shown.moment.to_string(),
        "menus": menus.collect::<Vec<_>>(),
    })
}
