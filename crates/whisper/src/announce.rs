//! What the operator is told of a server and its site (specs/040-blue-green-swaps research R12).

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::net::SocketAddr;

use adapter_http::Stopped;
use adapter_sandbox::PreparedModule;
use adapter_templates::Compiled;
use application::configuration::ProblemCode;
use application::extensions::outbound::ServiceKeys;
use application::extensions::{
    CheckedSettings, Registered, SecretProblem, SecretWarning, subscriptions,
};
use application::index::RebuildError;
use application::proposals::Mode;
use application::regions::WhyNotShown;
use application::serving::{IndexUse, ServedState, StartError, StartStep, StartWarning};
use application::themes::NotShown;
use domain::address::NOTICE_ADDRESS;
use domain::certificate::CertificateFacts;
use domain::configuration::{EnvironmentName, KeptOut};
use domain::extension::{
    Capability, EXTENSIONS_DIRECTORY, EventName, ExtensionVersion, FileRole, Manifest, Subscriber,
    Templates as Said,
};
use domain::notice::NoticeSender;
use domain::plugin_event::PluginEventName;
use domain::policy::ExtensionId;
use domain::repository::{BranchUpdate, CommitId, IntegrityReport, UpdateStatus};
use domain::serving_way::WayProblem;
use domain::theme::{Locations, Routes};
use serde_json::{Value, json};

use crate::certificate::NoCertificate;
use crate::cli::ReportFormat;
use crate::component;
use crate::extension::endpoints::{json, lines};
use crate::extension::{places, services, settings};
use crate::library;
use crate::make::Extensions;
use crate::rebuild_index::{items, rebuild_status, refuse_invalid};
use crate::report::{ExitStatus, render};
use crate::repository::{git_status, problem_lines};
use crate::validate::detail;

/// What is told once the site is served.
pub struct Announcement {
    pub format: ReportFormat,
    pub way: &'static str,
    pub mode: Mode,
    /// Whom a certificate may have to be waited for from.
    pub authority: String,
    pub url: String,
    pub address: SocketAddr,
    pub state: ServedState,
    pub index: IndexUse,
    /// The theme that shows the site, and the installed extensions, as JSON has them.
    pub theme: Value,
    pub proxy: Value,
    pub extensions: Value,
    /// Whose notices are taken, and where, if any are.
    pub notices: Value,
    /// Why search engines are asked not to list the site, and which environment they may list.
    pub kept_out: Option<KeptOut>,
    pub public: String,
    /// The newest commit, if it is not served, and why.
    pub held_back: Value,
}

impl Announcement {
    /// Says that the site is served, with `certificate` if it is encrypted here.
    pub fn tell(&self, certificate: Option<&CertificateFacts>) {
        print(&match self.format {
            ReportFormat::Human => {
                let certificate = certificate.map_or_else(String::new, |facts| {
                    format!(
                        "certificate {}, by {}, until {}\n",
                        facts.names().join(", "),
                        facts.issuer(),
                        facts.not_after()
                    )
                });
                let (url, fingerprint) = (&self.url, &self.state.fingerprint);
                let mode = match self.mode {
                    Mode::Serving => "",
                    Mode::Development { dry_run: false } => {
                        "development answers show what plugins do\n"
                    }
                    Mode::Development { dry_run: true } => {
                        "development dry run: answers show what plugins would do\n"
                    }
                };
                let engines = self.search_engines();
                format!(
                    "{certificate}{mode}{engines}serving     {url}  fingerprint {fingerprint}\n"
                )
            }
            ReportFormat::Json => format!("{}\n", self.json(certificate)),
        });
    }

    /// The line that says whether search engines may list the site.
    fn search_engines(&self) -> String {
        let (public, environment) = (&self.public, &self.state.environment);
        let reason = match self.kept_out {
            None => return "search engines  may list this site\n".to_owned(),
            Some(KeptOut::Setting) => "`discovery.search_engines` is `false`".to_owned(),
            Some(KeptOut::Environment) => {
                format!("this is `{environment}`, and the public environment is `{public}`")
            }
        };
        format!("search engines  are asked not to list this site: {reason}\n")
    }

