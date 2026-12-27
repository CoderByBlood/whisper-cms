//! Contract tests of `former_addresses`: the addresses a site's earlier commits had, and what had
//! them (specs/015-redirects research R3, R4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::repository::GitError;
use domain::address::Segment;
use domain::configuration::BranchName;

use crate::history::{History, SITE, START, post, published};

const HELLO: &str = "content/posts/hello.md";
const ABOUT: &str = "content/pages/about.md";
const TEAM: &str = "content/pages/about/team.md";
const CATEGORIES: &str = "content/taxonomies/categories.toml";

/// [`SITE`] and more settings.
fn site(more: &str) -> String {
    format!("{SITE}{more}")
}

/// A published page with `slug`, below `about` if `below`.
fn page(slug: &str, below: bool) -> String {
    let parent = if below { "\nparent = \"about\"" } else { "" };
    published(&format!("slug = \"{slug}\"{parent}"), "Text\n")
}

/// The definitions of top-level terms with these slugs.
fn terms(slugs: &[&str]) -> String {
    slugs
        .iter()
        .map(|slug| format!("[[terms]]\npath = \"{slug}\"\nname = \"{slug}\"\n"))
        .collect::<Vec<_>>()
        .concat()
}

#[test]
fn a_changed_slug_leaves_the_old_address_with_the_commit_that_changed_it() {
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &post("hello", "Hi\n"))],
        &[(HELLO, &post("hello-world", "Hi\n"))],
    ]);
    assert_eq!(history.found(), ["/2025/01/02/hello/: post hello until 1"]);
    assert_eq!(history.former().unwrap().commits, 2);
}

#[test]
fn every_old_address_names_the_item_not_another_old_address() {
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
        &[(HELLO, &post("two", "Hi\n"))],
        &[(HELLO, &post("three", "Hi\n"))],
    ]);
    assert_eq!(
        history.found(),
        [
            "/2025/01/02/one/: post hello until 1",
            "/2025/01/02/two/: post hello until 2",
        ]
    );
}

#[test]
fn a_page_s_children_and_theirs_leave_their_addresses_with_it() {
    let deep = published("slug = \"deep\"\nparent = \"about/team\"", "Text\n");
    let history = History::of(&[
        &[
            ("site.toml", SITE),
            (ABOUT, &page("about", false)),
            (TEAM, &page("team", true)),
            ("content/pages/about/team/deep.md", &deep),
            ("content/pages/other.md", &page("other", false)),
        ],
        &[(ABOUT, &page("company", false))],
    ]);
    assert_eq!(
        history.found(),
        [
            "/about/: page about until 1",
            "/about/team/: page about/team until 1",
            "/about/team/deep/: page about/team/deep until 1",
        ]
    );
}

#[test]
fn each_setting_addresses_follow_changes_every_address() {
    let late = published("slug = \"late\"\ndate = 2025-01-02T23:30:00Z", "Hi\n");
    let types = "[types.recipes]\nname = \"Recipes\"\n";
    for (before, after, expected) in [
        (
            site(""),
            site("[permalinks]\nposts = \"/{slug}/\"\n"),
            vec!["/2025/01/02/late/: post hello until 1"],
        ),
        (
            site(""),
            SITE.replace("UTC", "Asia/Tokyo"),
            vec!["/2025/01/02/late/: post hello until 1"],
        ),
        (
            SITE.replace("UTC", "Asia/Tokyo"),
            site(""),
            vec!["/2025/01/03/late/: post hello until 1"],
        ),
        (
            site(types),
            site(&format!("{types}base = \"food\"\n")),
            vec![
                "/2025/01/02/late/: post hello until 1",
                "/recipes/: listing recipes until 1",
                "/recipes/soup/: recipes soup until 1",
            ],
        ),
    ] {
        let soup = published("date = 2025-01-02T00:00:00Z", "Soup\n");
        let mut files = vec![("site.toml", before.as_str()), (HELLO, late.as_str())];
        if before.contains("recipes") {
            files.push(("content/recipes/soup.md", &soup));
        }
        let history = History::of(&[&files, &[("site.toml", &after)]]);
        assert_eq!(history.found(), expected, "{before} to {after}");
    }
}

#[test]
fn a_setting_addresses_do_not_follow_changes_none() {
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &post("hello", "Hi\n"))],
        &[("site.toml", &SITE.replace("\"Example\"", "\"Other\""))],
        &[(
            "site.toml",
            &SITE.replace("https://example.com/", "https://example.net/"),
        )],
    ]);
    assert_eq!(history.found(), Vec::<String>::new());
}

#[test]
fn a_base_address_s_path_is_part_of_old_addresses() {
    let blog = SITE.replace("example.com/", "example.com/blog/");
    let hello = post("hello", "Hi\n");
    // From `/blog/` to `/`: the old addresses are below the new base, the old home included.
    let history = History::of(&[
        &[("site.toml", &blog), (HELLO, &hello)],
        &[("site.toml", SITE)],
    ]);
    assert_eq!(
        history.found(),
        [
            "/blog/: listing posts until 1",
            "/blog/2025/01/02/hello/: post hello until 1",
        ]
    );
    // From `/` to `/blog/`: they are outside it, so not the site's to answer.
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &hello)],
        &[("site.toml", &blog)],
    ]);
    assert_eq!(history.found(), Vec::<String>::new());
    // And back again: they are the site's again.
    history.day(2, &[("site.toml", SITE)]);
    assert!(
        history
            .found()
            .contains(&"/blog/2025/01/02/hello/: post hello until 2".to_owned())
    );
}

