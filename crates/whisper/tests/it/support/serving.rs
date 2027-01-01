//! Running `whisper serve` in the process tests.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::io::{BufRead as _, BufReader, Read as _};
use std::net::SocketAddr;
use std::process::{Child, ChildStdout, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use domain::extension::Ending;
use testkit::http::{Reply, get};

#[cfg(unix)]
use crate::machine::Machine;
use crate::process::command;
use crate::site_repository::{KEY, Site, assert_status};

/// The command `whisper args`, as [`Site::whisper`] runs it, its output to be read.
pub fn whisper(site: &Site, args: &[&str], env: &[(&str, &str)]) -> Command {
    let home = site.work.join("home").display().to_string();
    let global = site.work.join("hostile-gitconfig").display().to_string();
    let mut all = vec![
        ("HOME", home.as_str()),
        ("LOCALAPPDATA", home.as_str()),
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

/// How often `log` says that a call of an extension took longer than it may, of a processor's time or by the
/// clock. Both happen on a busy computer to a call that is good.
pub fn late(log: &str) -> usize {
    let ends = [Ending::OutOfTime, Ending::Overdue];
    let said = ends.map(|end| format!("outcome=\"{}\"", end.as_str()));
    said.iter().map(|one| log.matches(one).count()).sum()
}

/// How the log says that a handler used up its part of what another plugin left, of time or of work.
pub const USED_UP: &str = "used up";

/// Lets `command` be asked to stop without any other program.
#[cfg(not(windows))]
const fn alone(_: &mut Command) {}

/// Lets `command` be asked to stop without any other program: it gets a console of its own, without a window
/// (`CREATE_NO_WINDOW`).
#[cfg(windows)]
fn alone(command: &mut Command) {
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000);
}

/// Asks the program `id` to stop, as a machine does that shuts down.
#[cfg(not(windows))]
fn ask_to_stop(id: u32) -> Command {
    let mut kill = Command::new("kill");
    kill.args(["-TERM", &id.to_string()]);
    kill
}

/// Asks the program `id` to stop, as Ctrl+Break does in its console, which is [`alone`] its own. What asks can be ended
/// by it too, so its status says nothing.
#[cfg(windows)]
fn ask_to_stop(id: u32) -> Command {
    // Double quotes would not all arrive, so `~` stands for them.
    let calls = [
        "FreeConsole()",
        "AttachConsole(uint id)",
        "GenerateConsoleCtrlEvent(uint key, uint to)",
    ]
    .map(|call| format!("[DllImport(~kernel32.dll~)] public static extern bool {call};"))
    .concat();
    let script = format!(
        "$calls = '{calls}'.Replace('~', [string][char]34); \
         $console = Add-Type -PassThru -Name Console -Namespace Tests -MemberDefinition $calls; \
         [void]$console::FreeConsole(); [void]$console::AttachConsole({id}); \
         [void]$console::GenerateConsoleCtrlEvent(1, 0)"
    );
    let mut shell = Command::new("powershell");
    shell.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    shell
}

/// A running server, ended when it is dropped.
pub struct Serving {
    pub child: Child,
    pub address: SocketAddr,
    /// The line of `--format json`.
    pub report: serde_json::Value,
    output: BufReader<ChildStdout>,
    /// What it logged so far.
    log: Arc<Mutex<String>>,
    /// What reads the log, until the server ends.
    reading: Option<JoinHandle<()>>,
    /// The machine that it is on, if that is another one.
    #[cfg(unix)]
    machine: Option<Arc<Machine>>,
}

impl Serving {
    /// Starts `whisper serve` on a port of this machine that the system chooses, and waits until it
    /// serves; or on the reference machine, if the test has one.
    pub fn start(site: &Site, args: &[&str]) -> Self {
        #[cfg(unix)]
        if let Some(machine) = Machine::reference() {
            let all = ["serve", "--listen", "0.0.0.0:8443", "--format", "json"];
            let all = [&all[..], args, &["--settings", "settings.toml"]].concat();
            return Self::running(machine.serving(site, &all)).on(machine);
        }
        Self::at(site, "127.0.0.1:0", args)
    }

    /// The same after `whisper pull`, as a start gets nothing from the remote once there is a repository.
    pub fn pulled(site: &Site, args: &[&str]) -> Self {
        assert_status(&site.pull(&[]), 0);
        Self::start(site, args)
    }

    /// Starts `whisper serve` at `listen`, and waits until it serves.
    pub fn at(site: &Site, listen: &str, args: &[&str]) -> Self {
        let mut all = vec!["serve", "--listen", listen, "--format", "json"];
        all.extend(args);
        Self::running(whisper(site, &all, &[]))
    }

    /// The same, with `args`, exporting metrics and spans to `endpoint` soon. Usually they wait for others.
    pub fn exporting(site: &Site, endpoint: &str, args: &[&str]) -> Self {
        let to = [&["--otlp-endpoint", endpoint, "--otlp-spans"], args].concat();
        let all = ["serve", "--listen", "127.0.0.1:0", "--format", "json"];
        let soon = [
            ("OTEL_BSP_SCHEDULE_DELAY", "100"),
            ("OTEL_METRIC_EXPORT_INTERVAL", "100"),
        ];
        Self::running(whisper(site, &[&all[..], &to[..]].concat(), &soon))
    }

    /// Starts `command`, which is `whisper serve --format json`, and waits until it serves.
    pub fn running(mut command: Command) -> Self {
        alone(&mut command);
        let mut child = command.spawn().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let report: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
        let address = report.get("address").and_then(|address| address.as_str());
        let address = address.and_then(|address| address.parse().ok());
        let log = Arc::new(Mutex::new(String::new()));
        let (errors, shared) = (child.stderr.take().unwrap(), Arc::clone(&log));
        let reading = thread::spawn(move || {
            for line in BufReader::new(errors).lines().map_while(Result::ok) {
                shared.lock().unwrap().extend([line.as_str(), "\n"]);
            }
        });
        let reading = if address.is_none() {
            reading.join().unwrap();
            child.wait().unwrap();
            None
        } else {
            Some(reading)
        };
        let errors = log.lock().unwrap().clone();
        assert!(address.is_some(), "it did not start: {line}{errors}");
        Self {
            child,
            address: address.unwrap(),
            report,
            output,
            log,
            reading,
            #[cfg(unix)]
            machine: None,
        }
    }

    /// The same, which is on `machine`.
    #[cfg(unix)]
    fn on(mut self, machine: Arc<Machine>) -> Self {
        self.address = machine.site();
        self.machine = Some(machine);
        self
    }

    /// What it answers to a `GET` of `target`.
    pub fn get(&self, target: &str) -> Reply {
        get(self.address, target).unwrap()
    }

    /// What it logged so far.
    pub fn log(&self) -> String {
        self.log.lock().unwrap().clone()
    }

    /// What it logged, once each of `parts` is in it. A test fails if one is not in time: it would
    /// otherwise wait that long each time, and nobody would see it.
    pub fn log_with(&self, parts: &[&str]) -> String {
        self.log_within(Duration::from_secs(10), parts)
    }

    /// The same, when a plugin is told only after its call was tried three times: that takes twelve
    /// seconds between the tries, and on Windows each may take many more. A test may take two minutes.
    pub fn log_after_repeats(&self, parts: &[&str]) -> String {
        self.log_within(Duration::from_secs(90), parts)
    }

    /// What it logged, once that is as `expected`, or after ten seconds.
    pub fn log_when(&self, mut expected: impl FnMut(&str) -> bool) -> String {
        let began = Instant::now();
        let mut log = self.log();
        while !expected(&log) && began.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(10));
            log = self.log();
        }
        log
    }

    /// What it logged, once each of `parts` is in it, which takes at most `time`.
    fn log_within(&self, time: Duration, parts: &[&str]) -> String {
        let began = Instant::now();
        while began.elapsed() < time {
            let log = self.log();
            if parts.iter().all(|part| log.contains(part)) {
                return log;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let log = self.log();
        let missing: Vec<_> = parts.iter().filter(|part| !log.contains(**part)).collect();
        assert!(missing.is_empty(), "{missing:?} is not in the log: {log}");
        log
    }

    /// What it answers to a `GET` of `target`, which should be as `expected`. On a busy machine a call
    /// of an extension may be over its time without any fault of its own: only if the log says so, this
    /// asks again, twice at most.
    pub fn get_in_time(&self, target: &str, expected: impl Fn(&Reply) -> bool) -> Reply {
        for _ in 0..2 {
            let before = late(&self.log());
            let reply = self.get(target);
            if expected(&reply) {
                return reply;
            }
            // The log is read beside this.
            thread::sleep(Duration::from_millis(200));
            if late(&self.log()) == before {
                return reply;
            }
        }
        self.get(target)
    }

    /// What it answers to a `GET` of `target`, which the default theme should show. On a busy machine that may be
    /// over its time, and then the built-in page is shown instead: as [`Self::get_in_time`].
    pub fn get_by_theme(&self, target: &str) -> Reply {
        // The theme's button for dark pages, which no built-in page has.
        self.get_in_time(target, |reply| reply.text().contains("id=\"mode\""))
    }

    /// Asks it to stop, as whoever runs it does, and waits until it has. Only then what it covered is counted.
    pub fn stop(self) {
        let asked = self.ask_to_stop();
        self.stopped(&asked);
    }

    /// Asks it to stop, waits until it has, and gives all that it logged. [`log`](Self::log) may not have yet what
    /// the server logged just before something else that a test sees.
    pub fn whole_log(mut self) -> String {
        let (log, reading) = (Arc::clone(&self.log), self.reading.take());
        self.stop();
        reading.unwrap().join().unwrap();
        let log = log.lock().unwrap();
        log.clone()
    }

    /// Asks it to stop, and gives what became of asking.
    pub fn ask_to_stop(&self) -> Output {
        ask_to_stop(self.child.id()).output().unwrap()
    }

    /// Waits until it has stopped, as it was `asked`.
    pub fn stopped(mut self, asked: &Output) {
        let began = Instant::now();
        let mut ended = self.child.try_wait().unwrap();
        while ended.is_none() && began.elapsed() < Duration::from_secs(60) {
            thread::sleep(Duration::from_millis(10));
            ended = self.child.try_wait().unwrap();
        }
        let code = ended.map(|status| status.code());
        assert_eq!(code, Some(Some(0)), "{asked:?}, {}", self.log());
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
