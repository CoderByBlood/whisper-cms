//! Process tests of what a running `whisper serve` answers (specs/018-server-runtime FR-008,
//! FR-010 to FR-016, FR-026, SC-004).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;

use jiff::{SignedDuration, Timestamp};
use serde_json::Value;
use testkit::http::{Reply, ask};

use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

const HELLO: &str = "+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2025-12-17T00:00:00Z\ncategories = [\"guides\"]\ntags = [\"release\"]\n+++\n![A picture](../../../media/2025/a%20picture.jpg)\n";
const SECOND: &str = "---\ntitle: Second\nauthor: ana\nstatus: published\ndate: 2025-12-18T00:00:00Z\ncategories: [guides]\n---\n";
const DRAFT: &str = "---\ntitle: Draft\nauthor: ana\n---\n";
const ABOUT: &str = "---\ntitle: About\nauthor: ana\nstatus: published\n---\n";
const CATEGORIES: &str = "[[terms]]\npath = \"guides\"\nname = \"Guides\"\n";
const PICTURE: &str = "not really a jpeg\r\n\0";
const DRAWING: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";

/// A site at `base` with every kind of address, and a post that appears at `later`.
fn site(base: &str, later: Timestamp) -> Site {
    let site = Site::new(ONE);
    let toml = site_toml(ONE).replace("/\"\n", &format!("{base}\"\n"))
        + &format!(
            "\n[permalinks]\nper_page = 1\n\n[[redirects]]\nfrom = \"{base}old/\"\n\
             to = \"{base}about/\"\n\n[[redirects]]\nfrom = \"{base}away/\"\n\
             to = \"https://example.org/\"\npermanent = false\n"
        );
    let scheduled = format!(
        "+++\ntitle = \"Later\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = {later:.0}\n+++\n"
    );
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/2025/hello.md", HELLO.as_bytes()),
            ("content/posts/2025/second.md", SECOND.as_bytes()),
            ("content/posts/draft.md", DRAFT.as_bytes()),
            ("content/posts/later.md", scheduled.as_bytes()),
            ("content/pages/about.md", ABOUT.as_bytes()),
            ("content/taxonomies/categories.toml", CATEGORIES.as_bytes()),
            ("media/2025/a picture.jpg", PICTURE.as_bytes()),
            ("media/drawing.svg", DRAWING.as_bytes()),
        ],
    );
    site
}

/// The status and the place to go that the server must answer where `whisper address resolve` gives
/// `report`.
fn expected(report: &Value) -> (u16, Option<String>) {
    match report["outcome"].as_str().unwrap() {
        "found" => (200, None),
        "redirect" => {
            let to = report["address"].as_str().unwrap();
            let path = to.strip_prefix("http://localhost:8080").unwrap_or(to);
            let permanent = report["permanent"] == true;
            let status = if permanent { 301 } else { 302 };
            (status, Some(path.to_owned()))
        }
        _ => (404, None),
    }
}

/// The server answers at every kind of address what `whisper address resolve` says of it.
fn agrees(base: &str) {
    let far = Timestamp::now().checked_add(SignedDuration::from_hours(24));
    let site = site(base, far.unwrap());
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let requests: Vec<String> = [
        "",
        "page/2/",
        "page/9/",
        "2025/",
        "2025/12/",
        "2025/12/17/hello/",
        "2025/12/17/HELLO",
        "about/",
        "about",
        "draft/",
        "category/guides/",
        "category/guides/page/2/",
        "tag/release/",
        "tag/none/",
        "old/",
        "away/",
        "nothing/here/",
    ]
    .iter()
    .map(|request| format!("{base}{request}"))
    .collect();
    let reports: Vec<Value> = requests
        .iter()
        .map(|request| {
            let args = ["address", "resolve", request, "--format", "json"];
            let output = site.whisper(&args, &[], None);
            assert_status(&output, 0);
            serde_json::from_slice(&output.stdout).unwrap()
        })
        .collect();
    let server = Serving::start(&site, &[]);
    let mut statuses = Vec::new();
    for (request, report) in requests.iter().zip(&reports) {
        let reply = server.get(request);
        let location = reply.header("location").map(str::to_owned);
        assert_eq!(
            (reply.status, location),
            expected(report),
            "{request}: {report}"
        );
        statuses.push(reply.status);
    }
    for status in [200, 301, 302, 404] {
        assert!(statuses.contains(&status), "{status}");
    }
    // Below the base address the site says that nothing is there, and elsewhere only the server.
    let outside = server.get("/nothing/");
    let missing = server.get(&format!("{base}nothing/"));
    assert_eq!((outside.status, missing.status), (404, 404));
    assert!(missing.text().contains("<h1>Not found</h1>"));
    assert_eq!(outside.body == missing.body, base == "/");
}