#[test]
fn archives_leave_their_addresses_when_a_base_changes() {
    let rust = published(
        "slug = \"a\"\ndate = 2025-01-02T00:00:00Z\ncategories = [\"guides/rust\"]\ntags = [\"fast\"]",
        "Hi\n",
    );
    let defined = format!(
        "{}[[terms]]\npath = \"guides/rust\"\nname = \"Rust\"\n",
        terms(&["guides", "unused"])
    );
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &rust), (CATEGORIES, &defined)],
        &[(
            "site.toml",
            &site("[permalinks]\ncategory_base = \"topics\"\ntag_base = \"label\"\n"),
        )],
    ]);
    assert_eq!(
        history.found(),
        [
            "/2025/01/02/a/: post hello until 1",
            "/category/guides/: term categories guides until 1",
            "/category/guides/rust/: term categories guides/rust until 1",
            "/category/unused/: term categories unused until 1",
            "/tag/fast/: term tags fast until 1",
        ]
    );
}

#[test]
fn a_tag_s_archive_is_remembered_when_no_item_holds_it_any_more() {
    let tagged = published("date = 2025-01-02T00:00:00Z\ntags = [\"fast\"]", "Hi\n");
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &tagged)],
        &[(HELLO, &published("date = 2025-01-02T00:00:00Z", "Hi\n"))],
        &[("site.toml", &site("[permalinks]\ntag_base = \"label\"\n"))],
    ]);
    assert!(
        history
            .found()
            .contains(&"/tag/fast/: term tags fast until 1".to_owned())
    );
}

#[test]
fn a_changed_term_file_changes_addresses_with_a_category() {
    let categories = site("[permalinks]\nposts = \"/{category}/{slug}/\"\n");
    let hello = published(
        "slug = \"a\"\ndate = 2025-01-02T00:00:00Z\ncategories = [\"rust\"]",
        "Hi\n",
    );
    // `rust` is a term's last slug, so moving the term moves the post.
    let nested = |parent: &str| {
        format!(
            "{}[[terms]]\npath = \"{parent}/rust\"\nname = \"Rust\"\n",
            terms(&[parent])
        )
    };
    let history = History::of(&[
        &[
            ("site.toml", &categories),
            (HELLO, &hello),
            (CATEGORIES, &nested("guides")),
        ],
        &[(CATEGORIES, &nested("languages"))],
    ]);
    assert_eq!(
        history.found(),
        [
            "/category/guides/: term categories guides until 1",
            "/category/guides/rust/: term categories guides/rust until 1",
            "/guides/rust/a/: post hello until 1",
        ]
    );
}

#[test]
fn a_renamed_file_is_the_same_item_also_in_another_kind() {
    let history = History::of(&[
        &[
            ("site.toml", SITE),
            (HELLO, &published("date = 2025-01-02T00:00:00Z", "Hi\n")),
        ],
        &[
            (HELLO, ""),
            (
                "content/posts/new.md",
                &published("date = 2025-01-02T00:00:00Z", "Hi\n"),
            ),
        ],
        &[
            ("content/posts/new.md", ""),
            ("content/pages/new.md", &published("", "Hi\n")),
        ],
    ]);
    assert_eq!(
        history.found(),
        [
            "/2025/01/02/hello/: page new until 1",
            "/2025/01/02/new/: page new until 2",
        ]
    );
}

#[test]
fn a_rename_that_is_not_certain_is_none() {
    let old = published("date = 2025-01-02T00:00:00Z", "Hi\n");
    let other = published("date = 2025-01-03T00:00:00Z", "Hi\n");
    let empty = published("date = 2025-01-02T00:00:00Z", "");
    let edited = published("date = 2025-01-02T00:00:00Z", "Hi!\n");
    let binary = "not a content file";
    for (name, before, after) in [
        (
            "an edited body",
            vec![(HELLO, old.as_str())],
            vec![("content/posts/new.md", edited.as_str())],
        ),
        (
            "an empty body",
            vec![(HELLO, empty.as_str())],
            vec![("content/posts/new.md", empty.as_str())],
        ),
        (
            "two removed files with the body",
            vec![(HELLO, old.as_str()), ("content/posts/two.md", &other)],
            vec![("content/posts/new.md", old.as_str())],
        ),
        (
            "two added files with the body",
            vec![(HELLO, old.as_str())],
            vec![
                ("content/posts/new.md", old.as_str()),
                ("content/posts/two.md", &other),
            ],
        ),
        (
            "a file without front matter",
            vec![(HELLO, old.as_str())],
            vec![("content/posts/new.md", binary)],
        ),
    ] {
        let mut first = vec![("site.toml", SITE)];
        first.extend(&before);
        let mut second: Vec<(&str, &str)> = before.iter().map(|(path, _)| (*path, "")).collect();
        second.extend(&after);
        let found = History::of(&[&first, &second]).items();
        assert!(
            !found.is_empty() && found.iter().all(|line| !line.contains("post new")),
            "{name}: {found:?}"
        );
    }
}

