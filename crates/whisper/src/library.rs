//! The sources of media of a site, and what plugins say of the media that they provide
//! (specs/037-media-references/contracts/whisper-cli.md).

use std::collections::BTreeSet;
use std::io::{self, Write};

use application::media::{ListedSource, UnusableSource, list};
use application::telemetry::Metrics;
use domain::extension::Manifest;
use serde_json::{Value, json};

use crate::cli::{LibraryListArgs, ReportFormat};
use crate::component_list::content_of;
use crate::report::ExitStatus;

/// `whisper library list`.
pub fn run(args: &LibraryListArgs, metrics: &impl Metrics) -> ExitStatus {
    let site = args.site.as_deref();
    let (offered, content) = match content_of(&args.instance, site, args.format, metrics) {
        Ok(read) => read,
        Err(status) => return status,
    };
    let all = list(&offered.library, &content);
    let text = match args.format {
        ReportFormat::Human => human(&all),
        ReportFormat::Json => {
            let all: Vec<_> = all.iter().map(written).collect();
            format!("{}\n", json!({ "outcome": "listed", "sources": all }))
        }
    };
    let _ = io::stdout().write_all(text.as_bytes());
    ExitStatus::Success
}

/// The listing for people.
fn human(all: &[ListedSource]) -> String {
    if all.is_empty() {
        return "the site has no library\n".to_owned();
    }
    let width = { all.iter() }.map(|one| one.name.as_str().len()).max();
    let width = width.unwrap_or_default();
    let line = |one: &ListedSource| {
        let state = match &one.hosts {
            Ok(hosts) => format!(", from {}", joined(hosts)),
            Err(why) => format!(" cannot be used: {why}"),
        };
        let used = match one.files {
            0 => "used nowhere".to_owned(),
            files => format!("used in {}", items(files)),
        };
        format!(
            "{:<width$}  {}{state}; {used}\n",
            one.name.as_str(),
            one.plugin
        )
    };
    all.iter().map(line).collect()
}

/// `hosts` in one line.
fn joined(hosts: &BTreeSet<String>) -> String {
    let hosts: Vec<_> = hosts.iter().map(String::as_str).collect();
    hosts.join(", ")
}

/// How many items `count` are.
fn items(count: impl std::fmt::Display) -> String {
    let count = count.to_string();
    let noun = if count == "1" { "item" } else { "items" };
    format!("{count} {noun}")
}

/// `source`, for programs.
fn written(source: &ListedSource) -> Value {
    json!({
        "name": source.name.as_str(),
        "plugin": source.plugin,
        "hosts": source.hosts.as_ref().ok(),
        "not_usable": source.hosts.as_ref().err().map(ToString::to_string),
        "items": source.files,
        "places": source.places,
    })
}

/// What is told of a source of media that visitors get nothing of.
pub fn not_usable(one: &UnusableSource) -> String {
    let UnusableSource { source, why, files } = one;
    let used = match files {
        0 => String::new(),
        files => format!(
            ", which {} use{}",
            items(files),
            if *files == 1 { "s" } else { "" }
        ),
    };
    format!(
        "media of a library cannot be shown: `{source}`{used}, as {why}; `whisper validate` tells more\n"
    )
}

/// The media that the plugin with `manifest` provides, for people; nothing if there are none.
pub fn lines_of(manifest: &Manifest) -> String {
    let line = |media: &domain::media::MediaProvider| {
        let hosts: Vec<_> = media.hosts().into_iter().collect();
        let widths: Vec<_> = media.widths().iter().map(ToString::to_string).collect();
        let widths = if widths.is_empty() {
            String::new()
        } else {
            format!("; pictures {} pixels wide", widths.join(", "))
        };
        format!(
            "provides media\n  {}\n  from {}{widths}\n",
            media.description().as_str(),
            hosts.join(", ")
        )
    };
    manifest.media.as_ref().map_or_default(line)
}

/// What the owner of a site writes to use the media that the plugin with `manifest` provides; nothing if there are none.
pub fn use_of(manifest: &Manifest) -> String {
    let lines = |media: &domain::media::MediaProvider| {
        let values = media.values().iter();
        let values: Vec<_> = values.map(|(name, _)| format!("{name} = \"…\"")).collect();
        let given = if values.is_empty() {
            String::new()
        } else {
            format!("    values = {{ {} }}\n", values.join(", "))
        };
        let about = media.values().iter();
        let about = about.map(|(name, about)| format!("    # {name}: {}\n", about.as_str()));
        format!(
            "  To use them, add this to site.toml, under a name of your own choice, and write `library:photos/` and \
             the name of a medium in content:\n    [library.photos]\n    plugin = \"{}\"\n{}{given}",
            manifest.id(),
            about.collect::<String>()
        )
    };
    manifest.media.as_ref().map_or_default(lines)
}

/// The media that each plugin with one of `manifests` provides.
pub fn provided_by<'a>(manifests: impl Iterator<Item = &'a Manifest>) -> String {
    let providers = manifests.filter(|manifest| manifest.media.is_some());
    let told = providers.map(|manifest| [manifest.id().to_string(), lines_of(manifest)].join(" "));
    told.collect()
}

/// The media of [`lines_of`] for programs; `null` if there are none.
pub fn json_of(manifest: &Manifest) -> Value {
    { manifest.media.as_ref() }.map_or(Value::Null, |media| {
        json!({
            "description": media.description().as_str(),
            "hosts": media.hosts(),
            "widths": media.widths(),
        })
    })
}
