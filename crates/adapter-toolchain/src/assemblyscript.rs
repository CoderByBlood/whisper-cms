//! `AssemblyScript` projects: their settings from `package.json`, and their module from the
//! project's own `AssemblyScript` compiler, compiled twice, and `Binaryen`'s `wasm-ctor-eval`
//! (specs/024-extension-sdk research R5, R6, R11).

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use application::extensions::{RawSettings, ToolchainError};
use domain::extension::project::{Built, Language};
use domain::extension::{EventName, HostInterface, HostRequirement};
use domain::service::Services;
use domain::theme::Routes;
use serde_json::Value;

use crate::assemblyscript_endpoints::Served;
use crate::assemblyscript_events::{Classes, InOrder};
use crate::assemblyscript_services;
use crate::assemblyscript_settings::Configured;
use crate::cargo::{accepted, names, text};
use crate::module::{facts, routes};
use crate::run::{failed, replace_file, run, unique};
use crate::settings::{Said, in_package};

/// The version of the generated entry that this build writes, which the SDK's `package.json`
/// gives as `whispercms.entryVersion`.
const ENTRY_VERSION: u64 = 1;

/// The author's entry file, in the project.
const SOURCE: &str = "assembly/index.ts";

/// The export of a plugin's start.
pub const START: &str = "start";

/// The functions of a theme's entry file that answer a page kind by their names, and that page kind.
const PAGES: [(&str, &str); 9] = [
    ("home", "home"),
    ("post", "post"),
    ("page", "page"),
    ("authorArchive", "author-archive"),
    ("dateArchive", "date-archive"),
    ("search", "search"),
    ("notFound", "not-found"),
    ("feed", "feed"),
    ("fallback", "fallback"),
];

/// The function that `asc` exports to run top-level code, and `wasm-ctor-eval` runs at build time.
const INITIALIZE: &str = "_initialize";

/// The SDK's `abort`, by its path inside the compiler.
const ABORT: &str = "abort=~lib/@whispercms/sdk/sdk/assemblyscript/assembly/entry/abort";

/// The settings of the `AssemblyScript` project at `project`, from its `package.json`.
pub fn settings(project: &Path) -> Result<RawSettings, ToolchainError> {
    let file = project.join("package.json");
    json(&file).and_then(|package| {
        let whispercms = package.get("whispercms");
        let at = |name: &str| package.get(name);
        let ours = |name: &str| whispercms.and_then(|values| values.get(name));
        // Values keep the order in which the project has them, for authors read them in it.
        let mut read = ["components", "media", "discovery"].into_iter();
        let read = read.find_map(ours);
        let read = read.and_then(|_| fs::read(&file).ok());
        let said = read.map_or_else(Said::default, |package| in_package(&package));
        let said = said.check(Language::AssemblyScript);
        said.map(|(components, media, crawlers)| RawSettings {
            id: text(ours("id")),
            version: text(at("version")),
            name: text(ours("name")),
            description: text(at("description")),
            license: text(at("license")),
            homepage: text(at("homepage")),
            optional: names(ours("optional")),
            scripts: names(ours("scripts")),
            templates: ours("templates").cloned(),
            widgets: ours("widgets").cloned(),
            components,
            media,
            crawlers,
            accepts: accepted(ours("accepts")),
        })
    })
}

/// What a project says that it is, `whispercms.kind` of its `package.json`.
#[derive(Clone, Debug)]
enum Project {
    /// A plugin, also when it says nothing.
    Plugin,
    /// A theme, with each route that `whispercms.routes` binds, and its function.
    Theme(Vec<(String, String)>),
}

/// `package.json`, as far as it is about routes.
#[derive(serde::Deserialize)]
struct Package {
    whispercms: Bound,
}

/// Its `whispercms`.
#[derive(serde::Deserialize)]
struct Bound {
    routes: InOrder<String>,
}

/// The routes that `file`, which has some, binds, in its order: that in which they are tried.
fn bound(file: &Path) -> Option<Vec<(String, String)>> {
    let package = fs::read(file)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok());
    package.map(|package: Package| package.whispercms.routes.0)
}

