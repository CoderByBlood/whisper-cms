//! Contract tests for the performance benchmarks' gate
//! (specs/017-performance-benchmarks/contracts/xtask-lib.md, contracts/xtask-cli.md), with a
//! scripted machine, so that they need neither Linux nor Valgrind.

use crate::temp;

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use crate::locked::locked;
use std::path::{Path, PathBuf};

use xtask::{
    Allowance, BenchmarkDescription, BenchmarksError, Bound, Comparison, Explanation, Measurement,
    Outcome, Tolerance, ToolError, ToolOutput, ToolRunner, Verdict, benchmarks_command,
    benchmarks_guardrail, compare, instructions, new_explanations, parse_descriptions,
    parse_explanations,
};

use temp::temp_workspace;

fn description(name: &str, tolerance: Option<f64>) -> BenchmarkDescription {
    BenchmarkDescription {
        name: name.to_owned(),
        rounds: 2,
        tolerance: tolerance.map(|percent| Tolerance {
            percent,
            reason: "It varies".to_owned(),
        }),
        at_most: None,
    }
}

/// The description of `name`, which may cost at most `times` times `of`.
fn bounded(name: &str, times: f64, of: &str) -> BenchmarkDescription {
    BenchmarkDescription {
        at_most: Some(Bound {
            times,
            of: of.to_owned(),
        }),
        ..description(name, None)
    }
}

fn measured(name: &str, cost: u64) -> Measurement {
    Measurement {
        name: name.to_owned(),
        cost,
        time: 1_500.0,
    }
}

fn explanation(name: &str, allowance: Allowance) -> Explanation {
    Explanation {
        benchmark: name.to_owned(),
        allowance,
        reason: "It checks more".to_owned(),
    }
}

// Descriptions.

#[test]
fn descriptions_are_parsed() {
    let parsed = parse_descriptions(
        r#"[{"name": "a/b-2", "rounds": 2},
            {"name": "a/c", "rounds": 2, "tolerance": {"percent": 10, "reason": "It varies"}}]"#,
    );
    let expected = vec![description("a/b-2", None), description("a/c", Some(10.0))];
    assert_eq!(parsed, Ok(expected.clone()));
    let percent: Vec<f64> = expected.iter().map(BenchmarkDescription::percent).collect();
    assert_eq!(percent, [5.0, 10.0]);
    let parsed = parse_descriptions(
        r#"[{"name": "t/render", "rounds": 2, "at_most": {"times": 4, "of": "t/by-hand"}},
            {"name": "t/by-hand", "rounds": 2}]"#,
    );
    assert_eq!(
        parsed,
        Ok(vec![
            bounded("t/render", 4.0, "t/by-hand"),
            description("t/by-hand", None)
        ])
    );
}

