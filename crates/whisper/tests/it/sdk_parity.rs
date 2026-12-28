//! The two SDKs are whole, and cost little (specs/024-extension-sdk SC-003, SC-006, SC-008, FR-005,
//! FR-022): the `parity` fixture of each language handles every event, calls every function of the
//! host, and logs each value it receives as `name=value`.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test fails by panicking"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use adapter_wasm::WasmModules;
use application::extensions::ModuleReader;
use domain::address::Address;
use domain::content::{ContentChange, ContentKind};
use domain::extension::trial::Inputs;
use domain::extension::{Capability, EventName, HostFunction, HostInterface};
use domain::feed::FeedFormat;
use domain::repository::CommitId;
use serde_json::Value;
use wasmi::{Caller, Engine, Extern, Linker, Module, Store};

use crate::extensions::Shop;
use crate::sdk::{LANGUAGES, build, fixture, test_report, tests_project};
use crate::site::arg;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// The `parity` fixture of `language`, built beside the site, and its report.
fn parity(shop: &Shop, language: &str) -> (PathBuf, Value) {
    let out = format!("parity-{language}");
    let report = build(shop, &fixture(language, "parity"), &out, 0);
    (shop.work().join(out), report)
}

/// The value of each name that `lines` log: their texts joined are the values, one on each line.
fn logged(lines: &Value) -> BTreeMap<String, String> {
    let text: String = lines
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["text"].as_str().unwrap())
        .collect();
    text.split('\n')
        .map(|entry| {
            let (name, value) = entry.split_once('=').unwrap();
            (name.to_owned(), value.to_owned())
        })
        .collect()
}

/// A value of the data of an event, as the fixtures log it.
fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The values of the data of an event, as the fixtures log them: each header as
/// `headers.<name>`, and `cut` as its names separated by commas, which is empty when the data has
/// none.
fn sent(data: &str) -> BTreeMap<String, String> {
    let Value::Object(object) = serde_json::from_str(data).unwrap() else {
        panic!("{data}");
    };
    let mut values = BTreeMap::new();
    for (key, value) in object {
        match value {
            Value::Object(headers) => {
                for (name, header) in headers {
                    values.insert(format!("{key}.{name}"), shown(&header));
                }
            }
            Value::Array(names) => {
                // Only what `content.changed` tells has objects.
                let change = |told: &Value| {
                    let of = ["change", "kind", "address", "former"].map(|name| shown(&told[name]));
                    if told.is_object() {
                        of.join(" ")
                    } else {
                        shown(told)
                    }
                };
                let names: Vec<String> = names.iter().map(change).collect();
                values.insert(key, names.join(","));
            }
            other => {
                values.insert(key, shown(&other));
            }
        }
    }
    if !values.contains_key("changes") {
        values.entry("cut".to_owned()).or_default();
    }
    values
}

#[test]
fn each_parity_plugin_subscribes_to_every_event_and_imports_every_function() {
    let shop = Shop::new();
    let all: Vec<&str> = EventName::SENT.iter().map(|event| event.as_str()).collect();
    // Those for content are in `plugin_content.rs`, and those for the sitemap in `sitemap_sdk.rs`.
    let elsewhere = [Capability::ReadContent, Capability::GuideCrawlers];
    let elsewhere = |function: &HostFunction| {
        let needs = function.capability;
        needs.is_some_and(|needs| elsewhere.contains(&needs))
    };
    let mut functions: Vec<(&str, &str)> = HostInterface::FUNCTIONS
        .iter()
        .filter(|function| function.only.is_none() && !elsewhere(function))
        .map(|function| (function.module, function.name))
        .collect();
    functions.sort_unstable();
    for language in LANGUAGES {
        let (folder, report) = parity(&shop, language);
        let events: Vec<&str> = report["manifest"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["name"].as_str().unwrap())
            .collect();
        assert_eq!(events, all, "{language}");
        let module = fs::read(folder.join("module.wasm")).unwrap();
        let shape = WasmModules::default().check(&[&module]).remove(0).unwrap();
        let mut imports: Vec<(&str, &str)> = shape
            .imports
            .iter()
            .map(|import| (import.module.as_str(), import.name.as_str()))
            .collect();
        imports.sort_unstable();
        assert_eq!(imports, functions, "{language}");
    }
}