    /// Says that the site is not served yet. The log tells why when it takes long.
    pub fn wait(&self) {
        if self.format == ReportFormat::Human {
            let authority = &self.authority;
            print(&format!("waiting     for a certificate from {authority}\n"));
        }
    }

    fn json(&self, certificate: Option<&CertificateFacts>) -> Value {
        json!({
            "outcome": "serving",
            "way": self.way,
            "url": self.url,
            "address": self.address.to_string(),
            "environment": self.state.environment.as_str(),
            "commit": self.state.commit.as_str(),
            "fingerprint": self.state.fingerprint.to_string(),
            "certificate": certificate.map(|facts| json!({
                "names": facts.names(),
                "issuer": facts.issuer(),
                "ends": facts.not_after().to_string(),
            })),
            "index": index_word(self.index),
            "mode": match self.mode {
                Mode::Serving => "serving",
                Mode::Development { dry_run: false } => "development",
                Mode::Development { dry_run: true } => "dry-run",
            },
            "theme": self.theme,
            "proxy": self.proxy,
            "extensions": self.extensions,
            "notices": self.notices,
            "kept_out": self.kept_out.map(KeptOut::as_str),
            "held_back": self.held_back,
        })
    }
}

/// Whose notices are taken on the site at `origin`, if any are, as docs/schemas/serve.schema.json describes it.
pub fn notices_json(from: Option<NoticeSender>, origin: &str) -> Value {
    from.map_or(
        Value::Null,
        |from| json!({ "from": from.as_str(), "address": format!("{origin}{NOTICE_ADDRESS}") }),
    )
}

/// The endpoints that are `registered` on the site at `origin`, each with what callers need, and
/// whether the server has it.
pub fn endpoints_lines(registered: &Registered, origin: &str) -> String {
    let plugins = registered.table().plugins().iter();
    let plugins = plugins.filter(|(_, endpoints)| !endpoints.is_empty());
    let lines = plugins.map(|(id, endpoints)| {
        let state = |name: &_| {
            if registered.has_secret(id, name) {
                ""
            } else {
                ", which is not there"
            }
        };
        format!(
            "endpoints   {id}\n{}",
            lines(id, endpoints, Some(origin), state)
        )
    });
    lines.collect::<Vec<_>>().concat()
}

/// The same as docs/schemas/serve.schema.json describes it.
pub fn endpoints_json(registered: &Registered, origin: &str) -> Value {
    let plugins = registered.table().plugins().iter();
    let all = plugins.flat_map(|(id, endpoints)| {
        let all = endpoints.all().iter();
        all.map(move |(name, endpoint)| {
            let available = endpoint.proof().is_none() || registered.has_secret(id, name);
            let mut one = json(id, (name, endpoint), Some(origin));
            one.as_object_mut().into_iter().for_each(|one| {
                one.insert("extension".to_owned(), json!(id.to_string()));
                one.insert("available".to_owned(), json!(available));
            });
            one
        })
    });
    all.collect()
}

/// The services that the loaded plugins declare, each with what the site grants, and whether the server
/// has its key.
pub fn services_lines(found: &Extensions, keys: &ServiceKeys) -> String {
    let plugins = found.loaded.iter();
    let plugins = plugins.filter(|one| !one.package.manifest().services.is_empty());
    let lines = plugins.map(|one| {
        let (id, granted) = (one.id(), one.access.services());
        let state = |host: &_| {
            if granted.get(host).is_none() || keys.has(id, host) {
                ""
            } else {
                ", which is not there"
            }
        };
        let services = &one.package.manifest().services;
        let lines = services::lines(id, services, Some(granted), state);
        format!("services    {id}\n{lines}")
    });
    lines.collect::<Vec<_>>().concat()
}

