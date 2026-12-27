//! Rust projects: their settings from `cargo metadata`, and their module from `cargo rustc` with
//! the settings that the host accepts (specs/024-extension-sdk research R2, R11, R20).

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use application::extensions::{RawSettings, ToolchainError};
use domain::extension::project::{Built, Language};
use serde::Deserialize;
use serde_json::Value;

use crate::module::{facts, sdk_section};
use crate::run::{failed, run};
use crate::settings::{Ordered, Said};

/// The target that plugins are built for.
const TARGET: &str = "wasm32-unknown-unknown";

/// What the compiler says when the target is not installed.
const NO_TARGET: &str = "target may not be installed";

/// The settings of the release profile that every plugin is built with, whatever its own profile
/// says, so that the host accepts the module.
const PROFILE: [&str; 5] = [
    "profile.release.opt-level=\"s\"",
    "profile.release.lto=true",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.strip=\"debuginfo\"",
];

/// The environment variables that would add flags to the compiler, or run another program in its
/// place, and so change the module: a build uses only the project's own configuration and these
/// settings.
const CLEARED: [&str; 6] = [
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_BUILD_RUSTFLAGS",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_BUILD_RUSTC_WRAPPER",
];

/// The error that `cargo` is not installed.
fn no_cargo(cargo: &Path) -> ToolchainError {
    ToolchainError::Missing {
        tool: cargo.display().to_string(),
        install: "install Rust from https://rustup.rs".to_owned(),
    }
}

