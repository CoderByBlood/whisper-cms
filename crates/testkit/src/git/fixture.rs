//! Git fixtures built with the `git` program.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use domain::repository::CommitId;

use super::Signer;
use crate::conformance::repository::TreeChange;

/// The author and committer of a commit as Git writes them, at the date that [`Git::command`] sets.
const PERSON: &str = "Fixture <fixture@example.com> 1767225600 +0000";

/// Runs the `git` program isolated from the user's and the system's configuration: no system
/// file, an empty global file, no terminal prompts, and a fixed author, committer, and date.
#[derive(Clone, Debug)]
pub struct Git {
    global: PathBuf,
}

impl Git {
    /// A runner whose empty global configuration file lives in `scratch`.
    ///
    /// # Errors
    ///
    /// A message when the file cannot be written.
    pub fn new(scratch: &Path) -> Result<Self, String> {
        let global = scratch.join("gitconfig");
        fs::write(&global, "")
            .map(|()| Self { global })
            .map_err(|error| format!("cannot write {}: {error}", scratch.display()))
    }

    /// An isolated `git` command run in `directory`.
    #[must_use]
    pub fn command(&self, directory: &Path) -> Command {
        let mut command = Command::new("git");
        command
            .current_dir(directory)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &self.global)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_AUTHOR_NAME", "Fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.com")
            .env("GIT_COMMITTER_NAME", "Fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.com")
            .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z");
        command
    }

    /// Runs `git args` in `directory` and returns its standard output, trimmed.
    ///
    /// # Errors
    ///
    /// A message naming the command and, when it ran, its standard error.
    pub fn run(&self, directory: &Path, args: &[&str]) -> Result<String, String> {
        finished(self.command(directory).args(args))
            .map_err(|error| format!("`git {}` failed: {error}", args.join(" ")))
    }

    /// Creates a repository at `directory` whose first branch is `branch`.
    ///
    /// # Errors
    ///
    /// As [`Git::run`].
    pub fn init(&self, directory: &Path, branch: &str) -> Result<(), String> {
        fs::create_dir_all(directory)
            .map_err(|error| error.to_string())
            .and_then(|()| self.run(directory, &["init", "--quiet", "-b", branch]))
            .map(drop)
    }

    /// Commits `files` (added or replaced) on `branch` of the repository at `directory`, creating
    /// the branch from the current one when it is new, then checks the first branch out again.
    /// Returns the new commit.
    ///
    /// # Errors
    ///
    /// As [`Git::run`], or a message when a file cannot be written.
    pub fn commit(
        &self,
        directory: &Path,
        branch: &str,
        files: &[(&str, &[u8])],
        message: &str,
    ) -> Result<CommitId, String> {
        self.on_branch(directory, branch, |git| {
            files
                .iter()
                .try_for_each(|(path, content)| write(&directory.join(path), content))
                .and_then(|()| git.run(directory, &["add", "--all"]))
                .and_then(|_| git.run(directory, &["commit", "--quiet", "-m", message]))
        })
    }

    /// Makes the changes `changes` on `branch` of the repository at `directory` and commits them
    /// `seconds` after the start of 1970, as [`Git::commit`] otherwise. Links and executable
    /// files are made in Git alone, so every platform can.
    ///
    /// # Errors
    ///
    /// As [`Git::run`].
    pub fn change(
        &self,
        directory: &Path,
        branch: &str,
        seconds: i64,
        changes: &[(&str, TreeChange<'_>)],
    ) -> Result<CommitId, String> {
        self.on_branch(directory, branch, |git| {
            changes
                .iter()
                .try_for_each(|(path, change)| {
                    let (mode, content): (_, &[u8]) = match change {
                        TreeChange::File(content) => ("100644", content),
                        TreeChange::Executable(content) => ("100755", content),
                        TreeChange::Link(target) => ("120000", target.as_bytes()),
                        TreeChange::Removed => {
                            return git
                                .run(directory, &["update-index", "--force-remove", path])
                                .map(drop);
                        }
                    };
                    git.store(directory, "blob", content)
                        .map(|id| format!("{mode},{id},{path}"))
                        .and_then(|entry| {
                            git.run(
                                directory,
                                &["update-index", "--add", "--replace", "--cacheinfo", &entry],
                            )
                        })
                        .map(drop)
                })
                .and_then(|()| {
                    finished(
                        git.command(directory)
                            .env("GIT_COMMITTER_DATE", format!("@{seconds} +0000"))
                            .args(["commit", "--quiet", "-m", "change"]),
                    )
                })
                .and_then(|_| git.run(directory, &["reset", "--quiet", "--hard"]))
        })
    }

    /// Replaces the last commit of `branch` with one holding the same files and another
    /// message, as `git commit --amend` does. Returns the new commit.
    ///
    /// # Errors
    ///
    /// As [`Git::run`].
    pub fn rewrite(&self, directory: &Path, branch: &str) -> Result<CommitId, String> {
        self.on_branch(directory, branch, |git| {
            git.run(
                directory,
                &["commit", "--quiet", "--amend", "-m", "rewritten history"],
            )
        })
    }

    /// As [`Git::commit`], signed by `signer`: the commit that [`Git::sign`] makes of that one, made at
    /// once, as each program that is started takes time, most of all on Windows.
    ///
    /// # Errors
    ///
    /// As [`Git::commit`].
    pub fn commit_signed(
        &self,
        directory: &Path,
        branch: &str,
        files: &[(&str, &[u8])],
        message: &str,
        signer: &Signer,
    ) -> Result<CommitId, String> {
        self.on_branch(directory, branch, |git| {
            files
                .iter()
                .try_for_each(|(path, content)| write(&directory.join(path), content))
                .and_then(|()| git.run(directory, &["add", "--all"]))
                .and_then(|_| git.run(directory, &["write-tree"]))
                .and_then(|tree| {
                    // The first commit of a repository has no parent.
                    let parent = git.head(directory, branch).map_or_else(
                        |_| String::new(),
                        |parent| format!("parent {}\n", parent.as_str()),
                    );
                    let headers =
                        format!("tree {tree}\n{parent}author {PERSON}\ncommitter {PERSON}");
                    signer
                        .sign("git", format!("{headers}\n\n{message}\n").as_bytes())
                        .map(|signature| signed(&headers, &signature, &format!("{message}\n")))
                })
                .and_then(|commit| git.store(directory, "commit", commit.as_bytes()))
                .and_then(|id| git.point(directory, branch, &id))
        })
    }

    /// Merges `other`, a branch or commit, into `branch`, whose commit stays the first parent,
    /// always making a merge commit. Returns it.
    ///
    /// # Errors
    ///
    /// As [`Git::run`].
    pub fn merge(&self, directory: &Path, branch: &str, other: &str) -> Result<CommitId, String> {
        self.on_branch(directory, branch, |git| {
            git.run(
                directory,
                &["merge", "--quiet", "--no-ff", "-m", "merge", other],
            )
        })
    }

    /// Replaces the last commit of `branch` with the same commit signed by `signer`, as
    /// `git commit -S` would have made it. Returns the signed commit.
    ///
    /// # Errors
    ///
    /// As [`Git::run`].
    pub fn sign(
        &self,
        directory: &Path,
        branch: &str,
        signer: &Signer,
    ) -> Result<CommitId, String> {
        self.payload(directory, branch).and_then(|payload| {
            signer
                .sign("git", &payload)
                .and_then(|signature| self.with_signature(directory, branch, &signature))
        })
    }

    /// The bytes of the last commit of `branch`, which a signature of it is over.
    ///
    /// # Errors
    ///
    /// As [`Git::run`].
    pub fn payload(&self, directory: &Path, branch: &str) -> Result<Vec<u8>, String> {
        self.command(directory)
            .args(["cat-file", "commit", branch])
            .output()
            .map_err(|error| error.to_string())
            .and_then(|output| succeeded(&output).map(|_| output.stdout))
    }

    /// Replaces the last commit of `branch` with the same commit carrying `signature`, whatever
    /// it is. Returns the new commit.
    ///
    /// # Errors
    ///
    /// As [`Git::run`].
    pub fn with_signature(
        &self,
        directory: &Path,
        branch: &str,
        signature: &str,
    ) -> Result<CommitId, String> {
        self.payload(directory, branch).and_then(|payload| {
            let text = String::from_utf8_lossy(&payload).into_owned();
            let (headers, message) = text.split_once("\n\n").unwrap_or((&text, ""));
            let commit = signed(headers, signature, message);
            self.store(directory, "commit", commit.as_bytes())
                .and_then(|id| self.point(directory, branch, &id))
                .and_then(|_| self.head(directory, branch))
        })
    }

    /// Makes `id` the last commit of `branch`.
    fn point(&self, directory: &Path, branch: &str, id: &str) -> Result<String, String> {
        let reference = format!("refs/heads/{branch}");
        self.run(directory, &["update-ref", &reference, id])
    }

    /// Stores an object of `kind` holding `content`, without checking it, and returns its id.
    ///
    /// # Errors
    ///
    /// As [`Git::run`].
    pub fn store(&self, directory: &Path, kind: &str, content: &[u8]) -> Result<String, String> {
        self.command(directory)
            .args(["hash-object", "--literally", "-t", kind, "-w", "--stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                // Dropping the pipe after writing ends the program's input.
                child
                    .stdin
                    .take()
                    .map_or(Ok(()), |mut input| input.write_all(content))
                    .and_then(|()| child.wait_with_output())
            })
            .map_err(|error| error.to_string())
            .and_then(|output| succeeded(&output))
    }

    /// Runs `change` with `branch` checked out (created when new), reads the branch's commit,
    /// and checks out the branch that was current before.
    fn on_branch(
        &self,
        directory: &Path,
        branch: &str,
        change: impl FnOnce(&Self) -> Result<String, String>,
    ) -> Result<CommitId, String> {
        let current = fs::read_to_string(directory.join(".git").join("HEAD"));
        let current = current.unwrap_or_default();
        let previous = current.trim_end().strip_prefix("ref: refs/heads/");
        if previous == Some(branch) {
            return change(self).and_then(|_| self.head(directory, branch));
        }
        let exists = self.head(directory, branch).is_ok();
        let switch = if exists {
            vec!["switch", "--quiet", branch]
        } else {
            vec!["switch", "--quiet", "-c", branch]
        };
        self.run(directory, &switch)
            .and_then(|_| change(self))
            .and_then(|_| self.head(directory, branch))
            .and_then(|commit| {
                self.run(directory, &["switch", "--quiet", previous.unwrap_or("-")])
                    .map(|_| commit)
            })
    }

    /// The commit `revision` names in the repository at `directory`.
    ///
    /// # Errors
    ///
    /// As [`Git::run`], or a message when the output is not a commit id.
    pub fn head(&self, directory: &Path, revision: &str) -> Result<CommitId, String> {
        // Git keeps the commit of a branch in a file of its own, or in one for all once it tidies up.
        let own = directory.join(".git").join("refs/heads").join(revision);
        fs::read_to_string(own)
            .map(|id| id.trim_end().to_owned())
            .or_else(|_| self.run(directory, &["rev-parse", revision]))
            .and_then(|id| CommitId::parse(&id).map_err(|error| format!("`{id}` {error}")))
    }
}

/// The commit with `headers` and `message` that carries `signature`.
fn signed(headers: &str, signature: &str, message: &str) -> String {
    // A header's later lines start with a space.
    let folded = signature.trim_end().replace('\n', "\n ");
    format!("{headers}\ngpgsig {folded}\n\n{message}")
}

/// Runs `command` to its end, giving its standard output, trimmed.
fn finished(command: &mut Command) -> Result<String, String> {
    command
        .output()
        .map_err(|error| error.to_string())
        .and_then(|output| succeeded(&output))
}

/// The standard output of `output`, trimmed, when it succeeded; its standard error otherwise.
fn succeeded(output: &Output) -> Result<String, String> {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    if output.status.success() {
        Ok(text(&output.stdout))
    } else {
        Err(text(&output.stderr))
    }
}

/// Writes `content` to `path`, creating its directories.
fn write(path: &Path, content: &[u8]) -> Result<(), String> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(path, content))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}