/// What the project at `project` is.
fn kind(project: &Path) -> Result<Project, ToolchainError> {
    let refused = |reason: &str| {
        Err(ToolchainError::Refused {
            reason: reason.to_owned(),
        })
    };
    let file = project.join("package.json");
    json(&file).and_then(|package| {
        let ours = |name: &str| package.get("whispercms").and_then(|ours| ours.get(name));
        let bound = ours("routes").map_or_else(|| Some(Vec::new()), |_| bound(&file));
        let kind = ours("kind").map_or(Some("plugin"), Value::as_str);
        match (kind, bound) {
            (Some("theme"), Some(bound)) => Ok(Project::Theme(bound)),
            (Some("plugin"), Some(bound)) if bound.is_empty() => Ok(Project::Plugin),
            (Some("plugin" | "theme"), None) => refused(
                "`whispercms.routes` of `package.json` must bind each route to the name of a \
                 function, such as `{ \"archive:categories\": \"category\" }`",
            ),
            (Some("plugin"), _) => refused(
                "`package.json` has `whispercms.routes`, which only themes have; delete it, or say \
                 `\"kind\": \"theme\"` in `whispercms`",
            ),
            _ => refused("`whispercms.kind` of `package.json` must be `plugin` or `theme`"),
        }
    })
}

/// The JSON of the file `file`.
pub fn json(file: &Path) -> Result<Value, ToolchainError> {
    let unreadable = ToolchainError::Refused {
        reason: format!("`{}` cannot be read", file.display()),
    };
    fs::read(file).or(Err(unreadable)).and_then(|bytes| {
        serde_json::from_slice(&bytes).map_err(|error| ToolchainError::Refused {
            reason: format!("`{}` is not JSON: {error}", file.display()),
        })
    })
}

/// The programs of a build, as the project finds them in its `node_modules`.
struct Tools {
    /// The `AssemblyScript` compiler.
    asc: PathBuf,
    /// `Binaryen`'s `wasm-ctor-eval`.
    ctor_eval: PathBuf,
    /// The host interface that the SDK works with.
    host_interface: HostRequirement,
}

/// What a module of the project at `project` is built with, found as Node.js finds packages: in
/// `node_modules` of the project's folder or of a folder above it. The SDK's `package.json` names the
/// host interface that it works with as `range`.
fn tools(project: &Path, range: &str) -> Result<Tools, ToolchainError> {
    let find = |relative: &str| {
        project
            .ancestors()
            .map(|folder| folder.join("node_modules").join(relative))
            .find(|path| path.is_file())
    };
    let install = |package: &str| ToolchainError::Missing {
        tool: package.to_owned(),
        install: format!(
            "run `npm install` in `{}`, with `{package}` among its `devDependencies`",
            project.display()
        ),
    };
    let asc = find("assemblyscript/bin/asc.js").ok_or(install("assemblyscript"));
    let ctor_eval = find("binaryen/bin/wasm-ctor-eval").ok_or(install("binaryen"));
    let sdk = find("@whispercms/sdk/package.json").ok_or(install("@whispercms/sdk"));
    asc.and_then(|asc| ctor_eval.map(|ctor_eval| (asc, ctor_eval)))
        .and_then(|(asc, ctor_eval)| sdk.map(|sdk| (asc, ctor_eval, sdk)))
        .and_then(|(asc, ctor_eval, sdk)| {
            let unknown = ToolchainError::Refused {
                reason: format!(
                    "`{}` is not a version of the SDK that this version of WhisperCMS builds \
                     with, which writes entry version {ENTRY_VERSION}; install the version of \
                     `@whispercms/sdk` made for this version of WhisperCMS",
                    sdk.display()
                ),
            };
            let package = json(&sdk).ok();
            let ours = package
                .as_ref()
                .and_then(|package| package.get("whispercms"));
            let known = ours
                .and_then(|ours| ours.get("entryVersion"))
                .and_then(Value::as_u64)
                .filter(|version| *version == ENTRY_VERSION);
            let host = ours
                .and_then(|ours| ours.get(range))
                .and_then(Value::as_str)
                .and_then(|range| HostRequirement::parse(range).ok());
            known
                .and(host)
                .map(|host_interface| Tools {
                    asc,
                    ctor_eval,
                    host_interface,
                })
                .ok_or(unknown)
        })
}

