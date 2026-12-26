//! `whisper theme take`: copies files of the parent of a child theme into its project, all or none, and
//! overwrites nothing (specs/033-child-themes/contracts/whisper-cli.md).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use application::telemetry::Metrics;
use application::themes::taken;
use domain::extension::PackagePath;
use serde_json::json;

use crate::cli::ThemeTakeArgs;
use crate::extension::report::{Done, Refusal, finish};
use crate::parent::{FILES, project};
use crate::report::ExitStatus;

/// `whisper theme take`.
pub fn run(args: &ThemeTakeArgs, metrics: &impl Metrics) -> ExitStatus {
    finish(args.format, take(args, metrics))
}

/// Copies the files.
fn take(args: &ThemeTakeArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let (child, found) = project(&args.project, &args.parent, metrics)?;
    let files = taken(FILES, &found.parts, &args.files).map_err(Refusal::of_taking)?;
    write(child.folder(), &files)?;
    let mut text = found.line();
    for path in files.keys() {
        let _ = writeln!(text, "took       {path}");
    }
    Ok(Done {
        text,
        outcome: "taken",
        fields: json!({
            "parent": found.json(),
            "files": files.keys().map(ToString::to_string).collect::<Vec<_>>(),
        }),
    })
}

/// Writes `files` in `project`, none of which may be there. If one cannot be written, none is left.
fn write(project: &Path, files: &BTreeMap<PackagePath, Vec<u8>>) -> Result<(), Refusal> {
    let place = |path: &PackagePath| {
        let parts = path.as_str().split('/');
        parts.fold(project.to_path_buf(), |all, part| all.join(part))
    };
    let mut paths = files.keys();
    if let Some(path) = paths.find(|path| fs::symlink_metadata(place(path)).is_ok()) {
        let message = format!("the project has `{path}` already; nothing was written");
        return Err(Refusal::new(ExitStatus::Failure, "already-there", message));
    }
    let mut written = Vec::new();
    let result = files.iter().try_for_each(|(path, bytes)| {
        put(&place(path), bytes, &mut written).map_err(|error| {
            let message = format!("`{path}` cannot be written, and nothing was: {error}");
            Refusal::new(ExitStatus::CannotCreate, "cannot-write", message)
        })
    });
    if result.is_err() {
        for place in written {
            let _ = fs::remove_file(place);
        }
    }
    result
}

/// Writes `bytes` at `place`, where nothing may be, and adds that to what is `written`.
fn put(place: &Path, bytes: &[u8], written: &mut Vec<PathBuf>) -> io::Result<()> {
    place
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| File::create_new(place))
        .and_then(|mut file| {
            written.push(place.to_path_buf());
            file.write_all(bytes)
        })
}
