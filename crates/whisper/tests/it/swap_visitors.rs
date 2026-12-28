//! Visitors do not notice that another instance takes over (specs/040-blue-green-swaps US2; FR-012 to FR-015).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::thread;
use std::time::{Duration, Instant};

use testkit::http::{Connection, Reply};
use testkit::packages::modules::{Handling, Said};

use crate::broken::{brought, titled};
use crate::callers::{SHOP, endpoint, plugin};
use crate::living::{Way, bring, field, fresh, living, swapped};
use crate::proposals::site;
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::themes::{THEME, answering, shown};

const LARGE: usize = 24 * 1024 * 1024;
const ENDED: &str = "the former instance has ended";
const FORM: &[u8] = b"order 17";

fn asked(connection: &mut Connection, target: &str) -> Reply {
    let request = format!("GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n");
    connection.send(&request).unwrap();
    connection.answer().unwrap()
}

/// The line that says that the instance of `commit` has ended, once it is there.
fn ended(server: &Serving, commit: &str) -> String {
    let of_it = |line: &&str| line.contains(ENDED) && line.contains(commit);
    let log = server.log_when(|log| log.lines().any(|line| of_it(&line)));
    let line = log.lines().find(of_it).map(str::to_owned);
    assert!(line.is_some(), "{commit} has not ended: {log}");
    line.unwrap()
}

