//! `whisper validate` and `whisper policy validate`: check the configuration, the policy, and the
//! content, and report every problem (contracts/whisper-cli.md;
//! specs/009-posts-and-pages/contracts/whisper-cli.md).

use domain::address::Permalinks;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::PathBuf;

use adapter_config::{ContentDirectory, DocumentFrontMatter, TomlFiles};
use adapter_policy::CedarEngine;
use application::configuration::{Invalid, Problem, load, load_site};
use application::content::{CheckedContent, SiteRules, check_content};
use application::policy::load_policy;
use application::telemetry::Metrics;
use domain::configuration::{Fingerprint, SITE_CONFIGURATION_FILE, TimeZoneName};
use domain::content::{ContentKind, ContentTypes, Taxonomies};
use domain::policy::PolicyFingerprint;

use crate::cli::{ReportFormat, ValidateArgs};
use crate::instance::{current_directory, overrides, settings_location};
use crate::report::ExitStatus;

/// What to check.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// The configuration, then the policy, then the content: `whisper validate`.
    All,
    /// Only the policy: `whisper policy validate`.
    Policy,
}

/// What was found valid.
struct Checked {
    /// The files read, in order.
    files: Vec<PathBuf>,
    /// The site configuration's fingerprint, when the configuration was checked.
    configuration: Option<Fingerprint>,
    /// The policy fingerprint.
    policy: PolicyFingerprint,
    /// How many items of each kind, when the content was checked.
    content: Option<Counts>,
}

/// How many posts, pages, and items of each declared type with any, by slug, were checked.
type Counts = (usize, usize, Vec<(String, usize)>);

/// The counts of `checked`'s items.
fn counts(checked: &CheckedContent) -> Counts {
    let set = &checked.set;
    let mut custom: Vec<(String, usize)> = Vec::new();
    for item in set.items() {
        if let ContentKind::Custom(slug) = item.kind() {
            match custom.last_mut() {
                Some((last, count)) if last == slug.as_str() => *count += 1,
                _ => custom.push((slug.as_str().to_owned(), 1)),
            }
        }
    }
    (
        set.count(ContentKind::Post),
        set.count(ContentKind::Page),
        custom,
    )
}

