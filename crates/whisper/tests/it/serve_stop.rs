//! Process tests of stopping `whisper serve` (specs/018-server-runtime FR-017 to FR-020, research
//! R11): Ctrl+C on every platform, and `SIGTERM` on Unix.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::{SocketAddr, TcpListener};

use testkit::http::{Connection, get};

use crate::site_repository::{KEY, ONE, Site};
use crate::terminal::Terminal;

/// Ctrl+C as a terminal sends it.
pub const CTRL_C: &str = "\u{3}";

/// Larger than what the system keeps for a visitor that does not read.
const LARGE: usize = 32 * 1024 * 1024;

/// `whisper serve` with `args` in a terminal.
pub fn terminal(site: &Site, args: &[&str]) -> Terminal {
    let home = site.work.join("home").display().to_string();
    let mut all = vec![
        "serve",
        "--settings",
        "settings.toml",
        "--listen",
        "127.0.0.1:0",
    ];
    all.extend(args);
    let env = [("HOME", home.as_str()), ("WHISPER_SECRETS_KEY", KEY)];
    Terminal::run(&site.work, &all, &env)
}

/// Waits until the server in `terminal` serves, and gives its address.
pub fn serving(terminal: &mut Terminal) -> SocketAddr {
    let shown = terminal.wait_for("fingerprint sha256:");
    // Addresses of endpoints are told before.
    let (_, after) = shown.split_once("serving ").unwrap();
    let (_, after) = after.split_once("http://").unwrap();
    let (address, _) = after.split_once('/').unwrap();
    address.parse().unwrap()
}

#[test]
fn ctrl_c_stops_it() {
    let site = Site::new(ONE);
    let mut human = terminal(&site, &[]);
    let address = serving(&mut human);
    assert_eq!(get(address, "/_whisper/health").unwrap().status, 200);
    human.type_keys(CTRL_C);
    let (succeeded, shown) = human.finish();
    assert!(succeeded, "{shown}");
    assert!(shown.contains("stopped"), "{shown}");
    assert!(!shown.contains("before they were finished"), "{shown}");
    assert!(get(address, "/").is_err());

    let mut json = terminal(&site, &["--format", "json"]);
    json.wait_for("\"held_back\":null}");
    json.type_keys(CTRL_C);
    let (succeeded, shown) = json.finish();
    assert!(succeeded, "{shown}");
    assert!(!shown.contains("stopped"), "{shown}");
}

#[test]
fn ctrl_c_again_stops_it_without_waiting() {
    let site = Site::new(ONE);
    site.commit("main", &[("media/large.bin", &vec![7; LARGE])]);
    let mut terminal = terminal(&site, &[]);
    let address = serving(&mut terminal);
    let mut visitor = Connection::open(address).unwrap();
    visitor
        .send("GET /media/large.bin HTTP/1.1\r\nHost: a\r\n\r\n")
        .unwrap();
    assert_eq!(visitor.head().unwrap().status, 200);
    terminal.type_keys(CTRL_C);
    // It no longer accepts, and still waits for the visitor.
    while get(address, "/_whisper/health").is_ok() {
        std::thread::yield_now();
    }
    terminal.type_keys(CTRL_C);
    let (succeeded, shown) = terminal.finish();
    assert!(succeeded, "{shown}");
    // The last connection that asked for the health may still have been closing, and is then counted
    // too. The exact number is tested in `adapter-http`.
    assert!(
        shown.contains("stopped; connections closed before they were finished: "),
        "{shown}"
    );
}

#[test]
fn ctrl_c_before_it_serves_ends_it() {
    let site = Site::new(ONE);
    // A remote that accepts the connection and never answers.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = silent.local_addr().unwrap();
    site.settings(&format!("https://{address}/site.git"), "");
    let terminal = terminal(&site, &[]);
    let _open = silent.accept().unwrap();
    terminal.type_keys(CTRL_C);
    let (succeeded, shown) = terminal.finish();
    assert!(!succeeded, "{shown}");
    assert!(!shown.contains("serving"), "{shown}");
}

#[cfg(unix)]
mod unix {
    use std::io::Read as _;
    use std::os::unix::process::ExitStatusExt as _;
    use std::process::Command;

    use testkit::collector::TestCollector;

    use super::{ONE, Site, TcpListener};
    use crate::serving::{Serving, whisper};

    fn terminate(process: u32) {
        let process = process.to_string();
        let sent = Command::new("kill").args(["-TERM", &process]).status();
        assert!(sent.unwrap().success());
    }

    #[test]
    fn a_request_to_terminate_stops_it_and_telemetry_is_sent() {
        let site = Site::new(ONE);
        let collector = TestCollector::start().unwrap();
        let endpoint = collector.endpoint();
        let mut server = Serving::start(&site, &["--otlp-endpoint", &endpoint, "--otlp-spans"]);
        assert_eq!(server.get("/_whisper/health").status, 200);
        terminate(server.child.id());
        assert_eq!(server.child.wait().unwrap().code(), Some(0));
        let received = collector.received();
        for span in ["whisper.server.start", "whisper.http.request"] {
            assert!(received.spans.iter().any(|s| s.name == span), "{span}");
        }
        for metric in ["whisper.http.requests", "whisper.command.duration"] {
            assert!(
                received.metrics.iter().any(|m| m.name == metric),
                "{metric}"
            );
        }
    }

    #[test]
    fn a_request_to_terminate_before_it_serves_ends_it_by_the_signal() {
        let site = Site::new(ONE);
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = silent.local_addr().unwrap();
        site.settings(&format!("https://{address}/site.git"), "");
        let mut child = whisper(&site, &["serve"], &[]).spawn().unwrap();
        let _open = silent.accept().unwrap();
        terminate(child.id());
        assert_eq!(child.wait().unwrap().signal(), Some(15));
        let mut output = String::new();
        let mut stream = child.stdout.take().unwrap();
        stream.read_to_string(&mut output).unwrap();
        assert_eq!(output, "");
    }
}

/// As `proposals_development` checks it, which ends its servers at once.
#[test]
fn one_in_development_mode_says_so_until_it_is_stopped() {
    let site = Site::new(ONE);
    for (args, said) in [
        (&["--development"][..], "show what plugins do"),
        (
            &["--development", "--dry-run"],
            "show what plugins would do",
        ),
        (
            &["--development", "--format", "json"],
            "\"mode\":\"development\"",
        ),
        (
            &["--development", "--dry-run", "--format", "json"],
            "\"mode\":\"dry-run\"",
        ),
    ] {
        let mut server = terminal(&site, args);
        server.wait_for("sha256:");
        server.type_keys(CTRL_C);
        let (succeeded, shown) = server.finish();
        assert!(succeeded && shown.contains(said), "{shown}");
    }
}