/// The error that Node.js is not installed.
fn no_node(node: &Path) -> ToolchainError {
    ToolchainError::Missing {
        tool: node.display().to_string(),
        install: "install Node.js 24 or later from https://nodejs.org".to_owned(),
    }
}

/// The name of the export that handles `event`: its name in lowerCamelCase, but for the one that is asked about
/// each entry of the sitemap.
pub fn export(event: EventName) -> String {
    if event == EventName::SitemapEntries {
        return "sitemap".to_owned();
    }
    let mut parts = event.as_str().split('.');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |name, part| {
        let mut letters = part.chars();
        let initial = letters.next().map(|letter| letter.to_ascii_uppercase());
        format!(
            "{name}{}{}",
            initial.into_iter().collect::<String>(),
            letters.as_str()
        )
    })
}

/// What a project declares of events of plugins, of endpoints, of services, and of settings.
struct Declarations {
    classes: Classes,
    served: Served,
    services: Services,
    configured: Configured,
}

/// The module of the `AssemblyScript` project at `project`: compiled alone to read its exports,
/// then through the generated entry, and with its top-level code run by `wasm-ctor-eval`.
pub fn compile(node: &Path, project: &Path) -> Result<Built, ToolchainError> {
    let place = Path::new("target").join("whispercms");
    let unwritable = ToolchainError::Failed {
        output: format!("`{}` cannot be written", project.join(&place).display()),
    };
    kind(project)
        .and_then(|kind| {
            let plugin = matches!(kind, Project::Plugin);
            let classes = Classes::read(project, plugin)?;
            let served = Served::read(project, plugin, classes.handlers())?;
            let services = assemblyscript_services::read(project, plugin)?;
            let declared = Declarations {
                classes,
                served,
                services,
                configured: Configured::read(project)?,
            };
            Ok((kind, declared))
        })
        .and_then(|(kind, declared)| {
            let range = match kind {
                Project::Plugin => "hostInterface",
                Project::Theme(_) => "themeHostInterface",
            };
            tools(project, range).map(|tools| (kind, declared, tools))
        })
        .and_then(|(kind, declared, tools)| {
            fs::create_dir_all(project.join(&place))
                .or(Err(unwritable))
                .and_then(|()| declared.classes.write(project))
                .and_then(|()| declared.configured.write(project))
                .map(|()| (kind, declared, tools))
        })
        .and_then(|(kind, declared, tools)| {
            let output = place.join(unique("exports", "wasm"));
            let flags = ["--runtime", "stub", "--noAssert"];
            asc(node, project, &tools, Path::new(SOURCE), &output, &flags)
                .and_then(|exported| Entry::of(&kind, &declared, &exported))
                .map(|entry| (tools, declared, entry))
        })
        .and_then(|(tools, declared, exported)| {
            let entry = place.join("entry.ts");
            let unwritten = ToolchainError::Failed {
                output: format!("`{}` cannot be written", project.join(&entry).display()),
            };
            replace_file(&project.join(&entry), exported.text.as_bytes())
                .or(Err(unwritten))
                .and_then(|()| {
                    let output = place.join(unique("entry", "wasm"));
                    let flags = [
                        "--runtime",
                        "stub",
                        "-O3",
                        "--noAssert",
                        "--exportStart",
                        INITIALIZE,
                        "--use",
                        ABORT,
                    ];
                    asc(node, project, &tools, &entry, &output, &flags)
                })
                .map(|module| (tools, declared, exported, module))
        })
        .and_then(|(tools, declared, exported, module)| {
            evaluated(node, project, &tools.ctor_eval, &place, &module).map(|module| Built {
                module,
                handled: exported.handled,
                emits: declared.classes.declared.emits,
                listens: declared.classes.declared.listens,
                endpoints: declared.served.declared,
                services: declared.services,
                settings: declared.configured.declared,
                routes: exported.routes,
                host_interface: tools.host_interface,
            })
        })
}

