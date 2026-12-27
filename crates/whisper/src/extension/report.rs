//! What the `whisper extension` commands report, for people and as
//! docs/schemas/extension-report.schema.json says.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use application::configuration::Invalid;
use application::extensions::{
    CheckError, CheckedPackage, CheckedSettings, Notice, PlaceError, Trust, first_problem,
    grant_advice,
};
use application::themes::TakeError;
use domain::extension::{Capability, HomePage, HostInterface, Manifest, ShownText};
use domain::plugin_event::EventShape;
use domain::policy::PolicySet;
use domain::proposal::AcceptanceRule;
use domain::template::{TemplateLanguage, TemplateName};
use domain::theme::Routes;
use serde_json::{Value, json};

use super::{endpoints, places, services, settings};
use crate::cli::ReportFormat;
use crate::component;
use crate::report::ExitStatus;
use crate::validate::{files_json, notice_lines, report_invalid};
use crate::{crawlers, library};

/// What a command did: its report for people, and the fields of the one in JSON.
pub struct Done {
    /// The lines for standard output.
    pub text: String,
    /// The `outcome`.
    pub outcome: &'static str,
    /// The other fields.
    pub fields: Value,
}

/// Writes `notices` to standard error in a report for people. The one in JSON has them as `notices`.
pub fn tell(format: ReportFormat, notices: &[Notice]) {
    if format == ReportFormat::Human {
        let text: Vec<_> = notices.iter().map(notice_lines).collect();
        let _ = io::stderr().write_all(text.concat().as_bytes());
    }
}

/// Why a command did nothing.
#[derive(Debug)]
pub struct Refusal {
    status: ExitStatus,
    reason: &'static str,
    message: String,
    /// The problems, and what has them.
    invalid: Option<(Invalid, &'static str)>,
}

impl Done {
    /// This, whose report in JSON has `more` fields too.
    pub fn with(mut self, more: [(&str, Value); 3]) -> Self {
        let more = more
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value));
        let fields = self.fields.as_object_mut().into_iter();
        fields
            .zip([more])
            .for_each(|(fields, more)| fields.extend(more));
        self
    }
}

impl Refusal {
    pub fn new(status: ExitStatus, reason: &'static str, message: String) -> Self {
        Self {
            status,
            reason,
            message,
            invalid: None,
        }
    }

    /// The site's settings or policy, `subject`, have problems.
    pub fn invalid_site(reason: &'static str, invalid: Invalid, subject: &'static str) -> Self {
        Self {
            status: ExitStatus::InvalidConfiguration,
            reason,
            message: invalid.summary(subject),
            invalid: Some((invalid, subject)),
        }
    }

    /// The files that the command was given, `subject`, have problems.
    pub fn invalid_files(reason: &'static str, invalid: Invalid, subject: &'static str) -> Self {
        Self {
            status: ExitStatus::InvalidInput,
            ..Self::invalid_site(reason, invalid, subject)
        }
    }

    /// Child themes in the site do not fit the package, as `message` says, with these problems.
    pub fn of_children(message: String, invalid: Invalid) -> Self {
        Self {
            status: ExitStatus::Failure,
            message,
            ..Self::invalid_site(
                "child-does-not-fit",
                invalid,
                "a child theme that would not work any more",
            )
        }
    }

    /// The project has problems, each with its code.
    pub fn invalid_project(invalid: Invalid) -> Self {
        let reason =
            first_problem(&invalid).map_or("invalid-value", |problem| problem.code.as_str());
        Self {
            status: ExitStatus::InvalidInput,
            reason,
            message: invalid.summary("the project"),
            invalid: Some((invalid, "the project")),
        }
    }

    /// This, after `done` was found.
    pub fn after(mut self, done: &str) -> Self {
        self.message = format!("{done}: {}", self.message);
        self
    }

