//! `whisper extension test`: runs test files against a built extension, as a server would run it
//! (specs/024-extension-sdk/contracts/whisper-cli.md, contracts/test-file.md, research R12), a theme on
//! the site that its test file names (specs/025-theme-runtime research R16), with what plugins propose
//! (specs/026-plugin-response-proposals FR-028). What endpoints answer is judged as a server judges it
//! (specs/027-plugin-endpoints FR-024), and services answer what the test says
//! (specs/028-outbound-network contracts/test-file.md). A test gives settings, and with those that a server
//! refuses it has no steps (specs/029-extension-configuration contracts/test-file.md).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use adapter_cache::{MemoryItems, MemorySnippets};
use adapter_config::{
    ContentDirectory, DocumentFrontMatter, TomlFiles, WrittenProposal, test_file,
};
use adapter_index::SiteIndex;
use adapter_markup::{Insertions, Markdown};
use adapter_sandbox::{MemoryStates, PreparedModule, WasmSandbox};
use adapter_templates::{Compiled, Templates};
use adapter_wasm::WasmModules;
use application::configuration::load_site;
use application::content::{ContentFiles as _, EntryKind, Formats, SiteRules, site_icon};
use application::extensions::{
    CheckError, StepReport, TrialLoadPorts, TrialPackage, TrialPorts, TrialReport, TrialSite,
    load_child_trial, load_trial, run_plugin_trial, run_theme_trial, run_trial,
};
use application::index::{IndexError, IndexStore, RebuildError, index_files};
use application::proposals::{InsertionMarkup as _, Mode, Proposing};
use application::telemetry::Metrics;
use domain::configuration::{BaseAddress, SiteConfiguration};
use domain::extension::ExtensionKind;
use domain::extension::trial::{
    Answered, Difference, MadeCall, Replied, Sent, SitemapChanges, TestFile,
};
use domain::html::PermittedHtml;
use domain::media::MEDIA_DIRECTORY;
use domain::plugin_event::Emission;
use domain::proposal::{AcceptanceRules, Proposal, ProposalRefusal, ProposalRules};
use domain::repository::CommitId;
use domain::theme::Locations;
use domain::widget::PluginWidget;
use serde_json::{Map, Value, json};
use tempfile::TempDir;

use super::report::{Done, Refusal};
use super::resolved;
use crate::cli::ExtensionTestArgs;
use crate::component;
use crate::instance::current_directory;
use crate::parent::{self, Found};
use crate::report::ExitStatus;

/// What `FILE` is when it reads standard input.
const STANDARD_INPUT: &str = "-";

/// A test file, as people know it, the folder it is in, and its text.
struct Source {
    shown: String,
    folder: PathBuf,
    text: String,
}

