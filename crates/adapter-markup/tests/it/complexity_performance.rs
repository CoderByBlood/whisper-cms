//! No body, and no page into which something is put, takes work out of proportion to its size (SC-005, research R1 and
//! R3). The work is counted in instructions by Valgrind, which are the same on every machine, so these tests are for Linux
//! only, where Valgrind is.
#![cfg(target_os = "linux")]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::process::Command;
use std::sync::Mutex;
use std::thread;

use adapter_markup::Insertions;
use application::proposals::InsertionMarkup;

use crate::patterns::{Pattern, body, html, markdown, pages, patterns, read};

/// The smallest body whose work is counted.
const SMALLEST: usize = 64 << 10;

/// The least work that is compared, in instructions: below it, what is done once for each body counts too much.
const COUNTABLE: u64 = 1_000_000_000;

/// The names of what tells [`work_that_is_counted`] what to do.
const GIVEN: [&str; 3] = ["COUNTED_KIND", "COUNTED_PATTERN", "COUNTED_SIZE"];

/// The instructions of the work on the body, or if `kind` is `page` the page, of the pattern `name` of `size` bytes.
fn counted(kind: &str, name: &str, size: usize) -> u64 {
    let output = Command::new("valgrind")
        .args(["--tool=cachegrind", "--cache-sim=no"])
        .arg("--cachegrind-out-file=/dev/null")
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "--ignored"])
        .arg("complexity_performance::work_that_is_counted")
        .envs(GIVEN.iter().zip([kind, name, &size.to_string()]))
        .output()
        .unwrap();
    let told = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{name}: {told}");
    let line = told.lines().find(|line| line.contains("I refs:"));
    let count = line.and_then(|line| line.rsplit(' ').next());
    count.unwrap().replace(',', "").parse().unwrap()
}

/// What Valgrind runs, in a process of its own: nothing by itself.
#[test]
#[ignore = "the other tests of this module run it"]
fn work_that_is_counted() {
    let [kind, name, size] = GIVEN.map(|name| std::env::var(name).unwrap());
    let all = if kind == "page" { pages() } else { patterns() };
    let (_, first, repeated) = all.into_iter().find(|(one, _, _)| *one == name).unwrap();
    let text = body(&first, &repeated, size.parse().unwrap());
    if kind == "page" {
        std::hint::black_box(Insertions.places(&text));
    } else {
        read(&text);
    }
}

/// What `wrong` says of each of `patterns`, of which as many are tried at once as there are processors.
fn of_each(patterns: Vec<Pattern>, wrong: impl Fn(&str) -> Option<String> + Sync) -> Vec<String> {
    let (left, found) = (Mutex::new(patterns.into_iter()), Mutex::new(Vec::new()));
    let threads = thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let next = || left.lock().unwrap().next();
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some((name, _, _)) = next() {
                    let one = wrong(name);
                    found.lock().unwrap().extend(one);
                }
            });
        }
    });
    found.into_inner().unwrap()
}

/// What is wrong with those of `patterns` of which twice the size takes more than three times the work.
fn growing(patterns: Vec<Pattern>) -> Vec<String> {
    let wrong = |name: &str| {
        let mut size = SMALLEST;
        let mut work = counted("body", name, size);
        while work < COUNTABLE {
            size *= 2;
            work = counted("body", name, size);
        }
        let twice = counted("body", name, size * 2);
        println!("{name}: {work} instructions for {size} bytes, and {twice} for twice as many");
        (twice > work * 3).then(|| format!("{name}: {work}, then {twice}"))
    };
    of_each(patterns, wrong)
}

#[test]
fn twice_the_html_takes_at_most_three_times_the_work() {
    assert_eq!(growing(html()), Vec::<String>::new());
}

#[test]
fn twice_the_markdown_takes_at_most_three_times_the_work() {
    assert_eq!(growing(markdown()), Vec::<String>::new());
}

#[test]
fn finding_the_places_of_a_page_takes_work_in_step_with_its_size() {
    /// The size of a page that is measured, and four times that size.
    const SIZES: [usize; 2] = [1 << 20, 4 << 20];
    let wrong = |name: &str| {
        let [one, four] = SIZES.map(|size| counted("page", name, size));
        println!("{name}: {one} instructions, and {four} for four times the size");
        (four > one * 8).then(|| format!("{name}: {one}, then {four}"))
    };
    assert_eq!(of_each(pages(), wrong), Vec::<String>::new());
}
