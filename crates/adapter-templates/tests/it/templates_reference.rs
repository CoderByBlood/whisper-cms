//! How long rendering takes: specs/023-template-engine SC-002 to SC-004, which calibrate `TemplateLimits::WORK`.

use std::time::{Duration, Instant};

use adapter_templates::Templates;
use application::templates::TemplateEngine;
use domain::template::Value;
use testkit::blog::{BLOG, post};

use crate::too_long::{TOO_LONG, compiled, render};

/// SC-002: a typical post page renders within a millisecond at the 95th percentile.
#[test]
fn a_post_page_renders_within_a_millisecond() {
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
    assert!(p95 < Duration::from_millis(1), "{p95:?}");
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
    assert!(elapsed < Duration::from_millis(100), "{elapsed:?}");
}

/// SC-004: a template that does all the work it may stops within 100 ms.
#[test]
fn a_template_that_works_too_long_stops_within_a_tenth_of_a_second() {
    let templates = compiled(TOO_LONG);
    let context = Value::fields([]);
    for (name, _) in TOO_LONG {
        render(&templates, name, &context).unwrap_err();
        let started = Instant::now();
        render(&templates, name, &context).unwrap_err();
        let elapsed = started.elapsed();
        println!("{name}: stopped after {elapsed:?}");
        assert!(elapsed < Duration::from_millis(100), "{name}: {elapsed:?}");
    }
}
