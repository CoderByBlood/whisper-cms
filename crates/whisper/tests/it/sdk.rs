//! Process tests of `whisper extension build` on the fixture plugins of both languages
//! (specs/024-extension-sdk/contracts/whisper-cli.md, US1 and US2).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::extensions::{Shop, acme};
use crate::serving::OUT_OF_TIME;
use crate::site::arg;
use crate::type_list::conforms;

/// The languages, as the fixtures' folders name them.
pub const LANGUAGES: [&str; 2] = ["rust", "assemblyscript"];

/// The fixture project `name` of `language`.
pub fn fixture(language: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/sdk")
        .join(language)
        .join(name)
}

/// Builds `project` into the folder `out` beside the site, and gives the JSON report, which must
/// end with `status`.
pub fn build(shop: &Shop, project: &Path, out: &str, status: i32) -> Value {
    let out = shop.work().join(out);
    shop.report(&["build", &arg(project), "--out", &arg(&out)], status)
}

/// The names of the events of a built report, and each capability with its need.
fn uses(report: &Value) -> (Vec<String>, Vec<String>) {
    let manifest = &report["manifest"];
    let names = |key: &str, show: fn(&Value) -> String| {
        manifest[key]
            .as_array()
            .into_iter()
            .flatten()
            .map(show)
            .collect::<Vec<_>>()
    };
    let events = names("events", |event: &Value| {
        event["name"].as_str().unwrap_or_default().to_owned()
    });
    let capabilities = names("capabilities", |capability: &Value| {
        format!(
            "{} {}",
            capability["name"].as_str().unwrap_or_default(),
            capability["need"].as_str().unwrap_or_default()
        )
    });
    (events, capabilities)
}

/// Seals the package at `out` beside the site, and signs it as the publisher `acme`.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
fn seal_and_sign(shop: &Shop, out: &str) {
    let folder = shop.work().join(out);
    shop.run(&["seal", &arg(&folder)], 0);
    let list = fs::read(folder.join("files.sha256")).unwrap();
    let signature = acme().sign("whispercms-extension", &list).unwrap();
    fs::write(folder.join("files.sha256.sig"), signature).unwrap();
}

/// The manifest of the fixture `name` lists exactly `events` and `capabilities`, in each language.
/// Builds of Rust wait for each other, so each fixture has a test of its own.
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]
fn lists_exactly(name: &str, events: &[&str], capabilities: &[&str]) {
    let shop = Shop::new();
    for language in LANGUAGES {
        let report = build(&shop, &fixture(language, name), name, 0);
        let owned = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        assert_eq!(
            uses(&report),
            (owned(events), owned(capabilities)),
            "{language} {name}"
        );
        assert_eq!(report["manifest"]["id"], format!("fixtures/{name}"));
        assert_eq!(report["manifest"]["requires_host_interface"], "^0.3");
        assert!(report["module_bytes"].as_u64().unwrap() > 8);
        let folder = shop.work().join(name);
        let mut written: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        written.sort();
        assert_eq!(
            written,
            ["extension.toml", "module.wasm"],
            "never sealed or signed"
        );
    }
}

#[test]
fn the_manifest_lists_each_event_and_capability_that_the_module_uses() {
    lists_exactly(
        "two",
        &["request.received", "system.started"],
        &["log required", "observe-requests required"],
    );
}

#[test]
fn the_manifest_lists_an_optional_capability_as_optional() {
    lists_exactly(
        "optional",
        &["request.received"],
        &["log optional", "observe-requests required"],
    );
}

#[test]
fn the_manifest_of_a_module_with_only_a_start_lists_no_event() {
    lists_exactly("start", &[], &["log required"]);
}

#[test]
fn the_manifest_of_a_module_that_uses_nothing_lists_nothing() {
    lists_exactly("none", &[], &[]);
}

