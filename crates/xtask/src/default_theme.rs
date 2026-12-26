//! `cargo xtask default-theme`: makes the package of the default theme from the starter of themes, which is
//! its only source, and checks the one that `whisper` holds
//! (specs/032-default-theme/contracts/whisper-cli.md, research R10, R11).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::commands::{Planned, Ran, failure, run_all};
use crate::runner::ToolRunner;
use crate::tools::NPM;

/// The folder of the package, with the public key of its publisher beside its files.
pub const DEFAULT_THEME: &str = "crates/whisper/default-theme";

/// The public key of the publisher, within [`DEFAULT_THEME`].
const PUBLISHER: &str = "publisher.pub";

/// The list of the package's files, which the publisher signs, and what the signature is called.
const LIST: &str = "files.sha256";
const SIGNATURE: &str = "files.sha256.sig";

/// The version of the package. A child theme names those that it works with, such as `^0.1`, so this changes with
/// what the package has, in the way of Semantic Versioning.
const VERSION: &str = "0.1.1";

/// The comment of a key that only stands in for the one of the project.
const THROWAWAY: &str = "throwaway";

/// The npm project whose installed packages, `assemblyscript` among them, the theme is built with.
const PACKAGES: &str = "crates/whisper/tests/fixtures/sdk/assemblyscript";

/// The project that is made, below [`PACKAGES`], so that Node.js finds the packages.
const PROJECT: &str = "target/default-theme";

/// What to do with the default theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultTheme {
    /// Make the package anew, for its publisher to sign.
    Build,
    /// Check the package that there is, as the merge gates do.
    Check,
}

/// Does `what` in the workspace at `root`, and says what was done and what is next.
///
/// # Errors
///
/// What went wrong. A package that was not made leaves the one that there is as it was.
pub fn default_theme_command<R: ToolRunner>(
    root: &Path,
    what: DefaultTheme,
    runner: &R,
) -> Result<String, String> {
    match what {
        DefaultTheme::Build => cleared(root)
            .map(|()| run_all(starting(root), root, runner))
            .and_then(|ran| succeeded(&ran))
            .and_then(|()| versioned(&root.join(PACKAGES).join(PROJECT).join("package.json")))
            .map(|()| run_all(building(), root, runner))
            .and_then(|ran| built(root, &ran)),
        DefaultTheme::Check => known(root)
            .map(|()| run_all(checking(), root, runner))
            .and_then(|ran| succeeded(&ran))
            .map(|()| "the default theme is what the starter gives, and is signed\n".to_owned()),
    }
}

/// Makes room for the project.
fn cleared(root: &Path) -> Result<(), String> {
    let project = root.join(PACKAGES).join(PROJECT);
    removed(&project)
        .and_then(|()| fs::create_dir_all(project.parent().unwrap_or(&project)))
        .map_err(|error| format!("{}: {error}", project.display()))
}

/// Removes the folder at `path`, if there is one.
fn removed(path: &Path) -> io::Result<()> {
    fs::remove_dir_all(path).or_else(|error| match error.kind() {
        io::ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    })
}

/// Gives the project of `manifest`, which has the version of a new one, that of the package.
fn versioned(manifest: &Path) -> Result<(), String> {
    fs::read_to_string(manifest)
        .and_then(|text| {
            let version = format!("\"version\": \"{VERSION}\"");
            fs::write(
                manifest,
                text.replacen("\"version\": \"0.1.0\"", &version, 1),
            )
        })
        .map_err(|error| format!("{}: {error}", manifest.display()))
}

/// The commands that make the project.
fn starting(root: &Path) -> Vec<Planned> {
    let project = format!("{PACKAGES}/{PROJECT}");
    let sdk = root.display().to_string();
    let npm = ["ci", "--no-audit", "--no-fund", "--prefix", PACKAGES];
    let new = [
        "new",
        &project,
        "--id",
        "whispercms/default",
        "--kind",
        "theme",
        "--language",
        "assemblyscript",
        "--sdk",
        &sdk,
    ];
    vec![planned(NPM, &npm), whisper(&new)]
}

/// The commands that make the package in the project.
fn building() -> Vec<Planned> {
    let project = format!("{PACKAGES}/{PROJECT}");
    let package = format!("{project}/package");
    vec![whisper(&["build", &project]), whisper(&["seal", &package])]
}

