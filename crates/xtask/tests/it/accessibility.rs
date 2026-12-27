//! Contract tests of the guardrail `accessibility` and of the Chromium that it uses
//! (specs/032-default-theme/research.md R14), with a runner that does what the real programs would.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use xtask::{
    CHROMIUM_BUILD, Machine, Outcome, ToolError, ToolOutput, ToolRunner, accessibility_guardrail,
    chromium,
};

use crate::temp::temp_workspace;

/// The archive of Linux and its SHA-256, and the program in it.
const PINNED: &str = "f0704c1ae4f70b50443d9b3aaa7f7c4552a79ae203d733de7348848a7a4a75e9";
const PROGRAM: &str = "chrome-linux/chrome";

/// What the checker says of the page that is wrong on purpose, and of one page in one view.
const FAULTY: &str = r#"{"page":"","width":320,"mode":"light","passed":1,
    "problems":["color-contrast: a","image-alt: b","the page is 3000 pixels wide in a frame of 320","a telephone loads the picture with 4000 pixels"]}"#;
const GOOD: &str = r#"{"page":"site /","width":320,"mode":"light","problems":[],"passed":9}"#;

/// Does what `curl`, `shasum`, `unzip`, `npm`, the test of `whisper`, and Chromium do.
struct Programs {
    /// The program that fails, by a part of its command line, and what it says.
    failing: Option<(&'static str, &'static str)>,
    /// The SHA-256 of what is fetched.
    sum: &'static str,
    /// What the archive has, below the folder it is unpacked to.
    archive: &'static str,
    /// What the test of `whisper` writes.
    pages: Option<&'static str>,
    /// What Chromium writes, or nothing if it does not end.
    shown: Option<String>,
    ran: Mutex<Vec<String>>,
}

impl Default for Programs {
    fn default() -> Self {
        Self {
            failing: None,
            sum: PINNED,
            archive: PROGRAM,
            pages: Some(r#"[["site /","<p>a</p></script><!--"]]"#),
            shown: Some(page(&[FAULTY, GOOD])),
            ran: Mutex::default(),
        }
    }
}

/// The page as Chromium writes it when the checker is done.
fn page(views: &[&str]) -> String {
    let views = views.join(",");
    format!(r#"<html><pre id="answer">BEGIN{{"views":[{views}]}}END</pre></html>"#)
}

impl Programs {
    /// How many of the commands that ran have `part` in them.
    fn count(&self, part: &str) -> usize {
        let ran = self.ran.lock().unwrap();
        ran.iter().filter(|line| line.contains(part)).count()
    }
}

impl ToolRunner for Programs {
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Result<ToolOutput, ToolError> {
        let line = format!("{program} {}", args.join(" "));
        self.ran.lock().unwrap().push(line.clone());
        let done = |status, stdout: String, stderr: &str| {
            Ok(ToolOutput {
                status,
                stdout,
                stderr: stderr.to_owned(),
            })
        };
        if let Some((part, said)) = self.failing
            && line.contains(part)
            && !line.contains("--no-sandbox")
        {
            return done(1, String::new(), said);
        }
        match program {
            "curl" => fs::write(dir.join("archive.zip"), "zip").unwrap(),
            "shasum" => return done(0, format!("{}  archive.zip\n", self.sum), ""),
            "unzip" => {
                let file = dir.join("whole").join(self.archive);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, "program").unwrap();
            }
            "env" => {
                let to = args
                    .first()
                    .unwrap()
                    .strip_prefix("WHISPER_PAGES=")
                    .unwrap();
                if let Some(pages) = self.pages {
                    fs::write(to, pages).unwrap();
                }
            }
            _ => {}
        }
        done(0, String::new(), "")
    }

    fn run_within(
        &self,
        program: &str,
        args: &[&str],
        dir: &Path,
        limit: std::time::Duration,
    ) -> Result<ToolOutput, ToolError> {
        assert_eq!(limit.as_secs(), 60);
        let ran = self.run(program, args, dir)?;
        match &self.shown {
            Some(_) if !ran.success() => Ok(ran),
            Some(stdout) => Ok(ToolOutput {
                stdout: stdout.clone(),
                ..ran
            }),
            None => Err(ToolError::Stopped {
                program: program.to_owned(),
                limit,
            }),
        }
    }
}

/// A workspace with the theme and the checker.
fn workspace(name: &str) -> PathBuf {
    let checker =
        "crates/whisper/tests/fixtures/sdk/assemblyscript/node_modules/axe-core/axe.min.js";
    let theme = "crates/whisper/starters/theme/templates/index.html";
    let files: [(&str, &[u8]); 2] = [(checker, b"axe('</script>')"), (theme, b"x")];
    temp_workspace(name, &files).unwrap()
}

/// A machine with Linux that keeps what it fetches in `root`.
fn linux(root: &Path) -> Machine {
    let cache = root.join("cache").into_os_string();
    Machine::new("linux", "x86_64", |name| {
        (name == "XDG_CACHE_HOME").then(|| cache.clone())
    })
}

/// Every finding of a failure, and otherwise what it is instead.
fn said(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Failed(findings) => {
            let findings = findings.iter();
            let findings = findings.map(|one| format!("{}: {}", one.location, one.message));
            findings.collect::<Vec<_>>().join("\n")
        }
        other => format!("{other:?}"),
    }
}

