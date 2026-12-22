//! Process tests of extensions that run in `whisper serve`
//! (specs/021-extension-sandbox-host/contracts/whisper-cli.md, US1, US2).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use domain::extension::{Capability, Need};
use serde_json::{Value, json};
use testkit::packages::{Package, modules};

use crate::extension_load::{commit, served, site, told, told_with};
use crate::extensions::acme;
use crate::site_repository::Site;

/// The plugin `id` with `module`, which requests to write to the log as `need` says, signed.
fn plugin(id: &str, module: &[u8], need: Need) -> Package {
    Package::plugin(id, "1.0.0")
        .with("module.wasm", module)
        .requesting(Capability::Log, need)
        .signed(&acme())
        .unwrap()
}

/// Commits a policy that grants each of `ids` to write to the log.
fn grant(site: &Site, ids: &[&str]) {
    let grants: Vec<_> = ids
        .iter()
        .map(|id| format!("\n[grants.\"{id}\"]\ncapabilities = [\"log\"]\n"))
        .collect();
    let text = format!("schema = 1\nkind = \"grants\"\n{}", grants.concat());
    site.commit("main", &[("policy/grants.toml", text.as_bytes())]);
}

/// A site with an extension that writes and may, one that may not, one that requires to, one that
/// never ends, and one that faults.
fn mixed() -> Site {
    let hello = modules::writing(1, "hello from the extension");
    let start = |body: &str| {
        modules::text(&format!(
            "(module (func (export \"whispercms_start\") {body}))"
        ))
    };
    let site = site(&[
        (
            "acme/allowed",
            &plugin("acme/allowed", &hello, Need::Required),
        ),
        (
            "acme/denied",
            &plugin("acme/denied", &hello, Need::Optional),
        ),
        (
            "acme/lacking",
            &plugin("acme/lacking", &hello, Need::Required),
        ),
        (
            "acme/endless",
            &plugin("acme/endless", &start("(loop br 0)"), Need::Optional),
        ),
        (
            "acme/faulty",
            &plugin("acme/faulty", &start("unreachable"), Need::Optional),
        ),
    ]);
    grant(&site, &["acme/allowed"]);
    site
}

#[test]
fn extensions_run_with_what_they_are_granted_and_those_that_fail_are_left_out() {
    let site = mixed();
    let (output, errors) = told(&site);
    let line = "\nextensions  acme/allowed 1.0.0 (plugin) log, acme/denied 1.0.0 (plugin)\n";
    assert!(output.contains(line), "{output}");
    let about = |id: &str| {
        let start = format!("warning: the extension extensions/acme/{id} is not loaded: ");
        errors
            .lines()
            .find(|line| line.starts_with(&start))
            .unwrap()
            .to_owned()
    };
    let lacking = about("lacking");
    assert!(lacking.ends_with("(capability-not-granted)"), "{lacking}");
    let lines = "\n  = help: if you want to allow this, add this to policy/grants.toml and commit it:\n\n    \
                 [grants.\"acme/lacking\"]\n    capabilities = [\"log\"]\n";
    assert!(errors.contains(lines), "{errors}");
    let endless = about("endless");
    // Which limit comes first depends on the machine.
    assert!(
        endless.contains("more work") || endless.contains("took longer"),
        "{endless}"
    );
    for line in [endless, about("faulty")] {
        assert!(line.ends_with("(failed-start); the site is served without it"));
    }

    let (extensions, _) = served(&site);
    let shown: Vec<_> = extensions["loaded"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| (&one["id"], &one["capabilities"], &one["denied"]))
        .collect();
    let (log, none) = (json!(["log"]), json!([]));
    assert_eq!(
        shown,
        [
            (&json!("acme/allowed"), &log, &none),
            (&json!("acme/denied"), &none, &log),
        ]
    );
    let reasons: Vec<&Value> = extensions["refused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["reason"])
        .collect();
    assert_eq!(
        reasons,
        ["failed-start", "failed-start", "capability-not-granted"]
    );
}

#[test]
fn what_extensions_write_and_are_denied_is_in_the_log_with_their_names() {
    let site = mixed();
    let (_, log) = told_with(&site, &[("WHISPER_LOG", "info")]);
    let with =
        |text: &str| -> Vec<&str> { log.lines().filter(|line| line.contains(text)).collect() };
    let says = with("an extension says");
    assert_eq!(says.len(), 1, "{log}");
    assert!(says[0].contains("acme/allowed") && says[0].contains("hello from the extension"));
    let denied = with("was denied a capability");
    assert_eq!(denied.len(), 1, "{log}");
    assert!(denied[0].contains("acme/denied") && denied[0].contains("log"));
    assert_eq!(with("an extension is loaded").len(), 2);
    assert_eq!(with("an invocation of an extension failed").len(), 2);
}

#[test]
fn a_grant_is_part_of_what_is_served_and_counts_from_the_next_start() {
    let hello = modules::writing(1, "hello");
    let site = site(&[("acme/a", &plugin("acme/a", &hello, Need::Optional))]);
    let before = served(&site);
    assert_eq!(before.0["loaded"][0]["denied"], json!(["log"]));
    grant(&site, &["acme/a"]);
    let after = served(&site);
    assert_eq!(after.0["loaded"][0]["capabilities"], json!(["log"]));
    assert_ne!(after.1, before.1);
    commit(&site, "acme/a", &plugin("acme/a", &hello, Need::Required));
    assert_eq!(served(&site).0["loaded"][0]["capabilities"], json!(["log"]));
}

/// The text of the code block of `kind` that has `text`, in docs/guide/extensions.md.
fn example(kind: &str, text: &str) -> String {
    let docs = include_str!("../../../../docs/guide/extensions.md").replace("\r\n", "\n");
    let fence = format!("\n```{kind}\n");
    docs.split(&fence)
        .skip(1)
        .filter_map(|rest| rest.split_once("\n```").map(|(block, _)| block))
        .find(|block| block.contains(text))
        .unwrap()
        .to_owned()
}

/// specs/021-extension-sandbox-host FR-028: the example is complete, and does what it says.
#[test]
fn the_documented_example_says_hello() {
    let module = modules::text(&example("wat", "whispercms_start"));
    let package = Package::plugin("acme/hello", "1.0.0")
        .with("extension.toml", example("toml", "acme/hello").as_bytes())
        .with("module.wasm", &module)
        .signed(&acme())
        .unwrap();
    let site = site(&[("acme/hello", &package)]);
    grant(&site, &["acme/hello"]);
    let (_, log) = told_with(&site, &[("WHISPER_LOG", "info")]);
    let said = log.lines().find(|line| line.contains("an extension says"));
    assert!(said.unwrap().contains("Hello from an extension"), "{log}");
}