#[test]
fn a_renamed_draft_leaves_nothing() {
    let draft = post("hello", "Hi\n").replace("published", "draft");
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &draft)],
        &[(HELLO, ""), ("content/posts/other.md", &draft)],
    ]);
    assert_eq!(history.found(), Vec::<String>::new());
}

#[test]
fn a_rename_joins_what_both_paths_had() {
    let at = |slug: &str, body: &str| post(slug, body);
    let history = History::of(&[
        &[
            ("site.toml", SITE),
            ("content/posts/b.md", &at("gone", "Gone\n")),
        ],
        &[("content/posts/b.md", "")],
        &[("content/posts/a.md", &at("gone", "Kept\n"))],
        &[
            ("content/posts/a.md", ""),
            ("content/posts/b.md", &at("now", "Kept\n")),
        ],
    ]);
    // The path `b` had the address until the second commit, and `a`, now `b`, until the last.
    assert_eq!(history.found(), ["/2025/01/02/gone/: post b until 3"]);
}

#[test]
fn a_file_removed_and_added_again_is_the_same_item() {
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &post("old", "Hi\n"))],
        &[(HELLO, "")],
        &[(HELLO, &post("new", "Other\n"))],
    ]);
    assert_eq!(history.found(), ["/2025/01/02/old/: post hello until 1"]);
}

#[test]
fn only_what_visitors_could_have_seen_is_remembered() {
    let draft = post("title", "Hi\n").replace("published", "draft");
    let soon = published("slug = \"soon\"\ndate = 2026-01-05T00:00:00Z", "Hi\n");
    let hidden_parent = page("about", false).replace("published", "draft");
    let history = History::of(&[
        &[
            ("site.toml", SITE),
            (HELLO, &draft),
            ("content/posts/soon.md", &soon),
            (ABOUT, &hidden_parent),
            (TEAM, &page("team", true)),
        ],
        // Before the date of `soon`: 2 January.
        &[
            (HELLO, &post("public", "Hi\n")),
            (
                "content/posts/soon.md",
                &soon.replace("\"soon\"", "\"later\""),
            ),
            (ABOUT, &hidden_parent.replace("\"about\"", "\"company\"")),
        ],
    ]);
    assert_eq!(history.found(), Vec::<String>::new());
    // After its date: visitors saw it, as they saw the published post.
    history.day(
        9,
        &[
            (HELLO, &post("other", "Hi\n")),
            (
                "content/posts/soon.md",
                &soon.replace("\"soon\"", "\"last\""),
            ),
        ],
    );
    assert_eq!(
        history.found(),
        [
            "/2025/01/02/public/: post hello until 2",
            "/2026/01/05/later/: post soon until 2",
        ]
    );
}

#[test]
fn the_very_moment_of_a_commit_is_not_before_it() {
    let soon = published("slug = \"soon\"\ndate = 2026-01-02T00:00:00Z", "Hi\n");
    let files = [
        ("site.toml", SITE),
        ("content/posts/soon.md", soon.as_str()),
    ];
    let moved = soon.replace("\"soon\"", "\"moved\"");
    let found = |seconds: i64| {
        let history = History::of(&[&files]);
        history.push(history.changes(seconds, &[("content/posts/soon.md", &moved)]));
        history.found()
    };
    assert_eq!(found(START + 86_400), Vec::<String>::new());
    assert_eq!(
        found(START + 86_401),
        ["/2026/01/02/soon/: post soon until 1"]
    );
}

#[test]
fn pages_whose_place_is_not_known_had_no_address() {
    // A parent that is missing, one that cannot be read, and a loop.
    let child = |parent: &str| published(&format!("parent = \"{parent}\""), "Text\n");
    let history = History::of(&[
        &[
            ("site.toml", SITE),
            ("content/pages/a.md", &child("missing")),
            ("content/pages/b.md", &child("broken")),
            ("content/pages/broken.md", "nothing"),
            ("content/pages/c.md", &child("d")),
            ("content/pages/d.md", &child("c")),
        ],
        &[
            ("content/pages/a.md", ""),
            ("content/pages/b.md", ""),
            ("content/pages/c.md", ""),
        ],
    ]);
    assert_eq!(history.found(), Vec::<String>::new());
}

#[test]
fn content_that_cannot_be_read_is_passed_over_but_still_followed() {
    let history = History::of(&[
        &[
            ("site.toml", SITE),
            (HELLO, &post("one", "Hi\n")),
            ("content/posts/bad.md", "+++\ntitle: bad\n+++\n"),
            (CATEGORIES, "not terms"),
            ("content/notes.txt", "not content"),
        ],
        &[(HELLO, "broken"), ("content/posts/bad.md", "")],
        &[(HELLO, &post("two", "Hi\n"))],
        &[(HELLO, &post("three", "Hi\n")), (CATEGORIES, "")],
    ]);
    assert_eq!(
        history.found(),
        [
            "/2025/01/02/one/: post hello until 1",
            "/2025/01/02/two/: post hello until 3",
        ]
    );
}

