//! Components of a plugin on the pages of a site (specs/036-content-components US1).

use std::thread;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};

use crate::components::{add_shop, commit_texts, plain};
use crate::default_theme::{shown_by_default, test_site};
use crate::process::text;
use crate::searching::{asking, post, titles};
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};

/// One component of each sort: with values, with an inside, within a sentence, and within another.
const EACH: &str = "Before\n\n<acme-shop-facts time=\"25\" difficulty=\"easy\" />\n\n\
    <acme-shop-notice kind=\"warning\">\n\nA **zanzibar** & [us](../pages/about.md).\n\n\
    <acme-shop-notice>\n\n- Inner\n\n</acme-shop-notice>\n\n</acme-shop-notice>\n\n\
    Press <acme-shop-key>K</acme-shop-key> on <acme-shop-day on=\"2026-12-26T18:00:00Z\" />, \
    <acme-shop-button to=\"../pages/about.md#team\" label=\"or <go>\" />.\n";

/// What visitors get for it, in the plain form.
const SHOWN: &str = "<p>Before</p>
<ul>
<li>Time: 25</li>
<li>easy</li>
</ul>
<div>
<p><strong>Warning</strong></p>

<p>A <strong>zanzibar</strong> &amp; <a href=\"/about/\">us</a>.</p>
<div>
<p><strong>Note</strong></p>

<ul>
<li>Inner</li>
</ul>

</div>

</div>
<p>Press <kbd>K</kbd> on <time datetime=\"2026-12-26T18:00:00Z\">26 December 2026</time>, \
<a href=\"/about/#team\" title=\"or &lt;go&gt;\">or &lt;go&gt;</a>.</p>
";

/// `html` without empty lines, which show nothing.
fn lines(html: &str) -> String {
    let lines = html.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join("\n")
}

fn about() -> (&'static str, String) {
    ("content/pages/about.md", post(1, "About", "", "## Team\n"))
}

/// Scenarios 1 to 3, FR-008, FR-013: no grant is needed, and the plugin of components runs nothing.
#[test]
fn each_sort_of_component_is_shown_at_its_place() {
    let (path, page) = about();
    let site = plain(&[("each", EACH)], &[(path, &page)]);
    add_shop(&site);
    let server = Serving::start(&site, &[]);
    let built_in = server.get("/2025/12/28/each/").text();
    assert!(lines(&built_in).contains(&lines(SHOWN)), "{built_in}");
    // What a plugin that only declares is, is said without a warning.
    let log = server.log();
    assert!(!log.contains("cannot be shown"), "{log}");
    drop(server);

    let rendered = site.whisper(&["content", "render", "posts/each"], &[], None);
    assert_status(&rendered, 0);
    assert_eq!(lines(&text(&rendered.stdout)), lines(SHOWN));

    let site = shown_by_default(&test_site());
    commit_texts(
        &site,
        &[(
            "content/posts/each.md".to_owned(),
            post(28, "Each", "", EACH),
        )],
    );
    add_shop(&site);
    let server = Serving::start(&site, &[]);
    let page = server.get("/2025/12/28/each/").text();
    assert!(lines(&page).contains(&lines(SHOWN)), "{page}");
}

/// FR-024, FR-025: the words of the inside and of the plain form, in the search, in excerpts, and in feeds.
#[test]
fn what_visitors_read_in_components_is_found_and_is_in_excerpts_and_feeds() {
    let button = "<acme-shop-button to=\"/x/\" label=\"Marmalade\" />\n";
    let (path, page) = about();
    let site = plain(
        &[
            ("each", EACH.trim_start_matches("Before\n\n")),
            ("button", button),
            ("none", "Text\n"),
        ],
        &[(path, &page)],
    );
    add_shop(&site);
    let server = Serving::start(&site, &[]);
    for (word, found) in [
        ("zanzibar", &["each"][..]),
        ("warning", &["each"]),
        ("marmalade", &["button"]),
        // Neither the names of components and values nor values that are not shown.
        ("facts", &[]),
        ("kind", &[]),
        ("acme", &[]),
    ] {
        assert_eq!(titles(&server, word), found, "{word}");
    }
    let results = server.get(&asking("easy")).text();
    assert!(
        results.contains("Time: 25 easy Warning A zanzibar"),
        "{results}"
    );
    for feed in ["/feed/", "/feed/atom/"] {
        let feed = server.get(feed).text();
        assert!(feed.contains("&lt;li&gt;Time: 25&lt;/li&gt;"), "{feed}");
        assert!(!feed.contains("acme-shop"), "{feed}");
    }
}