/// Runs the tests.
pub fn run(args: &ExtensionTestArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let project =
        resolved(&args.project).map_err(|error| Refusal::no_folder(&args.project, &error))?;
    let folder = args.package.as_ref().map_or_else(
        || project.join("package"),
        |package| current_directory().join(package),
    );
    let (modules, sandbox) = (WasmModules::default(), WasmSandbox::default());
    let load = TrialLoadPorts {
        files: parent::FILES,
        documents: &TomlFiles,
        modules: &modules,
        sandbox: &sandbox,
        templates: &Templates,
    };
    let named = parent::of(&folder);
    let parent = named.map(|named| parent::find(&named, &args.parent, metrics));
    let parent = parent.transpose()?;
    let loaded = match &parent {
        Some(parent) => load_child_trial(&load, &folder, &parent.parts),
        None => load_trial(&load, &folder),
    };
    let package = loaded.map_err(|error| match error {
        CheckError::NotFound => Refusal::new(
            ExitStatus::NoInput,
            "not-built",
            format!(
                "{}: there is no built package; build it first: whisper extension build",
                folder.display()
            ),
        ),
        error => Refusal::of_check(&folder, error),
    })?;
    let sources = sources(&project, &args.files)?;
    let mut problems = String::new();
    let mut files = Vec::new();
    for source in sources {
        // Its site may be read before the file is known to be good: only then are its problems told.
        let mut sites = BTreeMap::new();
        let mut check = |written: &WrittenProposal<'_>| {
            let place = source.folder.join(written.site);
            let site = sites
                .entry(place)
                .or_insert_with_key(|place| load_site(&TomlFiles, metrics, place).ok());
            site.as_ref().map(|(site, _)| checked(site, written))
        };
        let load =
            |path: &str| fs::read(source.folder.join(path)).map_err(|error| error.to_string());
        match test_file(&source.text, package.manifest(), load, &mut check) {
            Ok(file) => files.push((source.shown, source.folder, file)),
            Err(found) => {
                for problem in found {
                    let _ = writeln!(problems, "{}:{problem}", source.shown);
                }
            }
        }
    }
    if !problems.is_empty() {
        let message = format!("the tests are refused:\n{}", problems.trim_end());
        return Err(Refusal::new(
            ExitStatus::InvalidInput,
            "invalid-test-file",
            message,
        ));
    }
    let results = files
        .into_iter()
        .map(|(shown, folder, file)| {
            run_file((&sandbox, metrics), &package, &folder, &file).map(|reports| (shown, reports))
        })
        .collect::<Result<Vec<(String, Vec<TrialReport>)>, _>>()?;
    let passed = results
        .iter()
        .all(|(_, reports)| reports.iter().all(TrialReport::passed));
    Ok(Done {
        text: parent.as_ref().map_or_default(Found::line) + &text(&results),
        outcome: if passed { "passed" } else { "failed" },
        fields: json!({
            "passed": passed,
            "parent": parent.as_ref().map(Found::json),
            "files": results.iter().map(|(shown, reports)| json!({
                "file": shown,
                "tests": reports.iter().map(trial_json).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        }),
    })
}

/// The memory that rendered bodies of a test's site may take.
pub const RENDERED_BYTES: usize = 64 << 20;

/// The memory that cleaned snippets of plugins may take.
const SNIPPET_BYTES: usize = 1 << 20;

/// The proposal `written`, as a server of `site` would take it.
fn checked(
    site: &SiteConfiguration,
    written: &WrittenProposal<'_>,
) -> Result<Proposal, ProposalRefusal> {
    let rules = ProposalRules {
        base: site.base_address(),
        path: written.path,
        made: written.made,
    };
    let clean = |html: &str| Insertions.snippet(html, site.html());
    Proposal::of_a_test(written.json, &rules, clean)
}

/// What proposals are checked and judged with, for a site at `base` that permits `html`, when its theme
/// has `rules`, shows menus at `locations`, and has these widgets `placed`.
fn proposing(
    (rules, locations, placed): (Option<AcceptanceRules>, Locations, BTreeSet<PluginWidget>),
    base: BaseAddress,
    html: PermittedHtml,
) -> Proposing<Insertions, MemorySnippets> {
    Proposing {
        rules,
        locations,
        placed,
        base,
        html,
        mode: Mode::Serving,
        markup: Insertions,
        snippets: MemorySnippets::new(SNIPPET_BYTES),
    }
}

/// What tests run with.
const fn ports<'a, M: Metrics>(
    sandbox: &'a WasmSandbox,
    metrics: &'a M,
    proposing: &'a Proposing<Insertions, MemorySnippets>,
) -> TrialPorts<'a, WasmSandbox, MemoryStates, M, Insertions, MemorySnippets> {
    TrialPorts {
        sandbox,
        states: MemoryStates::default,
        metrics,
        proposing,
    }
}