/// `value` as a basic string of TOML.
fn quoted(value: &str) -> String {
    serde_json::to_string(value).unwrap()
}

/// The text of `headers` as an inline table of TOML.
fn headers(headers: &BTreeMap<String, String>) -> String {
    let pairs: Vec<String> = headers
        .iter()
        .map(|(name, value)| format!("{} = {}", quoted(name), quoted(value)))
        .collect();
    format!("{{ {} }}", pairs.join(", "))
}

/// The line of a step about a feed of `format`.
fn of_feed(format: Option<FeedFormat>) -> String {
    format.map_or_else(String::new, |format| format!("feed = \"{format}\""))
}

/// The step of a test file that sends `inputs`.
fn step(inputs: &Inputs) -> String {
    let body = match inputs {
        Inputs::Request {
            feed,
            method,
            path,
            query,
            headers: sent,
        } => {
            let query = query
                .as_ref()
                .map_or_else(String::new, |query| format!("query = {}\n", quoted(query)));
            format!(
                "method = {}\npath = {}\n{query}headers = {}\n{}",
                quoted(method),
                quoted(path),
                headers(sent),
                of_feed(*feed)
            )
        }
        Inputs::Content { kind, address } => {
            format!(
                "kind = {}\naddress = {}",
                quoted(kind.name()),
                quoted(address)
            )
        }
        Inputs::Answering {
            feed,
            status,
            headers: sent,
        } => {
            format!(
                "status = {status}\nheaders = {}\n{}",
                headers(sent),
                of_feed(*feed)
            )
        }
        Inputs::Sent {
            feed,
            status,
            bytes,
            complete,
            milliseconds,
        } => format!(
            "status = {status}\nbytes = {bytes}\ncomplete = {complete}\nmilliseconds = {milliseconds}\n{}",
            of_feed(*feed)
        ),
        Inputs::Started { commit } | Inputs::Stopping { commit } => {
            format!("commit = {}", quoted(commit.as_str()))
        }
        Inputs::Changed { changes } => {
            let change = |change: &ContentChange| {
                let former = { change.former() }
                    .map(|former| format!(", former = {}", quoted(&former.to_string())));
                format!(
                    "{{ change = {}, kind = {}, address = {}{} }}",
                    quoted(change.as_str()),
                    quoted(change.kind().name()),
                    quoted(&change.address().to_string()),
                    former.unwrap_or_default()
                )
            };
            let changes: Vec<String> = changes.iter().map(change).collect();
            format!("changes = [{}]", changes.join(", "))
        }
    };
    format!(
        "\n[[test.step]]\nsend = \"{}\"\n{body}\n",
        inputs.name().as_str()
    )
}

/// The steps of a test file with every step of `inputs`, run on the package at `package`.
fn run(shop: &Shop, package: &Path, name: &str, inputs: &[Inputs]) -> Vec<Value> {
    let steps: String = inputs.iter().map(step).collect();
    let text = format!("format = 1\n\n[[test]]\nname = \"t\"\n{steps}");
    let project = tests_project(shop, name, &[("t.toml", &text)]);
    let report = test_report(shop, &[&arg(&project), "--package", &arg(package)], 0);
    report["files"][0]["tests"][0]["steps"]
        .as_array()
        .unwrap()
        .clone()
}