/// The same as docs/schemas/serve.schema.json describes it.
pub fn services_json(found: &Extensions, keys: &ServiceKeys) -> Value {
    let all = found.loaded.iter().flat_map(|one| {
        let (id, granted) = (one.id(), one.access.services());
        let all = one.package.manifest().services.all().iter();
        all.map(move |(host, service)| {
            let has_key = service.key().is_none() || keys.has(id, host);
            let mut json = services::json(id, (host, service), Some(granted));
            json.as_object_mut().into_iter().for_each(|json| {
                let available = granted.get(host).is_some() && has_key;
                json.insert("extension".to_owned(), json!(id.to_string()));
                json.insert("available".to_owned(), json!(available));
            });
            json
        })
    });
    all.collect()
}

/// The settings that the loaded extensions declare, each with where its value comes from.
pub fn settings_lines(found: &Extensions) -> String {
    settings::lines_of_all(with_settings(found))
}

/// The manifest of each extension that is used, with where its settings come from: those that are loaded, and
/// the child theme that shows the site.
pub fn with_settings(found: &Extensions) -> impl Iterator<Item = (&Manifest, &CheckedSettings)> {
    let loaded = found.loaded.iter().map(|one| (&one.package, &one.sources));
    let child = found.child.iter().map(|one| (&one.package, &one.sources));
    let all = loaded.chain(child);
    all.map(|(package, sources)| (package.manifest(), sources))
}

/// The same as docs/schemas/serve.schema.json describes it.
pub fn settings_json(found: &Extensions) -> Value {
    let all = with_settings(found).flat_map(|(manifest, sources)| {
        let id = manifest.id().to_string();
        let all = settings::json_of(manifest, Some(sources));
        all.into_iter().map(move |mut json| {
            json.as_object_mut().into_iter().for_each(|json| {
                json.insert("extension".to_owned(), json!(id));
            });
            json
        })
    });
    all.collect()
}

/// What the operator is told of an endpoint without its secret for `environment`, and what they can do.
pub fn secret_text(warning: &SecretWarning, environment: &EnvironmentName) -> String {
    let SecretWarning {
        plugin,
        endpoint,
        secret,
        problem,
    } = warning;
    let problem = match problem {
        SecretProblem::Unread(error) => error.to_string(),
        SecretProblem::Unfit(error) => format!("the secret `{secret}` {error}"),
    };
    format!(
        "warning: the endpoint `{endpoint}` of {plugin} is not available, as it cannot check proofs: \
         {problem}\n  = help: store the secret with `whisper secret set {secret} --environment \
         {environment}`, and start the server again\n"
    )
}

/// Reports why the settings describe no way to serve.
pub fn refuse_way(format: ReportFormat, problems: &[WayProblem]) -> ExitStatus {
    let reason = problems.first().map_or("invalid", |problem| problem.kind());
    let text: String = problems.iter().map(render).collect();
    refuse(format, reason, &text, &way_text(problems));
    ExitStatus::InvalidConfiguration
}

/// What is wrong with the way to serve, in one line.
pub fn way_text(problems: &[WayProblem]) -> String {
    let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
    messages.join("; ")
}

/// Reports that others could see what a developer is shown.
pub fn refuse_development(format: ReportFormat) -> ExitStatus {
    let message = "in development mode, answers show which plugins the site has and what they do, and \
                   this server is not only for this machine";
    let help = "listen for this machine only, such as at `127.0.0.1:8080`, without a certificate and \
                without `behind_proxy`; or leave out --development";
    let text = format!("error: {message}\n  = help: {help}\n");
    refuse(format, "development_exposed", &text, message);
    ExitStatus::InvalidConfiguration
}

/// Reports why there is no certificate to serve with, and none can be obtained.
pub fn refuse_certificate(format: ReportFormat, error: &NoCertificate) -> ExitStatus {
    refuse(format, error.reason(), &render(error), &error.to_string());
    error.status()
}

