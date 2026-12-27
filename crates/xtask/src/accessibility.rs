//! The guardrail `accessibility` (specs/032-default-theme/research.md R14): Chromium without a window shows
//! every page of the default theme's test sites, narrow and wide, light and dark, and `axe-core` checks each
//! against WCAG 2.2, levels A and AA. Of pictures in several widths, a narrow screen must load a small one
//! (specs/037-media-references SC-006).
//!
//! The pages come from a test of `whisper`, which asks a server for them. The checker is itself checked in
//! every run: it has to find what is wrong on purpose in one more page.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::chromium::{CHROMIUM_BUILD, Machine, chromium};
use crate::commands::{Planned, failure, printed, run_all};
use crate::report::{Finding, Outcome};
use crate::runner::ToolRunner;
use crate::tools::{NPM, SDK_FIXTURES};

const RULE: &str = "accessibility";

/// The starter of themes, which is the default theme: without it there is nothing to look at.
const THEME: &str = "crates/whisper/starters/theme";

/// The checker, in the packages of the npm project that holds it.
const CHECKER: &str = "node_modules/axe-core/axe.min.js";

/// Where the guardrail works.
const WORK: &str = "target/accessibility";

/// The test that writes the pages to the file that `WHISPER_PAGES` names.
const TEST: &str = "test(=accessibility::every_page_can_be_used_without_seeing_it)";

/// How long Chromium may take before it is stopped. It takes seconds.
const LIMIT: Duration = Duration::from_secs(60);

/// How long the pages may believe to have, in milliseconds: time passes at once while nothing happens.
const BUDGET: &str = "--virtual-time-budget=600000";

/// A page with faults, which the checker has to find: grey text on white, a picture without words,
/// more width than any screen has, and a picture that is said to be wider than it is shown.
const FAULTY: &str = "<!DOCTYPE html><html lang=\"en\"><head><title>x</title></head><body><main><h1>x</h1>\
    <p style=\"color:#999;background:#fff;width:3000px\">Hard to read</p><img src=\"data:,\">\
    <img alt=\"x\" sizes=\"3000px\" srcset=\"https://widths.invalid/small 320w, https://widths.invalid/large 4000w\"></main></body></html>";
/// What the checker says of these, and whether it looks for it on every screen or on narrow ones only.
const FAULTS: [(&str, bool); 4] = [
    ("color-contrast", true),
    ("image-alt", true),
    ("pixels wide", true),
    ("a telephone loads", false),
];

/// What the checker says of one page, as it was shown once.
#[derive(Deserialize)]
struct View {
    page: String,
    width: u32,
    mode: String,
    problems: Vec<String>,
    passed: u32,
}

/// What the script of the checker writes.
#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    views: Vec<View>,
    #[serde(default)]
    error: Option<String>,
}

/// Looks at every page of the default theme in the workspace at `root`, on `machine`.
///
/// It does not apply on Windows, nor to a workspace without the theme.
pub fn accessibility_guardrail<R: ToolRunner>(
    root: &Path,
    machine: &Machine,
    runner: &R,
) -> Outcome {
    if machine.system == "windows" {
        let reason = "pages are looked at on macOS and Linux";
        return Outcome::NotApplicable(reason.to_owned());
    }
    if !root.join(THEME).is_dir() {
        return Outcome::NotApplicable(format!("there is no {THEME}"));
    }
    looked_at(root, machine, runner).unwrap_or_else(|(location, message)| {
        Outcome::failed(Finding::new(RULE, location, message))
    })
}

/// Why the pages were not looked at: where, and what happened.
type NotSeen = (String, String);

fn looked_at<R: ToolRunner>(
    root: &Path,
    machine: &Machine,
    runner: &R,
) -> Result<Outcome, NotSeen> {
    let program = chromium(machine, runner).map_err(|why| ("Chromium".to_owned(), why))?;
    let work = root.join(WORK);
    let pages = work.join("pages.json");
    // The pages of another run must not be taken for those of this one.
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|error| (WORK.to_owned(), error.to_string()))?;
    let work = work.canonicalize().unwrap_or(work);
    for (planned, result) in run_all(asking(&work), root, runner) {
        if let Some(output) = failure(&result) {
            return Err((planned.command_line(), output));
        }
    }
    let read = |path: &Path| {
        let text = fs::read_to_string(path);
        text.map_err(|error| (path.display().to_string(), error.to_string()))
    };
    let checker = read(&root.join(SDK_FIXTURES).join(CHECKER))?;
    let page = document(&checker, &read(&pages)?)
        .map_err(|error| (pages.display().to_string(), error.to_string()))?;
    let file = work.join("check.html");
    let program = program.display().to_string();
    fs::write(&file, page)
        .map_err(|error| (file.display().to_string(), error.to_string()))
        .and_then(|()| shown(&program, &work, runner).map_err(|why| (program.clone(), why)))
        .map(|answer| judged(&answer))
}

