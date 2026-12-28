//! `whisper rebuild-index`: rebuild the site's content index from the checked-out commit
//! (specs/010-content-index/contracts/whisper-cli.md).

use std::fmt::Write as _;
use std::io::{self, Write};

use adapter_config::{DocumentFrontMatter, TomlFiles};
use adapter_git::GixRepositories;
use adapter_index::{SiteIndex, SiteIndexes};
use adapter_markup::Markdown;
use adapter_policy::CedarEngine;
use application::configuration::{Invalid, load};
use application::content::Formats;
use application::index::{IndexBuild, IndexError, RebuildError, Rebuilt, rebuild_index};
use application::media::{UnusableSource, unusable};
use application::policy::load_policy;
use application::repository::SiteRepositories;
use application::telemetry::Metrics;

use crate::cli::{RebuildIndexArgs, ReportFormat};
use crate::component;
use crate::instance::{current_directory, overrides, settings_location};
use crate::library;
use crate::report::ExitStatus;
use crate::repository::git_status;
use crate::validate::{files_json, report_invalid};

/// `whisper rebuild-index`.
pub fn run(args: &RebuildIndexArgs, metrics: &impl Metrics) -> ExitStatus {
    let base = current_directory();
    let location = match settings_location(args.instance.settings.as_deref(), &base) {
        Ok(location) => location,
        Err(error) => return crate::fail(&error, ExitStatus::Usage),
    };
    let loaded = match load(
        &TomlFiles,
        metrics,
        &location,
        &overrides(&args.instance, base),
    ) {
        Ok(loaded) => loaded,
        Err(invalid) => return refuse_invalid(args.format, &invalid, "configuration"),
    };
    let directory = loaded.settings.site_directory();
    let path = directory.repository();
    let repository = match GixRepositories::default().open(&path) {
        Ok(Some(repository)) => repository,
        Ok(None) => return refuse(args.format, &RebuildError::NoRepository),
        Err(error) => return refuse(args.format, &RebuildError::from(error)),
    };
    let policy = match load_policy(&TomlFiles, &CedarEngine, metrics, &path) {
        Ok(policy) => policy,
        Err(invalid) => return refuse_invalid(args.format, &invalid, "policy"),
    };
    let indexes = SiteIndexes::new(directory.index());
    let store = match beside(&indexes) {
        Ok(store) => store,
        Err(error) => return refuse(args.format, &RebuildError::from(error)),
    };
    let offered = component::of_site((&path, &loaded.site), Some(&policy.set), metrics);
    let rebuilt = rebuild_index(
        &repository,
        &TomlFiles,
        Formats {
            front_matter: &DocumentFrontMatter,
            markup: &Markdown,
        },
        &store,
        metrics,
        offered.rules(&loaded.site),
        Some(&policy.set),
    );
    let rebuilt = rebuilt.and_then(|rebuilt| {
        let taken = indexes.take(&store).map(|()| rebuilt);
        taken.map_err(RebuildError::from)
    });
    // The former one, or the new one if there was an error. What stays is removed the next time.
    drop(store);
    drop(indexes.tidy());
    match rebuilt {
        Ok(rebuilt) => {
            let unusable = unusable(&offered.library, &rebuilt.build.from_library);
            print(&match args.format {
                ReportFormat::Human => human(&rebuilt, &unusable),
                ReportFormat::Json => format!("{}\n", built_json(&rebuilt, &unusable)),
            });
            ExitStatus::Success
        }
        Err(RebuildError::Invalid(invalid)) => refuse_invalid(args.format, &invalid, "content"),
        Err(error) => refuse(args.format, &error),
    }
}

/// A new index among `indexes`, which has the sitemap of the present one: that is good for as long as the content is the
/// same.
fn beside(indexes: &SiteIndexes) -> Result<SiteIndex, IndexError> {
    let present = indexes.present().ok().flatten();
    let copied = present.and_then(|present| indexes.beside(Some(&present)).ok());
    copied.map_or_else(|| indexes.beside(None), Ok)
}

/// The exit status of each kind of refusal (contracts/whisper-cli.md); any other is 1.
const STATUSES: [(&str, ExitStatus); 8] = [
    ("no_repository", ExitStatus::NoInput),
    ("nothing_checked_out", ExitStatus::InvalidInput),
    ("unfinished_update", ExitStatus::InvalidInput),
    ("unverified", ExitStatus::InvalidInput),
    ("uncommitted", ExitStatus::InvalidInput),
    ("invalid", ExitStatus::InvalidConfiguration),
    ("in_use", ExitStatus::TemporaryFailure),
    ("unwritable", ExitStatus::CannotCreate),
];

/// The exit status of `error`: a repository's error as `whisper pull` gives it.
pub fn rebuild_status(error: &RebuildError) -> ExitStatus {
    match error {
        RebuildError::Git(error) => git_status(error),
        other => STATUSES
            .iter()
            .find(|(kind, _)| *kind == other.kind())
            .map_or(ExitStatus::Failure, |(_, status)| *status),
    }
}

