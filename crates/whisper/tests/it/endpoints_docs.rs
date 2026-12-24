//! What docs/guide/extensions.md says of endpoints is true: its plugin builds and passes its tests in
//! both languages, and its lists and limits are those of the code (specs/027-plugin-endpoints FR-027).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use adapter_config::TomlFiles;
use adapter_http::Limits;
use application::extensions::parse_manifest;
use domain::configuration::BaseAddress;
use domain::endpoint::{
    ContentType, Endpoint, EndpointAnswer, EndpointAnswerLimits, EndpointField, EndpointHeader,
    Endpoints, MessageLimit, SeenHeader,
};
use domain::extension::Capability;
use domain::proof::Form;

use crate::extensions::Shop;
use crate::site::arg;
use crate::starter::{build, project};
use crate::theme_docs::{codes, column_of, write};

const DOCS: &str = include_str!("../../../../docs/guide/extensions.md");
const POLICY: &str = include_str!("../../../../docs/guide/policy.md");
const SECRETS: &str = include_str!("../../../../docs/guide/secrets.md");

/// Builds the documentation's plugin in `language`, whose tests must pass, and gives what its manifest
/// says of its endpoints.
fn built(language: &str) -> String {
    let shop = Shop::new();
    let folder = project(&shop, "plugin", language);
    // What the documentation says to replace.
    for name in ["hello.toml", "hello.rs"] {
        let _ = fs::remove_file(folder.join("tests").join(name));
    }
    write(DOCS, "endpoints", language, &folder);
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("2 tests, 0 failed\n"), "{tested}");
    let text = fs::read(folder.join("package/extension.toml")).unwrap();
    let manifest = parse_manifest(&TomlFiles, Path::new("extension.toml"), &text).unwrap();
    format!("{:?}", manifest.endpoints)
}

#[test]
fn the_plugin_is_built_and_tested_in_both_languages() {
    let [rust, assemblyscript] = std::thread::scope(|scope| {
        let rust = scope.spawn(|| built("rust"));
        let assemblyscript = built("assemblyscript");
        [rust.join().unwrap(), assemblyscript]
    });
    assert!(rust.contains("events.ics"), "{rust}");
    assert_eq!(rust, assemblyscript);
}

/// The code in the second column of the table of what is permitted, in the row that begins with `what`.
fn permitted(what: &str) -> Vec<&'static str> {
    let heading = "\n### What it can answer\n";
    let names = column_of(DOCS, heading, 0);
    let place = names
        .iter()
        .position(|name| name.starts_with(what))
        .unwrap();
    let cells = column_of(DOCS, heading, 1);
    codes(cells.get(place).unwrap()).collect()
}

/// Whether an endpoint may answer with this head and content.
fn answers(head: &str, content: &[u8]) -> bool {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    EndpointAnswer::parse(head.as_bytes(), content.to_vec(), &base).is_ok()
}

/// The statuses that are `right`.
fn statuses(right: impl Fn(u16) -> bool) -> Vec<String> {
    let all = (0..1_000).filter(|status| right(*status));
    all.map(|status| status.to_string()).collect()
}

#[test]
fn what_can_be_answered_is_what_the_code_permits() {
    let with_content = |status: u16| {
        let head = format!(r#"{{"status":{status},"type":"text/plain"}}"#);
        answers(&head, b"x")
    };
    let empty = |status: u16| answers(&format!(r#"{{"status":{status}}}"#), b"");
    let redirect = |status: u16| {
        let head = format!(r#"{{"status":{status},"redirect":"/a/"}}"#);
        answers(&head, b"")
    };
    assert_eq!(permitted("Statuses"), statuses(with_content));
    let only_empty = |status| empty(status) && !with_content(status);
    assert_eq!(permitted("Status without"), statuses(only_empty));
    assert_eq!(permitted("Redirects"), statuses(redirect));
    let types = |text: bool| -> Vec<_> {
        let all = ContentType::ALL.into_iter();
        let all = all.filter(|kind| kind.is_text() == text);
        all.map(ContentType::as_str).collect()
    };
    assert_eq!(permitted("Types of text"), types(true));
    assert_eq!(permitted("Types of bytes"), types(false));
    assert_eq!(permitted("Headers"), EndpointHeader::NAMES);
}

#[test]
fn the_settings_proofs_and_limits_are_those_of_the_code() {
    let heading = "\n### Declare an endpoint\n";
    let settings = column_of(DOCS, heading, 0).into_iter().flat_map(codes);
    let fields = EndpointField::ALL.map(EndpointField::as_str);
    assert_eq!(settings.collect::<Vec<_>>(), fields);

    let proofs = column_of(DOCS, "\n### Prove who sent a message\n", 0);
    let proofs: Vec<_> = proofs.into_iter().flat_map(codes).collect();
    let forms = Form::ALL.map(|form| format!("signature = \"{}\"", form.as_str()));
    assert_eq!(proofs.split_last().unwrap().1, forms);

    let mib = |bytes: usize| format!("{} MiB", bytes >> 20);
    let limits = Limits::default();
    let expected = [
        Endpoints::MAX.to_string(),
        Endpoint::HEADERS.to_string(),
        format!("{} KiB", MessageLimit::STANDARD.bytes() >> 10),
        mib(MessageLimit::MAX),
        mib(EndpointAnswerLimits::CONTENT),
        format!("{} KiB", EndpointAnswerLimits::HEAD >> 10),
        format!("{} seconds", limits.message_time.as_secs()),
        mib(limits.visitor_messages),
        mib(limits.messages),
        format!("{} second", limits.endpoint_wait.as_secs()),
    ];
    assert_eq!(column_of(DOCS, "\n### Limits of endpoints\n", 1), expected);
}

#[test]
fn no_endpoint_can_ask_for_the_headers_that_are_listed() {
    let (_, after) = DOCS
        .split_once("\nThese headers can never be asked for")
        .unwrap();
    let (list, _) = after.split_once("\n\n").unwrap();
    let names: Vec<_> = codes(list).collect();
    assert_eq!(names.len(), 23);
    for name in names {
        let name = format!("{name}{}", if name.ends_with('-') { "for" } else { "" });
        assert!(SeenHeader::new(&name).is_err(), "{name}");
    }
    assert!(SeenHeader::new("webhook-id").is_ok());
}

/// FR-006 and FR-027: what everybody should know who writes an endpoint, or permits one.
#[test]
fn what_anybody_can_do_is_said_where_endpoints_are_explained() {
    let anybody = "to which anybody on the internet can send messages";
    assert!(Capability::ServeEndpoints.allows().contains(anybody));
    assert!(POLICY.contains(anybody));
    let row = DOCS
        .lines()
        .find(|line| line.starts_with("| `serve-endpoints` |"));
    assert!(row.unwrap().contains(anybody));
    for said in [
        "**Anybody on the internet can call an endpoint.**",
        "**A message can come twice.**",
        "**Nothing can be stored yet.**",
        "must pass on `/_whisper/plugins/`",
    ] {
        assert!(DOCS.contains(said), "{said}");
    }
    let command = "whisper secret set plugin.acme.shop.signing --environment production";
    assert!(DOCS.contains(command) && SECRETS.contains(command));
}