#[test]
fn every_address_is_answered_as_it_resolves() {
    agrees("/");
}

#[test]
fn every_address_below_a_path_is_answered_as_it_resolves() {
    agrees("/a/blog/");
}

#[test]
fn a_post_appears_at_its_moment_and_nothing_else_changes_while_it_runs() {
    let moment = Timestamp::now()
        .checked_add(SignedDuration::from_secs(8))
        .unwrap();
    let moment = Timestamp::from_second(moment.as_second()).unwrap();
    let site = site("/", moment);
    let server = Serving::start(&site, &[]);

    // A new commit, pulled, and an edit of the working copy.
    let new = ABOUT.replace("About", "New");
    site.commit(
        "main",
        &[
            ("content/pages/new.md", new.as_bytes()),
            ("media/drawing.svg", b"another"),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    let drawing = site.repository().join("media/drawing.svg");
    assert_eq!(fs::read(&drawing).unwrap(), b"another");
    fs::write(&drawing, "edited").unwrap();

    let written = moment.to_string();
    let (day, _) = written.split_once('T').unwrap();
    let day = day.replace('-', "/");
    let address = format!("/{day}/later/");
    loop {
        let before = Timestamp::now();
        let status = server.get(&address).status;
        let after = Timestamp::now();
        if after < moment {
            assert_eq!(status, 404);
        } else if before >= moment {
            assert_eq!(status, 200);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(server.get("/new/").status, 404);
    assert_eq!(server.get("/media/drawing.svg").text(), DRAWING);
    server.kill();
    fs::write(&drawing, "another").unwrap();

    let next = Serving::start(&site, &[]);
    assert_eq!(next.get("/new/").status, 200);
    assert_eq!(next.get("/media/drawing.svg").text(), "another");
}

#[test]
fn media_are_the_files_of_the_commit_where_the_content_says() {
    let site = site("/", Timestamp::now());
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let args = ["content", "render", "posts/2025/hello"];
    let output = site.whisper(&args, &[], None);
    assert_status(&output, 0);
    let html = crate::process::text(&output.stdout);
    let (_, after) = html.split_once("src=\"").unwrap();
    let (address, _) = after.split_once('"').unwrap();
    let address = address
        .strip_prefix("http://localhost:8080")
        .unwrap_or(address);

    let server = Serving::start(&site, &[]);
    let whole = server.get(address);
    assert_eq!((whole.status, whole.text().as_str()), (200, PICTURE));
    assert_eq!(whole.header("content-type"), Some("image/jpeg"));
    let tag = whole.header("etag").unwrap();
    let more =
        |header: String| -> Reply { ask(server.address, "GET", address, &[&header]).unwrap() };
    let unchanged = more(format!("If-None-Match: {tag}"));
    assert_eq!((unchanged.status, unchanged.body), (304, Vec::new()));
    let part = more("Range: bytes=4-9".to_owned());
    assert_eq!((part.status, part.text().as_str()), (206, "really"));
    let drawing = server.get("/media/drawing.svg");
    assert_eq!(drawing.text(), DRAWING);
    let policy = drawing.header("content-security-policy").unwrap();
    assert!(policy.contains("sandbox"), "{policy}");
}

/// On Linux, the only socket a server has open, after it answered, is the one it listens on.
#[cfg(target_os = "linux")]
#[test]
fn it_reaches_nothing_but_its_visitors() {
    let site = site("/", Timestamp::now());
    let server = Serving::start(&site, &[]);
    for address in ["/", "/about/", "/media/drawing.svg", "/nothing/"] {
        let _ = server.get(address);
    }
    let process = format!("/proc/{}", server.child.id());
    let sockets: Vec<String> = fs::read_dir(format!("{process}/fd"))
        .unwrap()
        .filter_map(|entry| fs::read_link(entry.unwrap().path()).ok())
        .filter_map(|target| {
            let target = target.display().to_string();
            let inode = target.strip_prefix("socket:[")?.strip_suffix(']')?;
            Some(inode.to_owned())
        })
        .collect();
    let listens = format!("0100007F:{:04X}", server.address.port());
    let tables = ["tcp", "tcp6", "udp", "udp6"]
        .map(|table| fs::read_to_string(format!("{process}/net/{table}")).unwrap_or_default());
    let used: Vec<&str> = tables
        .iter()
        .flat_map(|table| table.lines().skip(1))
        .filter(|line| {
            let inode = line.split_whitespace().nth(9).unwrap_or_default();
            sockets.iter().any(|socket| socket == inode)
        })
        .filter_map(|line| line.split_whitespace().nth(1))
        .collect();
    assert_ne!(used, [""; 0]);
    assert!(used.iter().all(|local| *local == listens), "{used:?}");
}
