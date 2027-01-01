//! Sites with many extensions, and packages and modules that do harm.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use adapter_sandbox::WasmSandbox;
use application::extensions::{Call, NoSurroundings, Sandbox};
use domain::extension::InvocationLimits;
use serde_json::Value;
use testkit::conformance::sandbox::log_access;
use testkit::packages::{Package, modules};
use testkit::random_modules;

use crate::extension_damage::check;
use crate::extensions::{Shop, acme, gallery, publishers};
use crate::serving::Serving;
use crate::site_repository::Site;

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
    (bytes as u64 * 3 / 2) / 1024 + 100 * count as u64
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

/// How many threads can work at the same moment here.
pub fn processors() -> usize {
    thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

/// The folder in `shop` of the largest package that there may be.
pub fn largest(shop: &Shop) -> String {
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
    shop.offer("gallery", &package.signed(&acme()).unwrap())
}

/// Checks a million damaged packages, none of which may do harm, and gives how long the slowest took.
pub fn damaged() -> Duration {
    let cases: u64 = if cfg!(debug_assertions) {
        10_000
    } else {
        1_000_000
    };
    let (package, signer) = (gallery("1.0.0"), acme());
    let next = AtomicU64::new(0);
    thread::scope(|scope| {
        let workers: Vec<_> = (0..processors())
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
    })
}

/// Runs a million random modules, each with half of the memory and little work, so that they are done in minutes. None may
/// get past its limits. Gives how long the slowest took.
pub fn random() -> Duration {
    let cases: u64 = if cfg!(debug_assertions) {
        5_000
    } else {
        1_000_000
    };
    let limits = InvocationLimits {
        work: 20_000,
        portion: 10_000,
        time: Duration::from_mins(1),
        at_once: processors(),
        ..InvocationLimits::STANDARD
    };
    let sandbox = WasmSandbox::new(limits);
    let next = AtomicU64::new(0);
    thread::scope(|scope| {
        let workers: Vec<_> = (0..processors())
            .map(|_| {
                scope.spawn(|| {
                    let mut slowest = Duration::ZERO;
                    loop {
                        let seed = next.fetch_add(1, Ordering::Relaxed);
                        if seed >= cases {
                            return slowest;
                        }
                        let started = Instant::now();
                        let module = sandbox.prepare(&random_modules::module(seed)).unwrap();
                        let access = log_access(seed.is_multiple_of(2));
                        let ended = sandbox.run(
                            &module,
                            &Call::start(&limits),
                            &access,
                            &mut NoSurroundings,
                        );
                        slowest = slowest.max(started.elapsed());
                        assert!(ended.work <= limits.work, "{seed}");
                        assert!(ended.lines.len() <= limits.lines, "{seed}");
                        assert!(
                            ended
                                .lines
                                .iter()
                                .all(|line| line.text.len() <= limits.line),
                            "{seed}"
                        );
                        assert!(seed.is_multiple_of(2) || ended.lines.is_empty(), "{seed}");
                    }
                })
            })
            .collect();
        let slowest = workers.into_iter().map(|worker| worker.join().unwrap());
        slowest.max().unwrap()
    })
}