/// Whether `error` stopped the rebuild before it began, rather than made it fail.
const fn refused(error: &RebuildError) -> bool {
    !matches!(error, RebuildError::Git(_) | RebuildError::Index(_))
}

fn print(text: &str) {
    let _ = io::stdout().write_all(text.as_bytes());
}

/// The human report of a build.
fn human(rebuilt: &Rebuilt, unusable: &[UnusableSource]) -> String {
    let build = &rebuilt.build;
    let commit = build.commit.as_str();
    format!(
        "indexed {}, {} {}, {} {}, {} declared and {} automatic redirects from {} (schema {}) in {:.1} s\n{}{}",
        items(build),
        rebuilt.terms,
        noun(rebuilt.terms, "term", "terms"),
        rebuilt.addresses,
        noun(rebuilt.addresses, "address", "addresses"),
        rebuilt.declared,
        rebuilt.automatic,
        commit.get(..12).unwrap_or(commit),
        build.schema_version,
        rebuilt.elapsed.as_secs_f64(),
        component::not_shown(build.not_shown),
        { unusable.iter() }
            .map(library::not_usable)
            .collect::<String>(),
    )
}

const fn noun(count: u64, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 { one } else { many }
}

/// How many items of each kind a build holds: posts and pages, then each declared kind with items,
/// by slug, named by its slug.
pub fn items(build: &IndexBuild) -> String {
    let kinds: Vec<String> = [
        format!("{} {}", build.posts, noun(build.posts, "post", "posts")),
        format!("{} {}", build.pages, noun(build.pages, "page", "pages")),
    ]
    .into_iter()
    .chain(
        build
            .custom
            .iter()
            .map(|(slug, count)| format!("{count} {slug}")),
    )
    .collect();
    kinds.join(", ")
}

fn built_json(rebuilt: &Rebuilt, unusable: &[UnusableSource]) -> serde_json::Value {
    let build = &rebuilt.build;
    serde_json::json!({
        "outcome": "built",
        "commit": build.commit.as_str(),
        "schema_version": build.schema_version,
        "posts": build.posts,
        "pages": build.pages,
        "custom": build
            .custom
            .iter()
            .map(|(slug, count)| (slug.to_string(), serde_json::Value::from(*count)))
            .collect::<serde_json::Map<_, _>>(),
        "terms": rebuilt.terms,
        "addresses": rebuilt.addresses,
        "declared_redirects": rebuilt.declared,
        "automatic_redirects": rebuilt.automatic,
        "components_not_shown": {
            "mistakes": build.not_shown.mistakes,
            "missing": build.not_shown.missing,
        },
        "library_not_usable": unusable.iter().map(|one| serde_json::json!({
            "name": one.source.as_str(),
            "reason": one.why.to_string(),
            "items": one.files,
        })).collect::<Vec<_>>(),
        "seconds": rebuilt.elapsed.as_secs_f64(),
    })
}

/// Reports invalid settings, policy, or content as `whisper validate` does, and returns 78.
pub fn refuse_invalid(format: ReportFormat, invalid: &Invalid, subject: &str) -> ExitStatus {
    match format {
        ReportFormat::Human => report_invalid(invalid, subject),
        ReportFormat::Json => print(&format!(
            "{}\n",
            serde_json::json!({
                "outcome": "refused",
                "reason": "invalid",
                "message": invalid.summary(subject),
                "format": 1,
                "valid": false,
                "files": files_json(invalid),
            })
        )),
    }
    ExitStatus::InvalidConfiguration
}

/// Reports `error`, the uncommitted changes one per line, and returns its status.
fn refuse(format: ReportFormat, error: &RebuildError) -> ExitStatus {
    let changes = match error {
        RebuildError::Uncommitted(changes) => changes.as_slice(),
        _ => &[],
    };
    match format {
        ReportFormat::Human if changes.is_empty() => {
            let _ = io::stderr().write_all(crate::report::render(error).as_bytes());
        }
        ReportFormat::Human => {
            let mut text = String::from("the working copy has uncommitted changes:\n");
            for change in changes {
                let _ = writeln!(text, "  {change}");
            }
            text.push_str("commit or discard them, then run `whisper rebuild-index` again\n");
            let _ = io::stderr().write_all(text.as_bytes());
        }
        ReportFormat::Json => {
            let mut report = serde_json::json!({
                "outcome": if refused(error) { "refused" } else { "failed" },
                "reason": error.kind(),
                "message": error.to_string(),
            });
            if let (Some(fields), false) = (report.as_object_mut(), changes.is_empty()) {
                let listed = changes
                    .iter()
                    .map(|change| serde_json::json!({ "kind": change.kind(), "path": change.path() }))
                    .collect();
                fields.insert("changes".to_owned(), serde_json::Value::Array(listed));
            }
            print(&format!("{report}\n"));
        }
    }
    rebuild_status(error)
}