#[test]
fn chromium_is_kept_where_the_system_keeps_what_can_be_fetched_again() {
    let machine = |system, set: &'static [(&str, &str)]| {
        Machine::new(system, "x86_64", |name| {
            let found = set.iter().find(|(known, _)| *known == name);
            found.map(|(_, value)| OsString::from(value))
        })
    };
    let home = &[("HOME", "/home/ana"), ("XDG_CACHE_HOME", "")];
    let caches = |machine: Machine| machine.cache.unwrap();
    assert_eq!(
        caches(machine("linux", home)),
        Path::new("/home/ana/.cache")
    );
    assert_eq!(
        caches(machine("macos", home)),
        Path::new("/home/ana/Library/Caches")
    );
    let own = &[("HOME", "/home/ana"), ("XDG_CACHE_HOME", "/kept")];
    assert_eq!(caches(machine("linux", own)), Path::new("/kept"));
    let named = machine("linux", &[("WHISPER_CHROMIUM", "/usr/bin/chromium")]);
    assert_eq!(named.cache, None);
    assert_eq!(named.chromium.unwrap(), Path::new("/usr/bin/chromium"));
    let this = Machine::this();
    assert_eq!(this.system, std::env::consts::OS);
}

#[test]
fn chromium_is_fetched_once_and_then_found() {
    let root = temp_workspace("chromium-once", &[]).unwrap();
    let programs = Programs::default();
    let first = chromium(&linux(&root), &programs).unwrap();
    let builds = root
        .join("cache/whispercms-dev/chromium")
        .join(CHROMIUM_BUILD);
    assert_eq!(first, builds.join("linux-x64").join(PROGRAM));
    for _ in 0..3 {
        assert_eq!(chromium(&linux(&root), &programs).as_ref(), Ok(&first));
    }
    assert_eq!(programs.count("curl"), 1);
    let address = format!("snapshots/Linux_x64/{CHROMIUM_BUILD}/chrome-linux.zip");
    assert_eq!(programs.count(&address), 1);
    // Neither the archive nor the folder that it was unpacked in stays.
    assert_eq!(fs::read_dir(builds).unwrap().count(), 1);
}

#[test]
fn nothing_is_kept_of_an_archive_that_is_not_the_pinned_one_or_not_whole() {
    let wrong = Programs {
        sum: "0000",
        ..Programs::default()
    };
    let empty = Programs {
        archive: "other/chrome",
        ..Programs::default()
    };
    let failing = |part| Programs {
        failing: Some((part, "no such thing")),
        ..Programs::default()
    };
    for (name, programs, why) in [
        ("sum", wrong, "its SHA-256 is 0000, not f0704c1a"),
        ("curl", failing("curl"), "`curl --fail"),
        ("shasum", failing("shasum"), "no such thing"),
        ("unzip", failing("unzip"), "`unzip -q archive.zip"),
        (
            "empty",
            empty,
            "chrome-linux.zip has no chrome-linux/chrome",
        ),
    ] {
        let root = temp_workspace(&format!("chromium-{name}"), &[]).unwrap();
        let error = chromium(&linux(&root), &programs).unwrap_err();
        assert!(error.contains(why), "{name}: {error}");
        let builds = root
            .join("cache/whispercms-dev/chromium")
            .join(CHROMIUM_BUILD);
        assert_eq!(fs::read_dir(builds).unwrap().count(), 0, "{name}");
    }
    // A folder with something else is in its place, which no system replaces.
    let place = format!("cache/whispercms-dev/chromium/{CHROMIUM_BUILD}/linux-x64/other");
    let root = temp_workspace("chromium-place", &[(&place, b"x")]).unwrap();
    let error = chromium(&linux(&root), &Programs::default()).unwrap_err();
    assert!(error.contains("linux-x64: "), "{error}");
    // It cannot be kept where there is no folder.
    let root = temp_workspace("chromium-file", &[("cache", b"a file")]).unwrap();
    assert!(chromium(&linux(&root), &Programs::default()).is_err());
}