    /// There is no folder at `path`, or it cannot be reached.
    pub fn no_folder(path: &Path, error: &io::Error) -> Self {
        let (reason, message) = match error.kind() {
            io::ErrorKind::NotFound => ("not-found", "the folder does not exist".to_owned()),
            _ => ("unreadable", format!("the folder cannot be read: {error}")),
        };
        Self::new(
            ExitStatus::NoInput,
            reason,
            format!("{}: {message}", path.display()),
        )
    }

    /// The package at `folder` was not accepted.
    pub fn of_check(folder: &Path, error: CheckError) -> Self {
        Self::of_theme(folder, error, "the package")
    }

    /// The theme at `folder`, `subject`, was not accepted.
    pub fn of_theme(folder: &Path, error: CheckError, subject: &'static str) -> Self {
        let reason = error.code().as_str();
        match error {
            CheckError::Refused(invalid) => Self::invalid_files(reason, invalid, subject),
            error => Self::new(
                ExitStatus::NoInput,
                reason,
                format!("{}: {error}", folder.display()),
            ),
        }
    }

    /// Files of a parent cannot be had.
    pub fn of_taking(error: TakeError) -> Self {
        Self {
            status: ExitStatus::Failure,
            reason: error.reason(),
            message: error.to_string(),
            invalid: error.into_problems().zip(Some("the parent")),
        }
    }

    /// The package could not be placed.
    pub fn of_place(error: &PlaceError) -> Self {
        let (status, reason) = match error {
            PlaceError::Busy => (ExitStatus::TemporaryFailure, "busy"),
            _ => (ExitStatus::CannotCreate, "unwritable"),
        };
        Self::new(status, reason, error.to_string())
    }
}

/// Writes the report of a command, and gives its exit status.
pub fn finish(format: ReportFormat, result: Result<Done, Refusal>) -> ExitStatus {
    let status = result
        .as_ref()
        .map_or_else(|refusal| refusal.status, |_| ExitStatus::Success);
    match (format, result) {
        (ReportFormat::Human, Ok(done)) => print(&done.text),
        (ReportFormat::Human, Err(refusal)) => match refusal.invalid {
            Some((invalid, subject)) => report_invalid(&invalid, subject),
            None => {
                let _ = writeln!(io::stderr(), "error: {}", refusal.message);
            }
        },
        (ReportFormat::Json, Ok(done)) => print_json(done.outcome, done.fields),
        (ReportFormat::Json, Err(refusal)) => print_json(
            "refused",
            json!({
                "reason": refusal.reason,
                "message": refusal.message,
                "files": refusal
                    .invalid
                    .map_or_else(|| json!([]), |(invalid, _)| files_json(&invalid)),
            }),
        ),
    }
    status
}

/// Writes one JSON document with `outcome` and `fields`.
fn print_json(outcome: &str, mut fields: Value) {
    fields.as_object_mut().into_iter().for_each(|fields| {
        fields.insert("format".to_owned(), json!(1));
        fields.insert("outcome".to_owned(), json!(outcome));
    });
    print(&format!("{fields}\n"));
}

/// Writes `text` to standard output, ignoring write failures.
fn print(text: &str) {
    let _ = io::stdout().write_all(text.as_bytes());
}

/// Who and what `package` is, such as `acme/gallery 1.2.0, a plugin by acme`.
pub fn title(package: &CheckedPackage) -> String {
    let manifest = package.manifest();
    format!(
        "{} {}, {}",
        manifest.id(),
        manifest.version,
        origin(package)
    )
}

/// What kind `package` is of, and by whom, such as `a plugin by acme`.
pub fn origin(package: &CheckedPackage) -> String {
    let manifest = package.manifest();
    format!("a {} by {}", manifest.kind, manifest.id().publisher())
}

/// What is known of the site that was named, if one was.
#[derive(Clone, Copy)]
pub struct OnSite<'a> {
    /// Its policy.
    pub policy: Option<&'a PolicySet>,
    /// What its address begins with, if its configuration is valid.
    pub origin: Option<&'a str>,
    /// The settings that it gives the extension, likewise.
    pub settings: Option<&'a CheckedSettings>,
}