/// What is said after a stop.
pub fn stopped_line(stopped: Stopped) -> String {
    match stopped.closed {
        0 => "stopped\n".to_owned(),
        closed => format!("stopped; connections closed before they were finished: {closed}\n"),
    }
}

pub const fn index_word(index: IndexUse) -> &'static str {
    match index {
        IndexUse::Reused => "reused",
        IndexUse::Updated => "updated",
        IndexUse::Renewed => "renewed",
        IndexUse::Built => "built",
    }
}

/// Says that `step` is done, or what it warns of.
fn tell(format: ReportFormat, step: &StartStep<'_, PreparedModule, Compiled>) {
    let line = match step {
        StartStep::Warning(warning) => {
            warn(&warning_text(warning));
            return;
        }
        StartStep::Repository {
            environment,
            branch,
            commit,
        } => format!("repository  {environment}  {branch}  {}\n", commit.short()),
        StartStep::Integrity => "integrity   no problems\n".to_owned(),
        // The content is checked with the configuration, and the next line tells of both.
        StartStep::Configuration => return,
        StartStep::Extensions(found) => match extensions_line(found) {
            Some(line) => line,
            None => return,
        },
        StartStep::Theme { named, extensions } => theme_line(*named, extensions),
        StartStep::Content { build, index } => {
            let used = match index {
                IndexUse::Renewed => "built for this version",
                index => index_word(*index),
            };
            format!("index       {used}, {}\n", items(build))
        }
    };
    if format == ReportFormat::Human {
        print(&line);
    }
}

/// That widgets cannot be shown, each `unshown` with the setting that is wrong, and why.
pub fn unshown_text(unshown: &[(String, WhyNotShown)]) -> String {
    let unshown = unshown
        .iter()
        .map(|(setting, why)| format!("`{setting}` ({why})"));
    let unshown: Vec<_> = unshown.collect();
    format!(
        "warning: a widget cannot be shown: {}; everything else is shown, and `whisper validate` tells more\n",
        unshown.join(", ")
    )
}

