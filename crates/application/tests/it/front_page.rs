//! Contract tests of the front page and the posts page: what is at which address, for whom, and when
//! (specs/032-default-theme contracts/http.md, FR-009 to FR-015).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use application::content::{Formats, SiteRules, check_content, review_front_page};
use application::extensions::NoticeCode;
use application::index::{ContentIndex as _, IndexStore as _};
use application::serving::Answer;
use application::visibility::{RedirectReport, Visitors, list_content, list_redirects};
use domain::address::{RequestPath, Resolution};
use domain::content::ContentKind;
use jiff::Timestamp;
use testkit::content::sample_base;
use testkit::fakes::{FakeContentFiles, FakeIndexStore, FakeMarkup, FakeMetrics, FakeSandbox};

use crate::history::{History, SITE, published, settings, target};
use crate::nth::Nth;
use crate::served::{Served, ask, id};
use crate::themed::{
    asking, called, found, post, site_with, theme_module, themed as through, with_context,
};

const FRONT: &str = "[front_page]\npage = \"welcome\"\nposts = \"news\"\n";
const ALONE: &str = "[front_page]\npage = \"welcome\"\n";

/// The moment of these tests, and the one from which visitors see what is `SOON`.
const NOW: &str = "2026-06-01T00:00:00Z";
const LATER: &str = "2026-07-01T00:00:00Z";
const SOON: &str = "date = 2026-07-01T00:00:00Z";

fn moment(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// `text` as a draft.
fn draft(text: &str) -> String {
    text.replace("published", "draft")
}

/// The pages of the site, `welcome` and `news` as these texts, one below each, and `count` posts.
fn files(welcome: &str, news: &str, count: u8) -> Vec<(String, String)> {
    let below = |parent: &str| published(&format!("parent = \"{parent}\""), "Below\n");
    let pages = [
        ("welcome", welcome.to_owned()),
        ("news", news.to_owned()),
        ("team", below("welcome")),
        ("press", below("news")),
    ];
    let pages = pages.map(|(name, text)| (format!("content/pages/{name}.md"), text));
    let posts = (1..=count).map(|day| {
        let text = post(&format!("P{day:02}"), day, "", "[w](../pages/welcome.md)\n");
        (format!("content/posts/p{day:02}.md"), text)
    });
    pages.into_iter().chain(posts).collect()
}

/// The index of a site with the settings `more` and `files`.
fn index(more: &str, files: &[(String, String)]) -> FakeIndexStore {
    let toml = format!("{SITE}{more}");
    let mut all = vec![("site.toml", toml.as_str())];
    all.extend(
        files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str())),
    );
    History::of(&[&all]).index(&toml).0
}

/// What `request` is answered with at `moment`, in words.
fn at(store: &FakeIndexStore, request: &str, moment: Timestamp) -> String {
    let index = store.open().unwrap();
    let request = RequestPath::parse(request, sample_base()).unwrap();
    match Visitors::new(&index, moment).resolve(&request).unwrap() {
        Resolution::Found { target: found, .. } => {
            format!("{} {}", target(&found.target), found.page.get())
        }
        Resolution::Redirect { to, permanent, .. } => {
            let to = to.written(sample_base());
            let to = to.strip_prefix("https://example.com").unwrap();
            format!("{} {to}", if permanent { 301 } else { 302 })
        }
        Resolution::File(file) => file.path(),
        Resolution::NotFound => "404".to_owned(),
    }
}

/// What each address of the table of contracts/http.md is answered with.
fn table(store: &FakeIndexStore, moment: Timestamp) -> [String; 9] {
    [
        "/",
        "/page/2/",
        "/welcome/",
        "/news/",
        "/news/page/2/",
        "/feed/",
        "/news/feed/",
        "/welcome/team/",
        "/news/press/",
    ]
    .map(|request| at(store, request, moment))
}

/// The answers without a front page.
const WITHOUT: [&str; 9] = [
    "listing posts 1",
    "listing posts 2",
    "page welcome 1",
    "page news 1",
    "404",
    "feed rss posts 1",
    "404",
    "page team 1",
    "page press 1",
];

