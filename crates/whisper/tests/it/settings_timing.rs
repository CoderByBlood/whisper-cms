//! What settings cost those who read pages, and a start: specs/029-extension-configuration SC-005 and SC-006. The
//! bounds of time are the spec's in builds without debug assertions and ten times them otherwise. Unix only, as
//! the measures of `whisper serve` are.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use domain::extension::{Capability, EntryPoint, Need};
use serde_json::json;
use testkit::http::Connection;
use testkit::packages::Package;
use testkit::packages::settings::{hundred, texts, using};

use crate::endpoints_timing::served;
use crate::events_timing::best;
use crate::extension_timing::{MANY, loaded, start};
use crate::extensions::{acme, publishers};
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::settings::file;
use crate::site_repository::{ONE, Site, site_toml};
use crate::themes::{THEME, everything, theme};

/// The plugin `id` that is told of every request and its answer, and declares and reads the settings `names`.
fn plugin(id: &str, names: &[String]) -> Package {
    let of = Package::plugin(id, "1.0.0")
        .subscribing(&["request.received", "response.sent"])
        .requesting(Capability::ObserveRequests, Need::Required)
        .with(
            "module.wasm",
            &using(names, &[EntryPoint::Start, EntryPoint::Event], ""),
        );
    declaring(of, names)
}

/// `package` with the settings `names`, signed.
fn declaring(package: Package, names: &[String]) -> Package {
    let package = package
        .requesting(Capability::ReadSettings, Need::Required)
        .stating(&texts(names));
    package.signed(&acme()).unwrap()
}

/// SC-005, as far as one version can tell: pages of a site whose plugin has a hundred settings, which it does not
/// read, cost what they cost with a plugin that has none. Three starts of each kind are compared, as in
/// `events_timing`.
#[test]
fn settings_that_nothing_reads_cost_those_who_read_pages_nothing() {
    let _measuring = MEASURING.lock();
    let sites: Vec<(Site, Serving)> = [false, true, false, true, false, true]
        .into_iter()
        .map(|has| {
            let module = using(&[], &[EntryPoint::Event], "");
            let shop = Package::plugin("acme/shop", "1.0.0")
                .subscribing(&["response.sent"])
                .requesting(Capability::ObserveRequests, Need::Required)
                .with("module.wasm", &module);
            let shop = if has {
                declaring(shop, &hundred())
            } else {
                shop.signed(&acme()).unwrap()
            };
            served(&[("acme/shop".to_owned(), shop)])
        })
        .collect();
    for (_, server) in &sites {
        // A site whose plugin is refused would be measured without any.
        assert_eq!(server.report["extensions"]["refused"], json!([]));
    }
    let servers: [&Serving; 6] = std::array::from_fn(|at| &sites.get(at).unwrap().1);
    let [first, has_first, second, has_second, third, has_third] = best(servers, 11);
    println!(
        "95th percentile: without settings {:?}, with a hundred {:?}",
        [first, second, third],
        [has_first, has_second, has_third]
    );
    let fastest = first.min(second).min(third);
    let slowest = first.max(second).max(third);
    // How far servers of the same kind differ is what measuring alone adds.
    let allowed = fastest + fastest * 2 * SLACK / 100 + slowest.abs_diff(fastest);
    let has = has_first.min(has_second).min(has_third);
    assert!(has <= allowed, "{has:?} is more than {allowed:?}");
}

/// A site of `posts` posts with [`MANY`] extensions, of which one is its theme, that each have a hundred settings,
/// all with a value of the site, and read them all whenever they run.
fn adapted(posts: usize) -> Site {
    let toml = site_toml(ONE).replace("[site]\n", &format!("[site]\ntheme = \"{THEME}\"\n"));
    let site = site_with(&toml, posts, 10);
    // The posts were imported past the working copy, whose files the next commit has.
    let reset = ["reset", "--hard", "--quiet"];
    let _ = site.git.run(&site.origin, &reset).unwrap();
    let names = hundred();
    let module = using(&names, &[EntryPoint::Route], &everything("fallback"));
    let shown = declaring(theme(&["GET fallback"], &module), &names);
    let mut packages = vec![(THEME.to_owned(), shown)];
    packages.extend((1..MANY).map(|number| {
        let id = format!("acme/p{number:02}");
        let one = plugin(&id, &names);
        (id, one)
    }));
    let value = "b".repeat(300);
    let lines: Vec<_> = names
        .iter()
        .map(|name| format!("{name} = \"{value}\"\n"))
        .collect();
    let lines = file(&lines.concat());
    let trusted = publishers(&[("acme", &acme())]);
    let mut grants = "schema = 1\nkind = \"grants\"\n".to_owned();
    let mut files = vec![("policy/publishers.toml".to_owned(), trusted.as_bytes())];
    for (id, package) in &packages {
        grants.extend([
            "\n[grants.\"",
            id,
            "\"]\ncapabilities = [\"observe-requests\", \"read-settings\"]\n",
        ]);
        files.push((format!("settings/{id}/settings.toml"), lines.as_bytes()));
        let all = package.files().iter();
        files.extend(all.map(|(path, bytes)| (format!("extensions/{id}/{path}"), &bytes[..])));
    }
    files.push(("policy/grants.toml".to_owned(), grants.as_bytes()));
    let files: Vec<_> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), *bytes))
        .collect();
    site.commit("main", &files);
    site
}

/// SC-006, the start.
#[test]
fn twenty_extensions_with_a_hundred_settings_each_start_in_a_second() {
    let _measuring = MEASURING.lock();
    let site = adapted(1_000);
    // A site whose extensions are refused would be measured without any.
    let server = Serving::start(&site, &[]);
    assert_eq!(loaded(&server), MANY, "{}", server.report["extensions"]);
    server.kill();
    let mut times: Vec<_> = (0..9).map(|_| start(&site)).collect();
    times.sort();
    let took = times.get(4).copied().unwrap();
    println!("a start with {MANY} extensions of a hundred settings takes {took:?}");
    assert!(took < Duration::from_secs(1) * SLACK, "{took:?}");
}

/// SC-006, the pages.
#[test]
fn pages_whose_handlers_all_read_their_settings_are_answered_in_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let site = adapted(10_000);
    let server = Serving::start(&site, &[]);
    assert_eq!(loaded(&server), MANY, "{}", server.report["extensions"]);
    let page = server.get("/2026/01/01/p1/").text();
    assert!(
        page.contains("<p>fallback, item</p>") || page.contains("<p>fallback, "),
        "{page}"
    );
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    // None ran into its limits, which would make it fast.
    let log = server.log();
    assert!(
        !log.contains("an invocation of an extension failed"),
        "{log}"
    );
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}
