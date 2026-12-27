//! `whisper extension new`: writes the project of a new plugin or theme from the starter of its
//! language (specs/024-extension-sdk/contracts/whisper-cli.md, research R15,
//! specs/025-theme-runtime FR-027).

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use application::extensions::starter::{StarterError, child_files, files};
use application::telemetry::Metrics;
use domain::extension::ExtensionKind;
use domain::extension::project::Language;
use domain::extension::starter::{SdkSource, StarterFile, StarterSpec};
use domain::policy::ExtensionId;
use serde_json::json;

use super::report::{Done, Refusal};
use crate::cli::{ExtensionNewArgs, StarterKind, StarterLanguage};
use crate::instance::current_directory;
use crate::parent::{self, Found};
use crate::report::ExitStatus;

/// How `--sdk` names a tag or a commit of the repository.
const GIT: &str = "git:";

/// The templates, embedded in `whisper`: each kind, language, path, and text.
const TEMPLATES: [(ExtensionKind, Language, &str, &str); 24] = [
    (
        ExtensionKind::Plugin,
        Language::Rust,
        "Cargo.toml",
        include_str!("../../starters/rust/Cargo.toml"),
    ),
    (
        ExtensionKind::Plugin,
        Language::Rust,
        "src/lib.rs",
        include_str!("../../starters/rust/src/lib.rs"),
    ),
    (
        ExtensionKind::Plugin,
        Language::Rust,
        "tests/hello.toml",
        include_str!("../../starters/rust/tests/hello.toml"),
    ),
    (
        ExtensionKind::Plugin,
        Language::Rust,
        "tests/notice.toml",
        include_str!("../../starters/rust/tests/notice.toml"),
    ),
    (
        ExtensionKind::Plugin,
        Language::Rust,
        "tests/hello.rs",
        include_str!("../../starters/rust/tests/hello.rs"),
    ),
    (
        ExtensionKind::Plugin,
        Language::Rust,
        "README.md",
        include_str!("../../starters/rust/README.md"),
    ),
    (
        ExtensionKind::Plugin,
        Language::Rust,
        ".gitignore",
        include_str!("../../starters/rust/.gitignore"),
    ),
    (
        ExtensionKind::Plugin,
        Language::AssemblyScript,
        "package.json",
        include_str!("../../starters/assemblyscript/package.json"),
    ),
    (
        ExtensionKind::Plugin,
        Language::AssemblyScript,
        "assembly/index.ts",
        include_str!("../../starters/assemblyscript/assembly/index.ts"),
    ),
    (
        ExtensionKind::Plugin,
        Language::AssemblyScript,
        "assembly/tsconfig.json",
        include_str!("../../starters/assemblyscript/assembly/tsconfig.json"),
    ),
    (
        ExtensionKind::Plugin,
        Language::AssemblyScript,
        "tests/hello.toml",
        include_str!("../../starters/assemblyscript/tests/hello.toml"),
    ),
    (
        ExtensionKind::Plugin,
        Language::AssemblyScript,
        "tests/notice.toml",
        include_str!("../../starters/assemblyscript/tests/notice.toml"),
    ),
    (
        ExtensionKind::Plugin,
        Language::AssemblyScript,
        "README.md",
        include_str!("../../starters/assemblyscript/README.md"),
    ),
    (
        ExtensionKind::Plugin,
        Language::AssemblyScript,
        ".gitignore",
        include_str!("../../starters/assemblyscript/.gitignore"),
    ),
    (
        ExtensionKind::Theme,
        Language::Rust,
        "Cargo.toml",
        include_str!("../../starters/rust-theme/Cargo.toml"),
    ),
    (
        ExtensionKind::Theme,
        Language::Rust,
        "src/lib.rs",
        include_str!("../../starters/rust-theme/src/lib.rs"),
    ),
    (
        ExtensionKind::Theme,
        Language::Rust,
        "tests/pages.rs",
        include_str!("../../starters/rust-theme/tests/pages.rs"),
    ),
    (
        ExtensionKind::Theme,
        Language::Rust,
        "README.md",
        include_str!("../../starters/rust-theme/README.md"),
    ),
    (
        ExtensionKind::Theme,
        Language::Rust,
        ".gitignore",
        include_str!("../../starters/rust/.gitignore"),
    ),
    (
        ExtensionKind::Theme,
        Language::AssemblyScript,
        "package.json",
        include_str!("../../starters/assemblyscript-theme/package.json"),
    ),
    (
        ExtensionKind::Theme,
        Language::AssemblyScript,
        "assembly/index.ts",
        include_str!("../../starters/assemblyscript-theme/assembly/index.ts"),
    ),
    (
        ExtensionKind::Theme,
        Language::AssemblyScript,
        "assembly/tsconfig.json",
        include_str!("../../starters/assemblyscript/assembly/tsconfig.json"),
    ),
    (
        ExtensionKind::Theme,
        Language::AssemblyScript,
        "README.md",
        include_str!("../../starters/assemblyscript-theme/README.md"),
    ),
    (
        ExtensionKind::Theme,
        Language::AssemblyScript,
        ".gitignore",
        include_str!("../../starters/assemblyscript/.gitignore"),
    ),
];

