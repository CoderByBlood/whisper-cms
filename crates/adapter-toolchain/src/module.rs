//! What the build reads from a compiled module: its exports, and the section that the Rust SDK
//! writes (specs/024-extension-sdk research R4).

use std::collections::BTreeSet;

use application::extensions::ToolchainError;
use domain::extension::{EventName, HostRequirement};
use wasmparser::{Parser, Payload};

/// The custom section of a module built with the Rust SDK.
pub const SECTION: &str = "whispercms-sdk";

/// How the section begins.
const HOST_KEY: &str = "host-interface=";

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

/// The host interface and the events of the section `whispercms-sdk` of the module of the crate
/// `crate_name`.
pub fn sdk_section(
    crate_name: &str,
    section: Option<&[u8]>,
) -> Result<(HostRequirement, BTreeSet<EventName>), ToolchainError> {
    let refused = ToolchainError::Refused {
        reason: format!(
            "the module of `{crate_name}` was not built with the WhisperCMS SDK: it has no section \
             `{SECTION}` that this version of WhisperCMS can read; call `whispercms::plugin!` once \
             in its `src/lib.rs`, with a version of the crate `whispercms` made for this version of \
             WhisperCMS"
        ),
    };
    let text = section.map(String::from_utf8_lossy);
    let mut lines = text.iter().flat_map(|text| text.lines());
    let host = lines
        .next()
        .and_then(|line| line.strip_prefix(HOST_KEY))
        .and_then(|range| HostRequirement::parse(range).ok());
    let events: Option<BTreeSet<EventName>> = lines.map(EventName::named).collect();
    host.zip(events).ok_or(refused)
}
