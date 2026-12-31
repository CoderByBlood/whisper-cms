//! That what a site has and nothing uses costs those who read its pages nothing, as far as one version can tell: each
//! pair sends the same requests to two servers that differ only in that. The bound is a fiftieth.

use std::path::Path;
use std::time::Duration;

use domain::extension::{Capability, EntryPoint, Need};
use testkit::packages::settings::{hundred, texts, using};
use testkit::packages::{Package, modules};

use crate::Benchmark;
use crate::extensions::{phases, webhook};
use crate::serving::requests;
use crate::sites::Which;

/// The most that a request may cost with what is not used, as a number of times what it costs without.
const NOTHING: f64 = 1.02;

/// A package and its module.
type Plugin = (Package, Vec<u8>);

pub const BENCHMARKS: &[Benchmark] = &[
    without("unused/without-extensions", |folder, rounds| {
        measured(folder, rounds, extensions(false))
    }),
    with(
        "unused/extensions",
        "unused/without-extensions",
        |folder, rounds| measured(folder, rounds, extensions(true)),
    ),
    without("unused/without-leave-to-emit", |folder, rounds| {
        measured(folder, rounds, emitting(false))
    }),
    with(
        "unused/leave-to-emit",
        "unused/without-leave-to-emit",
        |folder, rounds| measured(folder, rounds, emitting(true)),
    ),
    without("unused/without-leave-to-propose", |folder, rounds| {
        measured(folder, rounds, proposing(false))
    }),
    with(
        "unused/leave-to-propose",
        "unused/without-leave-to-propose",
        |folder, rounds| measured(folder, rounds, proposing(true)),
    ),
    without("unused/without-endpoint", |folder, rounds| {
        measured(folder, rounds, endpoint(false))
    }),
    with(
        "unused/endpoint",
        "unused/without-endpoint",
        |folder, rounds| measured(folder, rounds, endpoint(true)),
    ),
    without("unused/without-settings", |folder, rounds| {
        measured(folder, rounds, settings(false))
    }),
    with(
        "unused/settings",
        "unused/without-settings",
        |folder, rounds| measured(folder, rounds, settings(true)),
    ),
];

/// Does the work of a benchmark.
type Work = fn(&Path, u32) -> Result<Duration, String>;

/// The benchmark `name` of a server without something.
const fn without(name: &'static str, work: Work) -> Benchmark {
    Benchmark {
        name,
        rounds: 1_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work,
    }
}

/// The benchmark `name` of a server that has it, and is otherwise as that of the benchmark `other`.
const fn with(name: &'static str, other: &'static str, work: Work) -> Benchmark {
    let mut benchmark = without(name, work);
    benchmark.at_most = Some((NOTHING, other));
    benchmark
}

/// Requests of pages to a server with `plugins`.
fn measured(folder: &Path, rounds: u32, plugins: Vec<Plugin>) -> Result<Duration, String> {
    requests(folder, rounds, phases(plugins)?)
}

/// A module that does nothing.
const EMPTY: &str = r#"(module (memory (export "memory") 1))"#;

/// The identities of three plugins.
const THREE: [&str; 3] = ["acme/a", "acme/b", "acme/c"];

/// The events of a request that a plugin can change its answer at.
const BEFORE_THE_END: [&str; 3] = ["request.received", "content.resolved", "response.answering"];

/// Three plugins that subscribe to nothing, or none (specs/022-event-bus-phases SC-001).
fn extensions(has: bool) -> Vec<Plugin> {
    let module = modules::text(EMPTY);
    let plugins = THREE.map(|id| {
        let package = Package::plugin(id, "1.0.0").with("module.wasm", &module);
        (package, module.clone())
    });
    plugins.into_iter().filter(|_| has).collect()
}

/// Three plugins that only watch requests, and may emit an event if `may`, which they never do
/// (specs/081-plugin-events SC-001).
fn emitting(may: bool) -> Vec<Plugin> {
    watching(&modules::acting(&[], ""), |package| {
        if may {
            package
                .requesting(Capability::EmitEvents, Need::Required)
                .stating("[emits.x]\n")
        } else {
            package
        }
    })
}

/// The same, which may propose something if `may` (specs/026-plugin-response-proposals SC-001).
fn proposing(may: bool) -> Vec<Plugin> {
    watching(&modules::proposing(&[], ""), |package| {
        if may {
            package.requesting(Capability::ProposeResponses, Need::Required)
        } else {
            package
        }
    })
}

/// Three plugins with `module` that are told of requests, each with what `more` adds.
fn watching(module: &[u8], more: impl Fn(Package) -> Package) -> Vec<Plugin> {
    let plugins = THREE.map(|id| {
        let package = Package::plugin(id, "1.0.0")
            .subscribing(&BEFORE_THE_END)
            .with("module.wasm", module);
        (more(package), module.to_vec())
    });
    plugins.into()
}

/// A plugin with an endpoint that nobody calls, or without one (specs/027-plugin-endpoints SC-001).
fn endpoint(has: bool) -> Vec<Plugin> {
    if has {
        vec![webhook()]
    } else {
        let module = modules::text(EMPTY);
        let package = Package::plugin("acme/shop", "1.0.0").with("module.wasm", &module);
        vec![(package, module)]
    }
}

/// A plugin that is told of each page, with a hundred settings that it does not read, or none
/// (specs/029-extension-configuration SC-005).
fn settings(has: bool) -> Vec<Plugin> {
    let module = using(&[], &[EntryPoint::Event], "");
    let package = Package::plugin("acme/shop", "1.0.0")
        .subscribing(&["response.sent"])
        .with("module.wasm", &module);
    let package = if has {
        package
            .requesting(Capability::ReadSettings, Need::Required)
            .stating(&texts(&hundred()))
    } else {
        package
    };
    vec![(package, module)]
}