/// The templates of a plugin that provides media: each language, path, and text.
const MEDIA: [(Language, &str, &str); 11] = [
    (
        Language::Rust,
        "Cargo.toml",
        include_str!("../../starters/rust-media/Cargo.toml"),
    ),
    (
        Language::Rust,
        "src/lib.rs",
        include_str!("../../starters/rust-media/src/lib.rs"),
    ),
    (
        Language::Rust,
        "tests/media.toml",
        include_str!("../../starters/rust-media/tests/media.toml"),
    ),
    (
        Language::Rust,
        "README.md",
        include_str!("../../starters/rust-media/README.md"),
    ),
    (
        Language::Rust,
        ".gitignore",
        include_str!("../../starters/rust/.gitignore"),
    ),
    (
        Language::AssemblyScript,
        "package.json",
        include_str!("../../starters/assemblyscript-media/package.json"),
    ),
    (
        Language::AssemblyScript,
        "assembly/index.ts",
        include_str!("../../starters/assemblyscript-media/assembly/index.ts"),
    ),
    (
        Language::AssemblyScript,
        "assembly/tsconfig.json",
        include_str!("../../starters/assemblyscript/assembly/tsconfig.json"),
    ),
    (
        Language::AssemblyScript,
        "tests/media.toml",
        include_str!("../../starters/assemblyscript-media/tests/media.toml"),
    ),
    (
        Language::AssemblyScript,
        "README.md",
        include_str!("../../starters/assemblyscript-media/README.md"),
    ),
    (
        Language::AssemblyScript,
        ".gitignore",
        include_str!("../../starters/assemblyscript/.gitignore"),
    ),
];