/// What was checked, or every problem found and what was invalid: `configuration`, `policy`,
/// `content`, or `policy and content`.
type Outcome = Result<Checked, (Invalid, &'static str)>;

/// What the configuration gave: the files read, its fingerprint when checked, the repository,
/// the site's time zone, its taxonomies, its content types, and its permalink settings.
type Site = (
    Vec<PathBuf>,
    Option<Fingerprint>,
    PathBuf,
    TimeZoneName,
    Taxonomies,
    ContentTypes,
    Permalinks,
);

/// Runs `validate` or `policy validate` and writes its report.
pub fn run(args: &ValidateArgs, metrics: &impl Metrics, check: Check) -> ExitStatus {
    let base = current_directory();
    let site: Result<Site, Invalid> = match &args.site {
        Some(repository) => {
            let repository = base.join(repository);
            match check {
                Check::All => {
                    load_site(&TomlFiles, metrics, &repository).map(|(site, fingerprint)| {
                        let files = vec![repository.join(SITE_CONFIGURATION_FILE)];
                        let zone = site.time_zone().clone();
                        let taxonomies = site.taxonomies().clone();
                        let types = site.content_types().clone();
                        (
                            files,
                            Some(fingerprint),
                            repository,
                            zone,
                            taxonomies,
                            types,
                            site.permalinks().clone(),
                        )
                    })
                }
                Check::Policy => Ok((
                    Vec::new(),
                    None,
                    repository,
                    TimeZoneName::utc(),
                    Taxonomies::default(),
                    ContentTypes::default(),
                    Permalinks::default(),
                )),
            }
        }
        None => match settings_location(args.instance.settings.as_deref(), &base) {
            Ok(location) => load(
                &TomlFiles,
                metrics,
                &location,
                &overrides(&args.instance, base),
            )
            .map(|loaded| {
                let repository = loaded.settings.site_directory().repository();
                let fingerprint = (check == Check::All).then_some(loaded.fingerprint);
                let files = if check == Check::All {
                    loaded.files
                } else {
                    Vec::new()
                };
                (
                    files,
                    fingerprint,
                    repository,
                    loaded.site.time_zone().clone(),
                    loaded.site.taxonomies().clone(),
                    loaded.site.content_types().clone(),
                    loaded.site.permalinks().clone(),
                )
            }),
            Err(error) => return crate::fail(&error, ExitStatus::Usage),
        },
    };
    let outcome: Outcome = site.map_err(|invalid| (invalid, "configuration")).and_then(
        |(files, configuration, repository, zone, taxonomies, types, permalinks)| {
            let policy = load_policy(&TomlFiles, &CedarEngine, metrics, &repository);
            let content = (check == Check::All).then(|| {
                let set = policy.as_ref().ok().map(|policy| &policy.set);
                let (files, front_matter) = (&ContentDirectory, &DocumentFrontMatter);
                check_content(
                    files,
                    front_matter,
                    metrics,
                    &repository,
                    SiteRules {
                        zone: &zone,
                        taxonomies: &taxonomies,
                        types: &types,
                        permalinks: &permalinks,
                    },
                    set,
                )
            });
            let policy = policy.map(|policy| (policy.fingerprint, policy.files));
            combine(files, configuration, policy, content)
        },
    );
    let status = if outcome.is_ok() {
        ExitStatus::Success
    } else {
        ExitStatus::InvalidConfiguration
    };
    match args.format {
        ReportFormat::Human => human(&outcome),
        ReportFormat::Json => {
            let _ = writeln!(io::stdout(), "{}", json(&outcome, check));
        }
    }
    status
}

/// The outcome of the policy and the content, checked after a valid configuration: both their
/// problems in one report when both are invalid.
fn combine(
    files: Vec<PathBuf>,
    configuration: Option<Fingerprint>,
    policy: Result<(PolicyFingerprint, Vec<PathBuf>), Invalid>,
    content: Option<CheckedContent>,
) -> Outcome {
    let counts = content.as_ref().map(counts);
    match (policy, content.and_then(|checked| checked.invalid)) {
        (Ok((policy, policy_files)), None) => Ok(Checked {
            files: files.into_iter().chain(policy_files).collect(),
            configuration,
            policy,
            content: counts,
        }),
        (Ok(_), Some(content)) => Err((content, "content")),
        (Err(policy), None) => Err((policy, "policy")),
        (Err(policy), Some(content)) => Err((
            Invalid {
                files: policy.files.into_iter().chain(content.files).collect(),
            },
            "policy and content",
        )),
    }
}

/// Writes the human report: the result on standard output, or the problems on standard error.
fn human(outcome: &Outcome) {
    match outcome {
        Ok(checked) => {
            let mut text = String::new();
            for file in &checked.files {
                let _ = writeln!(text, "checked {}", file.display());
            }
            if let Some((posts, pages, custom)) = &checked.content {
                let noun = |count: usize, one, many| if count == 1 { one } else { many };
                let mut kinds = vec![
                    format!("{posts} {}", noun(*posts, "post", "posts")),
                    format!("{pages} {}", noun(*pages, "page", "pages")),
                ];
                kinds.extend(custom.iter().map(|(slug, count)| format!("{count} {slug}")));
                let last = kinds.pop().unwrap_or_default();
                let joined = if kinds.len() == 1 {
                    format!("{} and {last}", kinds.join(", "))
                } else {
                    format!("{}, and {last}", kinds.join(", "))
                };
                let _ = writeln!(text, "checked {joined}");
            }
            match checked.configuration {
                Some(fingerprint) => {
                    let _ = write!(text, "configuration is valid\nfingerprint {fingerprint}\n");
                }
                None => text.push_str("policy is valid\n"),
            }
            let _ = writeln!(text, "policy fingerprint {}", checked.policy);
            let _ = io::stdout().write_all(text.as_bytes());
        }
        Err((invalid, subject)) => report_invalid(invalid, subject),
    }
}

/// Writes every problem in `invalid` to standard error, then the summary for `subject`.
pub fn report_invalid(invalid: &Invalid, subject: &str) {
    let mut text = String::new();
    for (file, problems) in &invalid.files {
        for problem in problems.iter() {
            text.push_str(&problem_lines(problem));
        }
        if problems.omitted() > 0 {
            let _ = writeln!(
                text,
                "… and {} more problems in {}",
                problems.omitted(),
                file.display()
            );
        }
    }
    let _ = writeln!(text, "error: {}", invalid.summary(subject));
    let _ = io::stderr().write_all(text.as_bytes());
}

/// One problem: its code and message, where it is, and what was expected and how to fix it.
fn problem_lines(problem: &Problem) -> String {
    let mut text = format!("error[{}]: {}\n", problem.code, problem.message);
    let place = problem.position.map_or_else(String::new, |position| {
        format!(":{}:{}", position.line, position.column)
    });
    let _ = writeln!(text, "  --> {}{place}", problem.file.display());
    for (label, value) in [("expected", &problem.expected), ("help", &problem.help)] {
        if let Some(value) = value {
            let _ = writeln!(text, "  = {label}: {value}");
        }
    }
    text
}

/// The JSON report, format 1. `fingerprint` is the configuration's for `validate` and the
/// policy's for `policy validate`; `content` counts the posts and pages of a valid site, is
/// `null` when anything is invalid, and is absent from `policy validate`.
fn json(outcome: &Outcome, check: Check) -> serde_json::Value {
    let mut report = report_json(outcome);
    if check == Check::All
        && let Some(fields) = report.as_object_mut()
    {
        let content = outcome
            .as_ref()
            .ok()
            .and_then(|checked| checked.content.as_ref());
        let content = content.map_or(serde_json::Value::Null, |(posts, pages, custom)| {
            let custom: serde_json::Map<String, serde_json::Value> = custom
                .iter()
                .map(|(slug, count)| (slug.clone(), serde_json::Value::from(*count)))
                .collect();
            serde_json::json!({ "posts": posts, "pages": pages, "custom": custom })
        });
        fields.insert("content".to_owned(), content);
    }
    report
}

/// The report's fields common to both commands.
fn report_json(outcome: &Outcome) -> serde_json::Value {
    match outcome {
        Ok(checked) => serde_json::json!({
            "format": 1,
            "valid": true,
            "fingerprint": checked
                .configuration
                .map_or_else(|| checked.policy.to_string(), |f| f.to_string()),
            "policy_fingerprint": checked.policy.to_string(),
            "files": checked.files
                .iter()
                .map(|file| serde_json::json!({
                    "path": file.display().to_string(),
                    "problems": [],
                    "omitted": 0,
                }))
                .collect::<Vec<_>>(),
        }),
        Err((invalid, _)) => serde_json::json!({
            "format": 1,
            "valid": false,
            "fingerprint": null,
            "policy_fingerprint": null,
            "files": files_json(invalid),
        }),
    }
}

/// Each file of `invalid` with its problems, as the JSON report gives them.
pub fn files_json(invalid: &Invalid) -> serde_json::Value {
    invalid
        .files
        .iter()
        .map(|(file, problems)| {
            serde_json::json!({
                "path": file.display().to_string(),
                "problems": problems.iter().map(problem_json).collect::<Vec<_>>(),
                "omitted": problems.omitted(),
            })
        })
        .collect()
}

fn problem_json(problem: &Problem) -> serde_json::Value {
    serde_json::json!({
        "code": problem.code.as_str(),
        "setting": problem.setting,
        "line": problem.position.map(|p| p.line),
        "column": problem.position.map(|p| p.column),
        "message": problem.message,
        "expected": problem.expected,
        "help": problem.help,
    })
}