/// What the operator is told of `warning`, and what they can do.
pub fn warning_text(warning: &StartWarning) -> String {
    match warning {
        StartWarning::Refused(update) => format!(
            "warning: {} ({}): {}; `whisper pull` tells more\n",
            update.environment,
            update.branch,
            refusal_text(update)
        ),
        StartWarning::EventsLeftOut(left) => {
            let events: Vec<_> = left.events.iter().map(|event| event.as_str()).collect();
            let needed: BTreeSet<_> = left
                .events
                .iter()
                .filter_map(|event| event.needs())
                .collect();
            let needed: Vec<_> = needed.iter().map(|one| format!("`{one}`")).collect();
            format!(
                "warning: the extension {} does not get {}, as the policy does not grant it {}; \
                 `whisper validate` tells how to grant it\n",
                left.extension,
                events.join(", "),
                needed.join(", ")
            )
        }
        StartWarning::PluginEventLeftOut(unfit) => {
            format!("warning: {unfit}; `whisper validate` tells more\n")
        }
        StartWarning::Theme { theme, why } => {
            let why = match why {
                NotShown::NotInstalled => "is not installed",
                NotShown::NotATheme => "is a plugin",
                NotShown::Refused => "is not loaded",
            };
            format!(
                "warning: the theme {theme} {why}, so the site is shown on the built-in pages; \
                 `whisper validate` tells more\n"
            )
        }
        StartWarning::Settings(problem) => format!(
            "warning: {}: {} ({}); `whisper validate` tells more\n",
            problem.file.display(),
            problem.message,
            problem.code
        ),
        StartWarning::SettingsNotInstalled(notice) => format!(
            "warning: {}: {}; `whisper validate` tells more\n",
            notice.file.display(),
            notice.message
        ),
        StartWarning::MenusLeadNowhere(missing) => {
            let missing: Vec<_> = missing
                .iter()
                .map(|(setting, to)| format!("`{setting}` (`{to}`)"))
                .collect();
            format!(
                "warning: a menu leads to something that is not there: {}; it is shown without that, and \
                 `whisper validate` tells more\n",
                missing.join(", ")
            )
        }
        StartWarning::ComponentsNotShown(uses) => {
            format!("warning: {}", component::not_shown(*uses))
        }
        StartWarning::LibraryNotUsable(one) => format!("warning: {}", library::not_usable(one)),
        StartWarning::WidgetsNotShown(unshown) => unshown_text(unshown),
        StartWarning::RoutesHidden { theme, routes } => {
            let routes: Vec<_> = routes.iter().map(|route| format!("`{route}`")).collect();
            format!(
                "warning: visitors do not get to {} of the theme {theme}, as the site has something \
                 else there; `whisper validate` tells more\n",
                routes.join(", ")
            )
        }
        StartWarning::Extension(package) => {
            let what = if package.place == EXTENSIONS_DIRECTORY {
                "something in the folder extensions".to_owned()
            } else {
                format!("the extension {}", package.place)
            };
            let more = match package.reason {
                // That command runs nothing, so it cannot tell why something does not start.
                ProblemCode::FailedStart => "; the site is served without it\n".to_owned(),
                // The lines that would grant it.
                ProblemCode::CapabilityNotGranted => {
                    let help = package.help().map(|help| detail("help", help));
                    format!("\n{}", help.unwrap_or_default())
                }
                _ => "; `whisper validate` tells more\n".to_owned(),
            };
            format!(
                "warning: {what} is not loaded: {} ({}){more}",
                package.message(),
                package.reason
            )
        }
    }
}

/// The events that `extension` of `found` was registered for, in their order.
pub fn registered(found: &Extensions, extension: &ExtensionId) -> Vec<&'static str> {
    let subscriptions = subscriptions(found);
    let events = EventName::ALL.iter().copied();
    events
        .filter(|event| subscriptions.handlers(*event).contains(extension))
        .map(EventName::as_str)
        .collect()
}

/// The events of other plugins that those of `found` get, each with its subscribers in the order in
/// which they are told, and whether these hear of visitors' requests.
pub fn plugin_events(found: &Extensions) -> Vec<(String, Vec<Subscriber>)> {
    let subscriptions = subscriptions(found);
    let emits = found.loaded.iter().flat_map(|one| {
        let manifest = one.package.manifest();
        let names = manifest.emits.keys().cloned();
        names.map(|name| PluginEventName::new(manifest.id().clone(), name))
    });
    emits
        .map(|event| {
            (
                event.to_string(),
                subscriptions.subscribers(&event).to_vec(),
            )
        })
        .filter(|(_, subscribers)| !subscribers.is_empty())
        .collect()
}

/// The theme that shows a site.
pub struct ShownTheme<'a> {
    version: &'a ExtensionVersion,
    /// Its parent, if it has one, whose code runs.
    parent: Option<&'a (ExtensionId, ExtensionVersion)>,
    routes: &'a Routes,
    /// What it says of its templates, among it where it can show menus and widgets, those of the parent included.
    said: &'a Said,
    /// How many assets there are, those of the parent included.
    assets: usize,
}

/// The theme `named` of `found`, if it is loaded and is one.
pub fn shown<'a>(named: Option<&ExtensionId>, found: &'a Extensions) -> Option<ShownTheme<'a>> {
    let named = named?;
    let code = &found.showing(named)?.package;
    let routes = code.manifest().routes.as_ref()?;
    let child = found.child.as_ref().map(|child| &child.theme);
    let child = child.filter(|child| child.child.0 == *named);
    let assets = code.files().iter();
    let assets = assets.filter(|(path, _)| path.role() == Some(FileRole::Asset));
    Some(ShownTheme {
        version: child.map_or(&code.manifest().version, |child| &child.child.1),
        parent: child.map(|child| &child.code),
        routes,
        said: child.map_or(&code.manifest().templates, |child| &child.said),
        assets: child.map_or_else(|| assets.count(), |child| child.assets.iter().count()),
    })
}