/// Texts became required later, so no address may be lost for the want of one.
#[test]
fn items_from_before_pictures_needed_texts_keep_their_addresses() {
    let with = |slug: &str, image: &str, body: &str| {
        let fields = format!("slug = \"{slug}\"\ndate = 2025-01-02T00:00:00Z\n{image}");
        published(&fields, body)
    };
    let without = [
        ("featured_image = \"a.jpg\"", "Hi\n"),
        ("featured_image = \"gone.jpg\"", "Hi\n"),
        ("", "![](../../media/a.jpg)\n"),
    ];
    for (image, body) in without {
        let text = "featured_image = { file = \"a.jpg\", alt = \"A\" }";
        let history = History::of(&[
            &[("site.toml", SITE), (HELLO, &with("one", image, body))],
            &[(HELLO, &with("two", text, "Hi\n"))],
        ]);
        assert_eq!(
            history.found(),
            ["/2025/01/02/one/: post hello until 1"],
            "{image} {body}"
        );
    }
}

#[test]
fn a_file_too_large_for_a_site_is_passed_over() {
    let large = "a".repeat(16 * 1024 * 1024 + 1);
    let history = History::of(&[
        &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
        &[(HELLO, &large)],
        &[(HELLO, "")],
    ]);
    assert_eq!(history.found(), ["/2025/01/02/one/: post hello until 1"]);
}

#[test]
fn the_last_readable_settings_stand_in_for_those_that_are_not() {
    let hello = post("one", "Hi\n");
    let other = site("[permalinks]\nposts = \"/{slug}/\"\n");
    let history = History::of(&[
        // Nothing is public before the first readable settings.
        &[(HELLO, &post("zero", "Hi\n"))],
        &[(HELLO, &hello), ("site.toml", "broken")],
        &[("site.toml", SITE)],
        &[("site.toml", "broken")],
        &[(HELLO, &post("two", "Hi\n"))],
        &[("site.toml", "")],
        &[(HELLO, &post("three", "Hi\n"))],
        &[("site.toml", &other)],
    ]);
    assert_eq!(
        history.found(),
        [
            "/2025/01/02/one/: post hello until 4",
            "/2025/01/02/three/: post hello until 7",
            "/2025/01/02/two/: post hello until 6",
        ]
    );
}

#[test]
fn a_site_without_readable_settings_had_no_address() {
    // Neither without a configuration, nor with one that is not a table of settings.
    let history = History::of(&[
        &[(HELLO, &post("one", "Hi\n"))],
        &[(HELLO, &post("two", "Hi\n"))],
        &[("site.toml", "odd"), (HELLO, &post("three", "Hi\n"))],
        &[("site.toml", SITE), (HELLO, &post("four", "Hi\n"))],
    ]);
    history.configurations.register(
        "odd",
        application::configuration::Node {
            position: application::configuration::Position::new(1, 1),
            value: application::configuration::Value::Nothing,
        },
    );
    assert_eq!(history.found(), Vec::<String>::new());
}

#[test]
fn a_mistake_in_the_redirects_leaves_the_other_settings_readable() {
    let looping = "[[redirects]]\nfrom = \"/a/\"\nto = \"/a/\"\n";
    let history = History::of(&[
        &[(HELLO, &post("one", "Hi\n")), ("site.toml", &site(looping))],
        &[(HELLO, &post("two", "Hi\n")), ("site.toml", SITE)],
    ]);
    assert_eq!(history.found(), ["/2025/01/02/one/: post hello until 1"]);
}

#[test]
fn only_the_served_branch_s_own_commits_count() {
    let history = History::of(&[&[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))]]);
    let side = BranchName::new("side").unwrap();
    let remote = history.remote();
    let first = remote.push(
        &side,
        history.changes(START + 10, &[(HELLO, &post("side", "Hi\n"))]),
    );
    let last = remote.push(
        &side,
        history.changes(START + 20, &[(HELLO, &post("two", "Hi\n"))]),
    );
    assert_ne!(first, last);
    let merge = history
        .changes(START + 30, &[(HELLO, &post("two", "Hi\n"))])
        .merging(&last);
    history.push(merge);
    assert_eq!(history.found(), ["/2025/01/02/one/: post hello until 1"]);
    assert_eq!(history.former().unwrap().commits, 2);
}

#[test]
fn the_last_to_leave_an_address_comes_first_then_by_target() {
    let a = "content/posts/a.md";
    let b = "content/posts/b.md";
    let c = "content/posts/c.md";
    let history = History::of(&[
        &[("site.toml", SITE), (b, &post("x", "B\n"))],
        &[(b, &post("b", "B\n")), (c, &post("x", "C\n"))],
        &[(c, &post("c", "C\n")), (a, &post("x", "A\n"))],
        &[(a, &post("a", "A\n"))],
        // The first one has it once more.
        &[(b, &post("x", "B\n"))],
        &[(b, &post("b", "B\n"))],
    ]);
    assert_eq!(
        history.items().first().map(String::as_str),
        Some("/2025/01/02/b/: post b until 4")
    );
    assert_eq!(
        history.items().last().map(String::as_str),
        Some("/2025/01/02/x/: post b until 5, post a until 3, post c until 2")
    );
}

#[test]
fn former_page_bases_are_kept_the_last_first() {
    let base = |name: &str| site(&format!("[permalinks]\npage_base = \"{name}\"\n"));
    let history = History::of(&[
        &[("site.toml", &base("one"))],
        &[("site.toml", &base("two"))],
        &[("site.toml", &base("one"))],
        &[("site.toml", &base("three"))],
        &[("site.toml", SITE)],
        &[("site.toml", &base("now"))],
    ]);
    let former = history.former().unwrap();
    let bases: Vec<&str> = former.page_bases.iter().map(Segment::as_str).collect();
    assert_eq!(bases, ["page", "three", "one", "two"]);
}

