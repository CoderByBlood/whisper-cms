//! What the build reads from a compiled module: its exports, and the section that the Rust SDK
//! writes (specs/024-extension-sdk research R4).

use std::collections::BTreeSet;

use application::extensions::ToolchainError;
use domain::extension::{EventName, HostRequirement};
use domain::theme::{Route, RouteProblem, Routes};
use wasmparser::{Parser, Payload};

use crate::declared::Declared;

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
    /// The events that a plugin declares for others, and listens to.
    pub declared: Declared,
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
            declared: Declared::default(),
            routes: Some(routes),
        });
    }
    let mut handled = BTreeSet::new();
    let mut events: Vec<Event<'_>> = Vec::new();
    for line in lines {
        let of_event = match line.split_once(' ') {
            Some((kind @ ("emits" | "listens"), name)) => {
                events.push(Event::new(kind == "listens", name));
                Some(())
            }
            Some((kind, text)) => events.last_mut().and_then(|event| event.add(kind, text)),
            None => EventName::named(line).map(|event| {
                handled.insert(event);
            }),
        };
        if of_event.is_none() {
            return Err(refused);
        }
    }
    let mut declared = Declared::default();
    events
        .iter()
        .try_for_each(|event| event.declare(&mut declared))
        .map_err(|reason| ToolchainError::Refused { reason })
        .map(|()| Section {
            host_interface,
            handled,
            declared,
            routes: None,
        })
}

/// An event of plugins, as the lines of a section tell of it.
struct Event<'a> {
    /// Whether it is one of another plugin, which this one listens to.
    listens: bool,
    name: &'a str,
    /// The lines of the comment above its type.
    about: Vec<&'a str>,
    /// The name and the type of each value.
    values: Vec<(&'a str, &'a str)>,
}

impl<'a> Event<'a> {
    const fn new(listens: bool, name: &'a str) -> Self {
        Self {
            listens,
            name,
            about: Vec::new(),
            values: Vec::new(),
        }
    }

    /// Adds what a line of the `kind` says of it in `text`, if there is such a kind.
    fn add(&mut self, kind: &str, text: &'a str) -> Option<()> {
        match kind {
            "about" => self.about.push(text.trim()),
            "value" => self.values.push(text.split_once(' ')?),
            _ => return None,
        }
        Some(())
    }

    /// Adds it to `declared`, with the first paragraph of its comment.
    fn declare(&self, declared: &mut Declared) -> Result<(), String> {
        let values = self.values.iter().copied();
        if self.listens {
            return declared.listen(self.name, values);
        }
        let about = self.about.iter().skip_while(|line| line.is_empty());
        let about = about.take_while(|line| !line.is_empty());
        let about: Vec<_> = about.flat_map(|line| line.split_whitespace()).collect();
        let about = (!about.is_empty()).then(|| about.join(" "));
        declared.emit(self.name, about.as_deref(), values)
    }
}
