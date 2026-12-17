//! A site whose repository is cloned from a source made with the `git` program, for the process
//! tests of `whisper pull` and `whisper integrity`.

use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Output, Stdio};

use testkit::git::{Git, HttpsServer};

use super::process::{command, text};

/// The protection key of the secrets store, given in `WHISPER_SECRETS_KEY`.
pub const KEY: &str = "abababababababababababababababababababababababababababababababab";

/// The token the HTTPS server requires. No output or file outside the store may contain it.
pub const TOKEN: &str = "ghp-hunter2-pull-token";

/// A site configuration with `environments` (lines of `name = "branch"`).
pub fn site_toml(environments: &str) -> String {
    format!(
        "schema = 1\n\n[site]\ntitle = \"Pulled\"\nbase_address = \"http://localhost:8080/\"\n\n\
         [environments]\n{environments}"
    )
}

/// One environment, `production` on `main`.
pub const ONE: &str = "production = \"main\"\n";

/// Two environments: `production` on `main` and `staging` on `staging`.
pub const TWO: &str = "production = \"main\"\nstaging = \"staging\"\n";

/// A temporary directory holding a source repository, `origin`, and the settings of a site in
/// `site` whose repository is cloned from it.
pub struct Site {
    _temporary: tempfile::TempDir,
    pub work: PathBuf,
    pub git: Git,
    pub origin: PathBuf,
}

#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
impl Site {
    /// An origin whose `main` holds `site.toml` with `environments`, and a `staging` branch from
    /// it; the settings clone from the origin's path.
    pub fn new(environments: &str) -> Self {
        let temporary = tempfile::tempdir().unwrap();
        let work = if cfg!(windows) {
            temporary.path().to_path_buf()
        } else {
            fs::canonicalize(temporary.path()).unwrap()
        };
        fs::create_dir(work.join("home")).unwrap();
        let git = Git::new(&work).unwrap();
        let origin = work.join("origin");
        git.init(&origin, "main").unwrap();
        let toml = site_toml(environments);
        let _ = git
            .commit(
                &origin,
                "main",
                &[("site.toml", toml.as_bytes()), ("index.md", b"hello\n")],
                "first",
            )
            .unwrap();
        git.run(&origin, &["branch", "staging"]).unwrap();
        // A global Git configuration that would run a hook on every checkout, if it were read.
        let hooks = work.join("hooks");
        fs::create_dir(&hooks).unwrap();
        for hook in ["post-checkout", "post-merge", "reference-transaction"] {
            let marker = work
                .join("hook-ran")
                .display()
                .to_string()
                .replace('\\', "/");
            fs::write(hooks.join(hook), format!("#!/bin/sh\ntouch '{marker}'\n")).unwrap();
        }
        fs::write(
            work.join("hostile-gitconfig"),
            format!(
                "[core]\n\thooksPath = {}\n[user]\n\tname = Hostile\n",
                hooks.display().to_string().replace('\\', "/")
            ),
        )
        .unwrap();
        let site = Self {
            _temporary: temporary,
            work,
            git,
            origin,
        };
        site.settings(&site.origin.display().to_string(), "");
        site
    }

    /// Writes the settings, cloning from `repository`, with `extra` top-level lines.
    pub fn settings(&self, repository: &str, extra: &str) {
        let repository = repository.replace('\\', "\\\\");
        fs::write(
            self.work.join("settings.toml"),
            format!(
                "schema = 1\nsite_directory = \"site\"\nrepository = \"{repository}\"\n{extra}\n\
                 [secrets]\nkey = \"environment\"\n"
            ),
        )
        .unwrap();
    }

    /// The site's working copy.
    pub fn repository(&self) -> PathBuf {
        self.work.join("site").join("repository")
    }

    /// Commits `files` on `branch` of the origin.
    pub fn commit(&self, branch: &str, files: &[(&str, &[u8])]) -> String {
        self.git
            .commit(&self.origin, branch, files, "change")
            .unwrap()
            .as_str()
            .to_owned()
    }

    /// The origin's commit `revision`.
    pub fn head(&self, revision: &str) -> String {
        self.git
            .head(&self.origin, revision)
            .unwrap()
            .as_str()
            .to_owned()
    }

    /// Runs `whisper args --settings settings.toml` with `env` and the key, and with `input` on
    /// standard input.
    pub fn whisper(&self, args: &[&str], env: &[(&str, &str)], input: Option<&[u8]>) -> Output {
        let home = self.work.join("home").display().to_string();
        let global = self.work.join("hostile-gitconfig").display().to_string();
        let mut all = vec![
            ("HOME", home.as_str()),
            ("GIT_CONFIG_GLOBAL", global.as_str()),
            ("WHISPER_SECRETS_KEY", KEY),
        ];
        all.extend(env.iter().copied());
        let mut args = args.to_vec();
        args.extend(["--settings", "settings.toml"]);
        let mut child = command(&args, &all)
            .current_dir(&self.work)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin.write_all(input).unwrap();
        }
        let output = child.wait_with_output().unwrap();
        assert!(
            !self.work.join("hook-ran").exists(),
            "a hook from the global Git configuration ran"
        );
        output
    }

    /// `whisper pull args`.
    pub fn pull(&self, args: &[&str]) -> Output {
        let mut all = vec!["pull"];
        all.extend(args);
        self.whisper(&all, &[], None)
    }

    /// Stores `token` as `git.remote.token` of `environment`.
    pub fn store_token(&self, environment: &str, token: &str) {
        let output = self.whisper(
            &[
                "secret",
                "set",
                "git.remote.token",
                "--environment",
                environment,
            ],
            &[],
            Some(token.as_bytes()),
        );
        assert_status(&output, 0);
    }

    /// Serves the origin over HTTPS, requiring `token`, and points the settings at it, trusting
    /// its authority.
    pub fn serve(&self, token: Option<&str>) -> HttpsServer {
        let server = HttpsServer::start(&self.git, &self.work, token).unwrap();
        fs::write(self.work.join("authority.pem"), server.authority()).unwrap();
        self.settings(
            &server.url("origin"),
            "repository_certificate = \"authority.pem\"",
        );
        server
    }

    /// Asserts no output of the run and no file under the site directory, except the secrets
    /// store, contains [`TOKEN`] (SC-006).
    pub fn assert_no_token(&self, output: &Output) {
        for stream in [&output.stdout, &output.stderr] {
            assert!(!text(stream).contains(TOKEN), "{}", text(stream));
        }
        let store = self.work.join("site").join("secrets");
        let mut pending = vec![self.work.join("site")];
        while let Some(directory) = pending.pop() {
            for entry in fs::read_dir(&directory).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.starts_with(&store) {
                    continue;
                }
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let content = fs::read(&path).unwrap_or_default();
                    assert!(
                        !String::from_utf8_lossy(&content).contains(TOKEN),
                        "{} holds the token",
                        path.display()
                    );
                }
            }
        }
    }
}

/// Asserts `output` exited with `status`, showing its streams otherwise.
pub fn assert_status(output: &Output, status: i32) {
    assert_eq!(
        output.status.code(),
        Some(status),
        "stdout: {}\nstderr: {}",
        text(&output.stdout),
        text(&output.stderr)
    );
}

/// The first twelve characters of `commit`.
pub fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}