#[test]
fn a_description_that_breaks_a_rule_is_refused() {
    for (json, expected) in [
        ("nothing", "JSON"),
        (r#"[{"name": "a/b"}]"#, "rounds"),
        (
            r#"[{"name": "a/b", "rounds": 1}, {"name": "a/b", "rounds": 1}]"#,
            "`a/b` is described twice",
        ),
        (r#"[{"name": "a", "rounds": 1}]"#, "`a`"),
        (r#"[{"name": "/b", "rounds": 1}]"#, "`/b`"),
        (r#"[{"name": "a/", "rounds": 1}]"#, "`a/`"),
        (r#"[{"name": "a/b/c", "rounds": 1}]"#, "`a/b/c`"),
        (r#"[{"name": "A/b", "rounds": 1}]"#, "`A/b`"),
        (r#"[{"name": "a/b", "rounds": 0}]"#, "`a/b`"),
        (
            r#"[{"name": "a/b", "rounds": 1, "tolerance": {"percent": 10.1, "reason": "r"}}]"#,
            "10 %",
        ),
        (
            r#"[{"name": "a/b", "rounds": 1, "tolerance": {"percent": 0, "reason": "r"}}]"#,
            "10 %",
        ),
        (
            r#"[{"name": "a/b", "rounds": 1, "tolerance": {"percent": 7, "reason": " "}}]"#,
            "reason",
        ),
        (
            r#"[{"name": "a/b", "rounds": 1, "at_most": {"times": 0, "of": "a/c"}},
                {"name": "a/c", "rounds": 1}]"#,
            "the bound of the benchmark `a/b` must be a number of times over 0",
        ),
        (
            r#"[{"name": "a/b", "rounds": 1, "at_most": {"times": -2, "of": "a/c"}},
                {"name": "a/c", "rounds": 1}]"#,
            "over 0",
        ),
        (
            r#"[{"name": "a/b", "rounds": 1, "at_most": {"times": 4, "of": "a/b"}}]"#,
            "the bound of the benchmark `a/b` must name another benchmark, not `a/b`",
        ),
        (
            r#"[{"name": "a/b", "rounds": 1, "at_most": {"times": 4, "of": "a/c"}}]"#,
            "not `a/c`",
        ),
        (
            r#"[{"name": "a/b", "rounds": 1, "at_most": {"times": 4}}]"#,
            "JSON",
        ),
    ] {
        let refused = parse_descriptions(json).err().unwrap_or_default();
        assert!(refused.contains(expected), "{json}: {refused}");
    }
}

// Instructions.

#[test]
fn instructions_are_read_from_what_valgrind_prints() {
    let printed = "==7== Cachegrind, a high-precision tracing profiler\n==7== \n\
                   ==7== I refs:        1,234,567\n";
    assert_eq!(instructions(printed), Some(1_234_567));
    assert_eq!(instructions("==7== I   refs:      42"), Some(42));
    assert_eq!(instructions("==7== Command: x\n"), None);
    assert_eq!(instructions("==7== I refs:   many\n"), None);
}

// Explanations.

#[test]
fn explanations_are_parsed() {
    assert_eq!(parse_explanations("# none yet\n"), Ok(Vec::new()));
    let parsed = parse_explanations(
        "[[explanation]]\nbenchmark = \"a/b\"\nallow = 12\nreason = \"It checks more\"\n\
         [[explanation]]\nbenchmark = \"a/c\"\nremoved = true\nreason = \"It checks more\"\n",
    );
    assert_eq!(
        parsed,
        Ok(vec![
            explanation("a/b", Allowance::Rise(12.0)),
            explanation("a/c", Allowance::Removal),
        ])
    );
}

#[test]
fn an_explanation_that_breaks_a_rule_is_refused() {
    let entry = |lines: &str| format!("[[explanation]]\n{lines}\n");
    for (text, expected) in [
        ("nothing".to_owned(), "TOML"),
        ("[[explanations]]\n".to_owned(), "explanations"),
        (entry("allow = 1\nreason = \"r\""), "benchmark"),
        (entry("benchmark = \"a/b\"\nallow = 1"), "reason"),
        (
            entry("benchmark = \"a/b\"\nallow = 1\nreason = \" \""),
            "entry 1 (`a/b`)",
        ),
        (entry("benchmark = \"a/b\"\nreason = \"r\""), "`allow`"),
        (
            entry("benchmark = \"a/b\"\nallow = 1\nremoved = true\nreason = \"r\""),
            "`allow`",
        ),
        (
            entry("benchmark = \"a/b\"\nremoved = false\nreason = \"r\""),
            "`removed` can only be true",
        ),
        (
            entry("benchmark = \"a/b\"\nallow = 0\nreason = \"r\""),
            "over 0",
        ),
        (
            entry("benchmark = \"a/b\"\nallow = inf\nreason = \"r\""),
            "over 0",
        ),
        (
            entry("benchmark = \"a/b\"\nallow = 1\nreason = \"r\"\nwhy = \"w\""),
            "why",
        ),
    ] {
        let refused = parse_explanations(&text).err().unwrap_or_default();
        assert!(refused.contains(expected), "{text}: {refused}");
    }
}

#[test]
fn only_entries_the_base_does_not_hold_are_new() {
    let old = explanation("a/b", Allowance::Rise(12.0));
    let changed = explanation("a/b", Allowance::Rise(13.0));
    let now = [old.clone(), changed.clone()];
    assert_eq!(new_explanations(&now, &[old]), vec![changed]);
    assert_eq!(new_explanations(&now, &[]), now.to_vec());
}

// Comparing.

/// The comparison of `a/b`, which cost 1,000,000, at `cost` now.
fn of_one(
    cost: u64,
    tolerance: Option<f64>,
    explanations: &[Explanation],
) -> Result<Comparison, Vec<String>> {
    compare(
        Some("46c2ce6a1f0bcafe"),
        &[measured("a/b", 1_000_000)],
        &[measured("a/b", cost)],
        &[description("a/b", tolerance)],
        explanations,
    )
}

fn verdicts(comparison: &Comparison) -> Vec<(&str, &Verdict)> {
    comparison.verdicts().collect()
}

#[test]
fn a_rise_over_the_tolerance_fails() -> Result<(), Vec<String>> {
    for (cost, tolerance, expected) in [
        (1_000_000, None, Verdict::Unchanged),
        (1_049_999, None, Verdict::Unchanged),
        (1_050_000, None, Verdict::Unchanged),
        (1_050_001, None, Verdict::Slower),
        (1_099_999, Some(10.0), Verdict::Unchanged),
        // A rise of 12 % fails whatever the tolerance may be (SC-001).
        (1_120_000, Some(10.0), Verdict::Slower),
        (1_020_001, Some(2.0), Verdict::Slower),
        (990_001, None, Verdict::Unchanged),
        (990_000, None, Verdict::Faster),
        (500_000, None, Verdict::Faster),
    ] {
        let comparison = of_one(cost, tolerance, &[])?;
        assert_eq!(verdicts(&comparison), [("a/b", &expected)], "{cost}");
        assert_eq!(comparison.passed(), expected != Verdict::Slower, "{cost}");
        let word = format!("{expected:?}").to_lowercase();
        assert!(comparison.render().contains(&word), "{cost}");
    }
    Ok(())
}

#[test]
fn new_and_removed_benchmarks_are_told_in_order_of_name() -> Result<(), Vec<String>> {
    let comparison = compare(
        Some("46c2ce6a1f0bcafe"),
        &[measured("b/kept", 10), measured("a/gone", 10)],
        &[measured("c/added", 10), measured("b/kept", 10)],
        &[description("c/added", None), description("b/kept", None)],
        &[],
    )?;
    assert_eq!(
        verdicts(&comparison),
        [
            ("a/gone", &Verdict::Removed { reason: None }),
            ("b/kept", &Verdict::Unchanged),
            ("c/added", &Verdict::New),
        ]
    );
    assert!(!comparison.passed());
    Ok(())
}

#[test]
fn an_explanation_allows_the_rise_it_states() -> Result<(), Vec<String>> {
    let reason = "It checks more".to_owned();
    for (allow, expected) in [
        (9.9, Verdict::Slower),
        (
            10.0,
            Verdict::Explained {
                reason: reason.clone(),
            },
        ),
        (
            20.0,
            Verdict::Explained {
                reason: reason.clone(),
            },
        ),
    ] {
        let entry = explanation("a/b", Allowance::Rise(allow));
        let comparison = of_one(1_100_000, None, &[entry])?;
        assert_eq!(verdicts(&comparison), [("a/b", &expected)], "{allow}");
        assert_eq!(comparison.passed(), expected != Verdict::Slower);
    }
    let gone = compare(
        Some("46c2ce6a1f0bcafe"),
        &[measured("a/b", 10)],
        &[],
        &[],
        &[explanation("a/b", Allowance::Removal)],
    )?;
    let removed = Verdict::Removed {
        reason: Some(reason),
    };
    assert_eq!(verdicts(&gone), [("a/b", &removed)]);
    assert!(gone.passed());
    assert!(gone.render().contains("removed: It checks more"));
    Ok(())
}

#[test]
fn the_suggested_explanation_fits_the_next_run_too() -> Result<(), Vec<String>> {
    for (cost, suggested) in [(1_099_900, 11), (1_120_000, 13), (1_124_000, 13)] {
        let text = of_one(cost, None, &[])?.render();
        assert!(text.contains(&format!("allow = {suggested}\n")), "{text}");
    }
    Ok(())
}

#[test]
fn an_explanation_that_is_not_needed_is_noted() -> Result<(), Vec<String>> {
    let comparison = of_one(1_000_000, None, &[explanation("a/b", Allowance::Rise(9.0))])?;
    assert!(comparison.passed());
    let text = comparison.render();
    assert!(
        text.contains("the explanation for a/b is not needed"),
        "{text}"
    );
    Ok(())
}

#[test]
fn explanations_that_do_not_fit_are_refused() {
    let rise = || Allowance::Rise(9.0);
    let refused = of_one(
        1_000_000,
        None,
        &[
            explanation("a/b", rise()),
            explanation("a/b", rise()),
            explanation("a/typo", rise()),
            explanation("a/gone", Allowance::Removal),
        ],
    );
    let errors = refused.err().unwrap_or_default();
    assert_eq!(errors.len(), 3, "{errors:?}");
    for (error, expected) in errors.iter().zip(["a/b", "a/typo", "a/gone"]) {
        assert!(error.contains(&format!("`{expected}`")), "{error}");
    }
    // One that is still there was not removed.
    let kept = of_one(1_000_000, None, &[explanation("a/b", Allowance::Removal)]);
    assert!(kept.is_err(), "{kept:?}");
}

#[test]
fn the_report_is_the_table_of_the_contract() -> Result<(), Vec<String>> {
    let comparison = compare(
        Some("46c2ce6a1f0bcafe"),
        &[
            Measurement {
                time: 310_000.0,
                ..measured("ingestion/rebuild-index", 5_953_511)
            },
            measured("old/gone", 900),
            Measurement {
                time: 999.0,
                ..measured("policy/allowed", 19_045)
            },
        ],
        &[
            Measurement {
                time: 340_000.0,
                ..measured("ingestion/rebuild-index", 6_548_900)
            },
            Measurement {
                time: 2_500_000_000.0,
                ..measured("policy/allowed", 19_050)
            },
            measured("policy/denied", 7),
        ],
        &[
            description("ingestion/rebuild-index", None),
            description("policy/allowed", None),
            description("policy/denied", None),
        ],
        &[],
    )?;
    assert_eq!(
        comparison.render(),
        "\
base 46c2ce6a1f0b
benchmark                instructions at base        now   change  time at base        now
ingestion/rebuild-index             5,953,511  6,548,900  +10.0 %     310.00 µs  340.00 µs  slower
old/gone                                  900                           1.50 µs             removed
policy/allowed                         19,045     19,050   +0.0 %     999.00 ns     2.50 s  unchanged
policy/denied                                          7                           1.50 µs  new

ingestion/rebuild-index costs 10.0 % more; at most 5 % is allowed.
See it again, on Linux, with: cargo xtask benchmarks --base 46c2ce6a1f0b ingestion/rebuild-index
If the rise is worth it, add to benchmark-explanations.toml:
  [[explanation]]
  benchmark = \"ingestion/rebuild-index\"
  allow = 11
  reason = \"...\"

old/gone is gone. If that is meant, add to benchmark-explanations.toml:
  [[explanation]]
  benchmark = \"old/gone\"
  removed = true
  reason = \"...\"
"
    );
    Ok(())
}

#[test]
fn without_a_base_the_report_is_the_costs_alone() -> Result<(), Vec<String>> {
    let now = [measured("b/c", 1_234), measured("a/b", 12)];
    let described = [description("a/b", None), description("b/c", None)];
    let comparison = compare(None, &[], &now, &described, &[])?;
    assert!(comparison.passed());
    assert_eq!(
        comparison.render(),
        "\
nothing has changed since the base; the costs are
benchmark  instructions     time
a/b                  12  1.50 µs
b/c               1,234  1.50 µs
"
    );
    Ok(())
}

#[test]
fn a_bound_holds_whatever_the_base_costs() -> Result<(), Vec<String>> {
    let described = [
        bounded("t/render", 4.0, "t/by-hand"),
        description("t/by-hand", None),
    ];
    for (cost, holds) in [(301, true), (400, true), (401, false)] {
        let now = [measured("t/render", cost), measured("t/by-hand", 100)];
        for (commit, base) in [(None, &[][..]), (Some("46c2ce6a1f0bcafe"), &now[..])] {
            let comparison = compare(commit, base, &now, &described, &[])?;
            assert_eq!(comparison.passed(), holds, "{cost}");
            let report = comparison.render();
            let line = format!(
                "t/render costs {:.2} times t/by-hand; at most 4 is allowed\n",
                f64::from(u32::try_from(cost).unwrap_or_default()) / 100.0
            );
            assert!(report.contains(&line), "{report}");
            let advice = "\nt/render is over its bound. See it again, on Linux, with: \
                          cargo xtask benchmarks --base HEAD t/render t/by-hand\n";
            assert_eq!(report.contains(advice), !holds, "{report}");
        }
    }
    Ok(())
}

#[test]
fn a_bound_is_checked_only_when_both_benchmarks_are_measured() -> Result<(), Vec<String>> {
    let described = [
        bounded("t/render", 4.0, "t/by-hand"),
        description("t/by-hand", None),
    ];
    for now in [
        vec![measured("t/render", 900)],
        vec![measured("t/by-hand", 100)],
    ] {
        let comparison = compare(None, &[], &now, &described, &[])?;
        assert!(comparison.passed());
        assert!(!comparison.render().contains("times"));
    }
    Ok(())
}

// Running.

type Answer = Result<ToolOutput, ToolError>;

/// The machine's answer to every command, unless a test gives another one first: a site at commit
/// `feed`, started from `beef`, whose two benchmarks cost the same at both.
struct Machine {
    /// What was run: the folder's last part, `>`, and the command line.
    ran: Mutex<Vec<String>>,
    /// The program that was built, which exists so that it can be copied.
    built: PathBuf,
    /// The answer to a command line that holds the first text, instead of the usual one.
    answers: Vec<(&'static str, Answer)>,
}

fn ok(stdout: &str) -> Answer {
    ToolOutput {
        status: 0,
        stdout: stdout.to_owned(),
        stderr: String::new(),
    }
    .into_answer()
}

fn fails(message: &str) -> Answer {
    ToolOutput {
        status: 1,
        stdout: String::new(),
        stderr: message.to_owned(),
    }
    .into_answer()
}

/// Makes an answer of an output, so that the helpers above need no `Ok` around everything.
trait IntoAnswer {
    fn into_answer(self) -> Answer;
}

impl IntoAnswer for ToolOutput {
    fn into_answer(self) -> Answer {
        Ok(self)
    }
}

fn counted(count: &str) -> Answer {
    ToolOutput {
        status: 0,
        stdout: String::new(),
        stderr: format!("==1== I refs:   {count}\n"),
    }
    .into_answer()
}

const DESCRIBED: &str = r#"[{"name": "a/x", "rounds": 100}, {"name": "b/y", "rounds": 1}]"#;

impl ToolRunner for Machine {
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Answer {
        let program = program.replace('\\', "/");
        let folder = |path: &Path| {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        // As on Linux, whatever this runs on.
        let line = format!("{program} {}", args.join(" ")).replace('\\', "/");
        let line = line.replace("/benchmarks.exe ", "/benchmarks ");
        let line = line
            .split(' ')
            .map(|word| {
                word.rsplit_once("/whisper-benchmarks-")
                    .map_or(word, |(_, p)| p)
            })
            .collect::<Vec<_>>()
            .join(" ");
        locked(&self.ran).push(format!("{}> {line}", folder(dir)));
        if let Some((_, answer)) = self.answers.iter().find(|(text, _)| line.contains(text)) {
            return answer.clone();
        }
        if line.contains("cargo build") {
            let target = serde_json::json!({ "name": "benchmarks" });
            let artifact = serde_json::json!({
                "reason": "compiler-artifact", "target": target, "executable": self.built,
            });
            let other = "{\"reason\":\"compiler-artifact\",\"target\":{\"name\":\"domain\"},\"executable\":null}";
            return ok(&format!("{other}\n{artifact}\n"));
        }
        if program == "valgrind" {
            return match args {
                ["--version"] => ok("valgrind-3.22.0\n"),
                [.., "0"] => counted("1,000,000"),
                _ => counted("51,000,000"),
            };
        }
        match args {
            ["merge-base", ..] => ok("beef\n"),
            ["rev-parse", .., "v1^{commit}"] => ok("cafe\n"),
            ["rev-parse", ..] => ok("feed\n"),
            ["ls-tree", ..] => {
                ok("benchmark-explanations.toml\ncrates/whisper/tests/benchmarks/main.rs\n")
            }
            ["--describe"] => ok(DESCRIBED),
            ["--time", ..] => {
                ok(r#"[{"name": "a/x", "nanoseconds": 10.5}, {"name": "b/y", "nanoseconds": 20}]"#)
            }
            _ => ok(""),
        }
    }
}

impl Machine {
    /// A machine, and a workspace on it that holds `explanations`.
    fn new(
        name: &str,
        explanations: &str,
        answers: Vec<(&'static str, Answer)>,
    ) -> Result<(Self, PathBuf), String> {
        let files: [(&str, &[u8]); 2] = [
            ("built", b"program"),
            ("benchmark-explanations.toml", explanations.as_bytes()),
        ];
        let root = temp_workspace(&format!("benchmarks-{name}"), &files)?;
        let machine = Self {
            ran: Mutex::new(Vec::new()),
            built: root.join("built"),
            answers,
        };
        Ok((machine, root))
    }

    /// Where `text` is first in what was run.
    fn place(&self, text: &str) -> Option<usize> {
        locked(&self.ran)
            .iter()
            .position(|line| line.contains(text))
    }
}

/// What the guardrail says on Linux when the machine gives `answers`.
fn guarded(
    name: &str,
    explanations: &str,
    answers: Vec<(&'static str, Answer)>,
) -> Result<(Machine, Outcome), String> {
    let (machine, root) = Machine::new(name, explanations, answers)?;
    let outcome = benchmarks_guardrail(&root, "linux", &machine);
    Ok((machine, outcome))
}

fn notes(outcome: &Outcome) -> String {
    match outcome {
        Outcome::PassedWith(notes) => notes.join("\n"),
        other => format!("not a pass: {other:?}"),
    }
}

fn message(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Failed(findings) => findings
            .iter()
            .map(|finding| finding.message.clone())
            .collect(),
        // Not what it says, which could be what the test looks for.
        Outcome::PassedWith(_) => "not a failure".to_owned(),
        other => format!("not a failure: {other:?}"),
    }
}

/// `commands` with those that count next to each other sorted by benchmark, each benchmark's in their order.
fn in_order_of_benchmarks<'a>(commands: &[&'a str]) -> Vec<&'a str> {
    let benchmark = |line: &str| {
        let counts = line.starts_with("valgrind --tool");
        counts.then(|| line.rsplit(' ').nth(1).unwrap_or_default().to_owned())
    };
    let mut sorted = commands.to_vec();
    for run in
        sorted.chunk_by_mut(|one, next| benchmark(one).is_some() == benchmark(next).is_some())
    {
        run.sort_by_key(|line| benchmark(line));
    }
    sorted
}

/// A machine on which counting `a/x` ends only once `b/y` is being counted, or after ten seconds.
struct Beside {
    machine: Machine,
    other: Mutex<bool>,
    began: Condvar,
    /// Whether `b/y` was counted beside `a/x`, each time.
    met: Mutex<Vec<bool>>,
}

impl ToolRunner for Beside {
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Answer {
        if program == "valgrind" && args.contains(&"b/y") {
            *locked(&self.other) = true;
            self.began.notify_all();
        }
        if program == "valgrind" && args.contains(&"a/x") {
            let waited = self.began.wait_timeout_while(
                locked(&self.other),
                Duration::from_secs(10),
                |began| !*began,
            );
            let (began, _) = waited.unwrap_or_else(PoisonError::into_inner);
            locked(&self.met).push(*began);
        }
        self.machine.run(program, args, dir)
    }
}

#[test]
fn benchmarks_are_counted_at_the_same_time() -> Result<(), String> {
    let (machine, root) = Machine::new("beside", "", Vec::new())?;
    let beside = Beside {
        machine,
        other: Mutex::new(false),
        began: Condvar::new(),
        met: Mutex::new(Vec::new()),
    };
    let outcome = benchmarks_guardrail(&root, "linux", &beside);
    assert_eq!(notes(&outcome).matches("unchanged").count(), 2);
    // Without the rounds and with them, for the change and for its base.
    assert_eq!(*locked(&beside.met), [true; 4]);
    Ok(())
}

#[test]
fn the_guardrail_measures_the_change_and_its_base() -> Result<(), String> {
    let (machine, outcome) = guarded("both", "", Vec::new())?;
    let notes = notes(&outcome);
    assert!(notes.starts_with("base beef\n"), "{notes}");
    assert!(notes.contains("500,000"), "{notes}");
    assert_eq!(notes.matches("unchanged").count(), 2, "{notes}");
    let ran = locked(&machine.ran).clone();
    let commands: Vec<&str> = ran
        .iter()
        .map(|line| {
            line.split_once("> ")
                .map_or(line.as_str(), |(_, rest)| rest)
        })
        .collect();
    // Benchmarks are counted at the same time, so only what is done for each is in order.
    let commands = in_order_of_benchmarks(&commands);
    let repository = machine.built.parent().and_then(Path::file_name);
    let repository = repository.unwrap_or_default().to_string_lossy();
    let id = format!("{}-{repository}", std::process::id());
    let build = "build --release --locked --package whisper --test benchmarks \
                 --message-format json-render-diagnostics --target-dir";
    let count = "valgrind --tool=cachegrind --cache-sim=no --cachegrind-out-file=/dev/null";
    let measured = |side: &str| {
        let program = format!("{id}/{side}/benchmarks");
        let sites = format!("{id}/{side}/sites");
        let work =
            |name: &str, rounds: u32| format!("{count} {program} --work {sites} {name} {rounds}");
        vec![
            format!("{program} --describe"),
            format!("{program} --prepare {sites}"),
            work("a/x", 0),
            work("a/x", 100),
            work("b/y", 0),
            work("b/y", 1),
            format!("{program} --time {sites} a/x b/y"),
        ]
    };
    let target = machine.built.with_file_name("target").join("benchmarks");
    let target = target.display().to_string().replace('\\', "/");
    let expected: Vec<String> = [
        "valgrind --version".to_owned(),
        "git merge-base HEAD origin/main".to_owned(),
        "git rev-parse --verify --quiet HEAD^{commit}".to_owned(),
        "git ls-tree -r --name-only beef -- benchmark-explanations.toml \
         crates/whisper/tests/benchmarks/main.rs"
            .to_owned(),
        "git show beef:benchmark-explanations.toml".to_owned(),
        format!("cargo clean --release --workspace --target-dir {target}"),
        format!("cargo {build} {target}"),
    ]
    .into_iter()
    .chain(measured("now"))
    .chain([
        "git worktree prune".to_owned(),
        format!("git worktree add --quiet --detach {id}/checkout beef"),
        format!("env -u RUSTUP_TOOLCHAIN cargo clean --release --workspace --target-dir {target}"),
        format!("env -u RUSTUP_TOOLCHAIN cargo {build} {target}"),
    ])
    .chain(measured("old"))
    .chain([format!("git worktree remove --force {id}/checkout")])
    .collect();
    assert_eq!(commands, expected);
    // The base is built in its own checkout.
    let old_build = machine.place("env -u RUSTUP_TOOLCHAIN cargo build");
    let old_build = old_build.and_then(|at| ran.get(at)).cloned();
    assert!(old_build.is_some_and(|line| line.starts_with("checkout> ")));
    Ok(())
}

#[test]
fn the_guardrail_applies_on_linux_only() -> Result<(), String> {
    for os in ["macos", "windows"] {
        let (machine, root) = Machine::new(os, "", Vec::new())?;
        let outcome = benchmarks_guardrail(&root, os, &machine);
        assert!(
            matches!(&outcome, Outcome::NotApplicable(reason)
                if reason.contains("Linux only") && reason.contains("benchmarks (linux)")),
            "{outcome:?}"
        );
        assert!(locked(&machine.ran).is_empty());
    }
    Ok(())
}

#[test]
fn the_base_is_where_the_branch_left_main() -> Result<(), String> {
    let no_remote = vec![("HEAD origin/main", fails("not a valid name"))];
    let (machine, outcome) = guarded("local-main", "", no_remote)?;
    assert!(notes(&outcome).starts_with("base beef\n"), "{outcome:?}");
    assert!(machine.place("git merge-base HEAD main").is_some());
    let (_, outcome) = guarded("no-main", "", vec![("merge-base", fails("no such commit"))])?;
    let message = message(&outcome);
    assert!(message.contains("no such commit"), "{message}");
    assert!(message.contains("git fetch"), "{message}");
    Ok(())
}

#[test]
fn a_commit_without_changes_is_its_own_base() -> Result<(), String> {
    let (machine, outcome) = guarded("itself", "", vec![("merge-base", ok("feed\n"))])?;
    let notes = notes(&outcome);
    assert!(notes.starts_with("nothing has changed"), "{notes}");
    assert!(machine.place("git status --porcelain").is_some());
    assert!(machine.place("worktree").is_none());
    let (machine, _) = guarded(
        "uncommitted",
        "",
        vec![("merge-base", ok("feed\n")), ("status", ok(" M a.rs\n"))],
    )?;
    assert!(machine.place("git worktree add").is_some());
    Ok(())
}

#[test]
fn a_base_without_the_program_makes_every_benchmark_new() -> Result<(), String> {
    let (machine, outcome) = guarded("first", "", vec![("ls-tree", ok(""))])?;
    let notes = notes(&outcome);
    assert_eq!(notes.matches("  new").count(), 2, "{notes}");
    assert!(machine.place("worktree").is_none());
    assert!(machine.place("git show").is_none());
    Ok(())
}

#[test]
fn a_base_without_the_explanations_explained_nothing() -> Result<(), String> {
    let program = ok("crates/whisper/tests/benchmarks/main.rs\n");
    let (machine, outcome) = guarded("no-explanations", "", vec![("ls-tree", program)])?;
    assert_eq!(notes(&outcome).matches("unchanged").count(), 2);
    assert!(machine.place("git show").is_none());
    Ok(())
}

#[test]
fn a_regression_fails_the_guardrail_until_it_is_explained() -> Result<(), String> {
    let slower = || vec![("now/benchmarks --work", counted("61,000,000"))];
    // Both counts of the change are the same, so it did nothing.
    let (_, outcome) = guarded("too-little", "", slower())?;
    let too_little = message(&outcome);
    assert!(
        too_little.contains("`a/x` does 0 instructions"),
        "{too_little}"
    );
    assert!(too_little.contains("40,000,000"), "{too_little}");

    let slower = || vec![("now/sites a/x 100", counted("61,000,000"))];
    let (_, outcome) = guarded("regression", "", slower())?;
    let regression = message(&outcome);
    assert!(regression.contains("a/x costs 20.0 % more"), "{regression}");
    assert!(!regression.contains("b/y costs"), "{regression}");

    let entry = "[[explanation]]\nbenchmark = \"a/x\"\nallow = 21\nreason = \"Safer\"\n";
    let (_, outcome) = guarded("explained", entry, slower())?;
    let explained = notes(&outcome);
    assert!(explained.contains("explained: Safer"), "{explained}");

    let mut old = slower();
    old.push(("git show", ok(entry)));
    let (_, outcome) = guarded("explained-before", entry, old)?;
    assert!(message(&outcome).contains("a/x costs 20.0 % more"));

    // What the base holds cannot be read, so it excuses nothing and stops nothing.
    let mut broken = slower();
    broken.push(("git show", ok("nothing")));
    let (_, outcome) = guarded("broken-before", entry, broken)?;
    assert!(notes(&outcome).contains("explained: Safer"));
    Ok(())
}

#[test]
fn the_explanations_file_may_be_missing_but_not_wrong() -> Result<(), String> {
    let (machine, root) = Machine::new("no-file", "", Vec::new())?;
    std::fs::remove_file(root.join("benchmark-explanations.toml")).map_err(|e| e.to_string())?;
    let outcome = benchmarks_guardrail(&root, "linux", &machine);
    assert!(notes(&outcome).contains("unchanged"), "{outcome:?}");
    let (machine, outcome) = guarded("wrong-file", "nothing", Vec::new())?;
    let wrong = message(&outcome);
    assert!(wrong.contains("benchmark-explanations.toml"), "{wrong}");
    assert!(machine.place("cargo").is_none(), "nothing is built for it");
    let entry = "[[explanation]]\nbenchmark = \"a/typo\"\nallow = 21\nreason = \"Safer\"\n";
    let (_, outcome) = guarded("unknown-name", entry, Vec::new())?;
    assert!(message(&outcome).contains("`a/typo`"), "{outcome:?}");
    Ok(())
}

#[test]
fn the_tool_that_counts_must_be_there_and_recent() -> Result<(), String> {
    let missing = ToolError::NotFound {
        program: "valgrind".to_owned(),
    };
    for (name, answer, expected) in [
        ("missing", Err(missing), "not found"),
        ("old", ok("valgrind-3.21.0\n"), "3.21.0"),
        ("odd", ok("grind\n"), "grind"),
        ("broken", fails("no"), "no"),
    ] {
        let name = format!("valgrind-{name}");
        let (_, outcome) = guarded(&name, "", vec![("valgrind --version", answer)])?;
        let message = message(&outcome);
        assert!(message.contains(expected), "{message}");
        assert!(
            message.contains("sudo apt-get install valgrind"),
            "{message}"
        );
        assert!(message.contains("3.22.0"), "{message}");
    }
    Ok(())
}

#[test]
fn a_step_that_fails_fails_the_guardrail_and_leaves_no_checkout() -> Result<(), String> {
    let no_cargo = ToolError::NotFound {
        program: "cargo".to_owned(),
    };
    let no_program = r#"{"reason":"build-finished","success":true}"#;
    let lost = r#"{"reason":"compiler-artifact","target":{"name":"benchmarks"},"executable":"/no/such/program"}"#;
    for (at, (step, answer, expected)) in [
        ("rev-parse", fails("no head"), "no head"),
        ("ls-tree", fails("no tree"), "no tree"),
        ("git show", fails("no file"), "no file"),
        ("cargo clean", fails("no clean"), "no clean"),
        ("cargo build", fails("no build"), "no build"),
        ("cargo build", Err(no_cargo), "cargo"),
        ("cargo build", ok(no_program), "did not name"),
        ("cargo build", ok(lost), "/no/such/program"),
        ("now/benchmarks --describe", fails("no words"), "no words"),
        ("now/benchmarks --describe", ok("nothing"), "JSON"),
        ("now/benchmarks --prepare", fails("no sites"), "no sites"),
        ("now/sites a/x 0", fails("no set-up"), "no set-up"),
        (
            "now/sites a/x 100",
            fails("a/x: wrong result"),
            "wrong result",
        ),
        ("now/sites a/x 100", ok("quiet"), "quiet"),
        ("now/benchmarks --time", fails("no time"), "no time"),
        ("now/benchmarks --time", ok("nothing"), "JSON"),
        ("now/benchmarks --time", ok("[]"), "`a/x`"),
        ("worktree prune", fails("no prune"), "no prune"),
        ("worktree add", fails("no checkout"), "no checkout"),
        (
            "env -u RUSTUP_TOOLCHAIN cargo build",
            fails("no base"),
            "no base",
        ),
        ("old/benchmarks --describe", ok("nothing"), "JSON"),
        (
            "old/benchmarks --prepare",
            fails("no old sites"),
            "no old sites",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (machine, outcome) = guarded(&format!("step-{at}"), "", vec![(step, answer)])?;
        let message = message(&outcome);
        assert!(message.contains(expected), "{step}: {message}");
        let added = machine.place("git worktree add");
        let removed = machine.place("git worktree remove --force");
        assert_eq!(added.is_some(), removed.is_some(), "{step}");
    }
    let (_, outcome) = guarded(
        "status",
        "",
        vec![("merge-base", ok("feed\n")), ("status", fails("no status"))],
    )?;
    assert!(message(&outcome).contains("no status"));
    let left = std::fs::read_dir(std::env::temp_dir()).map_err(|error| error.to_string())?;
    let ours = format!("whisper-benchmarks-{}-", std::process::id());
    let ours = left
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&ours))
        .filter(|entry| entry.file_name().to_string_lossy().contains("-step-"));
    assert_eq!(ours.count(), 0);
    Ok(())
}

// The command.

/// `cargo xtask benchmarks` with these arguments on `os`.
fn commanded(
    name: &str,
    os: &str,
    base: Option<&str>,
    names: &[&str],
    answers: Vec<(&'static str, Answer)>,
) -> Result<(Machine, Result<String, BenchmarksError>), String> {
    let (machine, root) = Machine::new(name, "", answers)?;
    let names: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
    let result = benchmarks_command(&root, base, &names, os, &machine);
    Ok((machine, result))
}

#[test]
fn times_are_given_on_every_platform() -> Result<(), String> {
    for os in ["linux", "macos", "windows"] {
        let (machine, printed) = commanded(&format!("times-{os}"), os, None, &[], Vec::new())?;
        assert_eq!(
            printed,
            Ok("benchmark      time\na/x        10.50 ns\nb/y        20.00 ns\n".to_owned()),
            "{os}"
        );
        let ran = locked(&machine.ran);
        assert!(ran.iter().all(|line| !line.contains("valgrind")), "{ran:?}");
        assert!(ran.iter().all(|line| !line.contains("git")), "{ran:?}");
        assert!(
            ran.iter().all(|line| !line.contains("cargo clean")),
            "{ran:?}"
        );
    }
    Ok(())
}

#[test]
fn a_name_is_a_benchmark_or_a_group() -> Result<(), String> {
    for (name, names, timed) in [
        ("one", &["b/y"][..], "sites b/y"),
        ("group", &["a"][..], "sites a/x"),
        ("twice", &["a", "a/x", "b"][..], "sites a/x b/y"),
    ] {
        let (machine, printed) = commanded(name, "macos", None, names, Vec::new())?;
        assert!(printed.is_ok(), "{printed:?}");
        let at = machine.place("--time");
        let line = at.and_then(|at| locked(&machine.ran).get(at).cloned());
        assert!(line.is_some_and(|line| line.ends_with(timed)), "{name}");
    }
    for base in [None, Some("main")] {
        let name = format!("unknown-{}", base.is_some());
        let (_, refused) = commanded(&name, "linux", base, &["a", "c/z"], Vec::new())?;
        let Err(BenchmarksError::Usage(message)) = refused else {
            return Err(format!("{refused:?}"));
        };
        assert!(message.contains("`c/z`"), "{message}");
        assert!(
            message.contains("a/x") && message.contains("b/y"),
            "{message}"
        );
    }
    Ok(())
}

#[test]
fn a_comparison_takes_any_commit() -> Result<(), String> {
    let (machine, printed) = commanded("any", "linux", Some("v1"), &["a"], Vec::new())?;
    let printed = printed.map_err(|error| format!("{error:?}"))?;
    assert!(printed.starts_with("base cafe\n"), "{printed}");
    assert!(
        printed.contains("a/x") && !printed.contains("b/y"),
        "{printed}"
    );
    assert!(machine.place("merge-base").is_none());

    // A benchmark that only the base has can be named as well.
    let only_x = r#"[{"name": "a/x", "rounds": 100}]"#;
    let answers = vec![("now/benchmarks --describe", ok(only_x))];
    let (_, failed) = commanded("gone", "linux", Some("v1"), &["b/y"], answers)?;
    let Err(BenchmarksError::Failed(message)) = failed else {
        return Err(format!("{failed:?}"));
    };
    assert!(message.contains("b/y is gone"), "{message}");

    let answers = vec![("rev-parse --verify --quiet v9", fails(""))];
    let (_, refused) = commanded("no-commit", "linux", Some("v9"), &[], answers)?;
    assert!(
        matches!(&refused, Err(BenchmarksError::Failed(message)) if message.contains("v9")),
        "{refused:?}"
    );
    let (_, refused) = commanded("elsewhere", "macos", Some("main"), &[], Vec::new())?;
    assert!(
        matches!(&refused, Err(BenchmarksError::Failed(message)) if message.contains("Linux only")),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn explanations_of_benchmarks_that_were_not_asked_for_are_left_alone() -> Result<(), String> {
    let entry = "[[explanation]]\nbenchmark = \"b/y\"\nallow = 21\nreason = \"Safer\"\n";
    let (machine, root) = Machine::new("part", entry, Vec::new())?;
    let printed = benchmarks_command(&root, Some("v1"), &["a".to_owned()], "linux", &machine);
    assert!(printed.is_ok_and(|text| !text.contains("not needed")));
    Ok(())
}

#[test]
fn times_that_cannot_be_taken_are_a_failure() -> Result<(), String> {
    for (at, (step, expected)) in [
        ("cargo build", "no"),
        ("--describe", "no"),
        ("--prepare", "no"),
        ("--time", "no"),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("no-times-{at}");
        let (_, failed) = commanded(&name, "macos", None, &[], vec![(step, fails("no"))])?;
        assert!(
            matches!(&failed, Err(BenchmarksError::Failed(message)) if message.contains(expected)),
            "{step}: {failed:?}"
        );
    }
    let (machine, _) = Machine::new("no-folder", "", Vec::new())?;
    let nowhere = Path::new("/no/such/workspace");
    let refused = benchmarks_command(nowhere, None, &[], "macos", &machine);
    assert!(matches!(refused, Err(BenchmarksError::Usage(_))));
    Ok(())
}