#[test]
fn every_address_of_the_table_is_answered_as_it_says() {
    let (page, now) = (published("", "Text\n"), moment(NOW));
    let shown = files(&page, &page, 12);
    assert_eq!(table(&index("", &shown), now), WITHOUT);
    let both = index(FRONT, &shown);
    assert_eq!(
        table(&both, now),
        [
            "page welcome 1",
            "301 /news/page/2/",
            "301 /",
            "listing posts 1",
            "listing posts 2",
            "feed rss posts 1",
            "301 /feed/",
            "page team 1",
            "page press 1",
        ]
    );
    // Archives and what else is below the home address stay there.
    assert_eq!(
        at(&both, "/2026/01/", now),
        at(&index("", &shown), "/2026/01/", now)
    );
    assert_eq!(at(&both, "/feed/atom/", now), "feed atom posts 1");
    assert_eq!(at(&both, "/welcome/page/2/", now), "404");
    assert_eq!(at(&both, "/NEWS/page/2", now), "301 /news/page/2/");
    let alone = [
        "page welcome 1",
        "404",
        "301 /",
        "page news 1",
        "404",
        "feed rss posts 1",
        "404",
        "page team 1",
        "page press 1",
    ];
    assert_eq!(table(&index(ALONE, &shown), now), alone);
    // A posts page that visitors do not see is like none, and is not there itself.
    let mut hidden = alone.map(str::to_owned);
    "404".clone_into(&mut hidden[3]);
    "404".clone_into(&mut hidden[8]);
    assert_eq!(
        table(&index(FRONT, &files(&page, &draft(&page), 12)), now),
        hidden
    );
}

#[test]
fn a_front_page_that_visitors_do_not_see_changes_nothing() {
    let (page, now) = (published("", "Text\n"), moment(NOW));
    let private = page.replace("published", "private");
    let soon = published(SOON, "Text\n");
    for hidden in [draft(&page), private, soon] {
        let files = files(&hidden, &page, 12);
        let (named, plain) = (index(FRONT, &files), index("", &files));
        assert_eq!(table(&named, now), table(&plain, now), "{hidden}");
        assert_eq!(at(&named, "/", now), "listing posts 1");
        assert_eq!(at(&named, "/welcome/", now), "404");
    }
    // One below a page that is hidden is hidden too.
    let below = files(&draft(&page), &page, 12);
    let front = FRONT.replace("\"welcome\"", "\"team\"");
    assert_eq!(
        table(&index(&front, &below), now),
        table(&index("", &below), now)
    );
}

#[test]
fn a_front_page_with_a_date_appears_and_the_posts_move_then() {
    let page = published("", "Text\n");
    let store = index(FRONT, &files(&published(SOON, "Text\n"), &page, 12));
    let nanosecond = jiff::SignedDuration::from_nanos(1);
    let before = moment(LATER) - nanosecond;
    let requests = ["/", "/news/", "/page/2/"];
    let answers = |moment| requests.map(|request| at(&store, request, moment));
    assert_eq!(
        answers(before),
        ["listing posts 1", "page news 1", "listing posts 2"]
    );
    assert_eq!(
        answers(moment(LATER)),
        ["page welcome 1", "listing posts 1", "301 /news/page/2/"]
    );
    // Whoever keeps an answer learns when to ask again.
    let index = store.open().unwrap();
    let change = Visitors::new(&index, moment(NOW)).next_change().unwrap();
    assert_eq!(change, Some(moment(LATER)));
}

#[test]
fn the_listing_of_the_posts_is_there_before_the_first_post() {
    let (page, now) = (published("", "Text\n"), moment(NOW));
    let empty = files(&page, &page, 0);
    assert_eq!(at(&index("", &empty), "/", now), "listing posts 1");
    assert_eq!(at(&index("", &empty), "/page/2/", now), "404");
    let both = index(FRONT, &empty);
    assert_eq!(at(&both, "/news/", now), "listing posts 1");
    assert_eq!(at(&both, "/news/page/2/", now), "404");
    assert_eq!(at(&both, "/page/2/", now), "404");
    assert_eq!(at(&both, "/news/feed/", now), "301 /feed/");
}