/// The settings of the Rust project at `project`, from its `Cargo.toml`, as `cargo` reads it.
pub fn settings(cargo: &Path, project: &Path) -> Result<RawSettings, ToolchainError> {
    package(cargo, project).and_then(|(package, _, _)| {
        let whispercms = package
            .get("metadata")
            .and_then(|metadata| metadata.get("whispercms"));
        let at = |name: &str| package.get(name);
        let ours = |name: &str| whispercms.and_then(|values| values.get(name));
        let said = Said {
            components: ours("components").map(Ordered::deserialize),
            media: ours("media").map(Ordered::deserialize),
            discovery: ours("discovery").map(Ordered::deserialize),
        };
        let said = said.check(Language::Rust);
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

/// The module of the Rust project at `project`, built for [`TARGET`] in release, and what its
/// section `whispercms-sdk` says.
pub fn compile(cargo: &Path, project: &Path) -> Result<Built, ToolchainError> {
    package(cargo, project)
        .and_then(|(package, target, root)| {
            let folder = package
                .get("manifest_path")
                .and_then(Value::as_str)
                .map(Path::new)
                .and_then(Path::parent)
                .map_or_else(PathBuf::new, Path::to_path_buf);
            let refused = ToolchainError::Refused {
                reason: "the project's `Cargo.toml` must make a `cdylib`: add `[lib]` with \
                         `crate-type = [\"cdylib\"]`"
                    .to_owned(),
            };
            library(&package)
                .map(|name| (name, target, folder, root))
                .ok_or(refused)
        })
        .and_then(|(name, target, folder, root)| {
            let place = target.join("whispercms");
            // A project's first build writes its lock file; every later one keeps to it.
            let locked = root.join("Cargo.lock").is_file();
            let mut args: Vec<String> = ["rustc", "--release", "--locked"]
                .into_iter()
                .filter(|arg| locked || *arg != "--locked")
                .chain(["--lib", "--target", TARGET, "--target-dir"])
                .map(str::to_owned)
                .collect();
            args.push(place.display().to_string());
            args.extend(
                PROFILE
                    .iter()
                    .flat_map(|one| ["--config".to_owned(), (*one).to_owned()]),
            );
            args.push("--config".to_owned());
            args.push(format!(
                "build.rustflags={}",
                Value::from(vec![remapped(&root)])
            ));
            // For the project's own crate alone: `cargo` builds every dependency anew for other flags,
            // and those above are the same for each project of a workspace.
            args.push("--".to_owned());
            args.push(remapped(&folder));
            let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
            run(
                cargo,
                &args,
                project,
                &CLEARED,
                no_cargo(cargo),
                target_or_failed,
            )
            .map(|_| {
                let file = place
                    .join(TARGET)
                    .join("release")
                    .join(format!("{name}.wasm"));
                (name, file)
            })
        })
        .and_then(|(name, file)| {
            let unwritten = ToolchainError::Failed {
                output: format!("`cargo rustc` wrote no `{}`", file.display()),
            };
            fs::read(&file)
                .or(Err(unwritten))
                .map(|module| (name, module))
        })
        .and_then(|(name, module)| {
            let found = facts(&module);
            sdk_section(&name, found.sdk.as_deref()).map(|section| Built {
                module,
                handled: section.handled,
                emits: section.declared.emits,
                listens: section.declared.listens,
                endpoints: section.endpoints,
                services: section.services,
                settings: section.settings,
                routes: section.routes,
                host_interface: section.host_interface,
            })
        })
}

/// The error of a `cargo rustc` that stopped, having written `output`: that the target is not
/// installed, if the compiler said so.
fn target_or_failed(output: String) -> ToolchainError {
    if output.contains(NO_TARGET) {
        ToolchainError::Missing {
            tool: format!("the Rust target `{TARGET}`"),
            install: format!("install it with `rustup target add {TARGET}`"),
        }
    } else {
        failed(output)
    }
}

/// The flag that keeps the place of `folder` out of the module, which panic messages would otherwise
/// name.
fn remapped(folder: &Path) -> String {
    format!("--remap-path-prefix={}=.", folder.display())
}

/// The package of `cargo metadata` whose `Cargo.toml` is the one at `project`, and the target
/// directory and the folder of its workspace.
fn package(cargo: &Path, project: &Path) -> Result<(Value, PathBuf, PathBuf), ToolchainError> {
    let args = ["metadata", "--no-deps", "--format-version", "1"].map(OsStr::new);
    let unreadable = ToolchainError::Failed {
        output: "`cargo metadata` wrote what is not JSON".to_owned(),
    };
    let virtual_manifest = ToolchainError::Refused {
        reason: format!(
            "`{}` is a workspace, and has no `[package]`; build the folder of one of its plugins",
            project.join("Cargo.toml").display()
        ),
    };
    run(cargo, &args, project, &CLEARED, no_cargo(cargo), failed)
        .and_then(|stdout| serde_json::from_slice::<Value>(&stdout).or(Err(unreadable)))
        .and_then(|metadata| {
            let here = fs::canonicalize(project).ok();
            let place = |name: &str| {
                let place = metadata.get(name).and_then(Value::as_str);
                place.map(PathBuf::from)
            };
            let packages = metadata.get("packages").and_then(Value::as_array);
            let ours = packages.into_iter().flatten().find(|package| {
                let manifest = package.get("manifest_path").and_then(Value::as_str);
                let folder = manifest.map(Path::new).and_then(Path::parent);
                folder.and_then(|folder| fs::canonicalize(folder).ok()) == here
            });
            ours.cloned()
                .zip(place("target_directory").zip(place("workspace_root")))
                .map(|(package, (target, root))| (package, target, root))
                .ok_or(virtual_manifest)
        })
}

/// The name of the file of the `cdylib` that `package` makes, without its extension.
fn library(package: &Value) -> Option<String> {
    let targets = package.get("targets").and_then(Value::as_array);
    targets.into_iter().flatten().find_map(|target| {
        let kinds = target.get("crate_types").and_then(Value::as_array);
        let cdylib = kinds
            .into_iter()
            .flatten()
            .any(|kind| kind.as_str() == Some("cdylib"));
        let name = target.get("name").and_then(Value::as_str);
        name.filter(|_| cdylib).map(|name| name.replace('-', "_"))
    })
}

/// A setting that `value` gives: text as it is, and any other value as JSON writes it, so that
/// the check of settings says what is wrong with it.
pub fn text(value: Option<&Value>) -> Option<String> {
    value.filter(|value| !value.is_null()).map(shown)
}

/// The names that `value` lists, each as [`text`] gives it. A value that is not a list is one
/// name.
pub fn names(value: Option<&Value>) -> Vec<String> {
    value.map_or_else(Vec::new, |value| {
        value.as_array().map_or_else(
            || vec![shown(value)],
            |items| items.iter().map(shown).collect(),
        )
    })
}

/// What `value` says that a theme accepts, each by its key, such as `status` or `feeds.status`. A value
/// that is not a table is a key that the check of settings does not know.
pub fn accepted(value: Option<&Value>) -> Vec<(String, Option<bool>)> {
    value.map_or_else(Vec::new, |value| {
        value.as_object().map_or_else(
            || vec![(shown(value), None)],
            |rules| {
                let rules = rules.iter();
                let rules = rules.flat_map(|(key, value)| match value.as_object() {
                    Some(inside) => inside
                        .iter()
                        .map(|(name, value)| (format!("{key}.{name}"), value.as_bool()))
                        .collect(),
                    None => vec![(key.clone(), value.as_bool())],
                });
                rules.collect()
            },
        )
    })
}

/// `value` as text: itself if it is text, and as JSON writes it otherwise.
fn shown(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}
