//! A site made by `whisper init`, whose policy trusts the publisher `acme`, and packages beside it,
//! for the process tests of `whisper extension` (specs/020-extension-packages).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use testkit::git::Signer;
use testkit::packages::Package;

use crate::process::text;
use crate::serving::{OUT_OF_TIME, USED_UP};
use crate::site::{Sandbox, arg};
use crate::site_repository::assert_status;
use crate::type_list::conforms;

/// The key of the publisher `acme`.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn acme() -> Signer {
    Signer::new(7).unwrap()
}

/// The policy file that gives each of `publishers` their key.
pub fn publishers(publishers: &[(&str, &Signer)]) -> String {
    let mut text = "schema = 1\nkind = \"publishers\"\n".to_owned();
    for (name, signer) in publishers {
        let key = signer.key();
        let _ = write!(text, "\n[publishers.{name}]\nkeys = [\"{key}\"]\n");
    }
    text
}

/// The gallery of `acme`, of `version`, signed.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn gallery(version: &str) -> Package {
    let package = Package::theme("acme/gallery", version);
    package.signed(&acme()).unwrap()
}

/// Every file and folder below `top` with its bytes.
pub fn contents(top: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![top.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path.clone());
            }
            found.insert(path.clone(), fs::read(path).unwrap_or_default());
        }
    }
    found
}

/// The site, and where packages are.
pub struct Shop {
    sandbox: Sandbox,
}

#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
impl Shop {
    pub fn new() -> Self {
        let sandbox = Sandbox::new().unwrap();
        let output = sandbox
            .run(&["init", "--admin", "ana", "--no-theme", "site"], &[])
            .unwrap();
        assert_status(&output, 0);
        let shop = Self { sandbox };
        // Without a language, `whisper validate` has a notice.
        let toml = shop.site().join("site.toml");
        let text = fs::read_to_string(&toml).unwrap();
        fs::write(
            toml,
            text.replacen("[site]\n", "[site]\nlanguage = \"en\"\n", 1),
        )
        .unwrap();
        shop.trust(&publishers(&[("acme", &acme())]));
        shop
    }

    /// Makes `text` the policy file with the publishers.
    pub fn trust(&self, text: &str) {
        fs::write(self.site().join("policy/publishers.toml"), text).unwrap();
    }

    /// The folder in which the commands run.
    pub fn work(&self) -> PathBuf {
        self.sandbox.work()
    }

    /// The working copy of the site.
    pub fn site(&self) -> PathBuf {
        self.work().join("site").join("repository")
    }

    /// Where the gallery of `acme` is installed.
    pub fn installed(&self) -> PathBuf {
        self.site().join("extensions").join("acme").join("gallery")
    }

    /// `path` as the commands show it, which on some platforms differs from how it was given.
    pub fn shown(path: &Path) -> String {
        let path = path.canonicalize().unwrap().display().to_string();
        path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
    }

    /// Writes `package` to the folder `name` beside the site, in the place of what was there.
    pub fn offer(&self, name: &str, package: &Package) -> String {
        let folder = self.work().join(name);
        let _ = fs::remove_dir_all(&folder);
        package.write(&folder).unwrap();
        arg(&folder)
    }

    /// Runs `whisper extension args`, which must end with `status`.
    pub fn run(&self, args: &[&str], status: i32) -> (String, String) {
        let output = self.output(args);
        assert_status(&output, status);
        (text(&output.stdout), text(&output.stderr))
    }

    /// Runs `whisper extension test args`, which must end with `status`, and gives its standard
    /// output. As in `Serving::get_in_time`, it runs again, twice at most, if a call was over its time,
    /// also when it ended as it must: a step that expects nothing passes even then.
    pub fn tested(&self, args: &[&str], status: i32) -> String {
        let args = [&["test"], args].concat();
        let mut output = self.output(&args);
        for _ in 0..2 {
            let log = text(&output.stderr);
            if !log.contains(OUT_OF_TIME) && !log.contains(USED_UP) {
                break;
            }
            output = self.output(&args);
        }
        assert_status(&output, status);
        text(&output.stdout)
    }

    /// Runs `whisper extension args`.
    pub fn output(&self, args: &[&str]) -> Output {
        let args: Vec<&str> = std::iter::once("extension")
            .chain(args.iter().copied())
            .collect();
        self.whisper(&args, &[])
    }

    /// Runs `whisper args`.
    pub fn whisper(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        self.sandbox.run(args, env).unwrap()
    }

    /// The JSON report of `whisper extension args`, which must end with `status`, checked against
    /// its schema.
    pub fn report(&self, args: &[&str], status: i32) -> Value {
        let args: Vec<&str> = args.iter().copied().chain(["--format", "json"]).collect();
        let (report, errors) = self.run(&args, status);
        assert_eq!(errors, "");
        let report: Value = serde_json::from_str(&report).unwrap();
        check_report(&report);
        report
    }
}

/// Checks `report` against the part of the schema that its outcome names.
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]
pub fn check_report(report: &Value) {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../../docs/schemas/extension-report.schema.json"
    ))
    .unwrap();
    let part = match report["outcome"].as_str().unwrap() {
        "valid" => "valid",
        "refused" => "refused",
        "installed" | "replaced" | "unchanged" => "installed",
        "built" => "built",
        "written" => "written",
        _ => "sealed",
    };
    conforms(&schema, &schema["$defs"][part], report, "$");
}
