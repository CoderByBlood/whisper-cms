//! Process tests of what administrators are told of settings (specs/029-extension-configuration
//! contracts/configuration.md, *Reports*).

use std::fs;

use domain::extension::Need;
use serde_json::{Value, json};

use crate::extensions::Shop;
use crate::process::text;
use crate::serving::whisper;
use crate::settings::{SHARED, TABLES, file, plugin, shop, site};

const SITE: [&str; 2] = ["--site", "site/repository"];

const OPEN: &str = "  Everybody who can read the site's repository can read settings. Keep \
                    passwords and keys in the secrets store.\n";

/// The settings of [`shop`] as lines, each followed by one of `sources`.
fn listed(sources: [&str; 4]) -> String {
    let [currency, days, note, rates] = sources;
    format!(
        "  currency (Currency): choice, one of `EUR`, `USD`; needed\n    The currency of all \
         prices.\n{currency}  days: integer, at least 1, at most 90; default 14\n{days}  \
         note: text\n{note}  rates: group of at most 3 entries\n    country: text, at most 2 \
         characters; needed\n    price: decimal, at least 0; default 4.5\n{rates}"
    )
}

/// The lines that give the shop what it needs.
const TO_SET: &str = "  A site must give a value in settings/acme/shop/settings.toml, such as:\n    \
     schema = 1\n\n    [settings]\n    currency = \"EUR\"\n";

#[test]
fn a_report_lists_every_setting_with_the_lines_for_what_is_missing() {
    let shops = Shop::new();
    let folder = shops.offer("shop", &shop());
    let (report, _) = shops.run(&["validate", &folder], 0);
    let expected = format!("settings\n{}{TO_SET}{OPEN}", listed([""; 4]));
    assert!(report.contains(&expected), "{report}");
    let default = "    production: default\n";
    let none = "    production: none\n";
    let of_site = listed([none, default, none, none]);
    for command in ["validate", "install"] {
        let args = [&[command, &folder][..], &SITE].concat();
        let (report, _) = shops.run(&args, 0);
        let expected = format!("settings\n{of_site}{TO_SET}{OPEN}");
        assert!(report.contains(&expected), "{report}");
        let missing = "error[missing-setting]: `currency` needs a value, and has none\n";
        assert!(report.contains(missing), "{report}");
    }
    let path = shops.site().join(SHARED);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, file("currency = \"USD\"\n")).unwrap();
    let args = [&["validate", &folder][..], &SITE].concat();
    let (report, _) = shops.run(&args, 0);
    let shared = "    production: shared\n";
    let expected = format!("settings\n{}{OPEN}", listed([shared, default, none, none]));
    assert!(report.contains(&expected), "{report}");
    assert!(
        !report.contains("USD\n") && !report.contains("error["),
        "{report}"
    );
    // A site whose configuration is not valid has no environments to tell of.
    fs::write(shops.site().join("site.toml"), "schema = 1\n").unwrap();
    let report = shops.report(&args, 0);
    assert_eq!(report["extension"]["settings"][0]["sources"], Value::Null);
}

#[test]
fn the_json_report_has_every_rule() {
    let shops = Shop::new();
    let tables = format!(
        "{TABLES}\n[settings.day]\ntype = \"date\"\nmin = 2026-01-01T00:00:00Z\n\
         default = 2026-06-01T00:00:00Z\n\n[settings.names]\ntype = \"text\"\nlist = true\n\
         min_length = 2\nmin_count = 1\nmax_count = 4\ndefault = [\"ab\"]\n\n[settings.few]\n\
         type = \"group\"\nmin_count = 1\ndefault = [{{ a = true }}]\n\n\
         [settings.few.fields.a]\ntype = \"boolean\"\n"
    );
    let package = plugin("acme/shop", &tables, Need::Optional, &[]);
    let folder = shops.offer("shop", &package);
    let report = shops.report(&["validate", &folder], 0);
    let settings = report["extension"]["settings"].as_array().unwrap();
    let named = |name: &str| {
        let mut all = settings.iter();
        all.find(|one| one["name"] == name).unwrap()
    };
    let plain = |name: &str, of: &str, more: Value| {
        let mut all = json!({
            "name": name, "type": of, "list": false, "label": null, "description": null,
            "required": false, "default": null, "min": null, "max": null, "min_length": null,
            "max_length": null, "min_count": null, "max_count": null, "values": [], "fields": [],
        });
        for (name, value) in more.as_object().unwrap() {
            all[name] = value.clone();
        }
        all
    };
    let unknown = json!(null);
    assert_eq!(
        *named("currency"),
        plain(
            "currency",
            "choice",
            json!({
                "label": "Currency", "description": "The currency of all prices.",
                "required": true, "values": ["EUR", "USD"], "sources": unknown,
            })
        )
    );
    let days = json!({ "min": 1, "max": 90, "default": 14, "sources": unknown });
    assert_eq!(*named("days"), plain("days", "integer", days));
    let fields = [
        plain(
            "country",
            "text",
            json!({ "required": true, "max_length": 2 }),
        ),
        plain("price", "decimal", json!({ "min": 0.0, "default": 4.5 })),
    ];
    let rates = json!({ "max_count": 3, "fields": fields, "sources": unknown });
    assert_eq!(*named("rates"), plain("rates", "group", rates));
    let day = json!({
        "min": "2026-01-01T00:00:00Z", "default": "2026-06-01T00:00:00Z", "sources": unknown,
    });
    assert_eq!(*named("day"), plain("day", "date", day));
    let list = json!({
        "list": true, "min_length": 2, "min_count": 1, "max_count": 4, "default": ["ab"],
        "sources": unknown,
    });
    assert_eq!(*named("names"), plain("names", "text", list));
    let few = &named("few")["default"];
    assert_eq!(*few, json!([{ "a": true }]));
    let (text, _) = shops.run(&["validate", &folder], 0);
    for line in [
        "  day: date, at least 2026-01-01T00:00:00Z; default \"2026-06-01T00:00:00Z\"\n",
        "  names: list of text, at least 2 characters, at least 1 values, at most 4 values; \
         default [\"ab\"]\n",
        "  few: group of at least 1 entries; default [{\"a\":true}]\n    a: boolean\n",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
}

/// The server's lines, which one that cannot listen has told already.
#[test]
fn a_server_lists_the_settings_and_warns_of_files_for_nothing() {
    let files = [
        (SHARED, "currency = \"EUR\"\n"),
        ("settings/acme/gone/settings.toml", "a = 1\n"),
        ("settings/acme/shop/settings.nowhere.toml", "days = 1\n"),
    ];
    let site = site(&[("acme/shop", &shop())], &files);
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = taken.local_addr().unwrap().to_string();
    let args = ["serve", "--listen", &listen, "--format", "human"];
    let output = whisper(&site, &args, &[]).output().unwrap();
    let (said, warned) = (text(&output.stdout), text(&output.stderr));
    let of = |source: &str| format!("    production: {source}\n");
    let sources = ["shared", "default", "none", "none"].map(of);
    let sources = sources.each_ref().map(String::as_str);
    let expected = format!("settings    acme/shop\n{}{OPEN}", listed(sources));
    assert!(said.contains(&expected), "{said}");
    let warned = warned.replace('\\', "/");
    for warning in [
        "warning: settings/acme/shop/settings.nowhere.toml: the site has no environment `nowhere`, \
         so nothing reads this file (unknown-environment); `whisper validate` tells more\n",
        "warning: settings/acme/gone/settings.toml: there are settings for `acme/gone`, which is \
         not installed; `whisper validate` tells more\n",
    ] {
        assert!(warned.contains(warning), "{warned}");
    }
}