/// The commands that install the checker and write the pages to the folder `work`.
fn asking(work: &Path) -> Vec<Planned> {
    let planned = |program: &str, args: &[&str]| {
        let args = args.iter().map(|&arg| arg.to_owned()).collect();
        Planned::new(program, args, program)
    };
    let npm = ["ci", "--no-audit", "--no-fund", "--prefix", SDK_FIXTURES];
    let pages = format!("WHISPER_PAGES={}", work.join("pages.json").display());
    let cargo = [
        "cargo",
        "nextest",
        "run",
        "--locked",
        "--package",
        "whisper",
    ];
    let test = [&[pages.as_str()][..], &cargo, &["--test", "it", "-E", TEST]].concat();
    vec![planned(NPM, &npm), planned("env", &test)]
}

/// The page that shows the others: `pages` is the list that the test wrote, of names and HTML.
fn document(checker: &str, pages: &str) -> serde_json::Result<String> {
    let checker = checker.replace("</script", "<\\/script");
    let script = include_str!("accessibility.js");
    serde_json::from_str(pages)
        .and_then(|mut all: Vec<(String, String)>| {
            all.push((String::new(), FAULTY.to_owned()));
            serde_json::to_string(&all)
        })
        .map(|all| {
            // Nothing in it begins or ends an element, or a comment.
            let all = all.replace('<', "\\u003c");
            format!(
                "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>x</title></head>\
                 <body><pre id=\"answer\"></pre><script id=\"axe\">{checker}</script>\
                 <script id=\"pages\" type=\"application/json\">{all}</script>\
                 <script>{script}</script></body></html>"
            )
        })
}

/// What the checker wrote when `program` showed the page in the folder `work`.
fn shown<R: ToolRunner>(program: &str, work: &Path, runner: &R) -> Result<Answer, String> {
    let profile = format!("--user-data-dir={}", work.join("profile").display());
    let file = format!("file://{}", work.join("check.html").display());
    let args = [
        "--headless",
        "--disable-gpu",
        "--force-device-scale-factor=3",
        "--no-first-run",
        "--disable-background-networking",
        "--host-resolver-rules=MAP * ~NOTFOUND",
        &profile,
        BUDGET,
        "--dump-dom",
        &file,
    ];
    let mut result = runner.run_within(program, &args, work, LIMIT);
    // Containers, and systems that keep programs from making sandboxes, need this; others do without. It opens
    // nothing but the pages of the project's own tests.
    if failure(&result).is_some_and(|said| said.contains("--no-sandbox")) {
        let args = [&["--no-sandbox"][..], &args].concat();
        result = runner.run_within(program, &args, work, LIMIT);
    }
    let page = printed(result)?;
    let written = page
        .split_once("BEGIN{")
        .and_then(|(_, rest)| rest.split_once("}END"))
        .map(|(inner, _)| format!("{{{inner}}}"));
    let text = written.ok_or("it wrote the page before the checker was done")?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// What `answer` means for the change: every problem of every page, unless the checker itself failed.
fn judged(answer: &Answer) -> Outcome {
    let checker = |message: String| Outcome::failed(Finding::new(RULE, "the checker", message));
    if let Some(error) = &answer.error {
        return checker(error.clone());
    }
    let (faulty, pages): (Vec<&View>, Vec<&View>) =
        answer.views.iter().partition(|view| view.page.is_empty());
    for (fault, everywhere) in FAULTS {
        let found = |view: &&View| {
            let told = view.problems.iter().any(|problem| problem.contains(fault));
            told || (!everywhere && view.width >= 400)
        };
        if faulty.is_empty() || !faulty.iter().all(found) {
            let what = "it does not find what is wrong on purpose";
            return checker(format!("{what}: {fault}"));
        }
    }
    if pages.is_empty() || pages.iter().any(|view| view.passed == 0) {
        return checker("there was nothing to look at".to_owned());
    }
    let findings: Vec<Finding> = pages
        .iter()
        .filter(|view| !view.problems.is_empty())
        .map(|view| {
            let location = format!("{} at {} pixels, {}", view.page, view.width, view.mode);
            Finding::new(RULE, location, view.problems.join("\n"))
        })
        .collect();
    let views = pages.len();
    if findings.is_empty() {
        let note = format!("{views} views, with Chromium {CHROMIUM_BUILD}");
        return Outcome::PassedWith(vec![note]);
    }
    Outcome::from_findings(findings)
}
