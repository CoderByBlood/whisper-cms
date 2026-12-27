//! `whisper validate` and `whisper policy validate`: check the configuration, the policy, and the
//! content, and report every problem (contracts/whisper-cli.md;
//! specs/009-posts-and-pages/contracts/whisper-cli.md).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use adapter_config::{ContentDirectory, DocumentFrontMatter, TomlFiles};
use adapter_git::GixRepositories;
use adapter_markup::Markdown;
use adapter_policy::CedarEngine;
use adapter_wasm::WasmModules;
use application::components::{self, components_of};
use application::configuration::{
    ConfigurationFiles, Invalid, Links, Problem, ProblemCode, check_serving_way, load, load_site,
    located,
};
use application::content::{
    CheckedContent, Formats, SiteRules, check_content, review_front_page, review_templates,
};
use application::discovery::{review_declared, review_robots};
use application::extensions::{
    CheckPorts, CheckedPackage, Notice, PackagePlace, check_installed, review_events,
    review_grants, review_media,
};
use application::media::{review_library, site_library};
use application::menus::review_menus;
use application::policy::load_policy;
use application::regions::review_regions;
use application::repository::SiteRepositories;
use application::search::review_language;
use application::telemetry::Metrics;
use application::themes::{
    ResolvedTheme, check_addresses, check_order, check_site, media_not_shown, never_accepted,
    unused_forms,
};
use domain::configuration::{Fingerprint, SITE_CONFIGURATION_FILE, SiteConfiguration};
use domain::content::ContentKind;
use domain::extension::EXTENSIONS_DIRECTORY;
use domain::media::Library;
use domain::policy::{PolicyFingerprint, PolicySet};
use domain::setting::SETTINGS_DIRECTORY;
use jiff::Timestamp;

use crate::children;
use crate::cli::{ReportFormat, ValidateArgs};
use crate::extension::{ports, settings_of};
use crate::instance::{current_directory, overrides, settings_location};
use crate::report::ExitStatus;

/// What to check.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// The configuration, then the policy, the content, and the installed extensions: `whisper
    /// validate`.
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
    /// The installed extensions, when they were checked.
    extensions: Option<Packages>,
}

/// The installed extensions that passed their checks: how many there are, and the child themes among them, each
/// with its parent.
type Packages = (usize, Vec<ResolvedTheme<()>>);

/// How many posts, pages, items of each declared type with any, by slug, and patterns were checked.
type Counts = (usize, usize, Vec<(String, usize)>, usize);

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
        checked.patterns.len(),
    )
}

/// What was checked, or every problem found and what was invalid: `configuration`, or any of
/// `policy`, `content`, and `extensions`, joined.
type Outcome = Result<Checked, (Invalid, String)>;

/// What the configuration gave: the files read, the repository, and the site with its
/// fingerprint when the configuration and the content are checked too.
type Site = (
    Vec<PathBuf>,
    PathBuf,
    Option<(SiteConfiguration, Fingerprint)>,
);

