//! What the build reads from a compiled module: its exports, and the section that the Rust SDK
//! writes (specs/024-extension-sdk research R4).

use std::collections::BTreeSet;

use application::extensions::ToolchainError;
use domain::endpoint::{Endpoints, WrittenEndpoint};
use domain::extension::{EventName, HostRequirement};
use domain::service::{Services, WrittenKey, WrittenService, WrittenUser};
use domain::theme::{Route, RouteProblem, Routes};
use wasmparser::{Parser, Payload};

use crate::declared::{Calling, Declared, Serving};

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
    /// The addresses at which a plugin answers.
    pub endpoints: Endpoints,
    /// The services that a plugin calls.
    pub services: Services,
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
            endpoints: Endpoints::default(),
            services: Services::default(),
            routes: Some(routes),
        });
    }
    let mut handled = BTreeSet::new();
    let mut parts: Vec<Part<'_>> = Vec::new();
    for line in lines {
        let known = match line.split_once(' ') {
            Some((kind @ ("emits" | "listens"), name)) => {
                parts.push(Part::Event(Event::new(kind == "listens", name)));
                Some(())
            }
            Some(("endpoint", name)) => {
                parts.push(Part::Endpoint(Served {
                    name,
                    ..Served::default()
                }));
                Some(())
            }
            Some(("service", host)) => {
                parts.push(Part::Service(Called {
                    host,
                    ..Called::default()
                }));
                Some(())
            }
            Some((kind, text)) => parts.last_mut().and_then(|part| match part {
                Part::Event(event) => event.add(kind, text),
                Part::Endpoint(endpoint) => endpoint.add(kind, text),
                Part::Service(service) => service.add(kind, text),
            }),
            None => EventName::named(line).map(|event| {
                handled.insert(event);
            }),
        };
        if known.is_none() {
            return Err(refused);
        }
    }
    let mut declared = Declared::default();
    let mut serving = Serving::default();
    let mut calling = Calling::default();
    parts
        .iter()
        .try_for_each(|part| match part {
            Part::Event(event) => event.declare(&mut declared),
            Part::Endpoint(endpoint) => endpoint.declare(&mut serving),
            Part::Service(service) => service.declare(&mut calling),
        })
        .and_then(|()| serving.all())
        .and_then(|endpoints| calling.all().map(|services| (endpoints, services)))
        .map_err(|reason| ToolchainError::Refused { reason })
        .map(|(endpoints, services)| Section {
            host_interface,
            handled,
            declared,
            endpoints,
            services,
            routes: None,
        })
}

/// What a section tells of in several lines.
enum Part<'a> {
    /// An event of plugins.
    Event(Event<'a>),
    /// An address at which the plugin answers.
    Endpoint(Served<'a>),
    /// A service that the plugin calls.
    Service(Called<'a>),
}

/// The first paragraph of the comment with the lines `about`, if it says anything.
fn paragraph(about: &[&str]) -> Option<String> {
    let about = about.iter().skip_while(|line| line.is_empty());
    let about = about.take_while(|line| !line.is_empty());
    let about: Vec<_> = about.flat_map(|line| line.split_whitespace()).collect();
    (!about.is_empty()).then(|| about.join(" "))
}

/// An endpoint, as the lines of a section tell of it.
#[derive(Default)]
struct Served<'a> {
    name: &'a str,
    /// The lines of the comment above it.
    about: Vec<&'a str>,
    /// The rest.
    written: WrittenEndpoint<'a>,
}

impl<'a> Served<'a> {
    /// Adds what a line of the `kind` says of it in `text`, if there is such a kind.
    fn add(&mut self, kind: &str, text: &'a str) -> Option<()> {
        let written = &mut self.written;
        match kind {
            "about" => self.about.push(text.trim()),
            "method" => written.method = Some(text),
            "path" => written.path = Some(text),
            "header" => written.headers.push(text),
            "largest-message" => written.largest_message = Some(text.parse().ok()?),
            "signature" => written.proof.get_or_insert_default().signature = Some(text),
            "token" => written.proof.get_or_insert_default().token = Some(text),
            "secret" => written.proof.get_or_insert_default().secret = Some(text),
            _ => return None,
        }
        Some(())
    }

    /// Adds it to those that are `serving`, with the first paragraph of its comment.
    fn declare(&self, serving: &mut Serving) -> Result<(), String> {
        let about = paragraph(&self.about);
        let written = WrittenEndpoint {
            description: about.as_deref(),
            ..self.written.clone()
        };
        serving.add(self.name, &written)
    }
}

/// A service, as the lines of a section tell of it.
#[derive(Default)]
struct Called<'a> {
    host: &'a str,
    /// The lines of the comment above it.
    about: Vec<&'a str>,
    /// The rest.
    written: WrittenService<'a>,
}

impl<'a> Called<'a> {
    /// Adds what a line of the `kind` says of it in `text`, if there is such a kind.
    fn add(&mut self, kind: &str, text: &'a str) -> Option<()> {
        if kind == "about" {
            self.about.push(text.trim());
            return Some(());
        }
        if (kind, text) == ("wait", "true") {
            self.written.waits = true;
            return Some(());
        }
        let key: &mut WrittenKey<'a> = self.written.key.get_or_insert_default();
        match kind {
            "bearer" => key.bearer = Some(text),
            "header" => key.header = Some(text),
            "user" => key.user = Some(WrittenUser(text)),
            "secret" => key.secret = Some(text),
            _ => return None,
        }
        Some(())
    }

    /// Adds it to those that the plugin is `calling`, with the first paragraph of its comment.
    fn declare(&self, calling: &mut Calling) -> Result<(), String> {
        let about = paragraph(&self.about);
        let written = WrittenService {
            description: about.as_deref(),
            ..self.written
        };
        calling.add(self.host, &written)
    }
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
        let about = paragraph(&self.about);
        declared.emit(self.name, about.as_deref(), values)
    }
}
