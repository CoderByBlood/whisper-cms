//! Process tests of themes that are adapted to a site by their settings (specs/029-extension-configuration
//! US4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::extension::{Capability, Need};
use testkit::packages::{Package, modules};

use crate::extensions::acme;
use crate::process::text;
use crate::serving::Serving;
use crate::settings::write;
use crate::site::Sandbox;
use crate::site_repository::{Site, assert_status};
use crate::themes::{THEME, configuration, shown};

/// The shared file of the theme.
const FILE: &str = "settings/acme/plain/settings.toml";

/// What the theme declares.
const TABLES: &str = "
[settings.accent]
type = \"color\"
default = \"#0a84ff\"

[settings.columns]
type = \"integer\"
default = 3

[settings.logo]
type = \"media\"

[settings.more]
type = \"address\"

[settings.opens]
type = \"date\"

[settings.closes]
type = \"date\"
";

/// The template: every setting where a theme shows it. `read` is what the handler read.
const PAGE: &str = "<style>:root { --accent: {{ settings.accent|css }}; --columns: {{ settings.columns|css }} }</style>\n\
    <p style=\"color: {{ settings.accent|css }}\">{{ settings.columns }}</p>\n\
    <img src=\"{{ settings.logo }}\"><a href=\"{{ settings.more }}\">More</a>\n\
    <i>{{ settings.opens|date(\"%Y-%m-%d %H:%M %Z\") }}</i><b>{{ settings.closes|date(\"%Y-%m-%d %H:%M %Z\") }}</b>\n\
    <u>{{ read }}</u><s>{% if settings is defined %}given{% else %}missing{% endif %}</s>\n";

/// A module whose handler answers with `page`, and the setting `opens` as it read it, or its result, as `read`.
fn module() -> Vec<u8> {
    let head = r#"{"template":"page","context":{"read":"#;
    let escaped = head.replace('"', "\\22");
    let at = head.len();
    modules::text(&format!(
        r#"(module
            (import "whispercms:settings" "read"
                (func $read (param i32 i32 i32 i32) (result i32)))
            (import "whispercms:theme" "answer" (func $answer (param i32 i32) (result i32)))
            (memory (export "memory") 1)
            (data (i32.const 0) "{escaped}")
            (data (i32.const 5000) "opens")
            (func (export "whispercms_route") (param i32 i32) (local $length i32)
                (local.set $length (call $read
                    (i32.const 5000) (i32.const 5) (i32.const {at}) (i32.const 4000)))
                (if (i32.lt_s (local.get $length) (i32.const 0))
                    (then
                        (i32.store8 (i32.const {at})
                            (i32.sub (i32.const 48) (local.get $length)))
                        (local.set $length (i32.const 1))))
                (i32.store16 (i32.add (i32.const {at}) (local.get $length)) (i32.const 0x7d7d))
                (drop (call $answer
                    (i32.const 0) (i32.add (i32.const {end}) (local.get $length))))))"#,
        end = at + 2,
    ))
}

/// The theme with [`TABLES`] and [`PAGE`], signed.
pub fn theme() -> Package {
    let theme = Package::theme(THEME, "1.0.0")
        .routing(&["GET fallback"], &module())
        .with("templates/page.html", PAGE.as_bytes())
        .requesting(Capability::ReadSettings, Need::Optional)
        .stating(TABLES);
    theme.signed(&acme()).unwrap()
}

/// A site at `base` in `zone`, shown through the theme, whose settings are `lines`.
pub fn site(base: &str, zone: &str, lines: &str) -> Site {
    let site = shown(Some(THEME), &[(THEME, &theme())]);
    let toml = configuration(Some(THEME));
    let there = "base_address = \"http://localhost:8080/\"\n";
    assert!(toml.contains(there), "{toml}");
    let zoned = format!("base_address = \"{base}\"\ntime_zone = \"{zone}\"\n");
    let path = base.trim_start_matches("http://localhost:8080");
    // The redirect of these sites, below the base path.
    let toml = toml
        .replace(there, &zoned)
        .replace("\"/old/\"", &format!("\"{path}old/\""))
        .replace("\"/about/\"", &format!("\"{path}about/\""));
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    write(&site, &[(FILE, lines)]);
    site
}

/// The page at `address` of `site`.
fn page(site: &Site, address: &str) -> String {
    let server = Serving::start(site, &[]);
    let reply = server.get(address);
    assert_eq!(reply.status, 200, "{}", server.log());
    text(&reply.body)
}

