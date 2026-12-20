//! Running `whisper serve` in the process tests.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::io::{BufRead as _, BufReader, Read as _};
use std::net::SocketAddr;
use std::process::{Child, ChildStdout, Command, Stdio};

use testkit::http::{Reply, get};

use crate::process::command;
use crate::site_repository::{KEY, Site};

/// The command `whisper args`, as [`Site::whisper`] runs it, its output to be read.
pub fn whisper(site: &Site, args: &[&str], env: &[(&str, &str)]) -> Command {
    let home = site.work.join("home").display().to_string();
    let global = site.work.join("hostile-gitconfig").display().to_string();
    let mut all = vec![
        ("HOME", home.as_str()),
        ("GIT_CONFIG_GLOBAL", global.as_str()),
        ("WHISPER_SECRETS_KEY", KEY),
    ];
    all.extend(env.iter().copied());
    let mut args = args.to_vec();
    args.extend(["--settings", "settings.toml"]);
    let mut command = command(&args, &all);
    command
        .current_dir(&site.work)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// A running server, ended when it is dropped.
pub struct Serving {
    pub child: Child,
    pub address: SocketAddr,
    /// The line of `--format json`.
    pub report: serde_json::Value,
    output: BufReader<ChildStdout>,
}

impl Serving {
    /// Starts `whisper serve` on a port of this machine that the system chooses, and waits until it
    /// serves.
    pub fn start(site: &Site, args: &[&str]) -> Self {
        Self::at(site, "127.0.0.1:0", args)
    }

    /// Starts `whisper serve` at `listen`, and waits until it serves.
    pub fn at(site: &Site, listen: &str, args: &[&str]) -> Self {
        let mut all = vec!["serve", "--listen", listen, "--format", "json"];
        all.extend(args);
        let mut child = whisper(site, &all, &[]).spawn().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let report: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
        let address = report.get("address").and_then(|address| address.as_str());
        let address = address.and_then(|address| address.parse().ok());
        let mut errors = String::new();
        if address.is_none() {
            let mut stream = child.stderr.take().unwrap();
            stream.read_to_string(&mut errors).unwrap();
            child.wait().unwrap();
        }
        assert!(address.is_some(), "it did not start: {line}{errors}");
        Self {
            child,
            address: address.unwrap(),
            report,
            output,
        }
    }

    /// What it answers to a `GET` of `target`.
    pub fn get(&self, target: &str) -> Reply {
        get(self.address, target).unwrap()
    }

    /// Ends it at once, as a power failure would.
    pub fn kill(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        let mut rest = String::new();
        self.output.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "");
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