#[test]
fn a_site_of_one_commit_has_no_former_address() {
    let history = History::of(&[&[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))]]);
    let former = history.former().unwrap();
    assert_eq!((former.addresses.len(), former.page_bases.len()), (0, 0));
    assert_eq!(former.commits, 1);
    // Only the line itself was read.
    let calls = history.repositories().calls();
    assert!(!calls.contains(&"changed_files"), "{calls:?}");
    assert!(!calls.contains(&"read_blob"), "{calls:?}");
}

/// At how many of its readings the repository of `history` can fail. Each of them must be an error.
fn failures(history: &History) -> usize {
    let clean = history.former().unwrap();
    let error = || GitError::Damaged {
        reason: "a bad disk".to_owned(),
    };
    let mut failed = 0;
    loop {
        history.repositories().fail_after(failed + 1, error());
        match history.former() {
            Ok(former) => {
                assert_eq!(former, clean);
                break;
            }
            Err(found) => assert!(found.to_string().contains("a bad disk"), "{found}"),
        }
        failed += 1;
    }
    failed
}

#[test]
fn a_repository_that_cannot_be_read_is_an_error_wherever_it_fails() {
    let categories = terms(&["news"]);
    let history = History::of(&[
        &[
            ("site.toml", SITE),
            (HELLO, &post("one", "Hi\n")),
            (ABOUT, &page("about", false)),
            (CATEGORIES, &categories),
        ],
        &[
            (HELLO, ""),
            ("content/posts/new.md", &post("one", "Hi\n")),
            (ABOUT, &page("company", false)),
            (CATEGORIES, &terms(&["other"])),
        ],
    ]);
    // The line, both commits' changes, and each blob once.
    let failed = failures(&history);
    assert!(failed > 6, "{failed}");
}

#[test]
fn a_missing_history_says_what_to_do() {
    let history = History::of(&[&[("site.toml", SITE)], &[(HELLO, &post("one", "Hi\n"))]]);
    history.repositories().fail(
        "line",
        GitError::Damaged {
            reason: "commit abc is missing".to_owned(),
        },
    );
    let help = history.former().unwrap_err().to_string();
    for part in [
        "commit abc is missing",
        "whole history",
        "`permalinks.automatic_redirects` to `false`",
    ] {
        assert!(help.contains(part), "{part}: {help}");
    }
    // Any other error is given as it is.
    let path = std::path::PathBuf::from("/gone");
    let gone = GitError::NoRepository { path };
    history.repositories().fail("line", gone.clone());
    assert_eq!(history.former(), Err(gone));
}

/// `[front_page]` with `page` and, if it is not empty, `posts`.
fn front(page: &str, posts: &str) -> String {
    let posts = if posts.is_empty() {
        String::new()
    } else {
        format!("posts = \"{posts}\"\n")
    };
    site(&format!("[front_page]\npage = \"{page}\"\n{posts}"))
}

#[test]
fn a_front_page_that_cannot_be_read_is_an_error_wherever_it_fails() {
    let history = History::of(&[
        &[
            ("site.toml", &front("about", "news")),
            (HELLO, &post("hello", "Hi\n")),
            (ABOUT, &page("about", false)),
            ("content/pages/news.md", &page("news", false)),
        ],
        // Only a post, so that nothing else has read the two pages.
        &[(HELLO, &post("moved", "Hi\n"))],
        &[("site.toml", SITE)],
    ]);
    let failed = failures(&history);
    assert!(failed > 6, "{failed}");
}

#[test]
fn the_listing_of_the_posts_leaves_the_posts_page() {
    let news = "content/pages/news.md";
    let first: &[(&str, &str)] = &[
        ("site.toml", &front("about", "news")),
        (HELLO, &post("hello", "Hi\n")),
        (ABOUT, &page("about", false)),
        (news, &page("news", false)),
    ];
    let hidden = |slug: &str| page(slug, false).replace("published", "draft");
    // Another posts page, none, no front page at all, or a front page that visitors do not see.
    for (path, text) in [
        ("site.toml", front("about", "about/team")),
        ("site.toml", front("about", "")),
        ("site.toml", site("")),
        (ABOUT, hidden("about")),
    ] {
        let found = History::of(&[first, &[(path, &text)]]).found();
        let news = found.iter().find(|line| line.starts_with("/news/: "));
        let kept = news.is_some_and(|line| line.contains("listing posts until 1"));
        assert!(kept, "{path}: {found:?}");
    }
    // The page takes the listing to its new address.
    let found = History::of(&[first, &[(news, &page("journal", false))]]).found();
    assert_eq!(found, ["/news/: page news until 1, listing posts until 1"]);
    // While the front page is hidden, there was nothing but the page.
    let mut early = first.to_vec();
    let draft = hidden("about");
    early.retain(|(path, _)| *path != ABOUT);
    early.push((ABOUT, &draft));
    let found = History::of(&[&early, &[("site.toml", SITE)]]).found();
    assert!(
        !found.iter().any(|line| line.contains("listing")),
        "{found:?}"
    );
}

