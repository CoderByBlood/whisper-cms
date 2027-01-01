//! A site whose repository is cloned from a source made with the `git` program, for the process
//! tests of `whisper pull` and `whisper integrity`. Its commits are signed, and its settings trust
//! the first, whose policy lets `ana` change everything and `bo` change `content/`; `old` is a
//! disabled administrator.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use domain::certificate::CertificatePair;
use testkit::git::{Git, HttpsServer, Signer};

use super::process::{command, text};

/// The protection key of the secrets store, given in `WHISPER_SECRETS_KEY`.
pub const KEY: &str = "abababababababababababababababababababababababababababababababab";

/// The token the HTTPS server requires. No output or file outside the store may contain it.
pub const TOKEN: &str = "ghp-hunter2-pull-token";

/// The base address of the sites of tests.
#[cfg(unix)]
pub use crate::machine::base;

/// The base address of the sites of tests.
#[cfg(not(unix))]
pub const fn base() -> &'static str {
    "http://localhost:8080/"
}

/// A site configuration with `environments` (lines of `name = "branch"`).
pub fn site_toml(environments: &str) -> String {
    let base = base();
    format!(
        "schema = 1\n\n[site]\ntitle = \"Pulled\"\nbase_address = \"{base}\"\n\n\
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
    /// The commit the settings name as `trusted_commit`.
    pub trusted: String,
    /// Whether commits were imported, which the origin's working copy does not have.
    pub imported: AtomicBool,
}

/// The roles of the fixture's policy.
const ROLES: &str = "schema = 1\nkind = \"roles\"\n\n[roles.administrator]\ngrants = [{ action = \"policy.change\" }]\n\n[roles.author]\n";

/// The signer rules of the fixture's policy.
const SIGNERS: &str = "schema = 1\nkind = \"signers\"\n\n[[rules]]\npaths = [\"*\"]\n\
                       roles = [\"administrator\"]\n\n[[rules]]\npaths = [\"content/*\"]\n\
                       roles = [\"author\"]\n";

/// The file that says who the admins are.
pub const IDENTITIES: &str = "policy/identities.toml";

/// The key of the person `name`, always the same for a name.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn signer(name: &str) -> Signer {
    let seed = name
        .bytes()
        .fold(0, |sum: u8, byte| sum.wrapping_mul(31) ^ byte);
    Signer::new(seed).unwrap()
}

/// An identities file of `people`: each name with a role, and `disabled` after it if so.
pub fn identities(people: &[(&str, &str)]) -> String {
    let mut text = "schema = 1\nkind = \"identities\"\n".to_owned();
    for (name, role) in people {
        let (role, disabled) = role
            .split_once(' ')
            .map_or((*role, false), |(role, _)| (role, true));
        let _ = write!(
            text,
            "\n[admins.{name}]\nname = \"The person {name}\"\nroles = [\"{role}\"]\n\
             disabled = {disabled}\nkeys = [\"{}\"]\n",
            signer(name).key()
        );
    }
    text
}

/// The people of the fixture's policy.
pub const PEOPLE: &[(&str, &str)] = &[
    ("ana", "administrator"),
    ("bo", "author"),
    ("old", "administrator disabled"),
];

#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
impl Site {
    /// Has the next server know of no commit that was served before, so that it has only the newest one to start on.
    pub fn forget_served(&self) {
        fs::remove_file(self.work.join("site/ops/served.toml")).unwrap();
    }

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
        let people = identities(PEOPLE);
        let trusted = git
            .commit_signed(
                &origin,
                "main",
                &[
                    ("site.toml", toml.as_bytes()),
                    ("index.md", b"hello\n"),
                    ("policy/roles.toml", ROLES.as_bytes()),
                    ("policy/signers.toml", SIGNERS.as_bytes()),
                    (IDENTITIES, people.as_bytes()),
                ],
                "first",
                &signer("ana"),
            )
            .unwrap()
            .as_str()
            .to_owned();
        git.point(&origin, "staging", &trusted).unwrap();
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
            trusted,
            imported: AtomicBool::new(false),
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
                "schema = 1\nsite_directory = \"site\"\nrepository = \"{repository}\"\n\
                 trusted_commit = \"{}\"\n{extra}\n[secrets]\nkey = \"environment\"\n",
                self.trusted
            ),
        )
        .unwrap();
    }

    /// Writes the settings, cloning from the origin, with `server` under `[server]`.
    pub fn server_settings(&self, server: &str) {
        let origin = self.origin.display().to_string();
        self.settings(&origin, &format!("[server]\n{server}"));
    }

    /// Writes `pair` to `name.pem` and `name.key`, which only the owner may read.
    pub fn certificate(&self, name: &str, pair: &CertificatePair) {
        let key = self.work.join(format!("{name}.key"));
        fs::write(self.work.join(format!("{name}.pem")), pair.chain()).unwrap();
        fs::write(&key, pair.key().expose()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
        }
    }

    /// The site's working copy.
    pub fn repository(&self) -> PathBuf {
        self.work.join("site").join("repository")
    }

    /// Commits `files` on `branch` of the origin, signed by `ana`.
    pub fn commit(&self, branch: &str, files: &[(&str, &[u8])]) -> String {
        self.commit_by("ana", branch, files)
    }

    /// Commits `files` on `branch` of the origin, signed by `name`.
    pub fn commit_by(&self, name: &str, branch: &str, files: &[(&str, &[u8])]) -> String {
        self.git
            .commit_signed(&self.origin, branch, files, "change", &signer(name))
            .unwrap()
            .as_str()
            .to_owned()
    }

    /// Adds the commits of `stream`, a `git fast-import` stream that makes the branch `plain` from
    /// a commit of `main`, to the origin's `main`, each made again signed by `ana`, with its time,
    /// on the one before it; gives the last.
    pub fn import(&self, stream: &str) -> String {
        let first = self.head("main");
        let mut child = self
            .git
            .command(&self.origin)
            .args(["fast-import", "--quiet"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        input.write_all(stream.as_bytes()).unwrap();
        drop(input);
        assert!(child.wait().unwrap().success());
        let range = format!("{first}..plain");
        let list = ["log", "--reverse", "--format=%T %ct", &range];
        let commits = self.git.run(&self.origin, &list).unwrap();
        let ana = signer("ana");
        let tip = commits.lines().fold(first, |parent, commit| {
            let (tree, time) = commit.split_once(' ').unwrap();
            let who = format!("F <f@example.com> {time} +0000");
            let headers = format!("tree {tree}\nparent {parent}\nauthor {who}\ncommitter {who}");
            let signature = ana.sign("git", format!("{headers}\n\nc").as_bytes());
            let folded = signature.unwrap().trim_end().replace('\n', "\n ");
            let signed = format!("{headers}\ngpgsig {folded}\n\nc");
            self.git
                .store(&self.origin, "commit", signed.as_bytes())
                .unwrap()
        });
        let update = ["update-ref", "refs/heads/main", &tip];
        let _ = self.git.run(&self.origin, &update).unwrap();
        self.imported.store(true, Ordering::Relaxed);
        tip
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
            ("LOCALAPPDATA", home.as_str()),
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
