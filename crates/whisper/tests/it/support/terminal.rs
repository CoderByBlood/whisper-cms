//! A program in a pseudo-terminal: a pty on Unix, and a pseudo-console (`ConPTY`) on Windows.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

use crate::process::{LOCATIONS, VARIABLES, text};

/// A `whisper` that runs in a terminal of its own.
pub struct Terminal {
    /// Gives whether the program succeeded, once it has ended.
    ended: JoinHandle<bool>,
    /// What is typed. The terminal closes at the first `None`.
    keyboard: Sender<Option<String>>,
    typing: JoinHandle<()>,
    received: Receiver<Vec<u8>>,
    reading: JoinHandle<()>,
    seen: Vec<u8>,
}

impl Terminal {
    /// Runs `whisper args` in `directory` with `env` and none of the other variables it reads.
    pub fn run(directory: &Path, args: &[&str], env: &[(&str, &str)]) -> Self {
        let size = PtySize {
            rows: 24,
            // Wide enough for a line of the log with the data of an event: the console of Windows
            // breaks longer lines, and repeats a character where it does.
            cols: 1_000,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = native_pty_system().openpty(size).unwrap();
        let mut whisper = CommandBuilder::new(env!("CARGO_BIN_EXE_whisper"));
        whisper.args(args);
        whisper.cwd(directory);
        for variable in VARIABLES.iter().chain(&LOCATIONS) {
            whisper.env_remove(variable);
        }
        whisper.env("NO_COLOR", "1");
        for (name, value) in env {
            whisper.env(name, value);
        }
        let mut child = pair.slave.spawn_command(whisper).unwrap();
        drop(pair.slave);
        // The terminal's output is read on another thread: it ends only when the terminal closes.
        // A Windows pseudo-console may ask the terminal who it is and where its cursor is, and wait
        // for the answers before it runs the command, so that thread answers as a terminal would,
        // whether or not the test is waiting for output.
        let mut reader = pair.master.try_clone_reader().unwrap();
        let (sender, received) = channel();
        let (keyboard, typed) = channel::<Option<String>>();
        let answering = keyboard.clone();
        let reading = thread::spawn(move || {
            let mut buffer = [0; 256];
            while let Ok(read @ 1..) = reader.read(&mut buffer) {
                let part = buffer.get(..read).unwrap_or_default();
                for answer in answers(&text(part)) {
                    // Nobody asks once the terminal has closed.
                    let _ = answering.send(Some(answer.to_owned()));
                }
                if sender.send(part.to_vec()).is_err() {
                    break;
                }
            }
        });
        let master = pair.master;
        let mut writer = master.take_writer().unwrap();
        let typing = thread::spawn(move || {
            for keys in typed.into_iter().map_while(|keys| keys) {
                writer.write_all(keys.as_bytes()).unwrap();
                writer.flush().unwrap();
            }
            drop(writer);
            drop(master);
        });
        Self {
            ended: thread::spawn(move || child.wait().unwrap().success()),
            keyboard,
            typing,
            received,
            reading,
            seen: Vec::new(),
        }
    }

    /// Waits until the terminal shows `wanted`, and gives everything it has shown.
    pub fn wait_for(&mut self, wanted: &str) -> String {
        self.wait_for_times(wanted, 1)
    }

    /// Waits until the terminal has shown `wanted` as many as `times` times since it began, and gives
    /// everything it has shown.
    pub fn wait_for_times(&mut self, wanted: &str, times: usize) -> String {
        while plain(&self.seen).matches(wanted).count() < times {
            let bytes = self.received.recv_timeout(Duration::from_secs(60));
            assert!(
                bytes.is_ok(),
                "no {wanted:?} {times} times; the terminal showed {:?}",
                text(&self.seen)
            );
            self.seen.extend(bytes.unwrap());
        }
        plain(&self.seen)
    }

    /// Types `keys`.
    pub fn type_keys(&self, keys: &str) {
        self.keyboard.send(Some(keys.to_owned())).unwrap();
    }

    /// Waits until the program ends, and gives whether it succeeded and everything it showed.
    pub fn finish(mut self) -> (bool, String) {
        let succeeded = self.ended.join().unwrap();
        // Collect what is left before closing the terminal, which ends the reader.
        thread::sleep(Duration::from_millis(500));
        self.keyboard.send(None).unwrap();
        self.typing.join().unwrap();
        self.reading.join().unwrap();
        self.seen.extend(self.received.try_iter().flatten());
        (succeeded, plain(&self.seen))
    }
}

/// A terminal's answers to the queries in `output`: device attributes (`ESC [ c`) and the cursor
/// position (`ESC [ 6 n`).
fn answers(output: &str) -> Vec<&'static str> {
    let attributes = output.matches("\u{1b}[c").count() + output.matches("\u{1b}[0c").count();
    let position = output.matches("\u{1b}[6n").count();
    std::iter::repeat_n("\u{1b}[?61;4c", attributes)
        .chain(std::iter::repeat_n("\u{1b}[1;1R", position))
        .collect()
}

/// The text a terminal shows for `output`: control sequences are removed, and a cursor move to the
/// right (which a Windows pseudo-console writes for spaces) becomes that many spaces.
fn plain(output: &[u8]) -> String {
    let output = text(output);
    let mut plain = String::new();
    let mut characters = output.chars();
    while let Some(character) = characters.next() {
        if character != '\u{1b}' {
            plain.push(character);
            continue;
        }
        match characters.next() {
            Some('[') => {
                let mut parameters = String::new();
                let mut last = None;
                for character in characters.by_ref() {
                    if ('@'..='~').contains(&character) {
                        last = Some(character);
                        break;
                    }
                    parameters.push(character);
                }
                if last == Some('C') {
                    let spaces = parameters.parse().unwrap_or(1);
                    plain.extend(std::iter::repeat_n(' ', spaces));
                }
            }
            Some(']') => {
                let ended = characters
                    .by_ref()
                    .find(|c| matches!(c, '\u{7}' | '\u{1b}'));
                if ended == Some('\u{1b}') {
                    characters.next();
                }
            }
            _ => {}
        }
    }
    plain
}
