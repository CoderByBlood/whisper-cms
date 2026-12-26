//! A plugin that proposes everything, once in each language: both give the same manifest, results,
//! pages, and headers (specs/026-plugin-response-proposals SC-004, SC-008).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::thread;
use std::time::Duration;

use testkit::git::Signer;

use crate::extensions::{acme, publishers};
use crate::proposals::site;
use crate::sdk_serve::{built, said_by};
use crate::serving::{OUT_OF_TIME, Serving};

const ID: &str = "fixtures/proposals";

/// The start of [`PAGE`](crate::proposals::PAGE) as a visitor gets it, with the additions of the
/// plugin.
const HEAD: &str = "<!DOCTYPE html>\n<html lang=\"en\"><head>\
    <meta name=\"description\" content=\"Boats &amp; &quot;rivers&quot;\"><title>page</title>\
    <!-- </head> --><script>\"</head><body></body>\"</script>\
    <meta property=\"og:title\" content=\"Boats\">\
    <link rel=\"canonical\" href=\"https://example.com/about/\">\
    <link rel=\"alternate\" href=\"https://example.com/de/\" hreflang=\"de\">\
    <link rel=\"alternate\" href=\"/feed/\" title=\"News\" type=\"application/rss+xml\">\
    <script src=\"https://stats.example/js/s.js\" async \
    integrity=\"sha384-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\" \
    crossorigin=\"anonymous\"></script>\
    <script src=\"https://stats.example/js/s.js\" type=\"module\"></script></head>\n";

const BODY: &str = "<body class=\"</body>\"><p>Top</p><h1>About &lt;us&gt;</h1><p>Who we are</p>\n\
    <textarea></body></textarea><p>Below</p>\
    <script src=\"https://stats.example/js/s.js\" defer data-domain=\"example.com\"></script>\
    </body></html>\n";

/// What the plugin logs for an item, and for `/refused/`.
const OF_AN_ITEM: [&str; 15] = [
    "robots=0",
    "description=0",
    "title=0",
    "canonical=0",
    "german=0",
    "feed=0",
    "top=0",
    "late=4",
    "late entry=4",
    "late widget=4",
    "posts=0",
    "below=0",
    "deferred=0",
    "async=0",
    "module=0",
];
/// What it logs for `/menu/`: 4 entries and one more are taken, and 17 are then too many.
const OF_A_MENU: [&str; 7] = [
    "shop=0",
    "cart=0",
    "bad address=6",
    "bad label=8",
    "bad heading=8",
    "too deep=8",
    "too many entries=2",
];
/// What it logs for `/widget/`.
const OF_A_WIDGET: [&str; 1] =
    ["widget=0 again=0 nothing=0 undeclared=8 bad title=8 an id=11 too large=3"];
const REFUSED: [&str; 9] = [
    "status=5",
    "address=6",
    "header=7",
    "value=8",
    "entry=10",
    "markup=11",
    "source=12",
    "too large=3",
    "too many=2",
];