/// The module that the compiler makes of `entry` in `project`, written to `output` with `flags`,
/// which is then removed.
fn asc(
    node: &Path,
    project: &Path,
    tools: &Tools,
    entry: &Path,
    output: &Path,
    flags: &[&str],
) -> Result<Vec<u8>, ToolchainError> {
    let mut args: Vec<&OsStr> = vec![tools.asc.as_os_str(), entry.as_os_str()];
    args.extend([OsStr::new("-o"), output.as_os_str()]);
    args.extend(flags.iter().map(OsStr::new));
    run(node, &args, project, &[], no_node(node), failed).and_then(|_| taken(&project.join(output)))
}

/// The bytes of the file at `path`, which is removed.
fn taken(path: &Path) -> Result<Vec<u8>, ToolchainError> {
    let unwritten = ToolchainError::Failed {
        output: format!("the compiler wrote no `{}`", path.display()),
    };
    let bytes = fs::read(path).or(Err(unwritten));
    // A file left behind is in the target directory, and harms nothing.
    fs::remove_file(path).ok();
    bytes
}

/// What the project's entry file exports, and the generated entry that registers it.
struct Entry {
    /// The events that a plugin handles.
    handled: BTreeSet<EventName>,
    /// The routes that a theme answers.
    routes: Option<Routes>,
    /// The text of the generated entry.
    text: String,
}

impl Entry {
    /// The entry of a project of `kind`, with what it has `declared`, whose entry file compiled to `module`
    /// alone.
    fn of(kind: &Project, declared: &Declarations, module: &[u8]) -> Result<Self, ToolchainError> {
        match kind {
            Project::Plugin => handled(module, declared).map(|(handled, start)| Self {
                text: generated(&handled, start, declared),
                handled,
                routes: None,
            }),
            Project::Theme(bound) => answered(module, bound),
        }
    }
}

/// The entry of a theme whose entry file compiled to `module` alone: its functions with the names of
/// page kinds answer these, and those of `bound` their routes. Any other export is refused.
fn answered(module: &[u8], bound: &[(String, String)]) -> Result<Entry, ToolchainError> {
    let exports = facts(module).exports;
    let exported = |name: &str| exports.iter().any(|export| export == name);
    let known = |name: &str| {
        [HostInterface::MEMORY, START].contains(&name)
            || guides().any(|(guide, _)| guide == name)
            || PAGES.iter().any(|(page, _)| *page == name)
            || bound.iter().any(|(_, function)| function == name)
    };
    let pages: Vec<String> = PAGES.iter().map(|(name, _)| format!("`{name}`")).collect();
    let others = exports.iter().filter(|name| !known(name)).map(|name| {
        format!(
            "`{SOURCE}` exports `{name}`, which answers nothing; bind it to a route in \
             `whispercms.routes` of `package.json`, or give it one of the names {}, {}, and `{START}`",
            pages.join(", "),
            guides().map(|(name, _)| format!("`{name}`")).collect::<Vec<_>>().join(", ")
        )
    });
    let missing = bound.iter().filter(|(_, function)| !exported(function));
    let missing = missing.map(|(route, function)| {
        format!(
            "`whispercms.routes` of `package.json` binds `{route}` to `{function}`, which \
             `{SOURCE}` does not export"
        )
    });
    let refused: Vec<String> = others.chain(missing).collect();
    if !refused.is_empty() {
        return Err(ToolchainError::Refused {
            reason: refused.join("\n"),
        });
    }
    let named = PAGES.iter().filter(|(name, _)| exported(name));
    let named = named.map(|(name, page)| (format!("GET {page}"), *name));
    let bound = bound.iter();
    let bound = bound.map(|(route, function)| (format!("GET {route}"), function.as_str()));
    let (texts, functions): (Vec<String>, Vec<&str>) = named.chain(bound).unzip();
    let guiding = guides().filter(|(name, _)| exported(name));
    let handled: BTreeSet<_> = guiding.map(|(_, event)| event).collect();
    let text = generated_theme(&functions, &handled, exported(START));
    routes(&texts).map(|routes| Entry {
        handled,
        routes: Some(routes),
        text,
    })
}