#[test]
fn a_build_gives_the_same_bytes_and_passes_validation_once_sealed_and_signed() {
    let shop = Shop::new();
    for language in LANGUAGES {
        let project = fixture(language, "two");
        build(&shop, &project, "first", 0);
        build(&shop, &project, "second", 0);
        for file in ["extension.toml", "module.wasm"] {
            let read = |out: &str| fs::read(shop.work().join(out).join(file)).unwrap();
            assert_eq!(read("first"), read("second"), "{language} {file}");
        }
        seal_and_sign(&shop, "first");
        let report = shop.report(&["validate", &arg(&shop.work().join("first"))], 0);
        assert_eq!(report["outcome"], "valid", "{language}");
        let manifest = shop.work().join("second/extension.toml");
        let text = fs::read_to_string(&manifest).unwrap();
        fs::write(
            &manifest,
            text.replace("host_interface = \"^0.3\"", "host_interface = \"^9\""),
        )
        .unwrap();
        let second = arg(&shop.work().join("second"));
        let refused = shop.report(&["validate", &second], 65);
        let codes: Vec<&str> = refused["files"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|file| file["problems"].as_array().into_iter().flatten())
            .filter_map(|problem| problem["code"].as_str())
            .collect();
        assert!(
            codes.contains(&"incompatible-host"),
            "{language}: {refused}"
        );
        let refused = shop.report(&["seal", &second], 65);
        assert_eq!(refused["reason"], "incompatible-host", "{language}");
        for out in ["first", "second"] {
            fs::remove_dir_all(shop.work().join(out)).unwrap();
        }
    }
}