#[test]
fn links_to_the_front_page_lead_home_from_the_moment_it_appears() {
    let soon = files(&published(SOON, "Text\n"), &published("", "Text\n"), 1);
    let (store, plain) = (index(FRONT, &soon), index("", &soon));
    let first = id(ContentKind::Post, "p01");
    let index = store.open().unwrap();
    let item = index.get(&first).unwrap().unwrap();
    let site = settings(&format!("{SITE}{FRONT}"));
    let fresh = |moment| {
        let visitors = Visitors::new(&index, moment);
        let rendered = visitors.render(&FakeMarkup, SiteRules::of(&site), &item);
        rendered.unwrap().unwrap()
    };
    assert_eq!(fresh(moment(NOW)).html, "<p>w</p>\n");
    let stored = index.content(&first).unwrap().unwrap();
    assert_eq!(stored.from, Some(moment(LATER)));
    assert_eq!(stored.content.html, "<a href=\"/\">w</a>\n");
    assert_eq!(fresh(moment(LATER)), stored.content);
    let plain = plain.open().unwrap().content(&first).unwrap().unwrap();
    assert_eq!(plain.content.html, "<a href=\"/welcome/\">w</a>\n");
    // Nor does one to the posts page change: it stays where it is.
    assert_eq!(at(&store, "/news/", moment(LATER)), "listing posts 1");
}

#[test]
fn a_list_of_the_content_says_where_visitors_find_it() {
    let page = published("", "Text\n");
    let addresses = |welcome: &str| {
        let store = index(FRONT, &files(welcome, &page, 1));
        let commit = store.open().unwrap().build().commit.clone();
        let site = settings(&format!("{SITE}{FRONT}"));
        let rules = SiteRules::of(&site);
        let listed = list_content(&store, &commit, rules, moment(NOW), None).unwrap();
        let pages = listed.pages.into_iter();
        let pages = pages.map(|page| (page.address.unwrap().to_string(), page.visible));
        pages.take(3).collect::<Vec<_>>()
    };
    let found = |address: &str, visible| (address.to_owned(), visible);
    let news = [found("/news/", true), found("/news/press/", true)];
    let [news, press] = news;
    let shown = [news.clone(), press.clone(), found("/", true)];
    assert_eq!(addresses(&page), shown);
    assert_eq!(
        addresses(&draft(&page)),
        [news, press, found("/welcome/", false)]
    );
}

/// The redirects at the last commit of a history that starts with `FRONT` and makes `changes`, with
/// the settings `more` at the end.
fn redirects(changes: &[&[(&str, &str)]], more: &str) -> (FakeIndexStore, Vec<String>) {
    let page = published("", "Text\n");
    let toml = format!("{SITE}{FRONT}");
    let files = files(&page, &page, 12);
    let mut first = vec![("site.toml", toml.as_str())];
    first.extend(
        files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str())),
    );
    let mut commits = vec![first.as_slice()];
    commits.extend(changes);
    let site = format!("{SITE}{more}");
    let (store, rebuilt) = History::of(&commits).index(&site);
    let rules = settings(&site);
    let commit = store.open().unwrap().build().commit.clone();
    let listed = list_redirects(&store, &commit, SiteRules::of(&rules), moment(NOW));
    let RedirectReport { redirects, .. } = listed.unwrap();
    assert!(u64::try_from(redirects.len()).unwrap() <= rebuilt.automatic);
    let lines = redirects.into_iter().map(|redirect| {
        let to = redirect.to.map(|to| to.written(sample_base()));
        let to = to.map_or("nowhere".to_owned(), |to| {
            to.replace("https://example.com", "")
        });
        format!("{} {to}", redirect.from)
    });
    (store, lines.collect())
}

