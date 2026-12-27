//! `whisper extension build`: builds the project of a plugin or a theme into its package folder
//! (specs/024-extension-sdk/contracts/whisper-cli.md, research R11).

use std::fmt::Write as _;

use adapter_config::{PackageFolder, TomlFiles};
use adapter_templates::Templates;
use adapter_toolchain::{Compilers, Folders};
use adapter_wasm::WasmModules;
use application::extensions::{
    BuildError, BuildPorts, BuildReport, ToolchainError, build, build_child,
};
use application::telemetry::Metrics;
use domain::extension::{Capability, ExtensionKind, HomePage, Manifest, PackagePath, ShownText};
use serde_json::{Value, json};

use super::report::{
    Done, Refusal, events_of, plugin_events_json, plugin_events_of, refusals, routes_of, tell,
};
use super::{endpoints, places, resolved, services};
use crate::children;
use crate::cli::ExtensionBuildArgs;
use crate::component;
use crate::instance::current_directory;
use crate::parent::{self, Found};
use crate::report::ExitStatus;
use crate::validate::notices_json;
use crate::{crawlers, library};

/// Builds the project.
pub fn run(args: &ExtensionBuildArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let project =
        resolved(&args.project).map_err(|error| Refusal::no_folder(&args.project, &error))?;
    let out = args.out.as_ref().map_or_else(
        || project.join("package"),
        |out| current_directory().join(out),
    );
    let ports = BuildPorts {
        toolchain: &Compilers::new(),
        documents: &TomlFiles,
        modules: &WasmModules::default(),
        folder: &Folders,
        files: &PackageFolder,
        templates: &Templates,
    };
    // Only a child theme has a manifest that its author wrote.
    let (report, parent) = if project.join(PackagePath::MANIFEST).is_file() {
        let named = parent::of(&project);
        let found = named.map(|named| parent::find(&named, &args.parent, metrics));
        let found = found.transpose()?;
        let theirs = found.as_ref().map(|found| &found.parts);
        let modules = WasmModules::default();
        let ports = parent::ports(&modules);
        let built = build_child(&ports, &Folders, (&project, &out), theirs);
        (built.map_err(refusal)?, found)
    } else {
        (build(&ports, &project, &out).map_err(refusal)?, None)
    };
    tell(args.format, &report.notices);
    Ok(Done {
        text: text(&report, parent.as_ref()),
        outcome: "built",
        fields: json!({
            "package": report.package.display().to_string(),
            "manifest": manifest_json(&report.manifest),
            "module_bytes": report.module_bytes,
            "presentation_files": report.presentation,
            "notices": notices_json(&report.notices),
        }),
    }
    .with(parent::fields(parent.as_ref().zip(report.theme.as_ref()))))
}

/// Why nothing was built, with the exit status of contracts/whisper-cli.md.
fn refusal(error: BuildError) -> Refusal {
    let (reason, message) = (error.reason(), error.to_string());
    match error {
        BuildError::Invalid(invalid) => Refusal::invalid_project(invalid),
        BuildError::Toolchain(ToolchainError::NoProject { .. }) => {
            Refusal::new(ExitStatus::NoInput, reason, message)
        }
        BuildError::Toolchain(ToolchainError::Missing { .. }) => {
            Refusal::new(ExitStatus::Unavailable, reason, message)
        }
        BuildError::Toolchain(_) => Refusal::new(ExitStatus::InvalidInput, reason, message),
        BuildError::Folder(_) => Refusal::new(ExitStatus::CannotCreate, reason, message),
    }
}

/// The report for people: what was written, and how to go on.
fn text(report: &BuildReport, parent: Option<&Found>) -> String {
    let manifest = &report.manifest;
    let folder = report.package.display();
    let mut text = format!("built {folder}\n");
    if let Some((language, bytes)) = report.language.zip(report.module_bytes) {
        let (id, version, kind) = (manifest.id(), &manifest.version, manifest.kind);
        let _ = writeln!(text, "{id} {version}, a {kind} in {language}");
        let _ = writeln!(text, "module     {bytes} bytes");
    }
    text.extend(report.theme.iter().map(children::lines));
    text.extend(parent.map(Found::line));
    text.push_str("capabilities\n");
    if manifest.capabilities.is_empty() {
        text.push_str("  none\n");
    }
    for (capability, need) in &manifest.capabilities {
        let _ = writeln!(
            text,
            "  {capability}  {}  {}",
            need.as_str(),
            capability.allows()
        );
    }
    text.push_str(&events_of(manifest));
    text.push_str(&plugin_events_of(manifest));
    text.push_str(&endpoints::lines_of(manifest, None));
    text.push_str(&services::lines_of(manifest, None));
    text.push_str(&places::widgets_of([manifest]));
    text.push_str(&component::lines_of([manifest]));
    text.push_str(&library::lines_of(manifest));
    text.push_str(&crawlers::lines_of(manifest));
    text.push_str(&routes_of(manifest));
    text.push_str(&refusals(manifest));
    if manifest.kind == ExtensionKind::Theme {
        let _ = writeln!(text, "templates and assets  {}", report.presentation);
    }
    let _ = write!(
        text,
        "\nIt is not sealed or signed. Seal it, sign its list of files as sealing shows, and check \
         it:\n\n  whisper extension seal {folder}\n  whisper extension validate {folder}\n"
    );
    text
}

/// The fields of the JSON report that describe `manifest`.
fn manifest_json(manifest: &Manifest) -> Value {
    let (emits, listens) = plugin_events_json(manifest);
    json!({
        "id": manifest.id().to_string(),
        "version": manifest.version.to_string(),
        "kind": manifest.kind.as_str(),
        "requires_host_interface": manifest.host.to_string(),
        "name": manifest.name.as_ref().map(ShownText::as_str),
        "description": manifest.description.as_ref().map(ShownText::as_str),
        "license": manifest.license.as_ref().map(ShownText::as_str),
        "homepage": manifest.homepage.as_ref().map(HomePage::as_str),
        "capabilities": manifest.capabilities.iter().map(|(capability, need)| json!({
            "name": capability.as_str(),
            "need": need.as_str(),
            "allows": capability.allows(),
            "granted": null,
        })).collect::<Vec<_>>(),
        "events": manifest.events.iter().map(|event| json!({
            "name": event.as_str(),
            "shows": event.shows(),
            "needs": event.needs().map(Capability::as_str),
        })).collect::<Vec<_>>(),
        "emits": emits,
        "listens": listens,
        "endpoints": endpoints::json_of(manifest, None),
        "services": services::json_of(manifest, None),
        "widgets": places::json_of(manifest.widgets.all()),
        "components": component::json_of(manifest),
        "media": library::json_of(manifest),
        "discovery": crawlers::json_of(manifest),
        "tells_of_visitors": manifest.tells_of_visitors(),
        "routes": manifest.routes.as_ref().map_or_default(|routes| {
            routes.all().iter().map(ToString::to_string).collect::<Vec<_>>()
        }),
    })
}