#[test]
fn settings_problems_are_refused_with_their_codes() {
    let shop = Shop::new();
    let rust = shop.work().join("rust-project");
    let cargo = |version: &str| {
        format!(
            "[package]\nname = \"hello\"\nversion = \"{version}\"\nedition = \"2024\"\n\
             homepage = \"https://me:secret@example.com/\"\n\
             [package.metadata.whispercms]\nid = \"hello\"\n[workspace]\n"
        )
    };
    fs::create_dir_all(rust.join("src")).unwrap();
    fs::write(rust.join("src/lib.rs"), "").unwrap();
    fs::write(rust.join("Cargo.toml"), cargo("0.1.0")).unwrap();
    let script = shop.work().join("script-project");
    fs::create_dir_all(&script).unwrap();
    fs::write(
        script.join("package.json"),
        r#"{"version": "1", "homepage": "https://me:secret@example.com/", "whispercms": {"id": "hello"}}"#,
    )
    .unwrap();
    for (project, expected) in [
        (&rust, vec!["invalid-value", "credential-in-address"]),
        (
            &script,
            vec!["invalid-value", "invalid-value", "credential-in-address"],
        ),
    ] {
        let report = build(&shop, project, "package", 65);
        let codes: Vec<&str> = report["files"][0]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|problem| problem["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, expected, "{}", project.display());
        assert!(!report.to_string().contains("secret"), "{report}");
    }
    // Cargo itself refuses a version that is not semantic, before WhisperCMS reads it.
    fs::write(rust.join("Cargo.toml"), cargo("1")).unwrap();
    let report = build(&shop, &rust, "package", 65);
    assert_eq!(report["reason"], "compile-failed");
}

#[test]
fn a_mistake_names_the_function_and_fails_the_build() {
    let shop = Shop::new();
    for (language, project, words) in [
        (
            "rust",
            "broken-unknown-event",
            ["E0560", "request_recieved"],
        ),
        ("rust", "broken-wrong-data", ["E0308", "on_request"]),
        ("rust", "broken-twice", ["E0062", "request_received"]),
        (
            "assemblyscript",
            "broken-unknown-event",
            ["is not an event", "requestRecieved"],
        ),
        (
            "assemblyscript",
            "broken-wrong-data",
            ["TS2322", "plugin.requestReceived"],
        ),
        (
            "assemblyscript",
            "broken-twice",
            ["TS2300", "requestReceived"],
        ),
        (
            "assemblyscript",
            "top-level",
            ["top-level code", "must not call the host"],
        ),
    ] {
        let project = arg(&fixture(language, project));
        let out = arg(&shop.work().join("package"));
        let (output, errors) = shop.run(&["build", &project, "--out", &out], 65);
        assert_eq!(output, "");
        for word in words {
            assert!(errors.contains(word), "{language} {project}: {errors}");
        }
    }
}

#[test]
fn each_exit_status_says_what_happened() {
    let shop = Shop::new();
    let nowhere = build(&shop, &shop.work().join("nowhere"), "package", 66);
    assert_eq!(nowhere["reason"], "not-found");
    let both = shop.work().join("both");
    fs::create_dir_all(&both).unwrap();
    fs::write(both.join("Cargo.toml"), "").unwrap();
    fs::write(both.join("package.json"), "{}").unwrap();
    assert_eq!(build(&shop, &both, "package", 65)["reason"], "refused");
    let file = shop.work().join("file");
    fs::write(&file, "").unwrap();
    assert_eq!(build(&shop, &file, "package", 66)["reason"], "no-project");
    for language in LANGUAGES {
        let project = arg(&fixture(language, "hello"));
        let output = shop.whisper(
            &["extension", "build", &project, "--format", "json"],
            &[("PATH", "")],
        );
        assert_eq!(output.status.code(), Some(69), "{language}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["reason"], "missing-tool");
        let occupied = shop.work().join("occupied");
        fs::create_dir_all(&occupied).unwrap();
        fs::write(occupied.join("notes.txt"), "mine").unwrap();
        let report = build(&shop, &fixture(language, "hello"), "occupied", 73);
        assert_eq!(report["reason"], "occupied");
        assert_eq!(
            fs::read_to_string(occupied.join("notes.txt")).unwrap(),
            "mine"
        );
    }
    let (output, errors) = shop.run(
        &["build", &arg(&fixture("rust", "hello")), "--out", "built"],
        0,
    );
    assert!(output.starts_with("built "), "{output}");
    assert!(output.contains("whisper extension seal"), "{output}");
    assert_eq!(errors, "");
    assert!(
        shop.work().join("built/module.wasm").is_file(),
        "--out is from the working folder"
    );
}

/// The project `name` beside the site, with `files` as its test files.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn tests_project(shop: &Shop, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let project = shop.work().join(name);
    let tests = project.join("tests");
    fs::create_dir_all(&tests).unwrap();
    for (file, text) in files {
        fs::write(tests.join(file), text).unwrap();
    }
    project
}

/// `cargo` in `folder`, as an author runs it: what builds these tests, such as coverage, is left
/// out, and `whispercms-test` runs this `whisper`. Where an instrumented `whisper` writes its
/// coverage is kept.
pub fn authors_cargo(folder: &Path) -> std::process::Command {
    let mut cargo = std::process::Command::new(env!("CARGO"));
    cargo
        .current_dir(folder)
        .env("WHISPER", env!("CARGO_BIN_EXE_whisper"));
    for name in [
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_BUILD_RUSTFLAGS",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "CARGO_BUILD_RUSTC_WRAPPER",
        "CARGO_TARGET_DIR",
        "CARGO_LLVM_COV_TARGET_DIR",
    ] {
        cargo.env_remove(name);
    }
    cargo
}

/// Runs `whisper extension test args`, which must end with `status`, and gives its standard
/// output. As in `Serving::get_in_time`, it runs again, twice at most, if a call was over its time,
/// also when it ended as it must: a step that expects nothing passes even then.
fn test_run(shop: &Shop, args: &[&str], status: i32) -> String {
    let args: Vec<&str> = std::iter::once("test")
        .chain(args.iter().copied())
        .collect();
    let mut output = shop.output(&args);
    for _ in 0..2 {
        let late = String::from_utf8_lossy(&output.stderr).contains(OUT_OF_TIME);
        if !late {
            break;
        }
        output = shop.output(&args);
    }
    assert_eq!(
        output.status.code(),
        Some(status),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The JSON report of `whisper extension test args`, checked against its schema.
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]
pub fn test_report(shop: &Shop, args: &[&str], status: i32) -> Value {
    let args: Vec<&str> = args.iter().copied().chain(["--format", "json"]).collect();
    let report: Value = serde_json::from_str(&test_run(shop, &args, status)).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../docs/schemas/extension-test.schema.json"
    ))
    .unwrap();
    let part = if report["outcome"] == "refused" {
        "refused"
    } else {
        "tested"
    };
    conforms(&schema, &schema["$defs"][part], &report, "$");
    report
}

/// The one step of the one test of the JSON report of `whisper extension test` on `text`, run on
/// the package `package`.
#[expect(
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]
fn one_step(shop: &Shop, package: &Path, text: &str) -> Value {
    let project = tests_project(shop, "one", &[("one.toml", text)]);
    let file = project.join("tests").join("one.toml");
    let report = test_report(
        shop,
        &[&arg(&project), &arg(&file), "--package", &arg(package)],
        0,
    );
    report["files"][0]["tests"][0]["steps"].clone()
}

const PASSING: &str = r#"format = 1

[[test]]
name = "logs the path"

[[test.step]]
send = "request.received"
path = "/hello"
expect = { outcome = "completed", lines = [{ level = "info", text = "/hello" }] }

[[test]]
name = "does not hear what it did not subscribe to"