/// A kept connection, a download, a style sheet of the former theme, and the program itself.
#[test]
fn connections_and_downloads_go_on() {
    let site = shown(Some(THEME), &[(THEME, &answering())]);
    let large: Vec<u8> = (0..LARGE).map(|n| u8::try_from(n % 251).unwrap()).collect();
    site.commit("main", &[("media/large.bin", &large)]);
    let server = living(&site);
    let first = server.report["commit"].as_str().unwrap().to_owned();
    let mut kept = Connection::open(server.address).unwrap();
    assert!(asked(&mut kept, "/").text().contains("Pulled"));
    let mut download = Connection::open(server.address).unwrap();
    download
        .send("GET /media/large.bin HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let head = download.head().unwrap();
    let begun = download.bytes(1000).unwrap();

    // The file is another one from now on.
    let mut files = titled("Second");
    files.insert("media/large.bin".to_owned(), b"small".to_vec());
    let second = brought(&site, &files);
    swapped(&server, &second);
    assert!(asked(&mut kept, "/").text().contains("Second"));
    assert_eq!(asked(&mut kept, "/_whisper/health").status, 200);
    assert_eq!(server.get("/media/large.bin").text(), "small");
    let length: usize = head.header("content-length").unwrap().parse().unwrap();
    let rest = download.bytes(length - begun.len()).unwrap();
    assert_eq!([begun, rest].concat(), large);
    let line = ended(&server, &first);
    assert_eq!(field(&line, "unfinished"), "false", "{line}");
    // It is the same program.
    let Serving { child, .. } = &server;
    assert!(child.id() > 0);
    server.stop();
}

/// The files that are written out for visitors stay where they are: the former instance still delivers them while another
/// is made, and the next one goes on with them.
#[test]
fn files_that_are_delivered_stay_there() {
    let site = shown(None, &[]);
    site.commit("main", &[("media/a.txt", b"a file")]);
    let server = living(&site);
    assert_eq!(server.get("/media/a.txt").text(), "a file");
    let folder = site.work.join("site/cache/media");
    let written = || {
        let files = std::fs::read_dir(&folder).unwrap();
        let of = |file: std::fs::DirEntry| {
            let written = file.metadata().unwrap().modified().unwrap();
            (file.file_name(), written)
        };
        files.map(|file| of(file.unwrap())).collect::<Vec<_>>()
    };
    let before = written();
    assert_eq!(before.len(), 1);
    let commit = brought(&site, &titled("Second"));
    swapped(&server, &commit);
    assert_eq!(written(), before);
    assert_eq!(server.get("/media/a.txt").text(), "a file");
    server.stop();
}

/// Crawlers always get a sitemap, of the one site or of the other, also in the moment in which another is written.
#[test]
fn a_sitemap_is_always_there() {
    let site = shown(None, &[]);
    let server = living(&site);
    // The first one is written after the start.
    server.log_with(&["the sitemap is stored"]);
    let mut kept = Connection::open(server.address).unwrap();
    let addresses = |sitemap: &Reply| {
        assert_eq!(sitemap.status, 200, "{}", sitemap.text());
        let text = sitemap.text();
        let of = ["/2025/12/18/second/", "/second/"].map(|path| text.contains(path));
        assert!(of[1], "{text}");
        of[0]
    };
    let target = "/sitemap.xml";
    let before = addresses(&asked(&mut kept, target));
    let text = String::from_utf8(titled("Second").remove("site.toml").unwrap()).unwrap();
    let permalinks = if before {
        "/{slug}/"
    } else {
        "/{year}/{month}/{day}/{slug}/"
    };
    let text = text.replace(
        "[permalinks]\n",
        &format!("[permalinks]\nposts = \"{permalinks}\"\n"),
    );
    let commit = brought(&site, &[("site.toml".to_owned(), text.into_bytes())].into());
    let mut found = Vec::new();
    let said = format!("commit={commit}");
    let done = |log: &str| {
        let mut lines = log.lines();
        lines.any(|line| line.contains(&said) && line.contains("the new instance serves the site"))
    };
    let log = server.log_when(|log| {
        // Asked at each look at the log, so also while the other instance is made.
        found.push(addresses(&asked(&mut kept, target)));
        done(log)
    });
    assert!(done(&log), "{log}");
    assert_eq!(addresses(&asked(&mut kept, target)), !before);
    // It changes once, and never back.
    assert!(found.windows(2).filter(|two| two[0] != two[1]).count() <= 1);
    server.stop();
}

/// Whoever has a page of the former theme gets for its files what a server gives that was started now.
#[test]
fn the_files_of_the_former_theme_are_answered_as_after_a_start() {
    let themed = |color: &str| {
        let theme = crate::themes::theme(
            &crate::themes::ROUTES,
            &testkit::packages::modules::answering(
                &[],
                &crate::themes::ROUTES
                    .map(crate::themes::everything)
                    .each_ref()
                    .map(String::as_str),
            ),
        );
        let style = format!("p {{ color: {color} }}");
        let page = "<!DOCTYPE html>\n<link rel=\"stylesheet\" href=\"{{ asset('style.css') }}\">\n";
        theme
            .with("assets/style.css", style.as_bytes())
            .with("templates/page.html", page.as_bytes())
            .signed(&crate::extensions::acme())
            .unwrap()
    };
    let site = shown(Some(THEME), &[(THEME, &themed("red"))]);
    let server = living(&site);
    let style = |server: &Serving| {
        let page = server.get("/").text();
        let (_, rest) = page.split_once("href=\"").unwrap();
        rest.split('"').next().unwrap().replace("&#x2f;", "/")
    };
    let former = style(&server);
    assert!(server.get(&former).text().contains("red"), "{former}");
    let commit = brought(&site, &crate::broken::installed(&themed("blue")));
    swapped(&server, &commit);
    let present = style(&server);
    assert_ne!(present, former);
    assert!(server.get(&present).text().contains("blue"));
    let other = fresh(&site, "fresh");
    let of = |server: &Serving| {
        let reply = server.get(&former);
        (reply.status, reply.text())
    };
    assert_eq!(of(&server), of(&other));
    other.stop();
    server.stop();
}

/// A server that was asked to stop still answers who is there. An instance that becomes ready then serves nobody, and the
/// next start has its commit.
#[test]
fn an_instance_that_comes_too_late_is_given_up() {
    let says = Handling::saying(
        r#"{"status":200,"type":"text/plain"}"#,
        Said::Bytes(b"thanks"),
    );
    let shop = plugin("acme/shop", &endpoint("buy", "POST", "buy", ""), &[says]);
    let site = site(&[("acme/shop", &shop)]);
    let server = living(&site);
    let mut form = begun(&server);
    let asked = server.ask_to_stop();
    let began = Instant::now();
    while Connection::open(server.address).is_ok() && began.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(5));
    }
    let commit = retitled(&site, "Too late");
    server.log_with(&["its new instance serves nobody", &commit]);
    form.send_bytes(&FORM[3..]).unwrap();
    let reply = form.answer().unwrap();
    assert_eq!((reply.status, reply.text().as_str()), (200, "thanks"));
    server.stopped(&asked);
    let server = living(&site);
    assert_eq!(server.report["commit"], commit.as_str());
    server.stop();
}