/// Everything there is to say of `package`, on the site `on`.
pub fn description(package: &CheckedPackage, on: OnSite<'_>) -> String {
    let OnSite {
        policy,
        origin,
        settings: checked,
    } = on;
    let manifest = package.manifest();
    let mut text = format!("{}\n", title(package));
    let trust = match package.trust() {
        Trust::Trusted => format!(
            "{} is a trusted publisher of this site",
            manifest.id().publisher()
        ),
        Trust::NotChecked => "not checked, like grants; name a site with --site".to_owned(),
    };
    let templates = templates(package).map(|(language, names)| {
        let count = match names.len() {
            1 => "1 template".to_owned(),
            count => format!("{count} templates"),
        };
        ("templates", format!("{language}, {count}"))
    });
    let lines = [
        Some((
            "requires",
            format!(
                "host interface {}; this version of WhisperCMS has {}",
                manifest.host,
                HostInterface::CURRENT
            ),
        )),
        Some((
            "files",
            format!("{}, {}", package.files().len(), size(package.size())),
        )),
        templates,
        Some(("signed by", package.signer().to_string())),
        Some(("package", package.fingerprint().to_string())),
        Some(("trust", trust)),
    ];
    for (label, value) in lines.into_iter().flatten() {
        let _ = writeln!(text, "{label:<11}{value}");
    }
    text.push_str("capabilities\n");
    if manifest.capabilities.is_empty() {
        text.push_str("  none\n");
    }
    text.push_str(&capabilities(package, policy));
    text.push_str(&events(package));
    text.push_str(&plugin_events_of(manifest));
    text.push_str(&endpoints::lines_of(manifest, origin));
    let granted = policy.map(|policy| services::granted(policy, manifest));
    text.push_str(&services::lines_of(manifest, granted.as_ref()));
    text.push_str(&settings::lines_of(manifest, checked));
    text.push_str(&settings::problems_text(checked));
    text.push_str(&routes(package));
    text.push_str(&places::lines_of(&manifest.templates));
    text.push_str(&places::widgets_of([manifest]));
    text.push_str(&component::lines_of([manifest]));
    text.push_str(&library::lines_of(manifest));
    text.push_str(&library::use_of(manifest));
    text.push_str(&crawlers::lines_of(manifest));
    text.push_str(&refusals(manifest));
    text
}

/// What the theme of `manifest` does not accept of plugins; nothing for one that accepts everything,
/// and for a plugin (specs/026-plugin-response-proposals FR-033).
pub fn refusals(manifest: &Manifest) -> String {
    let line = |what: &str, refused: Vec<&str>| {
        if refused.is_empty() {
            String::new()
        } else {
            format!(
                "does not accept from plugins{what}\n  {}\n",
                refused.join(", ")
            )
        }
    };
    let rules = &manifest.accepts;
    let pages = line("", rules.refused().map(AcceptanceRule::key).collect());
    let feeds = rules.refused_in_feeds().map(AcceptanceRule::key).collect();
    pages + &line(" for feeds", feeds)
}

/// The routes that `package` answers, each with its method; nothing for a plugin.
pub fn routes(package: &CheckedPackage) -> String {
    routes_of(package.manifest())
}

/// The routes that `manifest` lists, as [`routes`] shows them.
pub fn routes_of(manifest: &Manifest) -> String {
    let routes = manifest.routes.as_ref();
    let lines = routes.into_iter().flat_map(Routes::all);
    let lines: String = lines.fold(String::new(), |mut text, route| {
        let _ = writeln!(text, "  {route}");
        text
    });
    if lines.is_empty() {
        lines
    } else {
        format!("routes\n{lines}")
    }
}

/// The events that `package` subscribes to, what each shows it, and what each needs
/// (specs/022-event-bus-phases contracts/whisper-cli.md). Nothing for one that subscribes to none.
pub fn events(package: &CheckedPackage) -> String {
    events_of(package.manifest())
}