/// Runs the tests of `file`, which is in `folder`.
fn run_file<M: Metrics>(
    (sandbox, metrics): (&WasmSandbox, &M),
    package: &TrialPackage<PreparedModule, Compiled>,
    folder: &Path,
    file: &TestFile,
) -> Result<Vec<TrialReport>, Refusal> {
    let Some(site) = &file.site else {
        return Ok(BaseAddress::parse(TestFile::BASE).map_or_default(|base| {
            let proposing = proposing(<_>::default(), base, PermittedHtml::default());
            let ports = ports(sandbox, metrics, &proposing);
            run_trial(&ports, &Markdown, package, file)
        }));
    };
    let place = folder.join(site);
    let (site, _) = load_site(&TomlFiles, metrics, &place)
        .map_err(|invalid| Refusal::invalid_files("invalid-site", invalid, TESTED))?;
    // The folder of the index is removed when the tests are over.
    let offered = component::of_folder((&place, &site), metrics);
    let (_folder, index) = indexed(&place, offered.rules(&site), TESTED, metrics)?;
    let rules = offered.rules(&site);
    let icon = site_icon(&ContentDirectory, &place, &Markdown, rules);
    let trial = TrialSite {
        engine: &Templates,
        index: &index,
        site: &site,
        components: &offered.components,
        library: &offered.library,
        rendered: &MemoryItems::new(RENDERED_BYTES),
        markup: &Markdown,
        built_in: &crate::serve::PAGES,
        media: &media(&place),
        icon: icon.as_ref(),
        kept_out: false,
    };
    let manifest = package.manifest();
    if manifest.kind == ExtensionKind::Plugin {
        let (base, html) = (site.base_address().clone(), site.html().clone());
        let proposing = proposing(<_>::default(), base, html);
        let ports = ports(sandbox, metrics, &proposing);
        return Ok(run_plugin_trial(&ports, package, &trial, file));
    }
    // A child shows the site with what its parent says, too.
    let own = (&manifest.templates, &manifest.accepts);
    let (said, accepts) = package
        .child()
        .map_or(own, |child| (&child.said, &child.accepts));
    let placed = site.regions().of_plugins(&said.regions);
    let proposing = proposing(
        (Some(accepts.clone()), said.locations.clone(), placed),
        site.base_address().clone(),
        site.html().clone(),
    );
    Ok(run_theme_trial(
        &ports(sandbox, metrics, &proposing),
        package,
        &trial,
        file,
    ))
}

/// What the files that have problems belong to.
const TESTED: &str = "the site of the tests";

/// An index of the content of the site in the folder `place`, made with `rules`, in a folder of its own that is
/// removed with the value.
/// `subject` says which site it is when its content has problems.
pub fn indexed(
    place: &Path,
    rules: SiteRules<'_>,
    subject: &'static str,
    metrics: &impl Metrics,
) -> Result<(TempDir, <SiteIndex as IndexStore>::Index), Refusal> {
    let formats = Formats {
        front_matter: &DocumentFrontMatter,
        markup: &Markdown,
    };
    let commit = CommitId::from_bytes([0; 20]);
    let source = (&ContentDirectory, place);
    tempfile::tempdir()
        .map_err(|error| {
            RebuildError::Index(IndexError::Unwritable {
                path: std::env::temp_dir(),
                reason: error.to_string(),
            })
        })
        .and_then(|folder| {
            let store = SiteIndex::new(folder.path().to_path_buf());
            index_files(source, &commit, formats, &store, metrics, rules)
                .and_then(|_| store.open().map_err(RebuildError::from))
                .map(|index| (folder, index))
        })
        .map_err(|error| match error {
            RebuildError::Invalid(invalid) => {
                Refusal::invalid_files("invalid-site", invalid, subject)
            }
            other => Refusal::new(
                ExitStatus::InvalidInput,
                "invalid-site",
                format!("{}: the site cannot be indexed: {other}", place.display()),
            ),
        })
}

/// The media files of the site at `place`, each by its path from there.
pub fn media(place: &Path) -> BTreeSet<String> {
    let entries = ContentDirectory.entries(&place.join(MEDIA_DIRECTORY));
    entries
        .into_iter()
        .flatten()
        .filter(|entry| entry.kind == EntryKind::File)
        .map(|entry| {
            let parts = entry.path.iter().map(|part| part.to_string_lossy());
            let parts: Vec<_> = std::iter::once(MEDIA_DIRECTORY.into())
                .chain(parts)
                .collect();
            parts.join("/")
        })
        .collect()
}