/// How the site is shown: through the theme `named`, or on the built-in pages.
pub fn theme_line(named: Option<&ExtensionId>, found: &Extensions) -> String {
    match (named, shown(named, found)) {
        (Some(named), Some(theme)) => {
            let parent = theme.parent.map_or_default(|(parent, version)| {
                format!(", with its parent {parent} {version}")
            });
            format!(
                "theme       {named} {}{parent}; routes {}; assets {}\n{}",
                theme.version,
                theme.routes.all().len(),
                theme.assets,
                places::lines_of(theme.said)
            )
        }
        (Some(named), None) => {
            format!("theme       {named}, not loaded; the built-in pages are shown\n")
        }
        (None, _) => "theme       none; the built-in pages are shown\n".to_owned(),
    }
}

/// The same as docs/schemas/serve.schema.json describes it.
pub fn theme_json(named: Option<&ExtensionId>, found: &Extensions) -> Value {
    let shown = shown(named, found);
    let shown = shown.as_ref();
    let routes = shown.map_or_default(|theme| theme.routes.all());
    let places = |of: fn(&Said) -> &Locations| {
        shown.map_or_else(|| json!([]), |theme| places::json_of(of(theme.said).all()))
    };
    let state = match (named, shown) {
        (_, Some(_)) => "active",
        (Some(_), None) => "not-loaded",
        (None, None) => "none",
    };
    json!({
        "state": state,
        "id": named.map(ToString::to_string),
        "version": shown.map(|theme| theme.version.to_string()),
        "parent": shown.and_then(|theme| theme.parent).map(|(id, version)| {
            json!({ "id": id.to_string(), "version": version.to_string() })
        }),
        "routes": routes.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "locations": places(|said| &said.locations),
        "regions": places(|said| &said.regions),
    })
}

/// The extensions of `found` that are not refused, if the site has any at all.
pub fn extensions_line(found: &Extensions) -> Option<String> {
    let loaded: Vec<String> = found
        .loaded
        .iter()
        .map(|extension| {
            let manifest = extension.package.manifest();
            let granted = extension.access.granted().iter();
            let granted: Vec<_> = granted.map(|one| format!(" {one}")).collect();
            let events = registered(found, extension.id());
            let events = if events.is_empty() {
                String::new()
            } else {
                format!("; events {}", events.join(" "))
            };
            format!(
                "{} {} ({}){}{events}",
                manifest.id(),
                manifest.version,
                manifest.kind,
                granted.concat()
            )
        })
        .chain(found.child.iter().map(|child| {
            let (id, version) = &child.theme.child;
            format!("{id} {version} (theme, without code)")
        }))
        .chain(found.installed.iter().map(|package| {
            let manifest = package.manifest();
            format!("{} {} (theme, not used)", manifest.id(), manifest.version)
        }))
        .collect();
    match (loaded.as_slice(), found.refused.as_slice()) {
        ([], []) => None,
        ([], _) => Some("extensions  none\n".to_owned()),
        _ => Some(format!(
            "extensions  {}\n{}{}{}{}{}",
            loaded.join(", "),
            handlers_line(found),
            plugin_events_line(found),
            places::widgets_of(found.loaded.iter().map(|one| one.package.manifest())),
            component::lines_of(found.loaded.iter().map(|one| one.package.manifest())),
            library::provided_by(found.loaded.iter().map(|one| one.package.manifest())),
        )),
    }
}