/// Has another run finish while this one unpacks, which this one then uses.
struct Another(Programs, PathBuf);

impl ToolRunner for Another {
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Result<ToolOutput, ToolError> {
        if program == "unzip" {
            fs::create_dir_all(self.1.parent().unwrap()).unwrap();
            fs::write(&self.1, "of the other run").unwrap();
        }
        self.0.run(program, args, dir)
    }
}

#[test]
fn two_runs_at_once_end_with_one_chromium() {
    let root = temp_workspace("chromium-two", &[]).unwrap();
    let builds = root
        .join("cache/whispercms-dev/chromium")
        .join(CHROMIUM_BUILD);
    let program = builds.join("linux-x64").join(PROGRAM);
    let another = Another(Programs::default(), program.clone());
    assert_eq!(chromium(&linux(&root), &another).as_ref(), Ok(&program));
    assert_eq!(fs::read_to_string(program).unwrap(), "of the other run");
}

#[test]
fn an_installed_chromium_can_be_named_and_is_needed_where_there_is_none_to_fetch() {
    let root = temp_workspace("chromium-named", &[("bin/chromium", b"x")]).unwrap();
    let programs = Programs::default();
    let mut machine = linux(&root);
    "aarch64".clone_into(&mut machine.processor);
    let error = chromium(&machine, &programs).unwrap_err();
    for part in [
        "linux on aarch64",
        "apt-get install chromium",
        "WHISPER_CHROMIUM",
    ] {
        assert!(error.contains(part), "{error}");
    }
    machine.chromium = Some(root.join("bin/chromium"));
    assert_eq!(chromium(&machine, &programs), Ok(root.join("bin/chromium")));
    machine.chromium = Some(root.join("bin/nothing"));
    let error = chromium(&machine, &programs).unwrap_err();
    assert!(error.contains("WHISPER_CHROMIUM names no file"), "{error}");
    let nowhere = Machine {
        cache: None,
        ..linux(&root)
    };
    assert!(chromium(&nowhere, &programs).is_err());
    assert_eq!(programs.count(""), 0);
}

#[test]
fn it_applies_where_there_is_a_theme_and_not_on_windows() {
    let root = workspace("accessibility-where");
    let programs = Programs::default();
    let windows = Machine {
        system: "windows".to_owned(),
        ..linux(&root)
    };
    let empty = temp_workspace("accessibility-empty", &[]).unwrap();
    for (root, machine) in [(&root, &windows), (&empty, &linux(&root))] {
        let outcome = accessibility_guardrail(root, machine, &programs);
        assert!(matches!(outcome, Outcome::NotApplicable(_)), "{outcome:?}");
    }
    assert_eq!(programs.count(""), 0);
}

#[test]
fn every_page_is_shown_and_one_that_is_wrong_on_purpose() {
    let root = workspace("accessibility-passes");
    let programs = Programs::default();
    let outcome = accessibility_guardrail(&root, &linux(&root), &programs);
    let note = format!("1 views, with Chromium {CHROMIUM_BUILD}");
    assert_eq!(outcome, Outcome::PassedWith(vec![note]));
    assert_eq!(programs.count("ci --no-audit"), 1);
    assert_eq!(programs.count("--no-sandbox"), 0);
    let shown = fs::read_to_string(root.join("target/accessibility/check.html")).unwrap();
    // The page and the checker cannot end the elements that they are in.
    assert_eq!(shown.matches("</script>").count(), 3, "{shown}");
    for part in [
        r"\u003c/script>\u003c!--",
        r"axe('<\/script>')",
        "width:3000px",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
}

#[test]
fn chromium_goes_without_its_sandbox_only_where_it_cannot_have_one() {
    let root = workspace("accessibility-sandbox");
    let programs = Programs {
        failing: Some((
            "--headless",
            "Running as root without --no-sandbox is not supported.",
        )),
        ..Programs::default()
    };
    let outcome = accessibility_guardrail(&root, &linux(&root), &programs);
    assert!(matches!(outcome, Outcome::PassedWith(_)), "{outcome:?}");
    assert_eq!(programs.count("--headless"), 2);
    assert_eq!(programs.count("--no-sandbox --headless"), 1);
}

#[test]
fn what_is_wrong_with_a_page_is_told_with_where_it_is() {
    let root = workspace("accessibility-finds");
    let bad = r#"{"page":"site /a/","width":1280,"mode":"dark","passed":9,
        "problems":["image-alt: Images need words: \u003cimg>","the page is 400 pixels wide"]}"#;
    let wide = FAULTY.replace("\"width\":320", "\"width\":1280");
    let wide = wide.replace("a telephone loads", "it loads");
    let programs = Programs {
        // What is wrong only for telephones is not missed in a wide frame.
        shown: Some(page(&[GOOD, bad, FAULTY, &wide])),
        ..Programs::default()
    };
    let outcome = accessibility_guardrail(&root, &linux(&root), &programs);
    assert_eq!(
        said(&outcome),
        "site /a/ at 1280 pixels, dark: image-alt: Images need words: <img>\nthe page is 400 pixels wide"
    );
}