#[test]
fn the_posts_are_found_again_wherever_they_go() {
    let now = moment(NOW);
    let hello = post("P01", 1, "", "Another text\n");
    let edit: &[(&str, &str)] = &[("content/posts/p01.md", &hello)];
    // A post that changes moves nothing.
    let (store, listed) = redirects(&[edit], FRONT);
    assert_eq!(listed, Vec::<String>::new());
    assert_eq!(at(&store, "/news/", now), "listing posts 1");
    // Back to the home address: the posts page is a page again, and its other pages lead home.
    let site = SITE.to_owned();
    let (store, listed) = redirects(&[edit, &[("site.toml", &site)]], "");
    assert_eq!(listed, ["/news/ /"]);
    assert_eq!(at(&store, "/news/", now), "page news 1");
    assert_eq!(at(&store, "/news/page/2/", now), "301 /page/2/");
    assert_eq!(at(&store, "/news/feed/", now), "404");
    // To another page.
    let press = FRONT.replace("\"news\"", "\"press\"");
    let site = format!("{SITE}{press}");
    let (store, listed) = redirects(&[&[("site.toml", &site)]], &press);
    assert_eq!(listed, ["/news/ /news/press/"]);
    assert_eq!(at(&store, "/news/page/2/", now), "301 /news/press/page/2/");
    assert_eq!(at(&store, "/page/2/", now), "301 /news/press/page/2/");
    // With the page, whose slug changes.
    let journal = published("slug = \"journal\"", "Text\n");
    let (store, listed) = redirects(&[&[("content/pages/news.md", &journal)]], FRONT);
    assert_eq!(listed, ["/news/ /journal/", "/news/press/ /journal/press/"]);
    assert_eq!(at(&store, "/news/", now), "301 /journal/");
    assert_eq!(at(&store, "/news/page/2/", now), "301 /journal/page/2/");
    assert_eq!(at(&store, "/news/feed/", now), "301 /feed/");
    // The front page's own address leads home, whatever it is called.
    let hello = published("slug = \"hello\"", "Text\n");
    let (store, _) = redirects(&[&[("content/pages/welcome.md", &hello)]], FRONT);
    assert_eq!(at(&store, "/welcome/", now), "301 /");
    assert_eq!(at(&store, "/hello/", now), "301 /");
}

#[test]
fn a_front_page_that_is_hidden_again_leaves_no_trace_in_the_redirects() {
    let shown = published("", "Text\n");
    for hidden in [draft(&shown), published(SOON, "Text\n")] {
        let edit: &[(&str, &str)] = &[("content/pages/welcome.md", &hidden)];
        let site = SITE.to_owned();
        let (named, listed) = redirects(&[edit], FRONT);
        let (none, expected) = redirects(&[edit, &[("site.toml", &site)]], "");
        assert_eq!(listed, expected);
        assert_eq!(listed, ["/news/ /"]);
        for request in ["/", "/news/", "/news/page/2/", "/news/feed/", "/page/2/"] {
            let now = moment(NOW);
            assert_eq!(
                at(&named, request, now),
                at(&none, request, now),
                "{request}"
            );
        }
    }
    // Once it is there, the posts are on their page again, and nothing leads from there to itself.
    let soon = published(SOON, "Text\n");
    let edit: &[(&str, &str)] = &[("content/pages/welcome.md", &soon)];
    let (store, _) = redirects(&[edit], FRONT);
    let rules = settings(&format!("{SITE}{FRONT}"));
    let commit = store.open().unwrap().build().commit.clone();
    let later = list_redirects(&store, &commit, SiteRules::of(&rules), moment(LATER));
    assert_eq!(later.unwrap().redirects, []);
    assert_eq!(
        at(&store, "/news/page/2/", moment(LATER)),
        "listing posts 2"
    );
    assert_eq!(at(&store, "/news/page/9/", moment(LATER)), "404");
}

#[test]
fn a_redirect_from_the_page_that_the_posts_have_answers_only_where_nothing_is() {
    let page = published("", "Text\n");
    let more = format!(
        "{FRONT}[[redirects]]\nfrom = \"/news/page/9/\"\nto = \"/welcome/\"\n\
         [[redirects]]\nfrom = \"/start/\"\nto = \"/welcome/\"\n"
    );
    let store = index(&more, &files(&page, &page, 12));
    assert_eq!(at(&store, "/news/page/2/", moment(NOW)), "listing posts 2");
    assert_eq!(at(&store, "/news/page/9/", moment(NOW)), "301 /");
    assert_eq!(at(&store, "/start/", moment(NOW)), "301 /");
}

/// The site of `files` with `FRONT`, shown through a theme.
fn themed(files: &[(String, String)]) -> Served {
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    asking(site_with(SITE, FRONT, &files), &[])
}

