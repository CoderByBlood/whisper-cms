//! `whisper component list`: the components that a site has for its content, with an example of each, and where
//! content uses them (specs/036-content-components/contracts/whisper-cli.md). It reads files only.

use std::io::{self, Write};
use std::path::Path;

use adapter_config::{ContentDirectory, DocumentFrontMatter, TomlFiles};
use adapter_markup::Markdown;
use application::components::{ListedComponent, UnknownComponent, list};
use application::configuration::{Invalid, load, load_site};
use application::content::{CheckedContent, Formats, check_content};
use application::telemetry::Metrics;
use serde_json::{Value, json};

use crate::cli::{ComponentListArgs, InstanceArgs, ReportFormat};
use crate::component::{Offered, described, json as described_json, of_folder};
use crate::instance::{current_directory, overrides, settings_location};
use crate::rebuild_index::refuse_invalid;
use crate::report::{ExitStatus, render};

/// What the plugins of a site offer to its content, and that content: of the one in the folder `site`, or the one that
/// `instance` names. If its configuration is not valid, that is reported in `format`.
pub fn content_of(
    instance: &InstanceArgs,
    site: Option<&Path>,
    format: ReportFormat,
    metrics: &impl Metrics,
) -> Result<(Offered, CheckedContent), ExitStatus> {
    let base = current_directory();
    let site = if let Some(repository) = site {
        let repository = base.join(repository);
        load_site(&TomlFiles, metrics, &repository).map(|(site, _)| (repository, site))
    } else {
        let location = match settings_location(instance.settings.as_deref(), &base) {
            Ok(location) => location,
            Err(error) => return Err(crate::fail(&error, ExitStatus::Usage)),
        };
        let given = overrides(instance, base);
        let loaded = load(&TomlFiles, metrics, &location, &given);
        loaded.map(|loaded| (loaded.settings.site_directory().repository(), loaded.site))
    };
    let (repository, site) = site.map_err(|invalid| refused(format, &invalid))?;
    let offered = of_folder((&repository, &site), metrics);
    let formats = Formats {
        front_matter: &DocumentFrontMatter,
        markup: &Markdown,
    };
    let files = &ContentDirectory;
    let rules = offered.rules(&site);
    let content = check_content(files, formats, metrics, &repository, rules, None);
    Ok((offered, content))
}

/// `whisper component list`.
pub fn run(args: &ComponentListArgs, metrics: &impl Metrics) -> ExitStatus {
    let site = args.site.as_deref();
    let (offered, content) = match content_of(&args.instance, site, args.format, metrics) {
        Ok(read) => read,
        Err(status) => return status,
    };
    let named = args.name.is_some();
    let listed = list(&offered.components, &content, args.name.as_deref());
    match (args.format, listed) {
        (ReportFormat::Human, Ok(all)) => print(&human(&all, named)),
        (ReportFormat::Json, Ok(all)) => {
            let all: Value = all.iter().map(|one| written(one, named)).collect();
            print(&format!(
                "{}\n",
                json!({ "outcome": "listed", "components": all })
            ));
        }
        (format, Err(unknown)) => return not_found(format, &unknown),
    }
    ExitStatus::Success
}

/// Reports a configuration that is not valid.
fn refused(format: ReportFormat, invalid: &Invalid) -> ExitStatus {
    refuse_invalid(format, invalid, "configuration")
}

/// Reports that there is no such component.
fn not_found(format: ReportFormat, unknown: &UnknownComponent) -> ExitStatus {
    match format {
        ReportFormat::Human => {
            let _ = io::stderr().write_all(render(unknown).as_bytes());
        }
        ReportFormat::Json => {
            let message = unknown.to_string();
            let refusal =
                json!({ "outcome": "refused", "reason": "unknown-component", "message": message });
            print(&format!("{refusal}\n"));
        }
    }
    ExitStatus::Failure
}

/// The listing for people, with each place if one was `named`.
fn human(all: &[ListedComponent], named: bool) -> String {
    if all.is_empty() {
        return "the site has no components\n".to_owned();
    }
    let parts = all.iter().map(|one| {
        let what = one.component.as_ref().map_or_else(
            || {
                format!(
                    "{}  cannot be shown; `whisper validate` says why\n",
                    one.tag
                )
            },
            |(plugin, component)| {
                let example = component.example(&one.tag);
                let example = example.lines().map(|line| match line {
                    "" => "\n".to_owned(),
                    line => format!("  {line}\n"),
                });
                let example: Vec<_> = example.collect();
                let head = described(&one.tag, component, &format!(" ({plugin})"));
                format!("{head}\n{}", example.concat())
            },
        );
        let places = one.places.iter().filter(|_| named);
        let places: Vec<_> = places.map(|place| format!("  {place}\n")).collect();
        format!("{what}\n{}\n{}", used(one), places.concat())
    });
    let parts: Vec<_> = parts.collect();
    parts.join("\n")
}

/// How often `one` is used.
fn used(one: &ListedComponent) -> String {
    let plural = |count: usize| if count == 1 { "" } else { "s" };
    let (times, files) = (one.places.len(), one.files);
    if times == 0 {
        "used nowhere".to_owned()
    } else {
        format!(
            "used {times} time{} in {files} file{}",
            plural(times),
            plural(files)
        )
    }
}

/// `one` as docs/schemas/component-list.schema.json describes it, with each place if it was `named`.
fn written(one: &ListedComponent, named: bool) -> Value {
    let component = one.component.as_ref();
    json!({
        "tag": one.tag.as_str(),
        "plugin": component.map(|(plugin, _)| plugin),
        "component": component.map(|(_, component)| described_json(&one.tag, component)),
        "used": one.places.len(),
        "files": one.files,
        "places": named.then_some(&one.places),
    })
}

/// Writes `text` to standard output, ignoring write failures.
fn print(text: &str) {
    let _ = io::stdout().write_all(text.as_bytes());
}
