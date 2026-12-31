//! The reference machine (constitution, Types of tests). A test whose site has visitors keeps them on the computer that
//! runs it, and `REFERENCE_MACHINE` is who the machine that has the site lets in with SSH, such as `root@` and its
//! address. Without it, both are on one computer, and what a test measures says little.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::io::{BufRead as _, BufReader, Read as _};
use std::net::{SocketAddr, ToSocketAddrs as _};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::{self, JoinHandle};

use crate::site_repository::{KEY, Site};
use crate::wire::{Answered, answers};

/// Where the site is served, as `reference-machine.sh` has it.
const PORT: u16 = 8443;

/// The address at which every site is for its visitors when the machine has it: a server that others reach takes no
/// plain one.
pub const BASE: &str = "https://example.com/";

/// Who the machine lets in, if the test has one.
fn named() -> Option<String> {
    std::env::var("REFERENCE_MACHINE").ok()
}

/// The base address of the sites of tests.
pub fn base() -> &'static str {
    if named().is_some() {
        BASE
    } else {
        "http://localhost:8080/"
    }
}

/// `text` as one word of a shell.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The reference machine, whose port is open for this computer until it is dropped.
pub struct Machine {
    name: String,
    /// The address of this computer, as the machine sees it.
    pub visitor: String,
    /// The site that it has.
    placed: Mutex<Option<PathBuf>>,
    /// What leads from the machine to services on this computer.
    ways: Mutex<Vec<Child>>,
}

impl Machine {
    /// The machine, if the test has one.
    pub fn reference() -> Option<Arc<Self>> {
        static NOW: Mutex<Weak<Machine>> = Mutex::new(Weak::new());
        let name = named()?;
        let mut now = NOW.lock().unwrap_or_else(PoisonError::into_inner);
        Some(now.upgrade().unwrap_or_else(|| {
            let machine = Arc::new(Self::open(name));
            *now = Arc::downgrade(&machine);
            machine
        }))
    }

    fn open(name: String) -> Self {
        let told = Self::command(&name, "address").output().unwrap();
        let machine = Self {
            visitor: crate::process::text(&told.stdout).trim().to_owned(),
            name,
            placed: Mutex::default(),
            ways: Mutex::default(),
        };
        machine.does(&format!("open {}", machine.visitor));
        machine
    }

    /// Has the machine `name` do `what` of `reference-machine.sh`.
    fn command(name: &str, what: &str) -> Command {
        let script = include_str!("../../reference-machine.sh");
        let mut command = Command::new("ssh");
        command
            .args(["-o", "BatchMode=yes", "-o", "ServerAliveInterval=15", "-C"])
            .arg(name)
            .arg(format!("set -- {what}\n{script}"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        command
    }

    /// Does `what`, to its end.
    pub fn does(&self, what: &str) {
        let output = Self::command(&self.name, what).output().unwrap();
        assert!(output.status.success(), "{what}: {output:?}");
    }

    /// Starts `what`, which goes on until its input ends, or until it is done.
    pub fn start(&self, what: &str) -> Child {
        let mut command = Self::command(&self.name, what);
        command.stdin(Stdio::piped()).spawn().unwrap()
    }

    /// Where the site is served.
    pub fn site(&self) -> SocketAddr {
        let host = self.name.rsplit('@').next().unwrap();
        let mut all = (host, PORT).to_socket_addrs().unwrap();
        all.find(SocketAddr::is_ipv4).unwrap()
    }

    /// `whisper serve args` for `site` on the machine, which has all of it then. Of a site that it had before, it keeps
    /// what the server made.
    pub fn serving(&self, site: &Site, args: &[&str]) -> Command {
        let mut placed = self.placed.lock().unwrap_or_else(PoisonError::into_inner);
        let known = placed.replace(site.work.clone()).as_ref() == Some(&site.work);
        drop(placed);
        self.does(if known { "keep" } else { "clear" });
        let mut copy = Command::new("rsync");
        copy.args(["-az", "--delete", "-e", "ssh -o BatchMode=yes"]);
        if known {
            copy.args(["--exclude", "/site"]);
        }
        let to = format!("{}:/var/tmp/reference-site/", self.name);
        let copied = copy.arg(format!("{}/", site.work.display())).arg(to);
        assert!(copied.status().unwrap().success());
        // Only this computer is let in, as a proxy that says who asks.
        let settings = fs::read_to_string(site.work.join("settings.toml")).unwrap();
        let mut server = format!("[server]\ntrusted_proxies = [\"{}\"]\n", self.visitor);
        if !settings.contains("[server.certificate]") {
            server.push_str("behind_proxy = true\n");
        }
        let settings = if settings.contains("[server]\n") {
            settings.replace("[server]\n", &server)
        } else {
            settings + &server
        };
        let work = site.work.display().to_string();
        let words = [&[KEY, &work, &settings], args].concat();
        let words: Vec<_> = words.into_iter().map(quoted).collect();
        let mut command = Self::command(&self.name, &format!("serve {}", words.join(" ")));
        command.stdin(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    /// Moves the branch of the site that it has to `commit`.
    pub fn go_to(&self, commit: &str) {
        self.does(&format!("branch {commit}"));
    }

    /// Lets the machine reach the service at `port` of this computer, at the same port of its own.
    pub fn reach(&self, port: u16) {
        let mut way = Command::new("ssh");
        way.args([
            "-o",
            "BatchMode=yes",
            "-o",
            "ExitOnForwardFailure=yes",
            "-R",
        ])
        .arg(format!("127.0.0.1:{port}:127.0.0.1:{port}"))
        .arg(&self.name)
        .arg("echo there; cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
        let mut way = way.spawn().unwrap();
        let mut line = String::new();
        let mut output = BufReader::new(way.stdout.as_mut().unwrap());
        output.read_line(&mut line).unwrap();
        assert_eq!(line, "there\n");
        let mut ways = self.ways.lock().unwrap_or_else(PoisonError::into_inner);
        ways.push(way);
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let ways = self.ways.get_mut().unwrap_or_else(PoisonError::into_inner);
        for way in ways {
            let _ = way.kill();
            let _ = way.wait();
        }
        let closed = Self::command(&self.name, &format!("close {}", self.visitor)).output();
        let closed = closed.is_ok_and(|output| output.status.success());
        println!("the port is closed: {closed}");
    }
}

/// What the machine sees of its visitors, from when this is made until it is asked for.
pub struct Capture {
    seeing: Child,
    seen: JoinHandle<Vec<u8>>,
    _machine: Arc<Machine>,
}

impl Capture {
    /// Begins, if the test has a machine.
    pub fn start() -> Option<Self> {
        let machine = Machine::reference()?;
        let mut seeing = machine.start("packets");
        let mut output = BufReader::new(seeing.stdout.take().unwrap());
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        assert_eq!(line, "seeing\n");
        let seen = thread::spawn(move || {
            let mut all = Vec::new();
            output.read_to_end(&mut all).unwrap();
            all
        });
        Some(Self {
            seeing,
            seen,
            _machine: machine,
        })
    }

    /// Every request that was answered since.
    pub fn answered(mut self) -> Vec<Answered> {
        drop(self.seeing.stdin.take());
        let seen = self.seen.join().unwrap();
        assert!(self.seeing.wait().unwrap().success());
        answers(&seen, PORT)
    }
}