/// The templates that a theme has in every language: each path and text.
const THEME: [(&str, &str); 66] = [
    (
        "templates/layout.html",
        include_str!("../../starters/theme/templates/layout.html"),
    ),
    (
        "templates/index.html",
        include_str!("../../starters/theme/templates/index.html"),
    ),
    (
        "templates/home.html",
        include_str!("../../starters/theme/templates/home.html"),
    ),
    (
        "templates/archive.html",
        include_str!("../../starters/theme/templates/archive.html"),
    ),
    (
        "templates/search.html",
        include_str!("../../starters/theme/templates/search.html"),
    ),
    (
        "templates/404.html",
        include_str!("../../starters/theme/templates/404.html"),
    ),
    (
        "templates/single.html",
        include_str!("../../starters/theme/templates/single.html"),
    ),
    (
        "templates/page.html",
        include_str!("../../starters/theme/templates/page.html"),
    ),
    (
        "templates/landing.html",
        include_str!("../../starters/theme/templates/landing.html"),
    ),
    (
        "templates/parts/say.html",
        include_str!("../../starters/theme/templates/parts/say.html"),
    ),
    (
        "templates/parts/words.html",
        include_str!("../../starters/theme/templates/parts/words.html"),
    ),
    (
        "templates/parts/above.html",
        include_str!("../../starters/theme/templates/parts/above.html"),
    ),
    (
        "templates/parts/below.html",
        include_str!("../../starters/theme/templates/parts/below.html"),
    ),
    (
        "templates/parts/date.html",
        include_str!("../../starters/theme/templates/parts/date.html"),
    ),
    (
        "templates/parts/entry.html",
        include_str!("../../starters/theme/templates/parts/entry.html"),
    ),
    (
        "templates/parts/list.html",
        include_str!("../../starters/theme/templates/parts/list.html"),
    ),
    (
        "templates/parts/pages.html",
        include_str!("../../starters/theme/templates/parts/pages.html"),
    ),
    (
        "templates/parts/item.html",
        include_str!("../../starters/theme/templates/parts/item.html"),
    ),
    (
        "templates/parts/media.html",
        include_str!("../../starters/theme/templates/parts/media.html"),
    ),
    (
        "templates/parts/sort.html",
        include_str!("../../starters/theme/templates/parts/sort.html"),
    ),
    (
        "templates/parts/missing.html",
        include_str!("../../starters/theme/templates/parts/missing.html"),
    ),
    (
        "templates/parts/menu.html",
        include_str!("../../starters/theme/templates/parts/menu.html"),
    ),
    (
        "templates/parts/footer-menu.html",
        include_str!("../../starters/theme/templates/parts/footer-menu.html"),
    ),
    (
        "templates/parts/footer.html",
        include_str!("../../starters/theme/templates/parts/footer.html"),
    ),
    (
        "templates/parts/sidebar.html",
        include_str!("../../starters/theme/templates/parts/sidebar.html"),
    ),
    (
        "templates/parts/widget.html",
        include_str!("../../starters/theme/templates/parts/widget.html"),
    ),
    (
        "templates/parts/widgets/recent-posts.html",
        include_str!("../../starters/theme/templates/parts/widgets/recent-posts.html"),
    ),
    (
        "templates/parts/widgets/categories.html",
        include_str!("../../starters/theme/templates/parts/widgets/categories.html"),
    ),
    (
        "templates/parts/widgets/tag-cloud.html",
        include_str!("../../starters/theme/templates/parts/widgets/tag-cloud.html"),
    ),
    (
        "templates/parts/widgets/search.html",
        include_str!("../../starters/theme/templates/parts/widgets/search.html"),
    ),
    (
        "templates/parts/widgets/archives.html",
        include_str!("../../starters/theme/templates/parts/widgets/archives.html"),
    ),
    (
        "templates/parts/widgets/menu.html",
        include_str!("../../starters/theme/templates/parts/widgets/menu.html"),
    ),
    (
        "templates/parts/widgets/html.html",
        include_str!("../../starters/theme/templates/parts/widgets/html.html"),
    ),
    (
        "assets/site.css",
        include_str!("../../starters/theme/assets/site.css"),
    ),
    (
        "assets/mode.js",
        include_str!("../../starters/theme/assets/mode.js"),
    ),
    (
        "tests/pages.toml",
        include_str!("../../starters/theme/tests/pages.toml"),
    ),
    (
        "tests/site/site.toml",
        include_str!("../../starters/theme/tests/site/site.toml"),
    ),
    (
        "tests/site/media/boat.svg",
        include_str!("../../starters/theme/tests/site/media/boat.svg"),
    ),
    (
        "tests/site/media/tides.csv",
        include_str!("../../starters/theme/tests/site/media/tides.csv"),
    ),
    (
        "tests/site/content/posts/first.md",
        include_str!("../../starters/theme/tests/site/content/posts/first.md"),
    ),
    (
        "tests/site/content/posts/second.md",
        include_str!("../../starters/theme/tests/site/content/posts/second.md"),
    ),
    (
        "tests/site/content/posts/third.md",
        include_str!("../../starters/theme/tests/site/content/posts/third.md"),
    ),
    (
        "tests/site/content/posts/long-title.md",
        include_str!("../../starters/theme/tests/site/content/posts/long-title.md"),
    ),
    (
        "tests/site/content/posts/a-hundred-tags.md",
        include_str!("../../starters/theme/tests/site/content/posts/a-hundred-tags.md"),
    ),
    (
        "tests/site/content/posts/wide.md",
        include_str!("../../starters/theme/tests/site/content/posts/wide.md"),
    ),
    (
        "tests/site/content/posts/right-to-left.md",
        include_str!("../../starters/theme/tests/site/content/posts/right-to-left.md"),
    ),
    (
        "tests/site/content/pages/about.md",
        include_str!("../../starters/theme/tests/site/content/pages/about.md"),
    ),
    (
        "tests/site/content/pages/team.md",
        include_str!("../../starters/theme/tests/site/content/pages/team.md"),
    ),
    (
        "tests/site/content/pages/sail-with-us.md",
        include_str!("../../starters/theme/tests/site/content/pages/sail-with-us.md"),
    ),
    (
        "tests/site/content/recipes/soup.md",
        include_str!("../../starters/theme/tests/site/content/recipes/soup.md"),
    ),
    (
        "tests/site/content/taxonomies/categories.toml",
        include_str!("../../starters/theme/tests/site/content/taxonomies/categories.toml"),
    ),
    (
        "tests/front-page.toml",
        include_str!("../../starters/theme/tests/front-page.toml"),
    ),
    (
        "tests/front-page/site.toml",
        include_str!("../../starters/theme/tests/front-page/site.toml"),
    ),
    (
        "tests/front-page/content/pages/welcome.md",
        include_str!("../../starters/theme/tests/front-page/content/pages/welcome.md"),
    ),
    (
        "tests/front-page/content/pages/news.md",
        include_str!("../../starters/theme/tests/front-page/content/pages/news.md"),
    ),
    (
        "tests/front-page/content/posts/older.md",
        include_str!("../../starters/theme/tests/front-page/content/posts/older.md"),
    ),
    (
        "tests/front-page/content/posts/newer.md",
        include_str!("../../starters/theme/tests/front-page/content/posts/newer.md"),
    ),
    (
        "tests/menus.toml",
        include_str!("../../starters/theme/tests/menus.toml"),
    ),
    (
        "tests/menus/site.toml",
        include_str!("../../starters/theme/tests/menus/site.toml"),
    ),
    (
        "tests/menus/content/pages/about.md",
        include_str!("../../starters/theme/tests/menus/content/pages/about.md"),
    ),
    (
        "tests/menus/content/pages/team.md",
        include_str!("../../starters/theme/tests/menus/content/pages/team.md"),
    ),
    (
        "tests/menus/content/pages/plans.md",
        include_str!("../../starters/theme/tests/menus/content/pages/plans.md"),
    ),
    (
        "tests/widgets.toml",
        include_str!("../../starters/theme/tests/widgets.toml"),
    ),
    (
        "tests/widgets/site.toml",
        include_str!("../../starters/theme/tests/widgets/site.toml"),
    ),
    (
        "tests/widgets/content/posts/a-boat.md",
        include_str!("../../starters/theme/tests/widgets/content/posts/a-boat.md"),
    ),
    (
        "tests/widgets/content/taxonomies/categories.toml",
        include_str!("../../starters/theme/tests/widgets/content/taxonomies/categories.toml"),
    ),
];