/// The test files that `files` names, or else those in the project's `tests` folder in name
/// order.
fn sources(project: &Path, files: &[PathBuf]) -> Result<Vec<Source>, Refusal> {
    let named = if files.is_empty() {
        let tests = project.join("tests");
        let mut found: Vec<PathBuf> = fs::read_dir(&tests)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "toml")
            })
            .collect();
        found.sort();
        if found.is_empty() {
            return Err(Refusal::new(
                ExitStatus::NoInput,
                "no-tests",
                format!(
                    "{}: there are no test files (`*.toml`); write one as docs/guide/extensions.md \
                     shows, or name one",
                    tests.display()
                ),
            ));
        }
        found
            .into_iter()
            .map(|path| {
                let shown = path
                    .strip_prefix(project)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                (path, shown.replace('\\', "/"))
            })
            .collect()
    } else {
        files
            .iter()
            .map(|path| (current_directory().join(path), path.display().to_string()))
            .collect::<Vec<_>>()
    };
    named
        .into_iter()
        .map(|(path, shown)| {
            let text = if shown == STANDARD_INPUT {
                let mut text = String::new();
                io::stdin().read_to_string(&mut text).map(|_| text)
            } else {
                fs::read_to_string(&path)
            };
            let shown = if shown == STANDARD_INPUT {
                "standard input".to_owned()
            } else {
                shown
            };
            // That of standard input is the current one, in which `path` is.
            let folder = path.parent().unwrap_or(&path).to_path_buf();
            text.map(|text| Source {
                shown: shown.clone(),
                folder,
                text,
            })
            .map_err(|error| {
                let status = if error.kind() == io::ErrorKind::NotFound {
                    ExitStatus::NoInput
                } else {
                    ExitStatus::InvalidInput
                };
                Refusal::new(
                    status,
                    "unreadable-test-file",
                    format!("{shown}: the test file cannot be read: {error}"),
                )
            })
        })
        .collect()
}

/// The report for people: each file, each test with `ok` or `FAIL`, each difference, and the
/// count.
fn text(results: &[(String, Vec<TrialReport>)]) -> String {
    let mut text = String::new();
    let (mut tests, mut failed) = (0, 0);
    for (shown, reports) in results {
        let _ = writeln!(text, "{shown}");
        for report in reports {
            tests += 1;
            let passed = report.passed();
            failed += usize::from(!passed);
            let mark = if passed { "ok  " } else { "FAIL" };
            let _ = writeln!(text, "  {mark}  {}", report.name);
            for difference in &report.differences {
                let _ = writeln!(text, "        {difference}");
            }
            for step in &report.steps {
                for difference in &step.differences {
                    let _ = writeln!(text, "        {} {difference}", step_name(step));
                }
                // Why a server refuses a request, a caller is never told.
                let refused =
                    matches!(step.sent, Some(Sent::Endpoint(_))) && !step.differences.is_empty();
                if let Some(reason) = step.result.fault.as_ref().filter(|_| refused) {
                    let _ = writeln!(text, "        {} reason: {reason}", step_name(step));
                }
            }
        }
    }
    let tests_word = if tests == 1 { "test" } else { "tests" };
    let _ = writeln!(text, "{tests} {tests_word}, {failed} failed");
    text
}

/// `start`, or the step's number and what it sends, such as `step 1 (request.received)`.
fn step_name(step: &StepReport) -> String {
    match &step.sent {
        None => "start".to_owned(),
        Some(Sent::Event(inputs)) => format!("step {} ({})", step.step, inputs.name().as_str()),
        Some(Sent::PluginEvent { event, .. }) => format!("step {} ({})", step.step, event.name()),
        Some(Sent::Get(get)) => format!("step {} (GET {})", step.step, get.address),
        Some(Sent::Endpoint(sent)) => {
            format!("step {} ({} {})", step.step, sent.method, sent.address)
        }
        Some(Sent::Sitemap) => format!("step {} (sitemap)", step.step),
        Some(Sent::Robots) => format!("step {} (robots)", step.step),
    }
}

/// The JSON of a test (docs/schemas/extension-test.schema.json).
fn trial_json(report: &TrialReport) -> Value {
    json!({
        "name": report.name,
        "passed": report.passed(),
        "steps": report.steps.iter().map(step_json).collect::<Vec<_>>(),
        "refused_settings": report.refused_settings.iter().map(|one| json!({
            "setting": one.setting,
            "message": one.message,
        })).collect::<Vec<_>>(),
        "differences": differences_json(&report.differences),
    })
}

/// The JSON of `differences`.
fn differences_json(differences: &[Difference]) -> Value {
    differences
        .iter()
        .map(|difference| {
            json!({
                "field": difference.field,
                "expected": difference.expected,
                "found": difference.found,
            })
        })
        .collect()
}