/// Who handles each event in which order, if anyone handles one.
pub fn handlers_line(found: &Extensions) -> String {
    let handlers: Vec<_> = handlers(found)
        .into_iter()
        .map(|(event, ids)| format!("{event} {}", ids.join(" ")))
        .collect();
    if handlers.is_empty() {
        String::new()
    } else {
        format!("handlers    {}\n", handlers.join("; "))
    }
}

/// Who is told of which event of another plugin, if anyone is.
pub fn plugin_events_line(found: &Extensions) -> String {
    let events: Vec<_> = plugin_events(found)
        .into_iter()
        .map(|(event, subscribers)| {
            let subscribers = subscribers.iter().map(|one| {
                let only = if one.observes {
                    ""
                } else {
                    " (not during requests)"
                };
                format!(" {}{only}", one.extension)
            });
            event + &subscribers.collect::<Vec<_>>().concat()
        })
        .collect();
    if events.is_empty() {
        String::new()
    } else {
        format!("told        {}\n", events.join("; "))
    }
}

/// The handlers of each event that has any, in the order in which they run.
pub fn handlers(found: &Extensions) -> Vec<(&'static str, Vec<String>)> {
    let subscriptions = subscriptions(found);
    let events = EventName::ALL.iter().map(|event| {
        let ids = subscriptions.handlers(*event).iter();
        (event.as_str(), ids.map(ToString::to_string).collect())
    });
    events
        .filter(|(_, ids): &(_, Vec<_>)| !ids.is_empty())
        .collect()
}

/// `found` as docs/schemas/serve.schema.json describes it.
pub fn extensions_json(
    found: &Extensions,
    endpoints: &Registered,
    origin: &str,
    keys: &ServiceKeys,
) -> Value {
    let loaded: Vec<Value> = found
        .loaded
        .iter()
        .map(|extension| {
            let manifest = extension.package.manifest();
            let names = |capabilities: &BTreeSet<Capability>| -> Vec<&str> {
                capabilities.iter().map(|one| one.as_str()).collect()
            };
            json!({
                "id": manifest.id().to_string(),
                "version": manifest.version.to_string(),
                "kind": manifest.kind.as_str(),
                "package": extension.package.fingerprint().to_string(),
                "capabilities": names(extension.access.granted()),
                "denied": names(extension.access.denied()),
                "events": registered(found, extension.id()),
                "widgets": places::json_of(manifest.widgets.all()),
                "components": component::json_of(manifest),
                "media": library::json_of(manifest),
            })
        })
        .collect();
    let refused: Vec<Value> = found
        .refused
        .iter()
        .map(|package| {
            json!({
                "path": package.place,
                "reason": package.reason.as_str(),
                "message": package.message(),
            })
        })
        .collect();
    let child = found.child.iter().map(|child| &child.package);
    let installed: Vec<Value> = child
        .chain(&found.installed)
        .map(|package| {
            json!({
                "id": package.manifest().id().to_string(),
                "version": package.manifest().version.to_string(),
                "package": package.fingerprint().to_string(),
            })
        })
        .collect();
    let handlers: Vec<Value> = handlers(found)
        .into_iter()
        .map(|(event, ids)| json!({ "event": event, "extensions": ids }))
        .collect();
    let plugin_events = plugin_events(found).into_iter();
    let plugin_events = plugin_events.map(|(event, subscribers)| {
        let subscribers = subscribers.iter().map(|one| {
            json!({
                "extension": one.extension.to_string(),
                "during_requests": one.observes,
            })
        });
        json!({ "event": event, "subscribers": subscribers.collect::<Vec<_>>() })
    });
    let plugin_events: Vec<Value> = plugin_events.collect();
    json!({
        "loaded": loaded,
        "installed": installed,
        "refused": refused,
        "handlers": handlers,
        "plugin_events": plugin_events,
        "endpoints": endpoints_json(endpoints, origin),
        "services": services_json(found, keys),
        "settings": settings_json(found),
    })
}