/// The names of the exports that decide about the sitemap, which a theme can have as well as a plugin, each with
/// its event.
fn guides() -> impl Iterator<Item = (String, EventName)> {
    let events = EventName::OF_THEMES.into_iter();
    events.map(|event| (export(event), event))
}

/// What the generated entry imports and says to call those of the exports of `module` that decide about the
/// sitemap and are `handled`: nothing if there are none.
fn guiding(handled: &BTreeSet<EventName>, module: &str) -> [String; 2] {
    let handled = EventName::OF_THEMES
        .iter()
        .filter(|event| handled.contains(event));
    let (imports, calls): (Vec<_>, Vec<_>) = handled
        .map(|event| {
            let (number, does) = if *event == EventName::SitemapEntries {
                ("SITEMAP_ENTRIES", "sitemapEntries")
            } else {
                ("SITEMAP_ADDITIONS", "sitemapAdditions")
            };
            let function = export(*event);
            (
                format!("import {{ {number}, {does} }} from \"@whispercms/sdk/entry\";\n"),
                format!("  if (event == {number}) return {does}(length, {module}.{function});\n"),
            )
        })
        .unzip();
    [imports.concat(), calls.concat()]
}

/// The generated entry of a theme whose routes the `functions` of its entry file answer.
fn generated_theme(functions: &[&str], handled: &BTreeSet<EventName>, start: bool) -> String {
    let functions: Vec<String> = functions
        .iter()
        .map(|name| format!("  theme.{name},\n"))
        .collect();
    let functions = functions.concat();
    let [imports, calls] = guiding(handled, "theme");
    let event = if calls.is_empty() {
        String::new()
    } else {
        format!(
            "\n{imports}\nexport function whispercms_event(event: i32, length: i32): void {{\n{calls}}}\n"
        )
    };
    let start = if start {
        "\nexport function whispercms_start(): void {\n  theme.start();\n}\n"
    } else {
        ""
    };
    format!(
        "// Written by `whisper extension build`: it registers the functions of `assembly/index.ts`.\n\
         import * as theme from \"../../assembly/index\";\n\
         import {{ RouteHandler, route }} from \"@whispercms/sdk/entry\";\n\n\
         const routes: RouteHandler[] = [\n{functions}];\n\n\
         export function whispercms_route(number: i32, length: i32): void {{\n  \
         route(number, length, routes);\n}}\n{event}{start}"
    )
}

/// The events that the module, which the project's entry file compiled to alone, has handlers
/// for, and whether it has a start. Each event of plugins that is listened to has a handler too, and each
/// endpoint a function, as they are `declared`. Any other export is refused.
fn handled(
    module: &[u8],
    declared: &Declarations,
) -> Result<(BTreeSet<EventName>, bool), ToolchainError> {
    let Declarations {
        classes,
        served,
        services,
        configured: _,
    } = declared;
    let exports = facts(module).exports;
    let names: Vec<(String, EventName)> = EventName::ALL
        .iter()
        .map(|event| (export(*event), *event))
        .collect();
    let others: Vec<&String> = exports
        .iter()
        .filter(|name| name.as_str() != HostInterface::MEMORY && name.as_str() != START)
        .filter(|name| names.iter().all(|(known, _)| known != *name))
        .filter(|name| classes.handlers().all(|handler| handler != **name))
        .filter(|name| !served.answers(name))
        .filter(|name| services.is_empty() || *name != assemblyscript_services::HANDLER)
        .collect();
    let handled = names
        .iter()
        .filter(|(name, _)| exports.contains(name))
        .map(|(_, event)| *event)
        .collect();
    let start = exports.iter().any(|name| name == START);
    let listed: Vec<String> = names.iter().map(|(name, _)| format!("`{name}`")).collect();
    let refused = others.iter().map(|name| {
        format!(
            "`{SOURCE}` exports `{name}`, which is not an event; the events are {}, and a plugin \
             may also export `{START}`, a handler for each event of another plugin that \
             `whispercms.listens` of `package.json` names, a function for each endpoint of its \
             `whispercms.endpoints`, and `{}` when it has `whispercms.services`",
            listed.join(", "),
            assemblyscript_services::HANDLER
        )
    });
    let refused: Vec<String> = refused
        .chain(classes.unhandled(&exports))
        .chain(served.unanswered(&exports))
        .chain(assemblyscript_services::untold(services, &exports))
        .collect();
    if refused.is_empty() {
        Ok((handled, start))
    } else {
        Err(ToolchainError::Refused {
            reason: refused.join("\n"),
        })
    }
}