fn step_json(step: &StepReport) -> Value {
    let result = &step.result;
    let counts = |pairs: Vec<(&str, u64)>| -> Map<String, Value> {
        pairs
            .into_iter()
            .map(|(name, count)| (name.to_owned(), json!(count)))
            .collect()
    };
    json!({
        "step": step.step,
        "send": match &step.sent {
            None => "start".to_owned(),
            Some(Sent::Event(inputs)) => inputs.name().as_str().to_owned(),
            Some(Sent::PluginEvent { event, .. }) => event.name().to_string(),
            Some(Sent::Get(_)) => "get".to_owned(),
            Some(Sent::Endpoint(_)) => "call".to_owned(),
            Some(Sent::Sitemap) => "sitemap".to_owned(),
            Some(Sent::Robots) => "robots".to_owned(),
        },
        "outcome": result.outcome.as_str(),
        "fault": result.fault,
        "work": result.work,
        "lines": result.lines.iter().map(|line| json!({
            "level": line.level.as_str(),
            "text": line.text,
        })).collect::<Vec<_>>(),
        "lines_left_out": result.lines_left_out,
        "denied": counts(result.denied.iter().map(|(one, count)| (one.as_str(), *count)).collect()),
        "out_of_phase": counts(
            result.out_of_phase.iter().map(|(one, count)| (one.as_str(), *count)).collect()
        ),
        "proposals": result.proposals.iter().map(Proposal::to_json).collect::<Vec<_>>(),
        "refused": counts(
            result.refused.iter().map(|(one, count)| (one.as_str(), *count)).collect()
        ),
        "emitted": result.emitted.iter().map(Emission::to_json).collect::<Vec<_>>(),
        "not_emitted": counts(
            result.not_emitted.iter().map(|(one, count)| (one.as_str(), *count)).collect()
        ),
        "decisions": result.decisions.iter().map(|one| one.as_str()).collect::<Vec<_>>(),
        "differences": differences_json(&step.differences),
        "get": match &step.sent {
            Some(Sent::Get(get)) => Some(&get.address),
            _ => None,
        },
        "answer": result.answer.as_ref().map(answer_json),
        "call": match &step.sent {
            Some(Sent::Endpoint(sent)) => Some(&sent.address),
            _ => None,
        },
        "reply": result.reply.as_ref().map(reply_json),
        "refused_calls": counts(
            result.refused_calls.iter().map(|(one, count)| (one.as_str(), *count)).collect()
        ),
        "calls": result.calls.iter().map(call_json).collect::<Vec<_>>(),
        "sitemap": result.sitemap.as_ref().map(sitemap_json),
        "robots": result.robots,
    })
}

/// The JSON of what an extension decided about the sitemap.
fn sitemap_json(changes: &SitemapChanges) -> Value {
    let not_added = changes.not_added.iter();
    json!({
        "adds": changes.adds,
        "leaves_out": changes.leaves_out,
        "not_added": not_added.map(|(address, reason)| json!({
            "address": address,
            "reason": reason.as_str(),
        })).collect::<Vec<_>>(),
    })
}

/// The JSON of a call to a service, without what it says.
fn call_json(
    MadeCall {
        call,
        waited,
        outcome,
    }: &MadeCall,
) -> Value {
    json!({
        "host": call.service().as_str(),
        "method": call.method().as_str(),
        "path": call.path(),
        "waited": waited,
        "outcome": outcome,
    })
}

/// The JSON of what an endpoint answered.
fn reply_json(reply: &Replied) -> Value {
    json!({
        "status": reply.status,
        "type": reply.of(),
        "headers": reply.headers,
        "redirect": reply.redirect(),
        "content": std::str::from_utf8(&reply.content).ok(),
        "bytes": reply.content.len(),
    })
}

/// The JSON of what a theme answered, without the page.
fn answer_json(answer: &Answered) -> Value {
    json!({
        "route": answer.route,
        "status": answer.status,
        "headers": answer.headers,
        "template": answer.template.as_ref().map(|(name, _)| name),
        "theme": answer.theme,
        "tried": answer.tried,
        "redirect": answer.redirect,
        "built_in": answer.built_in,
        "entries": answer.entries,
    })
}