/// Scenario 1: the templates have the values, and the defaults of those that the site does not set.
#[test]
fn a_page_shows_the_settings_of_the_site() {
    let plain = page(&site("http://localhost:8080/", "UTC", ""), "/");
    for wanted in [
        ":root { --accent: #0a84ff; --columns: 3 }",
        "<p style=\"color: #0a84ff\">3</p>",
        "<img src=\"\"><a href=\"\">",
        "<u>3</u><s>given</s>",
    ] {
        assert!(plain.contains(wanted), "{wanted}: {plain}");
    }
    let lines = "accent = \"#C00\"\ncolumns = 2\nlogo = \"2026/logo.png\"\nmore = \"/about/\"\n";
    let own = page(&site("http://localhost:8080/", "UTC", lines), "/");
    for wanted in [
        ":root { --accent: #cc0000; --columns: 2 }",
        "<p style=\"color: #cc0000\">2</p>",
        "<img src=\"/media/2026/logo.png\"><a href=\"/about/\">",
    ] {
        assert!(own.contains(wanted), "{wanted}: {own}");
    }
}

/// Scenario 2: an address is nothing else, whatever its text; and what is on the site is below its base path.
#[test]
fn an_address_stays_an_address_and_paths_are_below_the_base_path() {
    let lines =
        "logo = \"a b/\\\"x\\\".png\"\nmore = \"https://example.org/?a=\\\"><script>&b='\"\n";
    let shown = page(&site("http://localhost:8080/blog/", "UTC", lines), "/blog/");
    let lines = shown.lines().find(|line| line.starts_with("<img")).unwrap();
    assert!(lines.starts_with("<img src=\"/blog/media/"), "{lines}");
    assert!(
        lines.ends_with(
            "<a href=\"https://example.org/?a=&quot;&gt;&lt;script&gt;&amp;b=&#39;\">More</a>"
        ),
        "{lines}"
    );
    assert_eq!(lines.matches('<').count(), 3, "{lines}");
    let path = page(
        &site("http://localhost:8080/blog/", "UTC", "more = \"/about/\"\n"),
        "/blog/",
    );
    assert!(path.contains("<a href=\"/blog/about/\">"), "{path}");
}

/// Dates are kept in UTC, which handlers read, and shown in the site's time zone with its rules for each date.
#[test]
fn dates_are_shown_in_the_time_zone_of_the_site_and_read_in_utc() {
    // Vienna changes its clocks between the two.
    let lines = "opens = 2026-03-28T08:00:00Z\ncloses = 2026-03-30T08:00:00Z\n";
    for (zone, opens, closes) in [
        ("Europe/Vienna", "09:00 CET", "10:00 CEST"),
        ("UTC", "08:00 UTC", "08:00 UTC"),
    ] {
        let page = page(&site("http://localhost:8080/", zone, lines), "/");
        let wanted = format!("<i>2026-03-28 {opens}</i><b>2026-03-30 {closes}</b>");
        assert!(page.contains(&wanted), "{page}");
        assert!(page.contains("<u>2026-03-28T08:00:00Z</u>"), "{page}");
    }
}

/// Without the grant neither the handler nor the templates have the settings.
#[test]
fn without_the_grant_the_name_is_missing() {
    let site = site("http://localhost:8080/", "UTC", "columns = 2\n");
    let policy = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"{THEME}\"]\ncapabilities = [\"log\"]\n"
    );
    site.commit("main", &[("policy/grants.toml", policy.as_bytes())]);
    let page = page(&site, "/");
    assert!(page.contains("<u>2</u><s>missing</s>"), "{page}");
    assert!(page.contains("--accent: ; --columns:  }"), "{page}");
}

/// Scenario 3: a theme that does not show the site.
#[test]
fn mistakes_of_a_theme_that_is_not_active_do_not_affect_the_site() {
    let site = shown(None, &[(THEME, &theme())]);
    write(&site, &[(FILE, "columns = \"many\"\n")]);
    let server = Serving::start(&site, &[]);
    let report = server.report.to_string();
    assert!(report.contains("columns"), "{report}");
    assert!(!report.contains("many"), "{report}");
    assert_eq!(server.get("/").status, 200);
}

/// `whisper theme render` knows no site: its context file has the settings, too.
#[test]
fn a_template_is_rendered_with_the_settings_of_the_context_file() {
    let sandbox = Sandbox::new().unwrap();
    theme().write(&sandbox.work().join("theme")).unwrap();
    let context = "[settings]\naccent = \"#123456\"\ncolumns = 4\n";
    std::fs::write(sandbox.work().join("context.toml"), context).unwrap();
    let args = [
        "theme",
        "render",
        "theme",
        "page",
        "--context",
        "context.toml",
    ];
    let output = sandbox.run(&args, &[]).unwrap();
    assert_status(&output, 0);
    let page = text(&output.stdout);
    assert!(
        page.contains(":root { --accent: #123456; --columns: 4 }"),
        "{page}"
    );
}