/// `whisper extension args`, as it is in the workspace.
fn whisper(args: &[&str]) -> Planned {
    let run = ["run", "--quiet", "--locked", "--package", "whisper", "--"];
    planned("cargo", &[&run, &["extension"][..], args].concat())
}

fn planned(program: &str, args: &[&str]) -> Planned {
    let args = args.iter().map(|&arg| arg.to_owned()).collect();
    Planned::new(program, args, program)
}

/// The tests that the merge gates run of the package.
fn checking() -> Vec<Planned> {
    let tests = "test(/^(default_theme_package|theme_starter)::/)";
    let args = ["nextest", "run", "--locked", "--package", "whisper", "-E"];
    vec![planned("cargo", &[&args, &[tests][..]].concat())]
}

/// Refuses a package without a key, or with one that only stands in for the project's.
fn known(root: &Path) -> Result<(), String> {
    let path = root.join(DEFAULT_THEME).join(PUBLISHER);
    let key = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    if key.split_whitespace().nth(2) == Some(THROWAWAY) {
        return Err(format!(
            "{DEFAULT_THEME} is signed with a throwaway key; sign it with the key of the project, \
             and put its public half into {DEFAULT_THEME}/{PUBLISHER}:\n  {}",
            signing()
        ));
    }
    Ok(())
}

/// The first of the commands that failed is what went wrong.
fn succeeded(ran: &[Ran]) -> Result<(), String> {
    let failed = ran.iter().find_map(|(command, result)| {
        failure(result).map(|output| format!("`{}` failed:\n{output}", command.command_line()))
    });
    failed.map_or(Ok(()), Err)
}

/// Puts the package that `ran` made in the place of the one that there is, unless they are the same.
fn built(root: &Path, ran: &[Ran]) -> Result<String, String> {
    succeeded(ran)?;
    let made = root.join(PACKAGES).join(PROJECT).join("package");
    let theme = root.join(DEFAULT_THEME);
    let files = files_of(&made)?;
    let mut before = files_of(&theme).unwrap_or_default();
    let key = before.remove(Path::new(PUBLISHER));
    let signed = before.remove(Path::new(SIGNATURE)).is_some();
    if before == files && signed {
        return Ok("the default theme is unchanged, and its signature stays\n".to_owned());
    }
    let key = key.map(|bytes| (PathBuf::from(PUBLISHER), bytes));
    let count = files.len();
    removed(&theme)
        .and_then(|()| write_all(&theme, files.into_iter().chain(key)))
        .map_err(|error| format!("{}: {error}", theme.display()))?;
    Ok(format!(
        "wrote {count} files to {DEFAULT_THEME}; its publisher signs them with\n  {}\n",
        signing()
    ))
}

/// The command with which the publisher signs.
fn signing() -> String {
    format!("ssh-keygen -Y sign -f KEY -n whispercms-extension {DEFAULT_THEME}/{LIST}")
}

/// Every file below `folder`: its path from there, and its bytes.
fn files_of(folder: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, String> {
    let mut found = BTreeMap::new();
    add_files(folder, folder, &mut found)
        .map(|()| found)
        .map_err(|error| format!("{}: {error}", folder.display()))
}

/// Adds every file below `next` to `found`, with its path from `folder`.
fn add_files(folder: &Path, next: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) -> io::Result<()> {
    fs::read_dir(next).and_then(|mut entries| {
        entries.try_for_each(|entry| {
            let path = entry.map(|entry| entry.path());
            path.and_then(|path| {
                if path.is_dir() {
                    return add_files(folder, &path, found);
                }
                fs::read(&path).map(|bytes| {
                    let inner = path.strip_prefix(folder).unwrap_or(&path);
                    found.insert(inner.to_path_buf(), bytes);
                })
            })
        })
    })
}

/// Writes `files` below `folder`.
fn write_all(folder: &Path, files: impl IntoIterator<Item = (PathBuf, Vec<u8>)>) -> io::Result<()> {
    files.into_iter().try_for_each(|(path, bytes)| {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap_or(folder)).and_then(|()| fs::write(path, bytes))
    })
}
