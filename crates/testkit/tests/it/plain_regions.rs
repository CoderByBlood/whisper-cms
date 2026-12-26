//! The plain reading of the rules is itself right for what is written in the spec.

use testkit::plain_regions::{PlainPost, PlainWidget, plain_widget, random_posts, random_widget};

fn post(day: &'static str, categories: &[&'static str], tags: &[&'static str]) -> PlainPost {
    PlainPost {
        day,
        draft: false,
        sticky: false,
        categories: categories.iter().copied().collect(),
        tags: tags.iter().copied().collect(),
    }
}

/// Three posts that visitors see in June 2026, one that comes, and a draft.
fn posts() -> Vec<PlainPost> {
    vec![
        post("2024-02-29", &["boats/sail"], &["a"]),
        post("2026-06-01", &["boats"], &["a", "b"]),
        PlainPost {
            sticky: true,
            ..post("2026-06-01", &["boats-old", "cars/old"], &["a"])
        },
        post("2026-06-20", &["cars"], &["c"]),
        PlainPost {
            draft: true,
            ..post("2026-06-01", &["cars"], &["z"])
        },
    ]
}

/// What visitors see of `widget` on 2 June 2026, a line for each: `-` for each level below the top.
fn lines(widget: &PlainWidget) -> Vec<String> {
    let shown = plain_widget(&posts(), widget, "2026-06-02").into_iter();
    let lines = shown.map(|(depth, name, address, more)| {
        let line = format!("{}{name} {address} {more}", "-".repeat(depth));
        line.trim_end().to_owned()
    });
    lines.collect()
}

#[test]
fn recent_posts_are_the_newest_that_visitors_see() {
    let all = [
        "Post 1 /2026/06/01/p1/",
        "Post 2 /2026/06/01/p2/",
        "Post 0 /2024/02/29/p0/",
    ];
    assert_eq!(lines(&PlainWidget::Recent(None, 9, false)), all);
    assert_eq!(lines(&PlainWidget::Recent(None, 1, false)), all[..1]);
    let boats = lines(&PlainWidget::Recent(Some("boats"), 9, true));
    let dated = |line: &str, day: &str| format!("{line} {day}T00:00:00Z");
    assert_eq!(
        boats,
        [dated(all[0], "2026-06-01"), dated(all[2], "2024-02-29")]
    );
}

#[test]
fn terms_count_what_is_below_them_and_only_what_visitors_see() {
    assert_eq!(
        lines(&PlainWidget::Categories(true, true)),
        [
            "boats /category/boats/ 2",
            "-sail /category/boats/sail/ 1",
            "boats-old /category/boats-old/ 1",
            "cars /category/cars/ 1",
            "-old /category/cars/old/ 1",
        ]
    );
    let flat = lines(&PlainWidget::Categories(false, false));
    assert_eq!(flat[1], "sail /category/boats/sail/");
    assert_eq!(
        lines(&PlainWidget::Cloud(true, 9)),
        ["a /tag/a/ 3 5", "b /tag/b/ 1 1"]
    );
    let most = lines(&PlainWidget::Cloud(false, 1));
    assert_eq!(most, ["boats /category/boats/ 2 1"]);
}

#[test]
fn archives_have_only_periods_with_posts() {
    let months = lines(&PlainWidget::Archives(false, 9, true));
    assert_eq!(months, ["2026-06 /2026/06/ 2", "2024-02 /2024/02/ 1"]);
    let years = lines(&PlainWidget::Archives(true, 1, false));
    assert_eq!(years, ["2026 /2026/"]);
}

#[test]
fn random_widgets_have_everything_that_the_rules_speak_of() {
    let mut state = 35;
    let (mut empty, mut deep, mut changed) = (0, 0, 0);
    for _ in 0..500 {
        let posts = random_posts(&mut state);
        let widget = random_widget(&mut state);
        let before = plain_widget(&posts, &widget, "2026-06-01");
        let after = plain_widget(&posts, &widget, "2026-06-22");
        empty += usize::from(before.is_empty());
        deep += usize::from(before.iter().any(|line| line.0 == 2));
        changed += usize::from(before != after);
    }
    assert!(
        empty > 20 && deep > 5 && changed > 100,
        "{empty} {deep} {changed}"
    );
}