/// The templates of a child theme: each path and text.
const CHILD: [(&str, &str); 7] = [
    (
        "extension.toml",
        include_str!("../../starters/child/extension.toml"),
    ),
    (
        "tests/pages.toml",
        include_str!("../../starters/child/tests/pages.toml"),
    ),
    (
        "tests/site/site.toml",
        include_str!("../../starters/child/tests/site/site.toml"),
    ),
    (
        "tests/site/content/posts/first.md",
        include_str!("../../starters/child/tests/site/content/posts/first.md"),
    ),
    (
        "tests/site/content/pages/about.md",
        include_str!("../../starters/child/tests/site/content/pages/about.md"),
    ),
    ("README.md", include_str!("../../starters/child/README.md")),
    (
        ".gitignore",
        include_str!("../../starters/child/.gitignore"),
    ),
];

/// The template of `path` in the project of a child theme.
fn child_template(path: &str) -> Option<&'static str> {
    let found = CHILD.iter().find(|(at, _)| *at == path);
    found.map(|(_, text)| *text)
}

/// The template of `path` in the project that `spec` describes.
fn template(spec: &StarterSpec, path: &str) -> Option<&'static str> {
    let (kind, language) = (spec.kind, spec.language);
    if spec.media {
        let mut all = MEDIA.iter();
        let found = all.find(|(by, at, _)| *by == language && *at == path);
        return found.map(|(_, _, text)| *text);
    }
    let own = TEMPLATES
        .iter()
        .filter(|(of, by, _, _)| *of == kind && *by == language)
        .map(|(_, _, at, text)| (*at, *text));
    let shared = THEME.into_iter().filter(|_| kind == ExtensionKind::Theme);
    own.chain(shared)
        .find(|(at, _)| *at == path)
        .map(|(_, text)| text)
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
pub fn run(args: &ExtensionNewArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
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
    let folder = current_directory().join(&args.folder);
    let language = match (args.language, &args.parent) {
        (_, Some(parent)) => {
            let parent = parent::given(parent, args.site.as_deref(), metrics)?;
            return child(&id, &parent, &folder);
        }
        (Some(StarterLanguage::Assemblyscript), _) => Language::AssemblyScript,
        // One of the two is always given.
        _ => Language::Rust,
    };
    let kind = match args.kind {
        StarterKind::Plugin => ExtensionKind::Plugin,
        StarterKind::Theme => ExtensionKind::Theme,
    };
    if args.media && kind == ExtensionKind::Theme {
        let message = "--media: a theme provides no media; leave out --kind theme";
        return Err(Refusal::new(
            ExitStatus::Usage,
            "invalid-value",
            message.to_owned(),
        ));
    }
    let sdk = sdk(args.sdk.as_deref())?;
    let spec = StarterSpec {
        kind,
        language,
        id,
        sdk,
        media: args.media,
    };
    let made = written(&folder, files(&spec, template))?;
    Ok(Done {
        text: text(&spec, &folder, &made),
        outcome: "written",
        fields: json!({
            "folder": folder.display().to_string(),
            "id": spec.id.to_string(),
            "kind": kind.as_str(),
            "language": language.as_str(),
            "parent": null,
            "files": made.iter().map(|file| file.path).collect::<Vec<_>>(),
        }),
    })
}