/// Why the branch of `update` was not moved to the remote's commit.
pub fn refusal_text(update: &BranchUpdate) -> String {
    let otherwise = match update.status {
        UpdateStatus::Missing { .. } => "the remote does not have the branch any more",
        _ => "the remote's history was rewritten, so the branch was not moved",
    };
    update.refusal.as_ref().map_or_else(
        || otherwise.to_owned(),
        |refusal| {
            format!(
                "commit {} was refused, so the last verified commit before it is used: {refusal}",
                refusal.commit.short()
            )
        },
    )
}

/// Reports why the site cannot be served, as the command that checks the same thing reports it, and
/// gives that command's status.
pub fn refuse_start(format: ReportFormat, error: &StartError) -> ExitStatus {
    let (status, text) = match error {
        StartError::Configuration(invalid) => {
            return refuse_invalid(format, invalid, "configuration");
        }
        StartError::Policy(invalid) => return refuse_invalid(format, invalid, "policy"),
        StartError::Index(RebuildError::Invalid(invalid)) => {
            return refuse_invalid(format, invalid, "content");
        }
        StartError::Damaged(report) => (ExitStatus::InvalidInput, damage(report)),
        StartError::EnvironmentRequired { .. } | StartError::BranchesDisagree { .. } => {
            (ExitStatus::Usage, render(error))
        }
        StartError::Git(error) => (git_status(error), render(error)),
        StartError::Index(error) => (rebuild_status(error), render(error)),
    };
    refuse(format, error.kind(), &text, &error.to_string());
    status
}

/// The problems of `report`, and where to find what to do.
pub fn damage(report: &IntegrityReport) -> String {
    format!(
        "{}error: the repository is not sound; correct this, or clone it again into an empty site \
         directory, and check it with `whisper integrity`\n",
        problem_lines(report)
    )
}

/// Reports a refusal: `text` to people, or `reason` and `message` as JSON.
pub fn refuse(format: ReportFormat, reason: &str, text: &str, message: &str) {
    match format {
        ReportFormat::Human => warn(text),
        ReportFormat::Json => print(&format!(
            "{}\n",
            json!({ "outcome": "refused", "reason": reason, "message": message })
        )),
    }
}

/// Writes `text` to standard output at once, ignoring write failures.
pub fn print(text: &str) {
    let mut output = io::stdout();
    let _ = output
        .write_all(text.as_bytes())
        .and_then(|()| output.flush());
}

/// Who hears what the making of an instance says.
#[derive(Clone, Debug)]
pub enum Voice {
    /// Whoever started the server, and sees its output in this format.
    Starting(ReportFormat),
    /// Whoever reads the log of a running server, about this commit. Only warnings are for them: what is made says the
    /// rest itself.
    Running(CommitId),
}

impl Voice {
    /// Says that `step` of a start is done, or its warning.
    pub fn step(&self, step: &StartStep<'_, PreparedModule, Compiled>) {
        match (self, step) {
            (Self::Starting(format), step) => tell(*format, step),
            (Self::Running(_), StartStep::Warning(warning)) => self.warn(&warning_text(warning)),
            (Self::Running(_), _) => {}
        }
    }

    /// Says the warning `text`, which begins with that word and may have help in a second line.
    pub fn warn(&self, text: &str) {
        match self {
            Self::Starting(_) => warn(text),
            Self::Running(commit) => {
                let text = text.trim_end();
                let text = text.strip_prefix("warning: ").unwrap_or(text);
                tracing::warn!(%commit, "{}", text.replace("\n  = help: ", "; "));
            }
        }
    }

    /// Prints what `lines` gives, for people who see how it starts.
    pub fn show(&self, lines: impl FnOnce() -> String) {
        if matches!(self, Self::Starting(ReportFormat::Human)) {
            print(&lines());
        }
    }
}

/// Writes `text` to standard error, ignoring write failures.
pub fn warn(text: &str) {
    let _ = io::stderr().write_all(text.as_bytes());
}
