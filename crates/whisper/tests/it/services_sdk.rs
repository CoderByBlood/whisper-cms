//! A plugin with every method, form of message, key, and kind of failure, once in each language: both give
//! the same manifest and make the same calls (specs/028-outbound-network SC-009).

use std::fmt::Write as _;
use std::{fs, thread};

use serde_json::Value;

use crate::extensions::Shop;
use crate::sdk::{build, fixture, test_report, tests_project};
use crate::site::arg;

/// The manifest that the build writes.
const MANIFEST: &str = r#"schema = 1
id = "fixtures/services"
version = "0.1.0"
kind = "plugin"
host_interface = "^0.3.5"
name = "Services"
description = "Calls services in every way, and says what comes of it."
license = "Apache-2.0"

[capabilities.call-services]
need = "required"

[capabilities.log]
need = "optional"

[capabilities.serve-endpoints]
need = "required"

[capabilities.wait-for-services]
need = "required"

[endpoints.ask]
method = "GET"
path = "ask/{path}"

[endpoints.every]
method = "GET"
path = "every"

[endpoints.refused]
method = "GET"
path = "refused/{which}"

[services."api.mail.example"]
description = "Sends mail."
key = { bearer = "mail" }

[services."pay.example:8443"]
description = "Takes payments."
key = { header = "x-api-key", secret = "pay" }
wait = true

[services."printer.example"]
key = { user = "shop", secret = "printer" }
"#;

/// Every call that `every` makes, one of each method and form of message, and what a call leads to.
const CALLS: &str = r#"
[[test]]
name = "every"
moment = 2026-12-24T10:00:00Z
secrets = { mail = "made-up-1", pay = "made-up-2", printer = "made-up-3" }
start = { out-of-phase = { "services.call" = 1 }, lines = [{ level = "warning", text = "phase" }] }

[[test.step]]
call = "/every"
services = [
  { host = "api.mail.example", method = "GET", path = "/get?a=%20&b=\"", headers = { x-kind = "a \"b\"" }, message = "", note = "", status = 200, answer_headers = { X-Kind = "ü" }, content = "ü 😀" },
  { host = "api.mail.example", method = "HEAD", path = "/head", message = "", note = "a \"note\", ü 😀", status = 599 },
  { host = "api.mail.example", method = "POST", path = "/post", headers = { content-type = "application/json" }, message = '{"ü":1}', status = 302, content_file = "bytes.bin" },
  { host = "api.mail.example", method = "PUT", path = "/put", headers = { content-type = "text/plain; charset=utf-8" }, message = "ü 😀", status = 404 },
  { host = "api.mail.example", method = "PATCH", path = "/patch", headers = { content-type = "application/x-www-form-urlencoded" }, message = "a+b=%C3%BC%26%3D%2F%7E&c=aZ09*-._", status = 200, content = "it is made-up-1" },
  { host = "printer.example", method = "DELETE", path = "/delete", headers = { x-a = "1" }, message = "", status = 200 },
  { host = "printer.example", method = "POST", path = "/bytes", headers = { content-type = "image/png" }, status = 200 },
  { host = "pay.example:8443", method = "GET", path = "/", status = 200, type = "text/plain" },
]
[test.step.expect]
status = 200
content = "malformed,none,none,none,none,none,none,none,none"
refused_calls = { malformed = 1 }
lines = [
  { level = "warning", text = "1000||200|ü|-|1094|ü 😀" },
  { level = "warning", text = "1000|a \"note\", ü 😀|599|-|-|0|" },
  { level = "warning", text = "1000||302|-|-|510|-" },
  { level = "warning", text = "1000||404|-|-|0|" },
  { level = "warning", text = "1000||gave-key" },
  { level = "warning", text = "0010||200|-|-|0|" },
  { level = "warning", text = "0010||200|-|-|0|" },
  { level = "warning", text = "0100||200|-|-|0|" },
]

[[test]]
name = "refused"
moment = 2026-12-24T10:00:00Z
secrets = { mail = "made-up-1", pay = "made-up-2", printer = "made-up-3" }
"#;

