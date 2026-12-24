//! A plugin and a theme with a setting of every type, once in each language: both give the same manifest and
//! read the same values (specs/029-extension-configuration SC-009).

use std::path::Path;
use std::{fs, thread};

use serde_json::Value;

use crate::extensions::Shop;
use crate::sdk::{LANGUAGES, build, fixture, test_report, tests_project};
use crate::site::arg;

/// The manifest that the build writes of the plugin.
const PLUGIN: &str = r##"schema = 1
id = "fixtures/settings"
version = "0.1.0"
kind = "plugin"
host_interface = "^0.3.6"
name = "Settings"
description = "Has a setting of every type, and logs the value of each."
license = "Apache-2.0"
events = ["request.received"]

[capabilities.log]
need = "optional"

[capabilities.observe-requests]
need = "required"

[capabilities.read-settings]
need = "optional"

[settings.currency]
type = "choice"
description = "The currency of all prices."
required = true
values = ["EUR", "USD"]

[settings.days]
type = "integer"
label = "Days to pay"
description = "How many days a customer has to pay."
min = 1
max = 90
default = 14

[settings.share_of_all]
type = "decimal"
min = 0.0
max = 100.5

[settings.loud]
type = "boolean"

[settings.title]
type = "text"
min_length = 2
max_length = 40

[settings.footer]
type = "long_text"
default = "Bye\u000A\"you\" */"

[settings.tags]
type = "text"
list = true
min_count = 1
max_count = 3

[settings.sizes]
type = "integer"
list = true
default = [1, -2]

[settings.ratios]
type = "decimal"
list = true

[settings.answers]
type = "boolean"
list = true

[settings.since]
type = "date"
min = 2026-01-01T00:00:00Z
default = 2026-12-24T08:00:00Z

[settings.accent]
type = "color"
default = "#336699"

[settings.terms]
type = "address"

[settings.logo]
type = "media"

[settings.rates]
type = "group"
description = "What sending costs."
max_count = 5
default = [{ country = "AT", price = 4.5 }, { country = "DE", price = 6.25, express = true }]

[settings.rates.fields.country]
type = "text"
description = "Two letters, such as `AT`."
required = true
max_length = 2

[settings.rates.fields.price]
type = "decimal"
min = 0.0
default = 4.5

[settings.rates.fields.free_above]
type = "integer"

[settings.rates.fields.express]
type = "boolean"

[settings.rates.fields.zones]
type = "integer"
list = true

[settings.rates.fields.type]
type = "choice"
values = ["post", "van"]

[settings.shops]
type = "group"
min_count = 1

[settings.shops.fields.name]
type = "text"
"##;

/// That of the theme.
const THEME: &str = r##"schema = 1
id = "fixtures/theme-settings"
version = "0.1.0"
kind = "theme"
host_interface = "^0.3.6"
name = "Theme with settings"
description = "Shows its settings, which the handler and the template read."
license = "Apache-2.0"
routes = ["GET fallback"]
template_language = "jinja"

[capabilities.log]
need = "required"

[capabilities.read-settings]
need = "required"

[settings.accent]
type = "color"
description = "The colour of links."
default = "#336699"

[settings.columns]
type = "integer"
min = 1
max = 6
"##;

/// What the plugin logs, in the lines of a test file.
const TESTS: &str = r##"format = 1

[settings]
currency = "EUR"

[[test]]
name = "defaults"
[[test.step]]
send = "request.received"
[test.step.expect]
lines = [
  { level = "info", text = "currency=EUR" },
  { level = "info", text = "days=14" },
  { level = "info", text = "share=none" },
  { level = "info", text = "loud=none" },
  { level = "info", text = "title=none" },
  { level = "info", text = "footer=Bye\n\"you\" */" },
  { level = "info", text = "tags=none" },
  { level = "info", text = "sizes=1,-2" },
  { level = "info", text = "ratios=none" },
  { level = "info", text = "answers=none" },
  { level = "info", text = "since=2026-12-24T08:00:00Z" },
  { level = "info", text = "accent=#336699" },
  { level = "info", text = "terms=none" },
  { level = "info", text = "logo=none" },
  { level = "info", text = "rates=AT/4.5/none/none/none/none;DE/6.25/none/true/none/none" },
  { level = "info", text = "shops=none" },
]