/// Runs `validate` or `policy validate` and writes its report.
pub fn run(args: &ValidateArgs, metrics: &impl Metrics, check: Check) -> ExitStatus {
    let base = current_directory();
    let site: Result<Site, Invalid> = match &args.site {
        Some(repository) => {
            let repository = base.join(repository);
            match check {
                Check::All => load_site(&TomlFiles, metrics, &repository).map(|site| {
                    let files = vec![repository.join(SITE_CONFIGURATION_FILE)];
                    (files, repository, Some(site))
                }),
                Check::Policy => Ok((Vec::new(), repository, None)),
            }
        }
        None => match settings_location(args.instance.settings.as_deref(), &base) {
            Ok(location) => load(
                &TomlFiles,
                metrics,
                &location,
                &overrides(&args.instance, base),
            )
            .and_then(|loaded| match check {
                // A server with this configuration must be able to start.
                Check::All => check_serving_way(&loaded, &location.path).map(|_| loaded),
                Check::Policy => Ok(loaded),
            })
            .map(|loaded| {
                let repository = loaded.settings.site_directory().repository();
                if check == Check::All {
                    (
                        loaded.files,
                        repository,
                        Some((loaded.site, loaded.fingerprint)),
                    )
                } else {
                    (Vec::new(), repository, None)
                }
            }),
            Err(error) => return crate::fail(&error, ExitStatus::Usage),
        },
    };
    let mut notices = Vec::new();
    let mut missing = Vec::new();
    let outcome: Outcome = site
        .map_err(|invalid| (invalid, "configuration".to_owned()))
        .and_then(|(files, repository, site)| {
            let policy = load_policy(&TomlFiles, &CedarEngine, metrics, &repository);
            let content = site.as_ref().map(|(site, _)| {
                let set = policy.as_ref().ok().map(|policy| &policy.set);
                let formats = Formats {
                    front_matter: &DocumentFrontMatter,
                    markup: &Markdown,
                };
                // Which sources there are is enough here; what they can show is told with the extensions.
                let named = Library::new(site.library(), &BTreeMap::new());
                let (files, rules) = (&ContentDirectory, SiteRules::of(site).with_library(&named));
                check_content(files, formats, metrics, &repository, rules, set)
            });
            let checked = site.as_ref().zip(content.as_ref());
            let extensions = checked.map(|((site, _), content)| {
                let set = policy.as_ref().ok().map(|policy| &policy.set);
                let (count, invalid, found, nowhere) =
                    installed(&repository, set, site, content, metrics);
                notices = found;
                missing = nowhere;
                (count, invalid)
            });
            let content = content.map(|content| CheckedContent {
                invalid: joined(content.invalid, missing),
                ..content
            });
            let policy = policy.map(|policy| (policy.fingerprint, policy.files));
            let configuration = site.map(|(_, fingerprint)| fingerprint);
            combine(files, configuration, policy, content, extensions)
        });
    let status = if outcome.is_ok() {
        ExitStatus::Success
    } else {
        ExitStatus::InvalidConfiguration
    };
    match args.format {
        ReportFormat::Human => {
            human(&outcome);
            let text: Vec<_> = notices.iter().map(notice_lines).collect();
            let _ = io::stderr().write_all(text.concat().as_bytes());
        }
        ReportFormat::Json => {
            let _ = writeln!(io::stdout(), "{}", json(&outcome, check, &notices));
        }
    }
    status
}

/// What is `invalid` together with `problems`, if there are any.
fn joined(invalid: Option<Invalid>, problems: Vec<Problem>) -> Option<Invalid> {
    let more = Invalid::new(problems).files;
    let files = invalid.map_or_default(|invalid| invalid.files);
    let files = [more, files].concat();
    (!files.is_empty()).then_some(Invalid { files })
}