/// Found by the generated histories below: while a page above the front page is gone, the posts are listed at home.
#[test]
fn the_listing_of_the_posts_leaves_home_when_a_page_above_the_front_page_comes_back() {
    let blog = |more: String| more.replace("example.com/", "example.com/blog/");
    let team = "content/pages/about/team.md";
    let below = page("team", false).replace("title", "parent = \"about\"\ntitle");
    let history = History::of(&[
        &[
            ("site.toml", &blog(front("about/team", ""))),
            (HELLO, &post("hello", "Hi\n")),
            (team, &below),
        ],
        &[(ABOUT, &page("about", false))],
        &[("site.toml", &front("about/team", ""))],
    ]);
    let found = history.found();
    let home = found.iter().find(|line| line.starts_with("/blog/: "));
    assert_eq!(
        home.map(String::as_str),
        Some("/blog/: page about/team until 2, listing posts until 1"),
        "{found:?}"
    );
}

#[test]
fn a_front_page_keeps_the_addresses_that_led_to_it() {
    let blog = |more: String| more.replace("example.com/", "example.com/blog/");
    let history = History::of(&[
        &[
            ("site.toml", &blog(front("about", ""))),
            (ABOUT, &page("about", false)),
        ],
        &[(ABOUT, &page("welcome", false))],
        &[("site.toml", &front("about", ""))],
    ]);
    assert_eq!(
        history.found(),
        [
            "/blog/: page about until 2",
            "/blog/about/: page about until 1",
            "/blog/welcome/: page about until 2",
        ]
    );
}

mod reference {
    //! Generated histories have the former addresses that a model computes from each commit in
    //! full (SC-001, SC-004).

    use std::collections::BTreeMap;
    use std::path::Path;

    use application::content::{SiteRules, split, validate_content_file};
    use domain::address::{Address, Target};
    use domain::content::{
        ContentId, ContentKind, ContentPath, TaxonomySlug, Term, TermId, TermName, TermPath,
    };
    use domain::redirect::Holder;
    use jiff::Timestamp;
    use proptest::prelude::{Strategy, any};
    use testkit::resolution::{PastSite, former_reference};

    use crate::history::{History, SITE, START, settings, target};

    /// A content file being edited.
    #[derive(Clone)]
    struct File {
        slug: usize,
        status: usize,
        date: usize,
        category: usize,
        tag: usize,
        parent: usize,
        body: usize,
    }

    /// The site as the edits have left it.
    #[derive(Clone, Default)]
    struct State {
        files: BTreeMap<String, File>,
        removed: BTreeMap<String, File>,
        site: usize,
        terms: usize,
        renames: usize,
    }

    /// One edit: what is done, to which file, and how.
    type Edit = (u8, usize, usize);

    const SLUGS: [&str; 4] = ["one", "two", "three", "four"];
    const STATUSES: [&str; 5] = ["published", "published", "published", "draft", "private"];
    // Dates before, between, and after the commits, which are a day apart.
    const DATES: [&str; 5] = [
        "2025-01-02T23:30:00Z",
        "2025-03-04T00:00:00Z",
        "2026-01-03T00:00:00Z",
        "2026-01-05T00:00:00Z",
        "2030-01-01T00:00:00Z",
    ];
    const CATEGORIES: [&str; 4] = ["", "rust", "news", "guides/rust"];
    const TAGS: [&str; 3] = ["", "fast", "small"];
    const BODIES: [&str; 6] = ["a\n", "b\n", "c\n", "d\n", "e\n", ""];
    const TERMS: [&[&str]; 4] = [
        &["guides", "guides/rust"],
        &["languages", "languages/rust", "news"],
        &["guides", "guides/rust", "news", "rust"],
        &[],
    ];
    const TYPES: &str = "[types.docs]\nname = \"Docs\"\nhierarchical = true\n\
                         [types.recipes]\nname = \"Recipes\"\n";

    /// The site configurations a commit may have.
    fn sites() -> Vec<String> {
        let with = |more: &str| format!("{SITE}{TYPES}{more}");
        vec![
            with(""),
            with("[permalinks]\nposts = \"/{slug}/\"\npage_base = \"seite\"\n"),
            with("[permalinks]\nposts = \"/{category}/{year}/{slug}/\"\ntag_base = \"label\"\n"),
            with("").replace("UTC", "Asia/Tokyo"),
            with("").replace("example.com/", "example.com/blog/"),
            with("").replace("\"Docs\"\n", "\"Docs\"\nbase = \"handbook\"\n"),
            with("[permalinks]\ncategory_base = \"topics\"\n")
                .replace("\"UTC\"\n", "\"UTC\"\ndefault_category = \"news\"\n"),
            // Not readable: the last one that is stands in.
            "broken".to_owned(),
            with("[front_page]\npage = \"a\"\nposts = \"b\"\n"),
            with("[front_page]\npage = \"b\"\n"),
            with("[front_page]\npage = \"c\"\nposts = \"a\"\n")
                .replace("example.com/", "example.com/blog/"),
        ]
    }

    /// One of `from`, which is not empty.
    fn pick<T: Copy>(from: &[T], place: usize) -> T {
        *from.get(place % from.len()).unwrap()
    }