/// The events that `manifest` subscribes to, as [`events`] shows them.
pub fn events_of(manifest: &Manifest) -> String {
    let events = &manifest.events;
    let width = events.iter().map(|event| event.as_str().len()).max();
    width.map_or_else(String::new, |width| {
        events
            .iter()
            .fold("events\n".to_owned(), |mut text, event| {
                let needs = event.needs().map(|needed| format!("  needs {needed}"));
                let (name, shows) = (event.as_str(), event.shows());
                let needs = needs.unwrap_or_default();
                let _ = writeln!(text, "  {name:<width$}  {shows}{needs}");
                text
            })
    })
}

/// The events that the plugin of `manifest` emits and those of others that it listens to, each with its
/// values (specs/081-plugin-events contracts/configuration.md). Nothing for one that has neither.
pub fn plugin_events_of(manifest: &Manifest) -> String {
    let emits = manifest.emits.iter().map(|(name, event)| {
        let meaning = event.description.as_ref();
        let meaning = meaning.map_or_default(|text| format!("  {}", text.as_str()));
        format!("  {name}{meaning}\n{}", values(&event.shape))
    });
    let listens = manifest.listens.iter().map(|(name, subscription)| {
        let need = subscription.need.as_str();
        format!("  {name}  {need}\n{}", values(&subscription.shape))
    });
    let part = |title: &str, lines: Vec<String>| {
        if lines.is_empty() {
            String::new()
        } else {
            format!("{title}\n{}", lines.concat())
        }
    };
    part("emits", emits.collect()) + &part("listens to", listens.collect())
}

/// The lines of the values of an event.
fn values(shape: &EventShape) -> String {
    let values = shape.values();
    let width = values.keys().map(|name| name.as_str().len()).max();
    let width = width.unwrap_or_default();
    let lines = values.iter();
    let lines: Vec<_> = lines
        .map(|(name, of)| format!("    {:<width$}  {of}\n", name.as_str()))
        .collect();
    lines.concat()
}

/// The events of [`plugin_events_of`], as docs/schemas/extension-report.schema.json describes them:
/// `emits` and `listens`.
pub fn plugin_events_json(manifest: &Manifest) -> (Value, Value) {
    let values = |shape: &EventShape| -> Value {
        let values = shape.values().iter();
        let values = values.map(|(name, value)| {
            json!({
                "name": name.as_str(),
                "type": value.of.to_string(),
                "optional": value.optional,
            })
        });
        values.collect()
    };
    let emits = manifest.emits.iter().map(|(name, event)| {
        json!({
            "name": name.as_str(),
            "description": event.description.as_ref().map(ShownText::as_str),
            "values": values(&event.shape),
        })
    });
    let listens = manifest.listens.iter().map(|(name, subscription)| {
        json!({
            "name": name.to_string(),
            "need": subscription.need.as_str(),
            "values": values(&subscription.shape),
        })
    });
    (emits.collect(), listens.collect())
}

/// What `package` requests, whether the site grants it by `policy`, and what would grant the rest.
/// Nothing for a package that requests nothing.
pub fn capabilities(package: &CheckedPackage, policy: Option<&PolicySet>) -> String {
    let manifest = package.manifest();
    let granted = policy.map(|policy| policy.granted(manifest.id()));
    let mut text = String::new();
    for (capability, need) in &manifest.capabilities {
        let state = granted.as_ref().map_or("", |granted| {
            if granted.contains(capability) {
                "  granted"
            } else {
                "  not granted"
            }
        });
        let (need, allows) = (need.as_str(), capability.allows());
        let _ = writeln!(text, "  {capability}  {need}  {allows}{state}");
    }
    let advice = policy
        .and_then(|policy| grant_advice(policy, manifest))
        .map(|advice| {
            let lines = advice.lines.lines();
            let lines: Vec<_> = lines
                .map(|line| format!("{}\n", format!("  {line}").trim_end()))
                .collect();
            format!("To grant them, {}:\n{}", advice.action, lines.concat())
        });
    text.push_str(&advice.unwrap_or_default());
    text
}

