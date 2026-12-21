//! `whisper extension new`: writes a new plugin project from the starter of its language
//! (specs/024-extension-sdk/contracts/whisper-cli.md, research R15).

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use application::extensions::starter::{StarterError, files};
use domain::extension::project::Language;
use domain::extension::starter::{SdkSource, StarterFile, StarterSpec};
use domain::policy::ExtensionId;
use serde_json::json;

use super::report::{Done, Refusal};
use crate::cli::{ExtensionNewArgs, StarterLanguage};
use crate::instance::current_directory;
use crate::report::ExitStatus;

/// How `--sdk` names a tag or a commit of the repository.
const GIT: &str = "git:";

/// The templates, embedded in `whisper`: each language, path, and text.
const TEMPLATES: [(Language, &str, &str); 12] = [
    (
        Language::Rust,
        "Cargo.toml",
        include_str!("../../starters/rust/Cargo.toml"),
    ),
    (
        Language::Rust,
        "src/lib.rs",
        include_str!("../../starters/rust/src/lib.rs"),
    ),
    (
        Language::Rust,
        "tests/hello.toml",
        include_str!("../../starters/rust/tests/hello.toml"),
    ),
    (
        Language::Rust,
        "tests/hello.rs",
        include_str!("../../starters/rust/tests/hello.rs"),
    ),
    (
        Language::Rust,
        "README.md",
        include_str!("../../starters/rust/README.md"),
    ),
    (
        Language::Rust,
        ".gitignore",
        include_str!("../../starters/rust/.gitignore"),
    ),
    (
        Language::AssemblyScript,
        "package.json",
        include_str!("../../starters/assemblyscript/package.json"),
    ),
    (
        Language::AssemblyScript,
        "assembly/index.ts",
        include_str!("../../starters/assemblyscript/assembly/index.ts"),
    ),
    (
        Language::AssemblyScript,
        "assembly/tsconfig.json",
        include_str!("../../starters/assemblyscript/assembly/tsconfig.json"),
    ),
    (
        Language::AssemblyScript,
        "tests/hello.toml",
        include_str!("../../starters/assemblyscript/tests/hello.toml"),
    ),
    (
        Language::AssemblyScript,
        "README.md",
        include_str!("../../starters/assemblyscript/README.md"),
    ),
    (
        Language::AssemblyScript,
        ".gitignore",
        include_str!("../../starters/assemblyscript/.gitignore"),
    ),
];

/// The template of `path` in a project in `language`.
fn template(language: Language, path: &str) -> Option<&'static str> {
    TEMPLATES
        .iter()
        .find(|(of, at, _)| *of == language && *at == path)
        .map(|&(_, _, text)| text)
}

/// Why nothing was written.
#[derive(Debug, thiserror::Error)]
enum NotWritten {
    /// The templates are at fault.
    #[error(transparent)]
    Starter(StarterError),
    /// The file system refused, or the folder is not empty.
    #[error(transparent)]
    Io(io::Error),
}

/// Writes the project.
pub fn run(args: &ExtensionNewArgs) -> Result<Done, Refusal> {
    let id = ExtensionId::parse(&args.id).map_err(|error| {
        Refusal::new(
            ExitStatus::Usage,
            "invalid-value",
            format!(
                "--id {}: {error}; give it as publisher/name, such as acme/seo",
                args.id
            ),
        )
    })?;
    let language = match args.language {
        StarterLanguage::Rust => Language::Rust,
        StarterLanguage::Assemblyscript => Language::AssemblyScript,
    };
    let sdk = sdk(args.sdk.as_deref())?;
    let spec = StarterSpec { language, id, sdk };
    let folder = current_directory().join(&args.folder);
    let made = files(&spec, template)
        .map_err(NotWritten::Starter)
        .and_then(|made| write(&folder, &made).map(|()| made).map_err(NotWritten::Io))
        .map_err(|error| not_written(&folder, &error))?;
    Ok(Done {
        text: text(&spec, &folder, &made),
        outcome: "written",
        fields: json!({
            "folder": folder.display().to_string(),
            "id": spec.id.to_string(),
            "language": language.as_str(),
            "files": made.iter().map(|file| file.path).collect::<Vec<_>>(),
        }),
    })
}