[[test.step]]
send = "content.resolved"
kind = "page"
address = "/about/"
expect = { outcome = "not-subscribed" }
"#;

const FAILING: &str = r#"format = 1

[[test]]
name = "logs another path"

[[test.step]]
send = "request.received"
path = "/hello"
expect = { lines = [{ level = "info", text = "/other" }] }
"#;

#[test]
fn test_files_pass_and_fail_with_the_file_the_test_the_step_and_the_difference() {
    let shop = Shop::new();
    for language in LANGUAGES {
        let out = format!("hello-{language}");
        build(&shop, &fixture(language, "hello"), &out, 0);
        let package = arg(&shop.work().join(&out));
        let passing = tests_project(
            &shop,
            &format!("passing-{language}"),
            &[("a.toml", PASSING)],
        );
        let text = test_run(&shop, &[&arg(&passing), "--package", &package], 0);
        assert_eq!(
            text,
            "tests/a.toml\n  ok    logs the path\n  ok    does not hear what it did not subscribe \
             to\n2 tests, 0 failed\n",
            "{language}"
        );
        let both = tests_project(
            &shop,
            &format!("both-{language}"),
            &[("b.toml", FAILING), ("a.toml", PASSING)],
        );
        let text = test_run(&shop, &[&arg(&both), "--package", &package], 1);
        assert_eq!(
            text,
            "tests/a.toml\n  ok    logs the path\n  ok    does not hear what it did not subscribe \
             to\ntests/b.toml\n  FAIL  logs another path\n        step 1 (request.received) \
             lines: expected [info \"/other\"], found [info \"/hello\"]\n3 tests, 1 failed\n",
            "{language}"
        );
        let report = test_report(&shop, &[&arg(&both), "--package", &package], 1);
        assert_eq!(report["outcome"], "failed");
        assert_eq!(report["passed"], false);
        assert_eq!(report["files"][1]["file"], "tests/b.toml");
        let step = &report["files"][1]["tests"][0]["steps"][0];
        assert_eq!(step["differences"][0]["field"], "lines");
        assert!(step["work"].as_u64().unwrap() > 0, "{language}");
    }
}

/// A test file that sends one request.
const ONE_REQUEST: &str = "format = 1\n[[test]]\nname = \"t\"\n[[test.step]]\nsend = \
                       \"request.received\"\npath = \"/x\"\n";

/// The steps of `text`, run on the fixture `name` of `language`.
/// Builds of Rust wait for each other, so each fixture has a test of its own.
fn steps_of(language: &str, name: &str, text: &str) -> Value {
    let shop = Shop::new();
    build(&shop, &fixture(language, name), "package", 0);
    one_step(&shop, &shop.work().join("package"), text)
}

#[test]
fn an_optional_capability_that_is_not_granted_is_reported_as_denied() {
    for language in LANGUAGES {
        // An optional capability that is not granted is denied, and the plugin goes on.
        let not_granted = ONE_REQUEST.replace(
            "name = \"t\"",
            "name = \"t\"\ngrants = [\"observe-requests\"]",
        );
        let steps = steps_of(language, "optional", &not_granted);
        assert_eq!(steps[0]["outcome"], "completed", "{language}");
        assert_eq!(steps[0]["denied"]["log"], 1, "{language}");
        assert_eq!(steps[0]["lines"], serde_json::json!([]), "{language}");
    }
}

#[test]
fn a_panic_and_a_throw_are_reported_as_faults_with_their_message() {
    for language in LANGUAGES {
        // A panic or a throw is a fault, and its message is written at the error level.
        let failing = if language == "rust" {
            "panics"
        } else {
            "throws"
        };
        let steps = steps_of(language, failing, ONE_REQUEST);
        assert_eq!(steps[0]["outcome"], "fault", "{language}");
        let fault = steps[0]["fault"].as_str().unwrap();
        assert!(fault.contains("unreachable"), "{language}: {fault}");
        assert_eq!(steps[0]["lines"][0]["level"], "error", "{language}");
        let line = steps[0]["lines"][0]["text"].as_str().unwrap();
        assert!(line.contains("no handler for /x"), "{language}: {line}");
    }
}

#[test]
fn taking_too_much_memory_is_reported_as_a_fault() {
    for language in LANGUAGES {
        // Taking more memory than a plugin may is a fault with the server's reason.
        let steps = steps_of(language, "memory", ONE_REQUEST);
        assert_eq!(steps[0]["outcome"], "fault", "{language}");
        assert!(steps[0]["fault"].as_str().unwrap().contains("unreachable"));
    }
}

