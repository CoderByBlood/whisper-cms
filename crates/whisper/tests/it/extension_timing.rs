//! What checking extensions costs: specs/020-extension-packages SC-005, SC-006, and SC-008, whose bound
//! for idle memory is in `sandbox_timing` since they stay loaded. The bounds of time
//! are the spec's in builds without debug assertions and ten times them otherwise. Unix only, for
//! `ps`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use testkit::packages::{Package, modules};

use crate::extension_damage::check;
use crate::extension_install::no_change_is_installed;
use crate::extensions::{Shop, acme, gallery, publishers};
use crate::process::command;
use crate::serve_timing::{MEASURING, SLACK, site_with, usage};
use crate::serving::{Serving, whisper};
use crate::site_repository::{ONE, Site, site_toml};

const MB: u64 = 1024;

/// How many extensions a site has here.
pub const MANY: usize = 20;

/// Commits an extension with each of `modules` to `site`.
pub fn install(site: &Site, modules: &[Vec<u8>]) {
    let trusted = publishers(&[("acme", &acme())]);
    let mut files = vec![("policy/publishers.toml".to_owned(), trusted.into_bytes())];
    for (number, module) in modules.iter().enumerate() {
        let id = format!("acme/e{number}");
        let package = Package::plugin(&id, "1.0.0").with("module.wasm", module);
        let package = package.signed(&acme()).unwrap();
        let named = package.files().iter();
        files.extend(named.map(|(path, bytes)| (format!("extensions/{id}/{path}"), bytes.clone())));
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
}

/// `count` modules of 1 MB of ordinary code, each another.
pub fn ordinary(count: usize) -> Vec<Vec<u8>> {
    (0..count)
        .map(|number| modules::ordinary(1_000_000 + number * 2_016))
        .collect()
}

/// The most kilobytes that `count` loaded extensions with modules of `bytes` together may keep
/// (specs/021-extension-sandbox-host SC-005).
pub const fn kept_by(count: usize, bytes: usize) -> u64 {
    (bytes as u64 * 3 / 2) / MB + 100 * count as u64
}

/// The time of one start of `site`, whose index is there.
pub fn start(site: &Site) -> Duration {
    let started = Instant::now();
    let server = Serving::start(site, &[]);
    let elapsed = started.elapsed();
    server.kill();
    elapsed
}

/// How many extensions `server` loaded.
pub fn loaded(server: &Serving) -> usize {
    let loaded = server.report.pointer("/extensions/loaded");
    loaded.and_then(Value::as_array).map_or(0, Vec::len)
}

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
fn twenty_extensions_lengthen_a_start_by_less_than_a_fifth_of_a_second() {
    let _measuring = MEASURING.lock();
    let toml = site_toml(ONE);
    let (without, with) = (site_with(&toml, 1_000, 10), site_with(&toml, 1_000, 10));
    install(&without, &[]);
    install(&with, &ordinary(MANY));
    let _ = (start(&without), start(&with));
    let (mut plain, mut extended): (Vec<_>, Vec<_>) =
        (0..9).map(|_| (start(&without), start(&with))).unzip();
    plain.sort();
    extended.sort();
    let (plain, extended) = (
        plain.get(4).copied().unwrap(),
        extended.get(4).copied().unwrap(),
    );
    println!("a start takes {plain:?}, and with {MANY} extensions {extended:?}");
    assert!(extended < plain + Duration::from_millis(200) * SLACK);
    assert!(extended < Duration::from_secs(1) * SLACK);
}

#[test]
fn hostile_extensions_take_little_memory_at_a_start() {
    let _measuring = MEASURING.lock();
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
fn the_largest_package_is_validated_in_two_seconds_and_little_memory() {
    let _measuring = MEASURING.lock();
    let shop = Shop::new();
    let size = 16 * 1024 * 1024 - 400_000;
    let module = modules::greedy_theme(size, 10_000, 50_000, "whispercms_route");
    let asset = vec![b'x'; 8 * 1024 * 1024 - 1];
    let mut package = Package::theme("acme/gallery", "1.0.0").with("module.wasm", &module);
    for number in 0..5 {
        package = package.with(&format!("assets/{number}.pdf"), &asset);
    }
    // As many templates as a theme may have, with its own `post`, and the other files small assets.
    for number in 0..999 {
        package = package.with(
            &format!("templates/{number}.html"),
            b"<p>{{ post.title }}</p>\n",
        );
    }
    for number in 0..901 {
        package = package.with(&format!("assets/small/{number}.txt"), b"text\n");
    }
    let folder = shop.offer("gallery", &package.signed(&acme()).unwrap());
    let started = Instant::now();
    shop.run(&["validate", &folder], 0);
    let elapsed = started.elapsed();
    let mut child = command(&["extension", "validate", &folder], &[])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let most = peak(&mut child, |child| child.try_wait().unwrap().is_some());
    println!("the largest package: {elapsed:?} and {most} KB");
    assert!(elapsed < Duration::from_secs(2) * SLACK, "{elapsed:?}");
    assert!(most < 128 * MB, "{most} KB");
}

#[test]
fn a_million_damaged_packages_do_no_harm() {
    let _measuring = MEASURING.lock();
    let cases: u64 = if cfg!(debug_assertions) {
        10_000
    } else {
        1_000_000
    };
    let (package, signer) = (gallery("1.0.0"), acme());
    let next = AtomicU64::new(0);
    let threads = thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let started = Instant::now();
    let slowest = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut slowest = Duration::ZERO;
                    loop {
                        let number = next.fetch_add(1, Ordering::Relaxed);
                        if number >= cases {
                            return slowest;
                        }
                        slowest = slowest.max(check(&package, &signer, number));
                    }
                })
            })
            .collect();
        let slowest = workers.into_iter().map(|worker| worker.join().unwrap());
        slowest.max().unwrap()
    });
    let (memory, _) = usage(std::process::id());
    println!(
        "{cases} packages in {:?}, the slowest {slowest:?}, {memory} KB",
        started.elapsed()
    );
    assert!(slowest < Duration::from_secs(1), "{slowest:?}");
    assert!(memory < 128 * MB, "{memory} KB");
}

/// SC-001. Here for the number of packages to check, not to measure them.
#[test]
fn no_byte_of_a_signed_package_can_be_changed() {
    let _measuring = MEASURING.lock();
    no_change_is_installed(1);
}
