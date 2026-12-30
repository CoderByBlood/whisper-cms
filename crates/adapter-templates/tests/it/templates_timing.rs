//! What rendering costs, and that templates cost no more than they may: specs/023-template-engine
//! SC-001 to SC-004, which calibrate `TemplateLimits::WORK`. The bounds of time are the spec's in
//! builds without debug assertions and ten times them otherwise.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use adapter_templates::{Compiled, Templates};
use application::templates::{RenderSettings, TemplateEngine, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::template::{RenderReason, TemplateLanguage, TemplateName, Value};

use testkit::blog::{BLOG, Theme, post};

use crate::escaping::random_templates_add_nothing_and_read_back;
use crate::rough::rough_templates_run_no_value;

/// How much longer than the spec's bounds a build with debug assertions may take.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

/// The compiled templates of `theme`.
fn compiled(theme: Theme<'_>) -> Compiled {
    let names: Vec<(TemplateName, PathBuf, &str)> = theme
        .iter()
        .map(|(name, text)| {
            let name = TemplateName::new(name).unwrap();
            let file = PathBuf::from(name.file());
            (name, file, *text)
        })
        .collect();
    let sources: Vec<TemplateSource<'_>> = names
        .iter()
        .map(|(name, file, text)| TemplateSource {
            name,
            file,
            text: text.as_bytes(),
            original: false,
        })
        .collect();
    Templates
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .unwrap()
}

/// Renders `name` of `templates` with `context`.
fn render(templates: &Compiled, name: &str, context: &Value) -> Result<String, RenderReason> {
    let mut out = String::new();
    Templates
        .render(
            templates,
            &TemplateName::new(name).unwrap(),
            context,
            &RenderSettings::new(&TimeZoneName::utc()),
            &mut out,
        )
        .map(|()| out)
        .map_err(|failure| failure.reason)
}

/// SC-002: a typical post page renders within a millisecond at the 95th percentile, with less than
/// one hundredth of the work that a rendering may do.
#[test]
fn a_post_page_renders_within_a_millisecond_with_a_hundredth_of_the_work() {
    let templates = compiled(BLOG);
    let context = post();
    let page = render(&templates, "post", &context).unwrap();
    assert!(page.len() > 5_000, "{page}");
    let mut times: Vec<_> = (0..1_000)
        .map(|_| {
            let started = Instant::now();
            let rendered = render(&templates, "post", &context);
            let elapsed = started.elapsed();
            assert_eq!(rendered.as_ref(), Ok(&page));
            elapsed
        })
        .collect();
    times.sort_unstable();
    let p95 = times[950];
    println!("a post page of {} bytes: p95 {p95:?}", page.len());
    assert!(p95 < Duration::from_millis(1) * SLACK, "{p95:?}");
    // A hundred of them, with their menus, fit in the work of one rendering.
    let hundred = render(&templates, "hundred", &context).map(|out| out.len());
    assert!(
        hundred.is_ok_and(|length| length > 100 * page.len() / 2),
        "{hundred:?}"
    );
}

/// SC-003: a theme of a hundred templates compiles within 100 ms.
#[test]
fn a_hundred_templates_compile_within_a_tenth_of_a_second() {
    let names: Vec<String> = (0..96).map(|at| format!("pages/page{at:02}")).collect();
    let theme: Vec<(&str, &str)> = BLOG
        .iter()
        .copied()
        .chain(names.iter().map(|name| (name.as_str(), BLOG[2].1)))
        .collect();
    assert_eq!(theme.len(), 100);
    compiled(&theme);
    let started = Instant::now();
    let templates = compiled(&theme);
    let elapsed = started.elapsed();
    println!("100 templates compiled in {elapsed:?}");
    assert_eq!(Templates.names(&templates).count(), 100);
    assert!(elapsed < Duration::from_millis(100) * SLACK, "{elapsed:?}");
}

/// The memory of this process in kilobytes, as `ps` shows it.
#[cfg(unix)]
fn memory() -> u64 {
    let shown = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&shown.stdout)
        .trim()
        .parse()
        .unwrap()
}

/// SC-004: a template that does all the work it may stops within 100 ms, and whatever it writes
/// takes at most 8 MiB more memory.
#[test]
fn a_template_that_works_too_long_stops_within_a_tenth_of_a_second() {
    let templates = compiled(&[
        (
            "loops",
            "{% for a in range(10000) %}{% for b in range(10000) %}{% endfor %}{% endfor %}",
        ),
        (
            "writes",
            "{% for a in range(10000) %}{% for b in range(10000) %}{{ b }}{% endfor %}{% endfor %}",
        ),
        (
            "filters",
            "{% for a in range(10000) %}{% for b in range(10000) %}{{ a ~ b|upper|lower }}{% endfor %}{% endfor %}",
        ),
    ]);
    let context = Value::fields([]);
    for name in ["loops", "writes", "filters"] {
        render(&templates, name, &context).unwrap_err();
        #[cfg(unix)]
        let before = memory();
        let started = Instant::now();
        let mut out = String::new();
        let failure = Templates.render(
            &templates,
            &TemplateName::new(name).unwrap(),
            &context,
            &RenderSettings::new(&TimeZoneName::utc()),
            &mut out,
        );
        let elapsed = started.elapsed();
        #[cfg(unix)]
        {
            let grown = memory().saturating_sub(before);
            println!("{name}: {} bytes written, {grown} KB more", out.len());
            assert!(grown <= 8 * 1024, "{name}: {grown} KB");
        }
        println!("{name}: stopped after {elapsed:?}");
        assert_eq!(
            failure.map_err(|failure| failure.reason),
            Err(RenderReason::TooMuchWork),
            "{name}"
        );
        assert!(
            elapsed < Duration::from_millis(100) * SLACK,
            "{name}: {elapsed:?}"
        );
    }
}

/// SC-001: of a million random templates with hostile values, none adds markup, and each value
/// reads back as written.
#[test]
fn of_a_million_random_templates_none_adds_markup() {
    let cases: u64 = if cfg!(debug_assertions) {
        50_000
    } else {
        1_000_000
    };
    let next = AtomicU64::new(0);
    let started = Instant::now();
    let threads = thread::available_parallelism().map_or(1, std::num::NonZero::get);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let first = next.fetch_add(1_000, Ordering::Relaxed);
                    if first >= cases {
                        return;
                    }
                    random_templates_add_nothing_and_read_back(first..(first + 1_000).min(cases));
                }
            });
        }
    });
    println!("{cases} random templates in {:?}", started.elapsed());
}

/// SC-002 of specs/089-page-feed-repairs: of 100,000 more rough templates that the guard accepts, none runs a
/// value.
#[test]
fn of_a_hundred_thousand_rough_templates_none_runs_a_value() {
    const CASES: u64 = 100_000;
    // Those before are of the ordinary tests.
    const FIRST: u64 = 10_000;
    let (next, accepted) = (AtomicU64::new(0), AtomicUsize::new(0));
    let started = Instant::now();
    let threads = thread::available_parallelism().map_or(1, std::num::NonZero::get);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let first = next.fetch_add(1_000, Ordering::Relaxed);
                    if first >= CASES {
                        return;
                    }
                    let first = FIRST + first;
                    let found = rough_templates_run_no_value(first..first + 1_000);
                    accepted.fetch_add(found, Ordering::Relaxed);
                }
            });
        }
    });
    let accepted = accepted.into_inner();
    assert!(accepted >= 10_000, "only {accepted} are accepted");
    println!(
        "{accepted} of {CASES} rough templates in {:?}",
        started.elapsed()
    );
}