/// Checks the installed extensions in the working copy `repository`, with the policy `set` if it is
/// valid, compares them with what it grants and with the theme that `site` names, that one's addresses
/// with those of its `content`, and looks for one that an interrupted install took away: how many there are, every problem of any, what else there
/// is to know, and the problems of menus, widgets, and components that name what is not there or are used wrongly.
fn installed(
    repository: &Path,
    set: Option<&PolicySet>,
    site: &SiteConfiguration,
    content: &CheckedContent,
    metrics: &impl Metrics,
) -> (Packages, Option<Invalid>, Vec<Notice>, Vec<Problem>) {
    let top = repository.join(EXTENSIONS_DIRECTORY);
    let modules = WasmModules::default();
    let folder = repository.join(SETTINGS_DIRECTORY);
    let ports = ports(&modules, metrics);
    let library = site_library(&ports, &top, set, site);
    let ports = CheckPorts {
        settings: Some(settings_of(site, &folder, &library)),
        ..ports
    };
    let found = check_installed(&ports, &top, set);
    let (missing, mut notices) = set.map_or_default(|set| review_grants(&found, &top, set));
    notices.extend(set.map_or_default(|set| review_declared(&top, site, &found, set)));
    let file = repository.join(SITE_CONFIGURATION_FILE);
    let (wrong, unchosen) = check_site(&file, site.theme(), &found);
    let clashes = check_addresses((&file, repository), site, &found, content);
    notices.extend(unchosen);
    notices.extend(review_language(&file, site));
    notices.extend(review_robots(&file, site));
    notices.extend(content.notices.iter().cloned());
    let front = review_front_page(&file, site.permalinks(), content, Timestamp::now());
    notices.extend(front);
    let (mut nowhere, menus) = review_menus(&file, site, &found, content, Timestamp::now());
    notices.extend(menus);
    let components = components_of(&found.loaded);
    let rules = SiteRules::of(site)
        .with_components(&components)
        .with_library(&library);
    let at = (&ContentDirectory, repository);
    nowhere.extend(review_media(at, &found, content, &library));
    let (wrong_uses, uses) = components::review(at, &Markdown, rules, content, &found);
    nowhere.extend(wrong_uses);
    notices.extend(uses);
    notices.extend(unused_forms(repository, site.theme(), &found, &components));
    // Without a policy, nothing is granted, which says nothing of the sources.
    notices.extend(set.map_or_default(|_| review_library(&file, &library, content, &found)));
    let plugins = (&found, set);
    let now = Timestamp::now();
    let (wrong_widgets, widgets) = review_regions(&file, site, plugins, content, &Markdown, now);
    nowhere.extend(wrong_widgets);
    notices.extend(widgets);
    notices.extend(review_templates(repository, site.theme(), &found, content));
    notices.extend(media_not_shown(repository, site.theme(), &found, content));
    notices.extend(set.map_or_default(|set| never_accepted(&file, site.theme(), &found, set)));
    let (unfit, events) = set.map_or_default(|set| review_events(&found, &top, set));
    notices.extend(events);
    // Without the file, which was there a moment ago, they are told without their lines.
    let source = TomlFiles.read(&file, Links::Refused).ok();
    let nowhere = source.iter().fold(nowhere, located);
    let misplaced = check_order(&file, site.plugin_order(), &found);
    let settings = found.settings.iter().flat_map(|one| &one.problems);
    let settings = settings.map(|(problem, _)| problem);
    // One that keeps the files of all from being known is told once.
    let mut wrong_settings: Vec<Problem> = found.review.problems.clone();
    for problem in settings {
        if !wrong_settings.contains(problem) {
            wrong_settings.push(problem.clone());
        }
    }
    notices.extend(found.review.notices.iter().cloned());
    let packages = found.loaded.iter().flat_map(CheckedPackage::notices);
    let children = found.children.iter().flat_map(|child| &child.notices);
    notices.extend(packages.chain(children).cloned());
    let missing = Some([missing, unfit].concat()).filter(|missing| !missing.is_empty());
    let opened = GixRepositories::default().open(repository).ok().flatten();
    let interrupted = opened.and_then(|repository| repository.unfinished().transpose());
    let interrupted = interrupted.map(|place| {
        let message = place.map_or_else(
            |error| error.to_string(),
            |place| format!("an interrupted install took the extension in `{place}` away"),
        );
        let problem = Problem::new(ProblemCode::UnfinishedInstall, &top, message);
        Invalid::one(problem.help(Some(
            "run `whisper extension install` again, which puts it back first".to_owned(),
        )))
    });
    let files: Vec<_> = found
        .refused
        .into_iter()
        .map(|package| package.problems)
        .chain(missing.map(Invalid::new))
        .chain(interrupted)
        .chain(Some(Invalid::new(clashes)))
        .chain(Some(Invalid::new(misplaced)))
        .chain(wrong.map(Invalid::one))
        .chain(Some(Invalid::new(wrong_settings)))
        .flat_map(|invalid| invalid.files)
        .collect();
    let invalid = Some(files).filter(|files| !files.is_empty());
    let invalid = invalid.map(|files| Invalid { files });
    (
        (found.loaded.len(), found.children),
        invalid,
        notices,
        nowhere,
    )
}

/// The outcome of the policy, the content, and the extensions, checked after a valid configuration:
/// the problems of all in one report.
fn combine(
    files: Vec<PathBuf>,
    configuration: Option<Fingerprint>,
    policy: Result<(PolicyFingerprint, Vec<PathBuf>), Invalid>,
    content: Option<CheckedContent>,
    extensions: Option<(Packages, Option<Invalid>)>,
) -> Outcome {
    let counts = content.as_ref().map(counts);
    let content = content.and_then(|checked| checked.invalid);
    let (extensions, wrong) = extensions.unzip();
    let others: Vec<(&str, Invalid)> = [("content", content), ("extensions", wrong.flatten())]
        .into_iter()
        .filter_map(|(subject, invalid)| invalid.map(|invalid| (subject, invalid)))
        .collect();
    match policy {
        Ok((policy, policy_files)) if others.is_empty() => Ok(Checked {
            files: files.into_iter().chain(policy_files).collect(),
            configuration,
            policy,
            content: counts,
            extensions,
        }),
        policy => {
            let invalid = policy.err().map(|invalid| ("policy", invalid));
            let (subjects, all): (Vec<_>, Vec<_>) = invalid.into_iter().chain(others).unzip();
            let files = all.into_iter().flat_map(|invalid| invalid.files).collect();
            Err((Invalid { files }, listed(&subjects)))
        }
    }
}

