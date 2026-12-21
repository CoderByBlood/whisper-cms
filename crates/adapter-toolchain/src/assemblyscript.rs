//! `AssemblyScript` projects: their settings from `package.json`, and their module from the
//! project's own `AssemblyScript` compiler, compiled twice, and `Binaryen`'s `wasm-ctor-eval`
//! (specs/024-extension-sdk research R5, R6, R11).

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use application::extensions::{RawSettings, ToolchainError};
use domain::extension::project::Built;
use domain::extension::{EventName, HostInterface, HostRequirement};
use serde_json::Value;

use crate::cargo::{names, text};
use crate::module::facts;
use crate::run::{failed, replace_file, run, unique};

/// The version of the generated entry that this build writes, which the SDK's `package.json`
/// gives as `whispercms.entryVersion`.
const ENTRY_VERSION: u64 = 1;

/// The author's entry file, in the project.
const SOURCE: &str = "assembly/index.ts";

/// The export of a plugin's start.
const START: &str = "start";

/// The function that `asc` exports to run top-level code, and `wasm-ctor-eval` runs at build time.
const INITIALIZE: &str = "_initialize";

/// The SDK's `abort`, by its path inside the compiler.
const ABORT: &str = "abort=~lib/@whispercms/sdk/sdk/assemblyscript/assembly/entry/abort";

/// The settings of the `AssemblyScript` project at `project`, from its `package.json`.
pub fn settings(project: &Path) -> Result<RawSettings, ToolchainError> {
    let file = project.join("package.json");
    json(&file).map(|package| {
        let whispercms = package.get("whispercms");
        let at = |name: &str| package.get(name);
        let ours = |name: &str| whispercms.and_then(|values| values.get(name));
        RawSettings {
            id: text(ours("id")),
            version: text(at("version")),
            name: text(ours("name")),
            description: text(at("description")),
            license: text(at("license")),
            homepage: text(at("homepage")),
            optional: names(ours("optional")),
        }
    })
}

/// The JSON of the file `file`.
fn json(file: &Path) -> Result<Value, ToolchainError> {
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
/// `node_modules` of the project's folder or of a folder above it.
fn tools(project: &Path) -> Result<Tools, ToolchainError> {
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
                .and_then(|ours| ours.get("hostInterface"))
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

/// The name of the export that handles `event`: its name in lowerCamelCase.
fn export(event: EventName) -> String {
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

/// The module of the `AssemblyScript` project at `project`: compiled alone to read its exports,
/// then through the generated entry, and with its top-level code run by `wasm-ctor-eval`.
pub fn compile(node: &Path, project: &Path) -> Result<Built, ToolchainError> {
    let place = Path::new("target").join("whispercms");
    let unwritable = ToolchainError::Failed {
        output: format!("`{}` cannot be written", project.join(&place).display()),
    };
    tools(project)
        .and_then(|tools| {
            fs::create_dir_all(project.join(&place))
                .or(Err(unwritable))
                .map(|()| tools)
        })
        .and_then(|tools| {
            let output = place.join(unique("exports", "wasm"));
            let flags = ["--runtime", "stub", "--noAssert"];
            asc(node, project, &tools, Path::new(SOURCE), &output, &flags)
                .and_then(|exported| handled(&exported))
                .map(|handled| (tools, handled))
        })
        .and_then(|(tools, (handled, start))| {
            let entry = place.join("entry.ts");
            let unwritten = ToolchainError::Failed {
                output: format!("`{}` cannot be written", project.join(&entry).display()),
            };
            replace_file(&project.join(&entry), generated(&handled, start).as_bytes())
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
                .map(|module| (tools, handled, module))
        })
        .and_then(|(tools, handled, module)| {
            evaluated(node, project, &tools.ctor_eval, &place, &module).map(|module| Built {
                module,
                handled,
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

/// The events that the module, which the project's entry file compiled to alone, has handlers
/// for, and whether it has a start. Any other export is refused.
fn handled(module: &[u8]) -> Result<(BTreeSet<EventName>, bool), ToolchainError> {
    let exports = facts(module).exports;
    let names: Vec<(String, EventName)> = EventName::ALL
        .iter()
        .map(|event| (export(*event), *event))
        .collect();
    let others: Vec<&String> = exports
        .iter()
        .filter(|name| name.as_str() != HostInterface::MEMORY && name.as_str() != START)
        .filter(|name| names.iter().all(|(known, _)| known != *name))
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
             may also export `{START}`",
            listed.join(", ")
        )
    });
    let refused: Vec<String> = refused.collect();
    if refused.is_empty() {
        Ok((handled, start))
    } else {
        Err(ToolchainError::Refused {
            reason: refused.join("\n"),
        })
    }
}

/// The generated entry, which registers the handlers of the author's entry file.
fn generated(handled: &BTreeSet<EventName>, start: bool) -> String {
    let mut text = String::from(
        "// Written by `whisper extension build`: it registers the handlers of `assembly/index.ts`.\n\
         import * as plugin from \"../../assembly/index\";\n\
         import { Handlers, dispatch, start } from \"@whispercms/sdk/entry\";\n\n\
         const handlers = new Handlers();\n",
    );
    let names = start
        .then(|| START.to_owned())
        .into_iter()
        .chain(handled.iter().map(|event| export(*event)));
    for name in names {
        text.push_str("handlers.");
        text.push_str(&name);
        text.push_str(" = plugin.");
        text.push_str(&name);
        text.push_str(";\n");
    }
    if !handled.is_empty() {
        text.push_str(
            "\nexport function whispercms_event(event: i32, length: i32): void {\n  \
             dispatch(event, length, handlers);\n}\n",
        );
    }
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