/// The generated entry, which registers the handlers of the author's entry file.
fn generated(handled: &BTreeSet<EventName>, start: bool, declared: &Declarations) -> String {
    let mut text = String::from(
        "// Written by `whisper extension build`: it registers the handlers of `assembly/index.ts`.\n\
         import * as plugin from \"../../assembly/index\";\n\
         import { Handlers, dispatch, start } from \"@whispercms/sdk/entry\";\n\n\
         const handlers = new Handlers();\n",
    );
    let told = handled.iter();
    let told = told.filter(|event| !EventName::OF_THEMES.contains(event));
    let names = start
        .then(|| START.to_owned())
        .into_iter()
        .chain(told.map(|event| export(*event)));
    for name in names {
        text.push_str("handlers.");
        text.push_str(&name);
        text.push_str(" = plugin.");
        text.push_str(&name);
        text.push_str(";\n");
    }
    let listening = declared.classes.entry();
    if listening.is_some() || !handled.is_empty() {
        let [imports, calls] = guiding(handled, "plugin");
        let heard = listening.as_ref();
        let heard = heard.map_or(
            "",
            |_| "  if (event == PLUGIN_EVENT) return whispercms_plugin_event(length);\n",
        );
        text.extend(listening);
        text.extend((!imports.is_empty()).then(|| format!("\n{imports}")));
        text.push_str("\nexport function whispercms_event(event: i32, length: i32): void {\n");
        text.extend([&calls, heard]);
        text.push_str("  dispatch(event, length, handlers);\n}\n");
    }
    text.extend(declared.served.entry());
    text.extend(assemblyscript_services::entry(&declared.services));
    if start {
        text.push_str("\nexport function whispercms_start(): void {\n  start(handlers);\n}\n");
    }
    text
}

/// `module` with its top-level code run at build time by `wasm-ctor-eval`, and the function that
/// runs it removed. A module whose top-level code calls the host cannot be evaluated, and is
/// refused.
fn evaluated(
    node: &Path,
    project: &Path,
    ctor_eval: &Path,
    place: &Path,
    module: &[u8],
) -> Result<Vec<u8>, ToolchainError> {
    let input = place.join(unique("initialized", "wasm"));
    let output = place.join(unique("evaluated", "wasm"));
    let unwritten = ToolchainError::Failed {
        output: format!("`{}` cannot be written", project.join(&input).display()),
    };
    let ctors = format!("--ctors={INITIALIZE}");
    let args: Vec<&OsStr> = vec![
        ctor_eval.as_os_str(),
        input.as_os_str(),
        OsStr::new(&ctors),
        OsStr::new("--all-features"),
        OsStr::new("-o"),
        output.as_os_str(),
    ];
    let ran = fs::write(project.join(&input), module)
        .or(Err(unwritten))
        .and_then(|()| run(node, &args, project, &[], no_node(node), failed));
    fs::remove_file(project.join(&input)).ok();
    ran.and_then(|_| taken(&project.join(&output)))
        .and_then(|module| {
            let refused = ToolchainError::Refused {
                reason: "top-level code must not call the host; move it into a handler or \
                         `start`"
                    .to_owned(),
            };
            let initializes = facts(&module).exports.iter().any(|name| name == INITIALIZE);
            if initializes {
                Err(refused)
            } else {
                Ok(module)
            }
        })
}