/// A post whose components lead to the page `name`, by a value and in an inside.
fn leading(name: &str) -> String {
    format!(
        "<acme-shop-button to=\"../pages/{name}.md\" label=\"A label\" />\n\n\
         <acme-shop-notice>\n\nSee [this](../pages/{name}.md).\n\n</acme-shop-notice>\n"
    )
}

/// The same without the page.
const WITHOUT: &str = "<acme-shop-button to=\"/hidden\" label=\"A label\" />\n\n\
    <acme-shop-notice>\n\nSee this.\n\n</acme-shop-notice>\n";

/// FR-008, FR-027: what visitors get for the post of a site in which it leads to a hidden page is what they get
/// where there is no such page.
#[test]
fn components_tell_nothing_of_hidden_items() {
    const PAGES: [&str; 5] = [
        "/",
        "/2025/12/28/leading/",
        "/feed/",
        "/search/?q=label",
        "/search/?q=merger",
    ];
    let answers = |site: &Site| {
        add_shop(site);
        let server = Serving::start(site, &[]);
        let replies = PAGES.map(|page| server.get(page));
        // A server that takes the index of another tells the same.
        assert!(!server.log().contains("cannot be shown"));
        replies.map(|reply| {
            let headers = reply.headers.into_iter().filter(|(name, _)| name != "date");
            (
                reply.status,
                headers.collect::<Vec<_>>(),
                String::from_utf8(reply.body).unwrap(),
            )
        })
    };
    let gone = WITHOUT.replace("to=\"/hidden\"", "to=\"../pages/shut.md\"");
    let page = post(1, "The merger", "", "The merger\n");
    let draft = page.replace("published", "draft");
    let without = answers(&plain(
        &[("leading", &gone)],
        &[("content/pages/shut.md", &draft)],
    ));
    assert!(without.iter().all(|(status, ..)| *status == 200));
    let post = without.get(1).unwrap();
    assert!(
        post.2.contains("A label") && !post.2.contains("shut"),
        "{}",
        post.2
    );
    let private = page.replace("published", "private");
    let later = page
        .replace("published", "scheduled")
        .replace("2025-", "2999-");
    let body = leading("secret");
    for hidden in [draft, private, later] {
        let files = [("content/pages/secret.md", hidden.as_str())];
        assert_eq!(answers(&plain(&[("leading", &body)], &files)), without);
    }
}

/// FR-008: an item that has another address since, and one that appears while the server runs.
#[test]
fn a_value_leads_to_the_present_address_from_the_moment_that_there_is_one() {
    let moment = Timestamp::now() + SignedDuration::from_secs(8);
    let moment = moment.round(jiff::Unit::Second).unwrap();
    let soon = format!(
        "---\ntitle: Soon\nauthor: ana\nstatus: scheduled\ndate: {moment}\nslug: then\n---\nText\n"
    );
    let about = post(1, "About", "", "Text\n");
    let body = "<acme-shop-button to=\"../pages/about.md\" label=\"Us\" /> and \
                <acme-shop-button to=\"../pages/soon.md\" label=\"Later\" />\n";
    let files = [
        ("content/pages/about.md", about.as_str()),
        ("content/pages/soon.md", &soon),
    ];
    let site = plain(&[("one", body)], &files);
    let renamed = post(1, "About", "slug: we\n", "Text\n");
    site.commit("main", &[("content/pages/about.md", renamed.as_bytes())]);
    add_shop(&site);
    let server = Serving::start(&site, &[]);
    let us = "<a href=\"/we/\" title=\"Us\">Us</a> and ";
    let (before, after) = (
        format!("{us}Later</p>"),
        format!("{us}<a href=\"/then/\" title=\"Later\">Later</a></p>"),
    );
    let (mut asked_before, began) = (0, Instant::now());
    loop {
        let asked = Timestamp::now();
        let page = server.get("/2025/12/28/one/").text();
        let answered = Timestamp::now();
        if answered < moment {
            assert!(page.contains(&before), "{page}");
            asked_before += 1;
        } else if asked >= moment {
            assert!(page.contains(&after), "{page}");
            break;
        }
        assert!(began.elapsed() < Duration::from_mins(1));
        thread::sleep(Duration::from_millis(50));
    }
    assert!(asked_before > 0, "the server started too late");
}