/// The manifest that the build writes.
const MANIFEST: &str = "schema = 1
id = \"fixtures/proposals\"
version = \"0.1.0\"
kind = \"plugin\"
host_interface = \"^0.3.12\"
name = \"Proposals\"
description = \"Proposes everything that a plugin can, and logs what the host says to it.\"
license = \"Apache-2.0\"
events = [\"request.received\", \"content.resolved\", \"response.answering\"]

[capabilities.add-scripts]
need = \"required\"
from = [\"https://stats.example/js/\"]

[capabilities.log]
need = \"optional\"

[capabilities.observe-requests]
need = \"required\"

[capabilities.propose-responses]
need = \"required\"

[widgets.offers]
description = \"What is \\\"cheap\\\" now\"
";

/// The parts of an answer that count here.
type Seen = (u16, Option<String>, Option<String>, String);

/// What a server with the plugin of `language` answers at each address, and what the plugin said, once
/// that is `lines` lines. On a busy machine a call may be over its time without any fault of the
/// plugin, and what it proposed is then lost: only if the log says so, this asks another server, twice
/// at most.
fn seen(language: &str, lines: usize) -> (Vec<Seen>, Vec<String>) {
    let own = Signer::new(9).unwrap();
    let plugin = built(language, "proposals").signed(&own).unwrap();
    assert_eq!(plugin.text("extension.toml"), MANIFEST);
    let site = site(&[(ID, &plugin)]);
    let trusted = publishers(&[("acme", &acme()), ("fixtures", &own)]);
    site.commit("main", &[("policy/publishers.toml", trusted.as_bytes())]);
    let ask = || answered(&Serving::start(&site, &["--log", "info"]), lines);
    let mut found = ask();
    for _ in 0..2 {
        if !found.1.contains(OUT_OF_TIME) {
            break;
        }
        found = ask();
    }
    let (answers, log) = found;
    // It is shown only if the test fails.
    println!("{log}");
    (answers, said_by(&log, ID))
}

/// What `server` answers at each address, and its log once the plugin said `lines` lines.
fn answered(server: &Serving, lines: usize) -> (Vec<Seen>, String) {
    let addresses = [
        "/about/",
        "/2025/12/17/first/",
        "/gone/",
        "/moved/",
        "/moved-for-good/",
        "/refused/",
        "/menu/",
        "/widget/",
    ];
    let answers = addresses.map(|address| {
        let reply = server.get(address);
        let header = |name| reply.header(name).map(str::to_owned);
        let (robots, location) = (header("x-robots-tag"), header("location"));
        (reply.status, robots, location, reply.text())
    });
    // The log is read beside this.
    for _ in 0..200 {
        if said_by(&server.log(), ID).len() >= lines {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    (answers.to_vec(), server.log())
}

#[test]
fn a_plugin_in_rust_proposes_everything() {
    proposes_everything("rust");
}

#[test]
fn a_plugin_in_assemblyscript_proposes_everything() {
    proposes_everything("assemblyscript");
}

/// What visitors get, and what the plugin is told, is the same in each `language`: it is all here.
fn proposes_everything(language: &str) {
    let answering = OF_AN_ITEM.iter().skip(7);
    let expected: Vec<&str> = ["start=-1"]
        .iter()
        .chain(&OF_AN_ITEM)
        .chain(&OF_AN_ITEM)
        .chain(&["gone=0"])
        .chain(answering.clone())
        .chain(&["moved=0"])
        .chain(answering.clone())
        .chain(&["moved for good=0"])
        .chain(answering.clone())
        .chain(&REFUSED)
        .chain(answering.clone())
        .chain(&OF_A_MENU)
        .chain(answering.clone())
        .chain(&OF_A_WIDGET)
        .chain(answering)
        .copied()
        .collect();
    let (answers, said) = seen(language, expected.len());
    let [about, first, gone, moved, for_good, refused, menu, widget] =
        <[Seen; 8]>::try_from(answers).unwrap();
    let noindex = Some("noindex".to_owned());
    assert_eq!(about, (200, noindex.clone(), None, format!("{HEAD}{BODY}")));
    assert_eq!((first.0, &first.1), (200, &noindex));
    assert!(first.3.contains("<p>A post</p>"), "{}", first.3);
    assert!(!first.3.contains("<p>Below</p>"), "{}", first.3);
    assert_eq!((gone.0, gone.1, gone.2), (410, None, None));
    let to = |address: &str| Some(address.to_owned());
    assert_eq!((moved.0, moved.2), (302, to("/about/")));
    assert_eq!((for_good.0, for_good.2), (301, to("/about/")));
    // Those that were taken before the limit count.
    assert_eq!((refused.0, refused.1.is_some()), (404, true));
    // This theme has no locations and no regions; what each has on a page, `menu_plugins` and `region_plugins` show.
    assert_eq!((menu.0, widget.0), (404, 404));
    assert_eq!(said, expected);
}