/// Every way in which nothing was checked fails: silence is no pass.
#[test]
fn a_check_that_did_not_happen_fails() {
    let showing = |shown: String| Programs {
        shown: Some(shown),
        ..Programs::default()
    };
    let failing = |part| Programs {
        failing: Some((part, "no such thing")),
        ..Programs::default()
    };
    let writing = |pages| Programs {
        pages,
        ..Programs::default()
    };
    let unseen = GOOD.replace("\"passed\":9", "\"passed\":0");
    let error = r#"BEGIN{"error":"TypeError: axe"}END"#;
    let cases = [
        ("fetch", failing("curl"), "Chromium: `curl"),
        ("npm", failing("ci --no-audit"), "no such thing"),
        ("test", failing("nextest"), "no such thing"),
        ("pages", writing(None), "pages.json: "),
        ("list", writing(Some("{}")), "pages.json: "),
        ("start", failing("--headless"), "chrome: no such thing"),
        (
            "early",
            showing("<html></html>".to_owned()),
            "before the checker was done",
        ),
        (
            "form",
            showing("BEGIN{\"views\":1}END".to_owned()),
            "chrome: invalid type",
        ),
        (
            "error",
            showing(error.to_owned()),
            "the checker: TypeError: axe",
        ),
        (
            "blind",
            showing(page(&[GOOD])),
            "wrong on purpose: color-contrast",
        ),
        (
            "half-blind",
            showing(page(&[&FAULTY.replace("image-alt", "x"), GOOD])),
            "wrong on purpose: image-alt",
        ),
        ("none", showing(page(&[FAULTY])), "nothing to look at"),
        (
            "unseen",
            showing(page(&[FAULTY, &unseen])),
            "nothing to look at",
        ),
    ];
    for (name, programs, why) in cases {
        let root = workspace(&format!("accessibility-{name}"));
        let outcome = accessibility_guardrail(&root, &linux(&root), &programs);
        let told = said(&outcome);
        assert!(told.contains(why), "{name}: {told}");
    }
    let stopped = Programs {
        shown: None,
        ..Programs::default()
    };
    let root = workspace("accessibility-stopped");
    let told = said(&accessibility_guardrail(&root, &linux(&root), &stopped));
    assert!(told.contains("was stopped after 60 seconds"), "{told}");
}

/// A runner without programs has no use for a limit.
#[test]
fn a_runner_without_a_limit_of_its_own_runs_the_program_as_any_other() {
    let root = workspace("accessibility-limit");
    let another = Another(Programs::default(), root.join("other/chrome"));
    let told = said(&accessibility_guardrail(&root, &linux(&root), &another));
    assert!(told.contains("before the checker was done"), "{told}");
}

/// Writes a folder where the page has to be.
struct Blocking(Programs);

impl ToolRunner for Blocking {
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Result<ToolOutput, ToolError> {
        if program == "env" {
            fs::create_dir_all(dir.join("target/accessibility/check.html")).unwrap();
        }
        self.0.run(program, args, dir)
    }
}

#[test]
fn a_folder_in_which_it_cannot_work_is_told() {
    let root = workspace("accessibility-blocked");
    let told = said(&accessibility_guardrail(
        &root,
        &linux(&root),
        &Blocking(Programs::default()),
    ));
    assert!(told.contains("check.html: "), "{told}");
    let root = workspace("accessibility-file");
    fs::write(root.join("target"), "a file").unwrap();
    let programs = Programs::default();
    let told = said(&accessibility_guardrail(&root, &linux(&root), &programs));
    assert!(told.contains("target/accessibility: "), "{told}");
    // Without the package of the checker there is none.
    let root = temp_workspace(
        "accessibility-checker",
        &[("crates/whisper/starters/theme/a", b"")],
    );
    let root = root.unwrap();
    let told = said(&accessibility_guardrail(&root, &linux(&root), &programs));
    assert!(told.contains("axe.min.js: "), "{told}");
}
