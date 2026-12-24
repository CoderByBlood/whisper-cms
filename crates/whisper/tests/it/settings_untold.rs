//! Process tests that no command tells the value of a setting (specs/029-extension-configuration FR-021).

use std::fs;

use domain::extension::Need;

use crate::callers::SHOP;
use crate::extensions::Shop;
use crate::process::text;
use crate::serving::{Serving, whisper};
use crate::settings::{SHARED, file, plugin, site};

/// What must not be told.
const MARK: &str = "hunter2";

const TABLES: &str = "[settings.note]\ntype = \"text\"\nmax_length = 20\n\n[settings.color]\n\
    type = \"color\"\n\n[settings.days]\ntype = \"integer\"\n\n[settings.rates]\ntype = \"group\"\n\n\
    [settings.rates.fields.country]\ntype = \"text\"\nmax_length = 9\n";

/// Files with [`MARK`]: one that is right, and ones that are wrong in every way there is.
fn files() -> Vec<String> {
    let lines = [
        format!("note = \"{MARK}\"\n"),
        format!("note = \"{MARK} {MARK} {MARK}\"\n"),
        format!("color = \"{MARK}\"\n"),
        format!("days = \"{MARK}\"\n"),
        format!("note = [\"{MARK}\"]\n"),
        format!("[[settings.rates]]\ncountry = \"{MARK} {MARK}\"\n"),
        format!("rates = \"{MARK}\"\n"),
        // No TOML: the parser's own words have the line.
        format!("note = \"{MARK}\n"),
        format!("note = {MARK}\n"),
    ];
    let mut files: Vec<_> = lines.iter().map(|lines| file(lines)).collect();
    files.push(format!("schema = \"{MARK}\"\n"));
    files.push(format!("schema = 1\nsettings = \"{MARK}\"\n"));
    files
}

#[test]
fn no_command_that_checks_tells_a_value() {
    let shops = Shop::new();
    // The plugin does not read them, so only WhisperCMS could tell.
    let shop = plugin("acme/shop", TABLES, Need::Optional, &[]);
    let package = shops.offer("shop", &shop);
    let path = shops.site().join(SHARED);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let site = ["--site", "site/repository"];
    for text_of_file in files() {
        fs::write(&path, &text_of_file).unwrap();
        for format in ["human", "json"] {
            let commands = [
                [
                    &["extension", "validate", &package][..],
                    &site,
                    &["--format", format],
                ]
                .concat(),
                [
                    &["extension", "install", &package, "--replace"][..],
                    &site,
                    &["--format", format],
                ]
                .concat(),
                vec!["validate", "--site", "site/repository", "--format", format],
            ];
            for command in commands {
                let output = shops.whisper(&command, &[]);
                let told = text(&output.stdout) + &text(&output.stderr);
                assert_ne!(told, "");
                assert!(!told.contains(MARK), "{command:?} {text_of_file}\n{told}");
            }
        }
    }
}

#[test]
fn a_server_tells_no_value() {
    let shop = plugin("acme/shop", TABLES, Need::Optional, &[]);
    let files = files();
    let site = site(&[("acme/shop", &shop)], &[]);
    // One that cannot listen has told all there is to tell people of its extensions.
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    // The log is as talkative as it can be.
    let log = [("WHISPER_LOG", "trace")];
    for file in [&files[0], &files[1], &files[7]] {
        site.commit("main", &[(SHARED, file.as_bytes())]);
        let args = ["serve", "--listen", &address, "--format", "human"];
        let output = whisper(&site, &args, &log).output().unwrap();
        let human = text(&output.stdout) + &text(&output.stderr);
        let args = ["serve", "--listen", "127.0.0.1:0", "--format", "json"];
        let server = Serving::running(whisper(&site, &args, &log));
        let _ = server.get(&format!("{SHOP}look"));
        let told = format!("{human}{}{}", server.report, server.log());
        assert!(!told.contains(MARK), "{file}\n{told}");
    }
}