#[test]
fn a_theme_tells_the_front_page_and_the_posts_page_from_others() {
    let page = published("", "Text\n");
    let news = page.replace("\"T\"", "\"The news\"");
    let served = themed(&files(&page, &news, 12));
    let home = found(&served, "/");
    assert!(
        home.starts_with(r#"{"front":true,"item":{"address":"/","#),
        "{home}"
    );
    assert!(home.ends_with(r#""kind":"page"}"#), "{home}");
    let first = found(&served, "/news/");
    let posts = concat!(
        r#""posts_page":{"address":"/news/","body":{"$value":"found.posts_page.body"},"#,
        r#""title":"The news"}"#
    );
    assert!(first.contains(posts), "{first}");
    assert!(first.contains(r#""kind":"home""#), "{first}");
    assert!(first.contains(r#""next":"/news/page/2/""#), "{first}");
    assert!(!first.contains("front"), "{first}");
    let second = found(&served, "/news/page/2/");
    let posts = r#""posts_page":{"address":"/news/","title":"The news"}"#;
    assert!(second.contains(posts), "{second}");
    assert!(second.contains(r#""previous":"/news/""#), "{second}");
    for other in ["/welcome/team/", "/news/press/", "/2026/01/"] {
        let other = found(&served, other);
        assert!(
            !other.contains(r#""front":"#) && !other.contains("posts_page"),
            "{other}"
        );
    }
    // A page below the front page finds it at the home address.
    let team = found(&served, "/welcome/team/");
    assert!(
        team.contains(r#""parent":{"address":"/","title":"T"}"#),
        "{team}"
    );
    // Without a front page in force, the latest posts are the front page, but not their second page.
    let served = themed(&files(&draft(&page), &news, 12));
    let home = found(&served, "/");
    assert!(home.starts_with(r#"{"feeds":"#), "{home}");
    assert!(home.contains(r#""front":true"#) && home.contains(r#""kind":"home""#));
    assert!(!home.contains("posts_page"), "{home}");
    assert!(!found(&served, "/page/2/").contains(r#""front":"#));
}

#[test]
fn every_read_that_fails_fails_the_answer() {
    let page = published("", "Text\n");
    let store = index(FRONT, &files(&page, &page, 12));
    for request in [
        "/",
        "/page/2/",
        "/news/",
        "/news/page/2/",
        "/news/feed/",
        "/welcome/",
    ] {
        let request = RequestPath::parse(request, sample_base()).unwrap();
        let reads = (0..1_000).find(|nth| {
            let mut index = Nth::never(store.open().unwrap());
            index.left = AtomicUsize::new(*nth);
            Visitors::new(&index, moment(NOW)).resolve(&request).is_ok()
        });
        assert!(reads.unwrap() > 1, "{request:?}");
    }
}

#[test]
fn every_read_that_fails_fails_what_a_theme_is_told() {
    let page = published("", "Text\n");
    let files = files(&page, &page, 12);
    for request in ["/", "/news/", "/news/page/2/", "/search/?q=t", "/2026/01/"] {
        let reads = (0..1_000).find(|nth| {
            let served = themed(&files);
            served.index.left.store(*nth, Ordering::Relaxed);
            ask(&served, request, moment(NOW)).is_ok()
        });
        assert!(reads.unwrap() > 3, "{request}: {reads:?}");
    }
    // The names of the listings, one of which is the title of the posts page.
    let texts: Vec<_> = { files.iter() }
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let reads = (0..1_000).find(|nth| {
        let served = asking(site_with(SITE, FRONT, &texts), &[r#"{"listings":true}"#]);
        served.index.left.store(*nth, Ordering::Relaxed);
        ask(&served, "/nothing/", moment(NOW)).is_ok()
    });
    assert!(reads.unwrap() > 3, "{reads:?}");
}

/// What the check of a site with `front`, a table, and the pages `welcome` and `news` says: its problems,
/// and what is worth knowing at `moment`.
fn checked(front: &str, welcome: &str, news: &str) -> (Vec<String>, Vec<String>) {
    let top = Path::new("/site");
    let texts = files(welcome, news, 0);
    let borrowed: Vec<_> = texts
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let history = History::of(&[&borrowed]);
    let folder = texts
        .iter()
        .fold(FakeContentFiles::default(), |folder, (path, text)| {
            folder.with_file(&top.join(path), text.as_bytes())
        });
    let site = settings(&format!("{SITE}{front}"));
    let formats = Formats {
        front_matter: &history.front_matter,
        markup: &FakeMarkup,
    };
    let rules = SiteRules::of(&site);
    let content = check_content(&folder, formats, &FakeMetrics::default(), top, rules, None);
    let file = Path::new("/site/site.toml");
    let notices = review_front_page(file, site.permalinks(), &content, moment(NOW));
    let notices = notices.into_iter().map(|notice| {
        assert_eq!(
            (notice.code, notice.file.as_path()),
            (NoticeCode::HiddenFrontPage, file)
        );
        notice.message
    });
    let invalid = content
        .invalid
        .into_iter()
        .flat_map(|invalid| invalid.files);
    let problems = invalid.flat_map(|(at, problems)| {
        assert_eq!(at, file);
        let told = problems.iter().map(|problem| {
            let (setting, help) = (problem.setting.as_deref(), problem.help.as_deref());
            let parts = [problem.code.as_str(), setting.unwrap(), help.unwrap()];
            parts.join(" ")
        });
        told.collect::<Vec<_>>()
    });
    (problems.collect(), notices.collect())
}

#[test]
fn an_owner_is_told_of_a_page_that_is_not_there_or_not_seen() {
    let page = published("", "Text\n");
    let none = (Vec::new(), Vec::new());
    assert_eq!(checked(FRONT, &page, &page), none);
    assert_eq!(checked("", &draft(&page), &page), none);
    let wrong = "[front_page]\npage = \"welcom\"\nposts = \"zzz\"\n";
    let (problems, notices) = checked(wrong, &page, &page);
    assert_eq!(
        problems,
        [
            "unknown-page front_page.page did you mean `welcome`?",
            "unknown-page front_page.posts add `content/pages/zzz.md`, or name a page of the site",
        ]
    );
    assert_eq!(notices, Vec::<String>::new());
    let (problems, notices) = checked(FRONT, &draft(&page), &published(SOON, "Text\n"));
    assert_eq!(problems, Vec::<String>::new());
    let [front, posts] = notices.as_slice() else {
        panic!("{notices:?}");
    };
    assert!(front.contains("`content/pages/welcome.md` now"), "{front}");
    assert!(
        front.contains("the latest posts are at the home address"),
        "{front}"
    );
    assert!(posts.contains("`front_page.posts`"), "{posts}");
    assert!(posts.contains("before 2026-07-01T00:00:00Z"), "{posts}");
    // A page that cannot be read is told of at its file, and is there.
    let broken = page.replace("published", "wrong");
    assert_eq!(checked_codes(&broken), ["invalid-value"]);
}

/// The codes of the problems of a site whose front page's file is `welcome`.
fn checked_codes(welcome: &str) -> Vec<&'static str> {
    let texts = [("content/pages/welcome.md", welcome)];
    let history = History::of(&[&texts]);
    let [(path, text)] = texts;
    let folder = FakeContentFiles::default();
    let folder = folder.with_file(&Path::new("/site").join(path), text.as_bytes());
    let site = settings(&format!("{SITE}{ALONE}"));
    let formats = Formats {
        front_matter: &history.front_matter,
        markup: &FakeMarkup,
    };
    let (metrics, rules) = (FakeMetrics::default(), SiteRules::of(&site));
    let content = check_content(&folder, formats, &metrics, Path::new("/site"), rules, None);
    let files = content
        .invalid
        .into_iter()
        .flat_map(|invalid| invalid.files);
    let codes = files.flat_map(|(_, problems)| {
        let codes = problems.iter().map(|problem| problem.code.as_str());
        codes.collect::<Vec<_>>()
    });
    codes.collect()
}

/// contracts/http.md: the posts come before an address of the theme's own, which has what they leave.
#[test]
fn an_address_of_the_theme_never_takes_a_page_of_the_posts() {
    let page = published("", "Text\n");
    let files = files(&page, &page, 12);
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let sandbox = FakeSandbox::default().running(&theme_module(), [with_context("{}")]);
    let routes = ["GET fallback", "GET /news/page/{n}/"];
    let served = through(site_with(SITE, FRONT, &files), &routes, sandbox);
    for (request, route) in [("/news/page/2/", 0), ("/news/page/9/", 1)] {
        let answer = ask(&served, request, moment(NOW));
        assert!(matches!(answer, Ok(Answer::Page(_))), "{request}");
        assert_eq!(called(&served).0, route, "{request}");
    }
}