    impl State {
        /// The site before its first commit.
        fn first() -> Self {
            let kinds = ["posts/a", "posts/b", "posts/c", "pages/a", "recipes/a"];
            let nested = ["pages/b", "pages/c", "docs/a", "docs/b"];
            let files = kinds
                .iter()
                .chain(&nested)
                .enumerate()
                .map(|(place, path)| {
                    let file = File {
                        slug: place,
                        status: 0,
                        date: place,
                        category: place,
                        tag: place,
                        parent: usize::from(path.ends_with('b'))
                            + 2 * usize::from(path.ends_with('c')),
                        body: place,
                    };
                    ((*path).to_owned(), file)
                });
            Self {
                files: files.collect(),
                ..Self::default()
            }
        }

        fn apply(&mut self, (what, which, how): Edit) {
            let paths: Vec<String> = self.files.keys().cloned().collect();
            match what % 13 {
                10 => self.site = how,
                11 => self.terms = how,
                12 => {
                    if let Some((path, file)) = self.removed.pop_last() {
                        self.files.entry(path).or_insert(file);
                    }
                }
                _ if paths.is_empty() => {}
                what => {
                    let path = paths.get(which % paths.len()).unwrap().clone();
                    let mut file = self.files.get(&path).unwrap().clone();
                    match what {
                        0 | 1 => file.slug = how,
                        2 => file.status = how,
                        3 => file.date = how,
                        4 => file.category = how,
                        5 => file.tag = how,
                        6 => file.parent = how,
                        7 => file.body = how,
                        _ => {
                            self.files.remove(&path);
                            if what == 8 {
                                self.removed.insert(path, file);
                                return;
                            }
                        }
                    }
                    let path = if what == 9 {
                        // To another name, and sometimes another kind.
                        self.renames += 1;
                        let kind = pick(&["posts", "pages", "docs", "recipes"], how);
                        format!("{kind}/r{}", self.renames)
                    } else {
                        path
                    };
                    self.files.insert(path, file);
                }
            }
        }

        /// The text of `file`, at `path`.
        fn text(path: &str, file: &File) -> String {
            let mut fields = format!(
                "title = \"T\"\nauthor = \"ana\"\nslug = \"{}\"\nstatus = \"{}\"\n",
                pick(&SLUGS, file.slug),
                pick(&STATUSES, file.status)
            );
            if path.starts_with("pages/") || path.starts_with("docs/") {
                let parent = pick(&["", "a", "b", "c", "missing"], file.parent);
                if !parent.is_empty() {
                    fields.extend(["parent = \"", parent, "\"\n"]);
                }
            } else {
                fields.extend(["date = ", pick(&DATES, file.date), "\n"]);
            }
            if path.starts_with("posts/") {
                for (field, value) in [
                    ("categories", pick(&CATEGORIES, file.category)),
                    ("tags", pick(&TAGS, file.tag)),
                ] {
                    if !value.is_empty() {
                        fields.extend([field, " = [\"", value, "\"]\n"]);
                    }
                }
            }
            format!("+++\n{fields}+++\n{}", pick(&BODIES, file.body))
        }

        /// Every file of the site, by path; what a commit adds is empty when it removes the file.
        fn written(&self) -> BTreeMap<String, String> {
            let sites = sites();
            let defined = pick(&TERMS, self.terms);
            let terms: String = defined
                .iter()
                .map(|path| format!("[[terms]]\npath = \"{path}\"\nname = \"N\"\n"))
                .collect::<Vec<_>>()
                .concat();
            let content = self
                .files
                .iter()
                .map(|(path, file)| (format!("content/{path}.md"), Self::text(path, file)));
            content
                .chain([
                    (
                        "site.toml".to_owned(),
                        sites.get(self.site % sites.len()).unwrap().clone(),
                    ),
                    ("content/taxonomies/categories.toml".to_owned(), terms),
                ])
                .filter(|(_, text)| !text.is_empty())
                .collect()
        }

        /// What the model is told of the site: its settings are `site`.
        fn past(&self, history: &History, day: i64, site: &str) -> PastSite {
            let settings = settings(site);
            let kinds = settings.content_types();
            let categories = TaxonomySlug::categories();
            let files = self.files.iter().map(|(path, file)| {
                let (folder, name) = path.split_once('/').unwrap();
                let kind: ContentKind = kinds.kind_of(folder).unwrap();
                let id = ContentId::new(kind, ContentPath::new(name).unwrap());
                let text = Self::text(path, file);
                let item = validate_content_file(
                    &id,
                    Path::new(path),
                    text.as_bytes(),
                    &history.front_matter,
                    SiteRules::of(&settings),
                );
                let body = split(text.as_bytes()).unwrap().body.to_owned();
                (id, Some(item.unwrap().item), body)
            });
            let files = files.collect();
            let terms = pick(&TERMS, self.terms).iter().map(|path| {
                let id = TermId::new(categories.clone(), TermPath::new(path).unwrap());
                Term::defined(id, TermName::new("N").unwrap(), None)
            });
            PastSite {
                commit: history.commits().last().unwrap().clone(),
                time: Timestamp::from_second(START + day * 86_400).unwrap(),
                definitions: vec![(categories.clone(), terms.collect())],
                files,
                settings,
            }
        }
    }