/// `names` as a sentence lists them: `a`, `a and b`, or `a, b, and c`.
fn listed(names: &[&str]) -> String {
    match names {
        [first, second] => format!("{first} and {second}"),
        [first @ .., last] if !first.is_empty() => format!("{}, and {last}", first.join(", ")),
        _ => names.concat(),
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
            if let Some((posts, pages, custom, patterns)) = &checked.content {
                let noun = |count: usize, one, many| if count == 1 { one } else { many };
                let mut kinds = vec![
                    format!("{posts} {}", noun(*posts, "post", "posts")),
                    format!("{pages} {}", noun(*pages, "page", "pages")),
                ];
                kinds.extend(custom.iter().map(|(slug, count)| format!("{count} {slug}")));
                let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
                let _ = writeln!(text, "checked {}", listed(&kinds));
                if *patterns > 0 {
                    let noun = noun(*patterns, "pattern", "patterns");
                    let _ = writeln!(text, "checked {patterns} {noun}");
                }
            }
            let packages = checked.extensions.as_ref();
            match packages.map(|(count, _)| count) {
                None | Some(0) => {}
                Some(1) => text.push_str("checked 1 extension\n"),
                Some(count) => {
                    let _ = writeln!(text, "checked {count} extensions");
                }
            }
            let children = packages.map_or_default(|(_, children)| children.as_slice());
            text.extend(children.iter().map(children::lines));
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

/// One notice, as problems are shown.
pub fn notice_lines(notice: &Notice) -> String {
    let text = format!("notice[{}]: {}\n", notice.code, notice.message);
    let place = notice.file.display().to_string();
    with_details(text, &place, [("help", Some(&notice.help))])
}

/// One problem: its code and message, where it is, and what was expected and how to fix it.
pub fn problem_lines(problem: &Problem) -> String {
    let text = format!("error[{}]: {}\n", problem.code, problem.message);
    let place = problem.position.map_or_else(String::new, |position| {
        format!(":{}:{}", position.line, position.column)
    });
    let place = format!("{}{place}", problem.file.display());
    let details = [
        ("expected", problem.expected.as_ref()),
        ("help", problem.help.as_ref()),
    ];
    with_details(text, &place, details)
}

/// `text`, and below it the place that it is about and `details`.
fn with_details<const N: usize>(
    mut text: String,
    place: &str,
    details: [(&str, Option<&String>); N],
) -> String {
    let _ = writeln!(text, "  --> {place}");
    for (label, value) in details {
        text.push_str(&value.map_or_default(|value| detail(label, value)));
    }
    text
}

/// The lines of one detail. Lines to copy into a file are part of some help.
pub fn detail(label: &str, value: &str) -> String {
    let mut lines = value.lines();
    let mut text = format!("  = {label}: {}\n", lines.next().unwrap_or_default());
    for line in lines {
        let _ = writeln!(text, "{}", format!("    {line}").trim_end());
    }
    text
}

/// The JSON report, format 1. `fingerprint` is the configuration's for `validate` and the
/// policy's for `policy validate`; `content` counts the posts and pages of a valid site, and
/// `extensions` its installed extensions; they are `null` when anything is invalid. `notices` tells
/// of grants and requests that do not match and keep nothing from working. All three are absent from
/// `policy validate`.
fn json(outcome: &Outcome, check: Check, notices: &[Notice]) -> serde_json::Value {
    let mut report = report_json(outcome);
    if check == Check::All
        && let Some(fields) = report.as_object_mut()
    {
        let content = outcome
            .as_ref()
            .ok()
            .and_then(|checked| checked.content.as_ref());
        let content = content.map_or(serde_json::Value::Null, |(posts, pages, custom, patterns)| {
            let custom: serde_json::Map<String, serde_json::Value> = custom
                .iter()
                .map(|(slug, count)| (slug.clone(), serde_json::Value::from(*count)))
                .collect();
            serde_json::json!({ "posts": posts, "pages": pages, "custom": custom, "patterns": patterns })
        });
        fields.insert("content".to_owned(), content);
        let valid = outcome.as_ref().ok();
        let extensions = valid.and_then(|checked| checked.extensions.as_ref());
        let count = extensions.map(|(count, _)| *count);
        fields.insert("extensions".to_owned(), count.into());
        let children = extensions.map(|(_, all)| all.iter().map(children::json).collect());
        fields.insert("children".to_owned(), children.unwrap_or_default());
        fields.insert("notices".to_owned(), notices_json(notices));
    }
    report
}

/// `notices` as the reports in JSON have them.
pub fn notices_json(notices: &[Notice]) -> serde_json::Value {
    let notices = notices.iter().map(|notice| {
        serde_json::json!({
            "code": notice.code.as_str(),
            "path": notice.file.display().to_string(),
            "message": notice.message,
            "help": notice.help,
        })
    });
    notices.collect()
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