/// The SDK that `--sdk` names: by default the tag of this version.
fn sdk(source: Option<&str>) -> Result<SdkSource, Refusal> {
    let default = format!("{GIT}v{}", env!("CARGO_PKG_VERSION"));
    let source = source.unwrap_or(&default);
    match source.strip_prefix(GIT) {
        Some("") => Err(Refusal::new(
            ExitStatus::Usage,
            "invalid-value",
            format!("--sdk {source}: name a tag or a commit after `{GIT}`, such as {default}"),
        )),
        Some(tag) => Ok(SdkSource::Git {
            tag: tag.to_owned(),
        }),
        None => Ok(SdkSource::Path(
            current_directory().join(source).display().to_string(),
        )),
    }
}

/// The refusal of a project that was not written: nothing of it is left.
fn not_written(folder: &Path, error: &NotWritten) -> Refusal {
    let (reason, message) = match error {
        NotWritten::Io(io) if io.kind() == io::ErrorKind::DirectoryNotEmpty => (
            "not-empty",
            "the folder is not empty; give a new folder, or an empty one".to_owned(),
        ),
        _ => (
            "cannot-write",
            format!("the project cannot be written, and nothing of it is left: {error}"),
        ),
    };
    Refusal::new(
        ExitStatus::CannotCreate,
        reason,
        format!("{}: {message}", folder.display()),
    )
}

/// Writes `made` into `folder`, which must not exist or must be empty: all of it, or nothing.
///
/// The files are written in a new folder beside it first, and moved into it once all are written.
/// That folder is new, so removing it removes what was written, and nothing else.
fn write(folder: &Path, made: &[StarterFile]) -> io::Result<()> {
    let staging = staging(folder);
    let written = free(folder)
        .and_then(|()| fs::create_dir_all(&staging))
        .and_then(|()| made.iter().try_for_each(|file| put(&staging, file)))
        .and_then(|()| fs::create_dir_all(folder))
        .and_then(|()| fs::read_dir(&staging))
        .and_then(|mut entries| {
            entries.try_for_each(|entry| {
                entry.and_then(|entry| fs::rename(entry.path(), folder.join(entry.file_name())))
            })
        });
    let _ = fs::remove_dir_all(&staging);
    written
}

/// A new folder beside `folder`, to write in first.
fn staging(folder: &Path) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    folder.with_file_name(format!(
        ".{name}.whisper-new-{}-{nanos}",
        std::process::id()
    ))
}

/// Whether `folder` is free: not there, or an empty folder.
fn free(folder: &Path) -> io::Result<()> {
    match fs::read_dir(folder) {
        Ok(mut entries) => entries.next().map_or(Ok(()), |_| {
            Err(io::Error::from(io::ErrorKind::DirectoryNotEmpty))
        }),
        // One arm, not two: below a file, only some platforms say anything but "not found".
        Err(error) => Some(error)
            .filter(|error| error.kind() != io::ErrorKind::NotFound)
            .map_or(Ok(()), Err),
    }
}

/// Writes `file` in `staging`, with the folders it is in.
fn put(staging: &Path, file: &StarterFile) -> io::Result<()> {
    let path = staging.join(file.path);
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&path, &file.text))
}

/// The report for people: what was written, and what to run next.
fn text(spec: &StarterSpec, folder: &Path, made: &[StarterFile]) -> String {
    let language = match spec.language {
        Language::Rust => "Rust",
        Language::AssemblyScript => "AssemblyScript",
    };
    let mut text = format!(
        "wrote the plugin {}, in {language}, in {}:\n",
        spec.id,
        folder.display()
    );
    for file in made {
        let _ = writeln!(text, "  {}", file.path);
    }
    let _ = writeln!(text, "next:\n  cd {}", folder.display());
    let mut next = Vec::new();
    if spec.language == Language::AssemblyScript {
        next.push("npm install");
    }
    next.extend([
        "whisper extension build",
        "whisper extension test",
        "whisper extension seal package",
        "ssh-keygen -Y sign -f ~/.ssh/your-key -n whispercms-extension package/files.sha256",
        "whisper extension validate package",
        "whisper extension install package --site path/to/site",
    ]);
    for line in next {
        let _ = writeln!(text, "  {line}");
    }
    text
}