    /// The history that `edits` make, a commit each, and what the model is told of it.
    fn generated(edits: &[Vec<Edit>]) -> (History, Vec<PastSite>) {
        let history = History::new();
        let mut state = State::first();
        let mut line = Vec::new();
        let mut before = BTreeMap::new();
        let mut readable = sites().remove(0);
        for (day, edits) in (0..).zip(std::iter::once(&Vec::new()).chain(edits)) {
            for edit in edits {
                state.apply(*edit);
            }
            let after = state.written();
            let mut changes: Vec<(&str, &str)> = after
                .iter()
                .filter(|(path, text)| before.get(*path) != Some(*text))
                .map(|(path, text)| (path.as_str(), text.as_str()))
                .collect();
            changes.extend(
                before
                    .keys()
                    .filter(|path: &&String| !after.contains_key(*path))
                    .map(|path| (path.as_str(), "")),
            );
            history.day(day, &changes);
            let site = after.get("site.toml").unwrap();
            if site != "broken" {
                readable.clone_from(site);
            }
            line.push(state.past(&history, day, &readable));
            before = after;
        }
        (history, line)
    }

    /// `found` in words, by address key.
    fn words(found: Vec<(Address, Vec<Holder>)>, line: &[PastSite]) -> Vec<String> {
        found
            .into_iter()
            .map(|(address, holders)| {
                let holders: Vec<String> = holders
                    .iter()
                    .map(|holder| {
                        let until = line.iter().position(|site| site.commit == holder.since);
                        format!("{} until {}", target(&holder.target), until.unwrap())
                    })
                    .collect();
                format!("{}: {}", address.key().as_str(), holders.join(", "))
            })
            .collect()
    }

    /// The former addresses found in `history`, without those that are their holder's still and
    /// without holders that are gone, as a rebuild leaves them out.
    fn moved(history: &History, line: &[PastSite]) -> Vec<(Address, Vec<Holder>)> {
        let present = line.last().unwrap().present();
        let found = history.former().unwrap().addresses.into_iter();
        found
            .map(|(address, mut holders)| {
                let key = address.key();
                holders.retain(|holder| {
                    let now = present.get(&holder.target);
                    now.is_some_and(|now| now.as_ref() != Some(&key))
                });
                (address, holders)
            })
            .filter(|(_, holders)| !holders.is_empty())
            .collect()
    }

    fn edits() -> impl Strategy<Value = Vec<Vec<Edit>>> {
        let edit = (any::<u8>(), 0_usize..12, 0_usize..24);
        proptest::collection::vec(proptest::collection::vec(edit, 1..4), 1..9)
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(200))]

        #[test]
        fn generated_histories_have_the_former_addresses_of_the_model(edits in edits()) {
            let (history, line) = generated(&edits);
            proptest::prop_assert_eq!(
                words(moved(&history, &line), &line),
                words(former_reference(&line), &line)
            );
        }
    }

    #[test]
    fn chosen_histories_have_the_former_addresses_of_the_model() {
        // In order of path: two docs, then pages `a`, `b`, and `c`, three posts, and a recipe.
        for (edits, expected) in [
            // `a` leaves `four`, then `b` takes and leaves it.
            (
                vec![vec![(0, 2, 0)], vec![(6, 3, 0), (0, 3, 3)], vec![(0, 3, 1)]],
                Some("four: page b until 3, page a until 1"),
            ),
            // The pages are below one another in a circle, then one is below none there is.
            (
                vec![vec![(6, 2, 3)], vec![(6, 3, 4)], vec![(0, 3, 1)]],
                None,
            ),
            // An address is left, then the site moves to another base address.
            (vec![vec![(0, 2, 0)], vec![(10, 0, 4)]], None),
        ] {
            let (history, line) = generated(&edits);
            let found = words(former_reference(&line), &line);
            assert_eq!(words(moved(&history, &line), &line), found);
            let has = |expected: &str| found.iter().any(|line| line == expected);
            assert!(expected.is_none_or(has), "{found:?}");
        }
    }

    #[test]
    fn the_model_finds_moves_of_every_kind_of_target_and_through_renames() {
        // `posts/b` gets another slug and file, the structure changes, and a page above others gets another slug.
        let edits = [
            vec![(0, 6, 3), (9, 6, 0)],
            vec![(10, 0, 2)],
            vec![(0, 2, 1), (10, 0, 5)],
        ];
        let (_, line) = generated(&edits);
        let found = former_reference(&line);
        let has = |kind: fn(&Target) -> bool| {
            found
                .iter()
                .any(|(_, holders)| holders.iter().any(|holder| kind(&holder.target)))
        };
        assert!(has(|target| matches!(target, Target::Item(_))));
        assert!(has(|target| matches!(target, Target::Term(_))));
        assert!(has(|target| matches!(target, Target::Listing(_))));
        let renamed = words(found, &line);
        assert!(
            renamed.iter().any(|line| line.contains("post r1 until 1")),
            "{renamed:?}"
        );
        assert_eq!(former_reference(&[]), Vec::new());
    }
}

/// specs/036-content-components research R7: a pattern has no address, and never had one.
#[test]
fn patterns_of_earlier_commits_had_no_addresses() {
    let history = History::of(&[
        &[
            ("site.toml", SITE),
            ("content/patterns/hours.md", "Open\n"),
            (HELLO, &post("one", "Hi\n")),
        ],
        &[
            (HELLO, &post("two", "Hi\n")),
            ("content/patterns/hours.md", "Shut\n"),
        ],
    ]);
    assert_eq!(history.found(), ["/2025/01/02/one/: post hello until 1"]);
}
