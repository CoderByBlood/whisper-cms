//! What memory checking extensions takes: specs/020-extension-packages SC-005, SC-006, and SC-008, whose bound for
//! idle memory is in `sandbox_performance` since they stay loaded. Unix only, for `ps`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::process::{Child, Command, Stdio};
use std::thread;

use testkit::packages::modules;

use crate::extensions::Shop;
use crate::many_extensions::{MANY, damaged, install, kept_by, largest, loaded, start};
use crate::measuring::{site_with, usage};
use crate::process::command;
use crate::serving::{Serving, whisper};
use crate::site_repository::{ONE, Site, site_toml};

const MB: u64 = 1024;

/// The most memory in kilobytes that `child` is seen to take until `ended` says so.
fn peak(child: &mut Child, mut ended: impl FnMut(&mut Child) -> bool) -> u64 {
    let id = child.id().to_string();
    let mut most = 0;
    while !ended(child) {
        let shown = Command::new("ps")
            .args(["-o", "rss=", "-p", &id])
            .output()
            .unwrap();
        let now = crate::process::text(&shown.stdout).trim().parse();
        most = most.max(now.unwrap_or(0));
    }
    most
}

/// The most memory that `whisper serve` of `site` takes until it serves.
fn peak_of_start(site: &Site) -> u64 {
    use std::io::{BufRead as _, BufReader};
    let args = ["serve", "--listen", "127.0.0.1:0", "--format", "json"];
    let mut child = whisper(site, &args, &[]).spawn().unwrap();
    let output = child.stdout.take().unwrap();
    let serving = thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(output).read_line(&mut line).unwrap();
        line
    });
    let most = peak(&mut child, |_| serving.is_finished());
    child.kill().unwrap();
    child.wait().unwrap();
    let line = serving.join().unwrap();
    assert!(line.contains("\"serving\""), "{line}");
    most
}

#[test]
fn hostile_extensions_take_little_memory_at_a_start() {
    let toml = site_toml(ONE);
    for size in [2_000_000, 4_000_000, 15_000_000] {
        let (without, with) = (site_with(&toml, 1, 1), site_with(&toml, 1, 1));
        install(&without, &[]);
        let module = modules::greedy(size, 10_000, 50_000);
        install(&with, &vec![module; MANY]);
        assert_eq!(loaded(&Serving::start(&with, &[])), MANY);
        let _ = (start(&without), start(&with));
        let (plain, extended) = (peak_of_start(&without), peak_of_start(&with));
        println!("{MANY} of {size} bytes: {extended} KB, and {plain} KB without");
        // They stay loaded, and the engine keeps up to 16 MB for so many entries, whatever the size
        // (specs/021-extension-sandbox-host/research.md R14).
        let kept = kept_by(MANY, MANY * size) + MANY as u64 * 16 * MB;
        assert!(
            extended < plain + 128 * MB + kept,
            "{extended} KB, {plain} KB"
        );
    }
}

#[test]
fn the_largest_package_is_validated_in_little_memory() {
    let shop = Shop::new();
    let folder = largest(&shop);
    shop.run(&["validate", &folder], 0);
    let mut child = command(&["extension", "validate", &folder], &[])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let most = peak(&mut child, |child| child.try_wait().unwrap().is_some());
    println!("the largest package: {most} KB");
    assert!(most < 128 * MB, "{most} KB");
}

#[test]
fn a_million_damaged_packages_take_little_memory() {
    let _ = damaged();
    let (memory, _) = usage(std::process::id());
    println!("{memory} KB after a million damaged packages");
    assert!(memory < 128 * MB, "{memory} KB");
}