/// Writes the project of the child `id` of the `parent` that was found in `folder`.
fn child(id: &ExtensionId, parent: &Found, folder: &Path) -> Result<Done, Refusal> {
    let of = parent.parts.manifest();
    if of.kind != ExtensionKind::Theme || of.parent.is_some() {
        let (reason, says) = if of.kind == ExtensionKind::Theme {
            (
                "parent-has-parent",
                "has a parent itself; name a theme that has none",
            )
        } else {
            ("parent-not-a-theme", "is a plugin; name a theme")
        };
        let message = format!("{} {says}", of.id());
        return Err(Refusal::new(ExitStatus::InvalidInput, reason, message));
    }
    let made = child_files(id, (of.id(), &of.version), child_template);
    let made = written(folder, made)?;
    let what = format!("child theme {id}");
    let first = ["whisper theme parts"];
    Ok(Done {
        text: report(&what, folder, &made, &first) + &parent.line(),
        outcome: "written",
        fields: json!({
            "folder": folder.display().to_string(),
            "id": id.to_string(),
            "kind": of.kind.as_str(),
            "language": null,
            "parent": parent.json(),
            "files": made.iter().map(|file| file.path).collect::<Vec<_>>(),
        }),
    })
}

/// Writes the files that were `made` in `folder`, and gives them.
fn written(
    folder: &Path,
    made: Result<Vec<StarterFile>, StarterError>,
) -> Result<Vec<StarterFile>, Refusal> {
    made.map_err(NotWritten::Starter)
        .and_then(|made| write(folder, &made).map(|()| made).map_err(NotWritten::Io))
        .map_err(|error| not_written(folder, &error))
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
    let first: &[&str] = match spec.language {
        Language::Rust => &[],
        Language::AssemblyScript => &["npm install"],
    };
    let what = format!("{} {}, in {language}", spec.kind.as_str(), spec.id);
    report(&what, folder, made, first)
}

/// The same, for `what` was written, with the commands to run `first`.
fn report(what: &str, folder: &Path, made: &[StarterFile], first: &[&str]) -> String {
    let mut text = format!("wrote the {what}, in {}:\n", folder.display());
    for file in made {
        let _ = writeln!(text, "  {}", file.path);
    }
    let _ = writeln!(text, "next:\n  cd {}", folder.display());
    let next = [
        "whisper extension build",
        "whisper extension test",
        "whisper extension seal package",
        "ssh-keygen -Y sign -f ~/.ssh/your-key -n whispercms-extension package/files.sha256",
        "whisper extension validate package",
        "whisper extension install package --site path/to/site",
    ];
    for line in first.iter().chain(&next) {
        let _ = writeln!(text, "  {line}");
    }
    text
}