[[test]]
name = "all"
[test.settings]
currency = "USD"
days = 90
share_of_all = 12.5
loud = false
title = "Größe \"L\" 😀"
footer = "a\nb"
tags = ["a,b", "c"]
sizes = [9223372036854775807, -9223372036854775808]
ratios = [0.1, -3.5]
answers = [true, false]
since = 2027-01-01T00:00:00.5Z
accent = "#ABCDEF"
terms = "/terms/"
logo = "logo.png"
rates = [
  { country = "NL", price = 0.5, free_above = 0, express = false, zones = [3], type = "van" },
  { country = "BE" },
]
shops = [{}, { name = "Main" }]
[[test.step]]
send = "request.received"
[test.step.expect]
lines = [
  { level = "info", text = "currency=USD" },
  { level = "info", text = "days=90" },
  { level = "info", text = "share=12.5" },
  { level = "info", text = "loud=false" },
  { level = "info", text = "title=Größe \"L\" 😀" },
  { level = "info", text = "footer=a\nb" },
  { level = "info", text = "tags=a,b,c" },
  { level = "info", text = "sizes=9223372036854775807,-9223372036854775808" },
  { level = "info", text = "ratios=0.1,-3.5" },
  { level = "info", text = "answers=true,false" },
  { level = "info", text = "since=2027-01-01T00:00:00.5Z" },
  { level = "info", text = "accent=#abcdef" },
  { level = "info", text = "terms=/terms/" },
  { level = "info", text = "logo=/media/logo.png" },
  { level = "info", text = "rates=NL/0.5/0/false/3/van;BE/4.5/none/none/none/none" },
  { level = "info", text = "shops=none;Main" },
]

[[test]]
name = "denied"
grants = ["log", "observe-requests"]
[[test.step]]
send = "request.received"
expect = { denied = { read-settings = 1 }, lines = [{ level = "warning", text = "denied" }] }

[[test]]
name = "refused"
settings = { days = 365, rates = [{ price = 1 }, { country = "AUT" }], dayz = 1 }
refused_settings = ["days", "rates[1].country", "rates[2].country", "dayz"]
"##;

/// The report without the work that each step did.
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]
fn same(mut report: Value) -> Value {
    let tests = report["files"][0]["tests"].as_array_mut().unwrap();
    for test in tests {
        for step in test["steps"].as_array_mut().unwrap() {
            step["work"] = Value::Null;
        }
    }
    report
}

/// The report of the test file `text` on the fixture `name` of each language, whose manifest must be
/// `manifest`.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
fn both(name: &str, manifest: &str, text: &str) -> [Value; 2] {
    // Each build takes a while, and none needs the other.
    thread::scope(|scope| {
        let ran = LANGUAGES.map(|language| {
            scope.spawn(move || {
                let shop = Shop::new();
                build(&shop, &fixture(language, name), "package", 0);
                let package = shop.work().join("package");
                let written = fs::read_to_string(package.join("extension.toml")).unwrap();
                assert_eq!(written, manifest, "{language}");
                let project = tests_project(&shop, "settings", &[("settings.toml", text)]);
                same(test_report(
                    &shop,
                    &[&arg(&project), "--package", &arg(&package)],
                    0,
                ))
            })
        });
        ran.map(|ran| ran.join().unwrap())
    })
}

#[test]
fn both_languages_declare_and_read_the_same_settings() {
    let [one, other] = both("settings", PLUGIN, TESTS);
    assert_eq!(one, other);
}

#[test]
fn a_theme_reads_its_settings_in_its_handler_and_its_templates() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk/site");
    let site = arg(&site).replace('\\', "/");
    let text = format!(
        r##"format = 1
site = "{site}"
[[test]]
name = "given"
moment = 2026-12-21T09:00:00Z
settings = {{ accent = "#123456", columns = 4 }}
[[test.step]]
get = "/none/"
expect = {{ status = 404, page = ["a {{ color: #123456 }}", "<p>4 8</p>"], context = {{ doubled = 8 }} }}

[[test]]
name = "defaults"
moment = 2026-12-21T09:00:00Z
[[test.step]]
get = "/none/"
expect = {{ page = ["a {{ color: #336699 }}", "<p>none 2</p>"] }}

[[test]]
name = "not granted"
moment = 2026-12-21T09:00:00Z
grants = ["log"]
[[test.step]]
get = "/none/"
expect = {{ outcome = "not-loaded" }}
"##
    );
    let [one, other] = both("theme-settings", THEME, &text);
    assert_eq!(one, other);
}