#[test]
fn reading_an_event_at_the_start_is_reported_as_out_of_its_phase() {
    for language in LANGUAGES {
        // Reading an event at the start is out of its phase, and the start goes on.
        let steps = steps_of(language, "out-of-phase", ONE_REQUEST);
        assert_eq!(steps[0]["send"], "start", "{language}");
        assert_eq!(steps[0]["outcome"], "completed", "{language}");
        assert_eq!(steps[0]["out_of_phase"]["events.read"], 1, "{language}");
        assert_eq!(steps[0]["lines"][0]["level"], "warning", "{language}");
        assert_eq!(steps[1]["lines"][0]["text"], "/x", "{language}");
    }
}

#[test]
fn refused_tests_and_packages_say_why() {
    let shop = Shop::new();
    build(&shop, &fixture("rust", "hello"), "hello", 0);
    let package = arg(&shop.work().join("hello"));
    // A malformed file: every problem, with its file, line, and column.
    let malformed = tests_project(
        &shop,
        "malformed",
        &[("a.toml", "format = 1\n[[test]]\nname = 1\nsteps = 2\n")],
    );
    let report = test_report(&shop, &[&arg(&malformed), "--package", &package], 65);
    assert_eq!(report["reason"], "invalid-test-file");
    let message = report["message"].as_str().unwrap();
    assert!(message.contains("tests/a.toml:3:8: "), "{message}");
    assert!(message.contains("tests/a.toml:4:1: "), "{message}");
    // A refused package: one built for a host interface this host does not have.
    let unsealed = shop.work().join("hello");
    let manifest = fs::read_to_string(unsealed.join("extension.toml")).unwrap();
    let incompatible = shop.work().join("incompatible");
    fs::create_dir_all(&incompatible).unwrap();
    fs::copy(
        unsealed.join("module.wasm"),
        incompatible.join("module.wasm"),
    )
    .unwrap();
    let requires = manifest
        .lines()
        .find(|line| line.starts_with("host_interface"))
        .unwrap();
    fs::write(
        incompatible.join("extension.toml"),
        manifest.replace(requires, "host_interface = \"^9\""),
    )
    .unwrap();
    let passing = tests_project(&shop, "passing", &[("a.toml", PASSING)]);
    let report = test_report(
        &shop,
        &[&arg(&passing), "--package", &arg(&incompatible)],
        65,
    );
    assert_eq!(report["outcome"], "refused");
    // A missing package says to build it.
    let missing = arg(&shop.work().join("missing"));
    let report = test_report(&shop, &[&arg(&passing), "--package", &missing], 66);
    assert_eq!(report["reason"], "not-built");
    let message = report["message"].as_str().unwrap();
    assert!(
        message.ends_with("build it first: whisper extension build"),
        "{message}"
    );
    // A project folder that is not there.
    let report = test_report(&shop, &[&missing], 66);
    assert_eq!(report["reason"], "not-found");
    // A project without tests, and a test file that is not there.
    let empty = tests_project(&shop, "empty", &[]);
    let report = test_report(&shop, &[&arg(&empty), "--package", &package], 66);
    assert_eq!(report["reason"], "no-tests");
    let gone = arg(&empty.join("gone.toml"));
    let report = test_report(&shop, &[&arg(&empty), &gone, "--package", &package], 66);
    assert_eq!(report["reason"], "unreadable-test-file");
    let folder = arg(&empty.join("tests"));
    let report = test_report(&shop, &[&arg(&empty), &folder, "--package", &package], 65);
    assert_eq!(report["reason"], "unreadable-test-file");
    // A test file of the project, without `--package`: the project's own `package` folder.
    let own = tests_project(&shop, "own", &[("a.toml", PASSING)]);
    fs::rename(shop.work().join("hello"), own.join("package")).unwrap();
    test_run(&shop, &[&arg(&own)], 0);
}

#[test]
fn a_plugin_s_own_rust_tests_run_it_as_a_server_would() {
    let output = authors_cargo(&fixture("rust", ""))
        .args(["test", "--locked", "--package", "hello"])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(
        shown.contains("test logs_the_path_of_each_request ... ok"),
        "{shown}"
    );
    assert!(
        shown.contains("test is_left_out_without_the_log ... ok"),
        "{shown}"
    );
}