/// What each step that wants something wrong is told.
const REFUSED: [(&str, &str); 7] = [
    ("path", "malformed"),
    ("header", "malformed"),
    ("key", "malformed"),
    ("message", "malformed"),
    ("large", "malformed,malformed,malformed"),
    ("seconds", "malformed"),
    ("service", "service"),
];

/// Every failure there is.
const FAILURES: [&str; 12] = [
    "not-permitted",
    "not-found",
    "no-proxy",
    "no-connection",
    "bad-certificate",
    "timed-out",
    "broken-off",
    "too-large",
    "bad-answer",
    "gave-key",
    "no-key",
    "paused",
];

/// The tests as a file.
fn file() -> String {
    let mut text = format!("format = 1\n{CALLS}");
    for (which, said) in REFUSED {
        let _ = write!(
            text,
            "[[test.step]]\ncall = \"/refused/{which}\"\n\
             expect = {{ content = \"{said}\", lines = [] }}\n"
        );
    }
    let secrets =
        "moment = 2026-12-24T10:00:00Z\nsecrets = { mail = \"made-up-1\", pay = \"made-up-2\" }\n";
    // Of 17, one is too many.
    let answers = "{ host = \"api.mail.example\", status = 200 },".repeat(16);
    let taken = "none,".repeat(16);
    let _ = write!(
        text,
        "[[test.step]]\ncall = \"/refused/room\"\nservices = [{answers}]\n\
         expect = {{ content = \"{taken}room\", refused_calls = {{ room = 1 }} }}\n\
         [[test]]\nname = \"waits\"\n{secrets}"
    );
    for failure in FAILURES {
        let _ = write!(
            text,
            "[[test.step]]\ncall = \"/ask/a\"\nservices = [\n\
             {{ host = \"pay.example:8443\", method = \"GET\", path = \"/a\", status = 201, content = \"ok\", \
             answer_headers = {{ X-Kind = \"b\" }} }},\n\
             {{ host = \"pay.example:8443\", fails = \"{failure}\" }},\n]\n\
             expect = {{ content = \"201|b|-|218|ok\\nfailed: {failure}\" }}\n"
        );
    }
    let grants = "[\"log\", \"serve-endpoints\", \"call-services\", \"wait-for-services\"]";
    let _ = write!(
        text,
        "[[test]]\nname = \"no secrets\"\nmoment = 2026-12-24T10:00:00Z\ngrants = {grants}\n\
         [[test.step]]\ncall = \"/ask/a\"\nservices = [{answer}, {answer}]\n\
         expect = {{ content = \"failed: no-key\\nfailed: no-key\" }}\n",
        answer = "{ host = \"pay.example:8443\", status = 200 }"
    );
    text
}

#[test]
fn both_languages_declare_and_call_the_same() {
    // Each build takes a while, and none needs the other.
    let [one, other] = thread::scope(|scope| {
        let ran = ["rust", "assemblyscript"].map(|language| {
            scope.spawn(move || {
                let shop = Shop::new();
                build(&shop, &fixture(language, "services"), "package", 0);
                let package = shop.work().join("package");
                let manifest = fs::read_to_string(package.join("extension.toml")).unwrap();
                assert_eq!(manifest, MANIFEST, "{language}");
                let project = tests_project(&shop, "calls", &[("calls.toml", &file())]);
                fs::write(project.join("tests/bytes.bin"), [0xff, 0xff]).unwrap();
                test_report(&shop, &[&arg(&project), "--package", &arg(&package)], 0)
            })
        });
        ran.map(|ran| ran.join().unwrap())
    });
    // The same, but for the work that each did.
    let [one, other] = [one, other].map(|mut report| {
        let tests = report["files"][0]["tests"].as_array_mut().unwrap();
        for step in tests
            .iter_mut()
            .flat_map(|test| test["steps"].as_array_mut().unwrap())
        {
            step["work"] = Value::Null;
        }
        report
    });
    assert_eq!(one, other);
}