/// The language of the templates of `package`, and their names in order; `None` for a package
/// without templates. A package that passed its check has compiled every template it has.
fn templates(package: &CheckedPackage) -> Option<(TemplateLanguage, Vec<TemplateName>)> {
    let mut names: Vec<_> = package
        .files()
        .iter()
        .filter_map(|(path, _)| TemplateName::of(path))
        .collect();
    names.sort();
    let language = package.manifest().template_language;
    language
        .filter(|_| !names.is_empty())
        .map(|language| (language, names))
}

/// `bytes` in the unit that suits it, with one decimal.
fn size(bytes: u64) -> String {
    let (unit, name) = if bytes < 1_000_000 {
        (1_000, "KB")
    } else {
        (1_000_000, "MB")
    };
    // Rounded up, so that no package looks empty.
    let tenths = (bytes * 10).div_ceil(unit);
    format!("{}.{} {name}", tenths / 10, tenths % 10)
}

/// The fields of a report that describe `package`, on the site `on`.
pub fn extension_json(package: &CheckedPackage, on: OnSite<'_>) -> Value {
    let OnSite {
        policy,
        origin,
        settings: checked,
    } = on;
    let manifest = package.manifest();
    let granted = policy.map(|policy| policy.granted(manifest.id()));
    let capabilities: Vec<_> = manifest
        .capabilities
        .iter()
        .map(|(capability, need)| {
            json!({
                "name": capability.as_str(),
                "need": need.as_str(),
                "allows": capability.allows(),
                "granted": granted.as_ref().map(|granted| granted.contains(capability)),
            })
        })
        .collect();
    let grant = policy
        .and_then(|policy| grant_advice(policy, manifest))
        .map(|advice| advice.lines);
    let (emits, listens) = plugin_events_json(manifest);
    let granted_services = policy.map(|policy| services::granted(policy, manifest));
    let in_feeds: Vec<_> = { manifest.accepts.refused_in_feeds() }
        .map(AcceptanceRule::key)
        .collect();
    json!({
        "id": manifest.id().to_string(),
        "version": manifest.version.to_string(),
        "kind": manifest.kind.as_str(),
        "publisher": manifest.id().publisher().as_str(),
        "name": manifest.name.as_ref().map(ShownText::as_str),
        "description": manifest.description.as_ref().map(ShownText::as_str),
        "license": manifest.license.as_ref().map(ShownText::as_str),
        "homepage": manifest.homepage.as_ref().map(HomePage::as_str),
        "requires_host_interface": manifest.host.to_string(),
        "host_interface": HostInterface::CURRENT.to_string(),
        "files": package.files().len(),
        "size": package.size(),
        "signer": package.signer().to_string(),
        "package": package.fingerprint().to_string(),
        "trusted": (package.trust() == Trust::Trusted).then_some(true),
        "capabilities": capabilities,
        "grant": grant,
        "templates": templates(package).map(|(language, names)| json!({
            "language": language.as_str(),
            "names": names.iter().map(TemplateName::as_str).collect::<Vec<_>>(),
        })),
        "routes": manifest.routes.as_ref().map_or_default(|routes| {
            routes.all().iter().map(ToString::to_string).collect::<Vec<_>>()
        }),
        "locations": places::json_of(manifest.templates.locations.all()),
        "regions": places::json_of(manifest.templates.regions.all()),
        "widgets": places::json_of(manifest.widgets.all()),
        "components": component::json_of(manifest),
        "media": library::json_of(manifest),
        "discovery": crawlers::json_of(manifest),
        "not_accepted": manifest.accepts.refused().map(AcceptanceRule::key).collect::<Vec<_>>(),
        "not_accepted_in_feeds": in_feeds,
        "events": manifest.events.iter().map(|event| json!({
            "name": event.as_str(),
            "shows": event.shows(),
            "needs": event.needs().map(Capability::as_str),
        })).collect::<Vec<_>>(),
        "emits": emits,
        "listens": listens,
        "endpoints": endpoints::json_of(manifest, origin),
        "services": services::json_of(manifest, granted_services.as_ref()),
        "tells_of_visitors": manifest.tells_of_visitors(),
        "settings": settings::json_of(manifest, checked),
    })
}
