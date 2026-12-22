//! What the build reads from a compiled module: its exports, and the section that the Rust SDK
//! writes (specs/024-extension-sdk research R4).

use std::collections::BTreeSet;

use application::extensions::ToolchainError;
use domain::extension::{EventName, HostRequirement};
use domain::theme::{Route, RouteProblem, Routes};
use wasmparser::{Parser, Payload};

/// The custom section of a module built with the Rust SDK.
pub const SECTION: &str = "whispercms-sdk";

/// How the section begins.
const HOST_KEY: &str = "host-interface=";

/// The line that tells a theme's section from a plugin's.
const THEME: &str = "kind=theme";

/// What a module exports, and its section `whispercms-sdk`, as far as it can be read.
#[derive(Debug, Default)]
pub struct Facts {
    /// The names of its exports, in their order.
    pub exports: Vec<String>,
    /// What its section `whispercms-sdk` holds, if it has one.
    pub sdk: Option<Vec<u8>>,
}

/// The facts of `module`. What cannot be read is left out; the host's check of the module says
/// why.
pub fn facts(module: &[u8]) -> Facts {
    let mut facts = Facts::default();
    for payload in Parser::new(0).parse_all(module).flatten() {
        match payload {
            Payload::ExportSection(section) => facts.exports.extend(
                section
                    .into_iter()
                    .flatten()
                    .map(|export| export.name.to_owned()),
            ),
            Payload::CustomSection(section) if section.name() == SECTION => {
                facts.sdk = Some(section.data().to_vec());
            }
            _ => {}
        }
    }
    facts
}

/// What the section `whispercms-sdk` of a module says.
#[derive(Debug)]
pub struct Section {
    /// The host interface that its SDK works with.
    pub host_interface: HostRequirement,
    /// The events that a plugin handles.
    pub handled: BTreeSet<EventName>,
    /// The routes that a theme answers.
    pub routes: Option<Routes>,
}

/// The routes written as `texts`, in their order, or what is wrong with them.
pub fn routes(texts: &[String]) -> Result<Routes, ToolchainError> {
    let named =
        |text: &str, problem: &RouteProblem| format!("the route `{text}` is refused: {problem}");
    let read: Vec<_> = texts.iter().map(|text| Route::parse(text)).collect();
    let mut problems: Vec<String> = texts
        .iter()
        .zip(&read)
        .filter_map(|(text, route)| route.as_ref().err().map(|problem| named(text, problem)))
        .collect();
    if problems.is_empty() {
        match Routes::new(read.into_iter().flatten().collect()) {
            Ok(routes) => return Ok(routes),
            Err(found) => problems.extend(found.iter().map(|one| {
                let text = one.at.and_then(|at| texts.get(at));
                text.map_or_else(|| one.problem.to_string(), |text| named(text, &one.problem))
            })),
        }
    }
    Err(ToolchainError::Refused {
        reason: problems.join("\n"),
    })
}

/// The section `whispercms-sdk` of the module of the crate `crate_name`.
pub fn sdk_section(crate_name: &str, section: Option<&[u8]>) -> Result<Section, ToolchainError> {
    let refused = ToolchainError::Refused {
        reason: format!(
            "the module of `{crate_name}` was not built with the WhisperCMS SDK: it has no section \
             `{SECTION}` that this version of WhisperCMS can read; call `whispercms::plugin!`, or \
             `whispercms::theme!` for a theme, once in its `src/lib.rs`, with a version of the crate `whispercms` made for this version of \
             WhisperCMS"
        ),
    };
    let text = section.map(String::from_utf8_lossy);
    let mut lines = text.iter().flat_map(|text| text.lines()).peekable();
    let host = lines
        .next()
        .and_then(|line| line.strip_prefix(HOST_KEY))
        .and_then(|range| HostRequirement::parse(range).ok());
    let Some(host_interface) = host else {
        return Err(refused);
    };
    if lines.next_if_eq(&THEME).is_some() {
        let texts: Vec<String> = lines.map(str::to_owned).collect();
        return routes(&texts).map(|routes| Section {
            host_interface,
            handled: BTreeSet::new(),
            routes: Some(routes),
        });
    }
    let events: Option<BTreeSet<EventName>> = lines.map(EventName::named).collect();
    events
        .map(|handled| Section {
            host_interface,
            handled,
            routes: None,
        })
        .ok_or(refused)
}