fn pairs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn every_value_of_every_event_reaches_the_plugin_as_the_host_sent_it() {
    let shop = Shop::new();
    let commit = CommitId::parse(COMMIT).unwrap();
    let long = "é".repeat(3000);
    let at = |segments: &[&str]| Address::new(segments).unwrap();
    // The examples of docs/guide/extensions.md, and values that the host cuts or changes.
    let inputs = [
        Inputs::Request {
            feed: None,
            method: "GET".to_owned(),
            path: "/blog/".to_owned(),
            query: Some("page=2".to_owned()),
            headers: pairs(&[("accept", "text/html"), ("user-agent", "Browser/1.0")]),
        },
        Inputs::Request {
            feed: Some(FeedFormat::Rss),
            method: "POST".to_owned(),
            path: format!("/{}", "a".repeat(5000)),
            query: None,
            headers: pairs(&[("user-agent", &long), ("referer", "https://example.com/")]),
        },
        Inputs::Content {
            kind: ContentKind::Post,
            address: "/blog/hello/".to_owned(),
        },
        Inputs::Answering {
            feed: Some(FeedFormat::Atom),
            status: 404,
            headers: pairs(&[("content-type", "text/html"), ("etag", "\"x1\"")]),
        },
        Inputs::Sent {
            feed: Some(FeedFormat::Rss),
            status: 200,
            bytes: 1234,
            complete: false,
            milliseconds: 12,
        },
        Inputs::Started {
            commit: commit.clone(),
        },
        Inputs::Stopping { commit },
        Inputs::Changed {
            changes: vec![
                ContentChange::published(ContentKind::Post, at(&["blog", "crème \"brûlée\""])),
                ContentChange::changed(ContentKind::Page, at(&["about"]), at(&["about-us"])),
                ContentChange::changed(ContentKind::Page, at(&[]), at(&[])),
                ContentChange::removed(ContentKind::Post, at(&["blog", "old"])),
            ],
        },
    ];
    for language in LANGUAGES {
        let (package, _) = parity(&shop, language);
        let steps = run(&shop, &package, &format!("values-{language}"), &inputs);
        // The start writes a line at each level, and the versions of the host interface.
        let start: Vec<(&str, &str)> = steps[0]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| {
                (
                    line["level"].as_str().unwrap(),
                    line["text"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            start,
            [
                ("debug", "start=debug"),
                ("info", "start=info"),
                ("warning", "start=warning"),
                ("error", "start=error"),
                ("info", "host_interface=^0.3"),
            ],
            "{language}"
        );
        for (index, inputs) in inputs.iter().enumerate() {
            let step = &steps[index + 1];
            assert_eq!(step["outcome"], "completed", "{language}: {step}");
            let event = inputs.event();
            assert_eq!(
                logged(&step["lines"]),
                sent(event.data()),
                "{language}: {}",
                inputs.name().as_str()
            );
        }
        // The second request was cut.
        let cut = logged(&steps[2]["lines"])["cut"].clone();
        assert_eq!(cut, "path,headers.user-agent", "{language}");
    }
}

/// SC-006: reading and handling the largest event takes at most a tenth of an invocation's work.
/// The `each` fixture reads the event and logs one of its values, so this is the cost of the SDK;
/// what `parity` adds to it is the work of its own logging.
#[test]
fn reading_and_handling_the_largest_request_costs_at_most_two_million_units_of_work() {
    let shop = Shop::new();
    let long = "h".repeat(5000);
    let all: Vec<(&str, &str)> = domain::extension::REQUEST_HEADERS
        .iter()
        .map(|name| (*name, long.as_str()))
        .collect();
    let largest = Inputs::Request {
        feed: None,
        method: "GET".to_owned(),
        path: format!("/{}", "p".repeat(5000)),
        query: Some("q".repeat(5000)),
        headers: pairs(&all),
    };
    let event = largest.event();
    let size = event.data().len();
    assert!(
        size > domain::extension::EventLimits::EVENT - 1024,
        "{size}"
    );
    assert_eq!(
        domain::extension::InvocationLimits::STANDARD.work / 10,
        2_000_000
    );
    for language in LANGUAGES {
        let out = format!("each-{language}");
        build(&shop, &fixture(language, "each"), &out, 0);
        let steps = run(
            &shop,
            &shop.work().join(&out),
            &format!("largest-{language}"),
            std::slice::from_ref(&largest),
        );
        // `each` has no start, so its one step is the request.
        assert_eq!(steps[0]["outcome"], "completed", "{language}");
        let work = steps[0]["work"].as_u64().unwrap();
        assert!(work <= 2_000_000, "{language}: {work} units");
        let (package, _) = parity(&shop, language);
        let steps = run(
            &shop,
            &package,
            &format!("parity-{language}"),
            std::slice::from_ref(&largest),
        );
        assert_eq!(steps[1]["outcome"], "completed", "{language}");
        assert_eq!(logged(&steps[1]["lines"]), sent(event.data()), "{language}");
    }
}

/// What a module of the tests' own host was told, and what it gives the module to read.
struct Told {
    data: Vec<u8>,
    lines: Vec<(i32, String)>,
}

/// Runs `module` on the `request.received` data `data` with a host of the tests' own, which takes
/// every line and gives the data as it is: whether the call ended, and the lines.
fn handled(module: &[u8], data: &str) -> (bool, Vec<(i32, String)>) {
    let engine = Engine::default();
    let module = Module::new(&engine, module).unwrap();
    let told = Told {
        data: data.as_bytes().to_vec(),
        lines: Vec::new(),
    };
    let mut store = Store::new(&engine, told);
    let mut linker = Linker::<Told>::new(&engine);
    let memory = |caller: &Caller<'_, Told>| {
        caller
            .get_export(HostInterface::MEMORY)
            .and_then(Extern::into_memory)
            .unwrap()
    };
    linker
        .func_wrap(
            "whispercms:log",
            "write",
            move |mut caller: Caller<'_, Told>, level: i32, address: i32, length: i32| -> i32 {
                let mut bytes = vec![0; usize::try_from(length).unwrap()];
                let offset = usize::try_from(address).unwrap();
                memory(&caller).read(&caller, offset, &mut bytes).unwrap();
                let line = String::from_utf8(bytes).unwrap();
                caller.data_mut().lines.push((level, line));
                0
            },
        )
        .unwrap();
    linker
        .func_wrap(
            "whispercms:events",
            "read",
            move |mut caller: Caller<'_, Told>, address: i32, capacity: i32| -> i32 {
                let data = caller.data().data.clone();
                if data.len() <= usize::try_from(capacity).unwrap() {
                    let offset = usize::try_from(address).unwrap();
                    memory(&caller).write(&mut caller, offset, &data).unwrap();
                }
                i32::try_from(data.len()).unwrap()
            },
        )
        .unwrap();
    // Only a start reads a setting, and this host sends an event.
    linker
        .func_wrap(
            "whispercms:settings",
            "read",
            |_: i32, _: i32, _: i32, _: i32| -> i32 { -3 },
        )
        .unwrap();
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    let event = instance
        .get_typed_func::<(i32, i32), ()>(&store, "whispercms_event")
        .unwrap();
    let length = i32::try_from(data.len()).unwrap();
    let number = EventName::RequestReceived.number();
    let ended = event.call(&mut store, (number, length)).is_ok();
    (ended, store.into_data().lines)
}

#[test]
fn unknown_fields_are_ignored_and_a_missing_value_is_named_before_the_handler_stops() {
    let shop = Shop::new();
    let later = r#"{"method":"GET","path":"/x","query":null,"headers":{"accept":"a","x-later":"b"},"cut":[],"later":{"a":[1,2.5,true]}}"#;
    let missing = r#"{"method":"GET","query":null,"headers":{},"cut":[]}"#;
    for language in LANGUAGES {
        let (package, _) = parity(&shop, language);
        let module = fs::read(package.join("module.wasm")).unwrap();
        let (ended, lines) = handled(&module, later);
        assert!(ended, "{language}: {lines:?}");
        let texts: Vec<&str> = lines.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(
            texts,
            ["method=GET\npath=/x\nquery=null\nfeed=null\nheaders.accept=a\ncut="],
            "{language}"
        );
        let (ended, lines) = handled(&module, missing);
        assert!(!ended, "{language}: {lines:?}");
        let error = lines.iter().find(|(level, _)| *level == 3);
        let (_, text) = error.unwrap_or_else(|| panic!("{language}: {lines:?}"));
        assert!(text.contains("path"), "{language}: {text}");
    }
}