/// A form that `server` has the beginning of.
fn begun(server: &Serving) -> Connection {
    let mut form = Connection::open(server.address).unwrap();
    let head = format!(
        "POST {SHOP}buy HTTP/1.1\r\nHost: localhost\r\nExpect: 100-continue\r\nContent-Length: {}\r\n\r\n",
        FORM.len()
    );
    form.send(&head).unwrap();
    // Whoever reads it says so, so an instance has it from here on.
    assert_eq!(form.head().unwrap().status, 100);
    form.send_bytes(FORM.get(..3).unwrap()).unwrap();
    form
}

/// Brings another title to a site with an endpoint.
fn retitled(site: &Site, title: &str) -> String {
    let present = std::fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let line = present.lines().find(|line| line.starts_with("title = "));
    let next = present.replace(line.unwrap(), &format!("title = \"{title}\""));
    bring(site, Way::GitPull, &[("site.toml", next.as_bytes())])
}

/// Forms that are being sent are answered by the instance that had them, which ends then, but no more than two of them
/// wait. None of that holds up a swap.
#[test]
fn a_form_is_answered_and_no_more_than_two_instances_wait() {
    let says = Handling::saying(
        r#"{"status":200,"type":"text/plain"}"#,
        Said::Bytes(b"thanks"),
    );
    let shop = plugin("acme/shop", &endpoint("buy", "POST", "buy", ""), &[says]);
    let site = site(&[("acme/shop", &shop)]);
    // An instance waits for ten of these minutes, here 20 seconds.
    let server = Serving::start(&site, &["--log", "info", "--minute", "2000"]);
    let mut commits = vec![server.report["commit"].as_str().unwrap().to_owned()];
    let mut forms = Vec::new();
    for number in 0..3 {
        forms.push(begun(&server));
        let commit = retitled(&site, &format!("Title {number}"));
        swapped(&server, &commit);
        commits.push(commit);
    }
    // The first of three had to end, before its time was over.
    let line = ended(&server, &commits[0]);
    assert_eq!(field(&line, "unfinished"), "true", "{line}");
    let waited: u32 = field(&line, "milliseconds").parse().unwrap();
    assert!(waited < 20_000, "{line}");
    assert_eq!(server.log().matches(ENDED).count(), 1);
    for (mut form, commit) in forms.into_iter().zip(&commits) {
        form.send_bytes(&FORM[3..]).unwrap();
        let reply = form.answer().unwrap();
        assert_eq!((reply.status, reply.text().as_str()), (200, "thanks"));
        ended(&server, commit);
    }
    assert_eq!(server.log().matches("unfinished=true").count(), 1);
    // Nothing of them is left.
    let folder = site.work.join("site/index");
    let left = || {
        let entries = std::fs::read_dir(&folder).unwrap();
        entries
            .filter(|entry| entry.as_ref().unwrap().path().is_dir())
            .count()
    };
    server.log_when(|_| left() == 1);
    assert_eq!(left(), 1);
    server.stop();
}
