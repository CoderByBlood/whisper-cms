//! Contract tests of `robots.txt` (specs/038-sitemaps-discovery research R10, data-model.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet, HashSet};

use domain::configuration::{CrawlerName, CrawlerPath, CrawlerRules, CrawlerRulesError, Rules};
use domain::discovery::{Robots, WhyLeftOut, robots};
use domain::policy::ExtensionId;
use testkit::random_answers::{below, one};

const SITEMAP: &str = "https://example.com/sitemap.xml";

fn name(text: &str) -> CrawlerName {
    CrawlerName::new(text).unwrap()
}

fn paths(all: &[&str]) -> BTreeSet<CrawlerPath> {
    let all = all.iter();
    all.map(|path| CrawlerPath::new(path).unwrap()).collect()
}

/// Rules that allow and disallow these paths.
fn rules(allow: &[&str], disallow: &[&str]) -> Rules {
    Rules::new(paths(allow), paths(disallow)).unwrap()
}

/// The rules of `all`, and of these crawlers.
fn crawlers(all: Rules, named: &[(&str, Rules)]) -> CrawlerRules {
    let named = named.iter();
    let named = named.map(|(one, rules)| (name(one), rules.clone()));
    CrawlerRules::new(all, named.collect()).unwrap()
}

fn nothing() -> Rules {
    Rules::default()
}

#[test]
fn by_default_crawlers_read_all_but_the_server_s_own_addresses() {
    let none = CrawlerRules::default();
    assert!(none.is_empty());
    assert_eq!(
        robots(&none, &[], Some(SITEMAP)).text,
        "User-agent: *\nDisallow: /_whisper/\n\nSitemap: https://example.com/sitemap.xml\n"
    );
    assert_eq!(
        robots(&none, &[], None).text,
        "User-agent: *\nDisallow: /_whisper/\n"
    );
}

/// FR-011: a crawler that finds its name ignores the rules for all, so they are repeated.
#[test]
fn the_rules_for_all_hold_for_each_crawler_with_a_name() {
    let own = crawlers(
        rules(&["/drafts/open/"], &["/drafts/", "/*.pdf$"]),
        &[
            ("gptbot", rules(&[], &["/"])),
            ("CCBot", rules(&["/a/"], &["/drafts/"])),
            ("Empty", nothing()),
        ],
    );
    assert!(!own.is_empty());
    assert_eq!(
        robots(&own, &[], Some(SITEMAP)).text,
        "User-agent: *
Allow: /drafts/open/
Disallow: /*.pdf$
Disallow: /_whisper/
Disallow: /drafts/

User-agent: CCBot
Allow: /a/
Allow: /drafts/open/
Disallow: /*.pdf$
Disallow: /_whisper/
Disallow: /drafts/

User-agent: Empty
Allow: /drafts/open/
Disallow: /*.pdf$
Disallow: /_whisper/
Disallow: /drafts/

User-agent: gptbot
Allow: /drafts/open/
Disallow: /
Disallow: /*.pdf$
Disallow: /_whisper/
Disallow: /drafts/

Sitemap: https://example.com/sitemap.xml
"
    );
}

#[test]
fn names_and_paths_have_limits() {
    let long = "a".repeat(64);
    for good in ["a", "Google-Extended", "my_bot", &long] {
        assert_eq!(name(good).to_string(), good);
    }
    let longer = "a".repeat(65);
    for bad in ["", "*", "a b", "bot1", "a\nb", "é", &longer] {
        assert_eq!(CrawlerName::new(bad), None, "{bad:?}");
    }
    assert_eq!(name("GPTBot"), name("gptbot"));
    assert!(name("GPTBot") < name("ccbot-x").max(name("zbot")));
    assert_eq!(
        name("a").partial_cmp(&name("B")),
        Some(std::cmp::Ordering::Less)
    );

    let long = format!("/{}", "a".repeat(499));
    for good in ["/", "/$", "/*", "/a?b=c&d", "/%C3%A9/", "/*/b*c$", &long] {
        assert_eq!(CrawlerPath::new(good).unwrap().to_string(), good);
    }
    let longer = format!("{long}a");
    for bad in [
        "", "a/", "*", "/a b", "/a#b", "/$a", "/a$$", "/é", "/a\n", "/\u{7f}", &longer,
    ] {
        assert_eq!(CrawlerPath::new(bad), None, "{bad:?}");
    }
    for (path, everything) in [
        ("/", true),
        ("/*", true),
        ("/**", true),
        ("/*$", true),
        ("/$", false),
        ("/a", false),
        ("/*a", false),
    ] {
        let path = CrawlerPath::new(path).unwrap();
        assert_eq!(path.is_everything(), everything, "{path}");
    }
}

#[test]
fn rules_have_limits() {
    let many = |count: usize| -> BTreeSet<CrawlerPath> {
        let all = (0..count).map(|at| CrawlerPath::new(&format!("/{at}/")).unwrap());
        all.collect()
    };
    assert!(Rules::new(many(50), many(50)).is_some());
    assert_eq!(Rules::new(many(50), many(51)), None);
    let named = |count: usize| -> BTreeMap<CrawlerName, Rules> {
        let letter = |at: usize| char::from(b'a' + u8::try_from(at).unwrap());
        let names = (0..count).map(|at| format!("{}{}", letter(at / 26), letter(at % 26)));
        names.map(|one| (name(&one), nothing())).collect()
    };
    assert!(CrawlerRules::new(nothing(), named(100)).is_ok());
    assert_eq!(
        CrawlerRules::new(nothing(), named(101)),
        Err(CrawlerRulesError::TooManyNamed)
    );
    // Five hundred bytes a hundred times, and that for each of the crawlers.
    let long = |at: usize| CrawlerPath::new(&format!("/{at:0>499}")).unwrap();
    let all = Rules::new(BTreeSet::new(), (0..100).map(long).collect()).unwrap();
    assert!(CrawlerRules::new(all.clone(), named(2)).is_ok());
    assert_eq!(
        CrawlerRules::new(all, named(4)),
        Err(CrawlerRulesError::TooLong)
    );
}

fn extension(text: &str) -> ExtensionId {
    ExtensionId::parse(text).unwrap()
}

/// Whose rule was left out, for whom, and why, in short.
fn left_out(robots: &Robots) -> Vec<(String, String)> {
    let all = robots.left_out.iter().map(|one| {
        let crawler = { one.crawler.as_ref() }.map_or("*", CrawlerName::as_str);
        let why = match &one.reason {
            WhyLeftOut::Everyone => "everyone".to_owned(),
            WhyLeftOut::Allowed(path) => format!("allowed {path}"),
            WhyLeftOut::TooLong => "too long".to_owned(),
        };
        (format!("{} {crawler} {}", one.extension, one.path), why)
    });
    all.collect()
}

/// FR-036: extensions can only forbid, a named crawler everything, and nothing that the owner allows.
#[test]
fn extensions_add_what_takes_nothing_away() {
    let own = crawlers(
        rules(&["/shop/open/"], &["/drafts/"]),
        &[("GPTBot", rules(&["/news/"], &["/"]))],
    );
    let seo = crawlers(
        rules(
            &[],
            &["/", "/cart/", "/drafts/", "/shop/", "/news/old/", "/x*"],
        ),
        &[
            ("CCBot", rules(&[], &["/a/"])),
            ("gptbot", rules(&[], &["/b/", "/news/old/", "/"])),
        ],
    );
    let other = crawlers(
        nothing(),
        &[("CCBot", rules(&[], &["/cart/", "/shop/open/x"]))],
    );
    let (first, second) = (extension("acme/seo"), extension("acme/other"));
    let made = robots(&own, &[(&first, &seo), (&second, &other)], None);
    assert_eq!(
        made.text,
        "User-agent: *
Allow: /shop/open/
Disallow: /_whisper/
Disallow: /cart/
Disallow: /drafts/

User-agent: CCBot
Allow: /shop/open/
Disallow: /_whisper/
Disallow: /a/
Disallow: /cart/
Disallow: /drafts/

User-agent: GPTBot
Allow: /news/
Allow: /shop/open/
Disallow: /
Disallow: /_whisper/
Disallow: /b/
Disallow: /cart/
Disallow: /drafts/
"
    );
    let added: Vec<_> = { made.added.iter() }
        .map(|(crawler, path)| {
            let crawler = crawler.as_ref().map_or("*", CrawlerName::as_str);
            format!("{crawler} {path}")
        })
        .collect();
    // What the owner says already is not because of an extension, and neither is what all crawlers are told.
    assert_eq!(added, ["* /cart/", "CCBot /a/", "gptbot /b/"]);
    let expected = [
        ("acme/seo * /", "everyone"),
        ("acme/seo * /news/old/", "allowed /news/"),
        ("acme/seo * /shop/", "allowed /shop/open/"),
        ("acme/seo * /x*", "allowed /shop/open/"),
        ("acme/seo gptbot /", "allowed /shop/open/"),
        ("acme/seo gptbot /news/old/", "allowed /shop/open/"),
        ("acme/other CCBot /shop/open/x", "allowed /shop/open/"),
    ];
    let mut found = left_out(&made);
    // Which allowed path is named first does not matter where there are two.
    for (rule, why) in &mut found {
        if rule == "acme/seo gptbot /news/old/" {
            assert_eq!(why, "allowed /news/");
            "allowed /shop/open/".clone_into(why);
        }
    }
    let expected = expected.map(|(rule, why)| (rule.to_owned(), why.to_owned()));
    assert_eq!(found, expected);

    // Without anything allowed, a named crawler can be shut out.
    let shut = crawlers(nothing(), &[("CCBot", rules(&[], &["/"]))]);
    let made = robots(&CrawlerRules::default(), &[(&first, &shut)], None);
    assert_eq!(
        made.text,
        "User-agent: *\nDisallow: /_whisper/\n\nUser-agent: CCBot\nDisallow: /\nDisallow: /_whisper/\n"
    );
    assert_eq!(left_out(&made), []);
}

/// Random rules of an owner, or with only `disallow` of an extension.
fn random(seed: &mut u64, extension: bool) -> CrawlerRules {
    let text = |seed: &mut u64| {
        let odd = ["#", "$", " ", "\n", "é", "\nAllow: /"];
        let parts = ["a", "/", "*", "%20", "?x=", "b", "."];
        let count = 1 + below(seed, 4) * below(seed, 90);
        let mut path: String = (0..count).map(|_| one(seed, &parts)).collect();
        if below(seed, 8) == 0 {
            path.push_str(one(seed, &odd));
        }
        format!("/{path}")
    };
    let some = |seed: &mut u64| {
        let count = below(seed, 40);
        let some = |seed: &mut u64| -> BTreeSet<CrawlerPath> {
            let texts = (0..count).map(|_| text(seed));
            texts.filter_map(|path| CrawlerPath::new(&path)).collect()
        };
        let allow = if extension {
            BTreeSet::new()
        } else {
            some(seed)
        };
        Rules::new(allow, some(seed)).unwrap()
    };
    let all = some(seed);
    let count = below(seed, 60);
    let named = (0..count).filter_map(|_| {
        let letters = ["a", "B", "-", "_", "1", "bot"];
        let name: String = (0..3).map(|_| one(seed, &letters)).collect();
        Some((CrawlerName::new(&name)?, some(seed)))
    });
    CrawlerRules::new(all, named.collect()).unwrap_or_default()
}

/// FR-011 and FR-013: whatever the settings and the extensions say, the file is one that crawlers can read.
#[test]
fn any_rules_give_a_valid_file_below_the_limit() {
    let ids = ["acme/one", "acme/two", "acme/three"].map(extension);
    let mut seed = 38;
    let (mut longest, mut cut) = (0, 0);
    for _ in 0..60 {
        let own = random(&mut seed, false);
        let theirs = [0; 3].map(|_| random(&mut seed, true));
        let declared: Vec<_> = ids.iter().zip(&theirs).collect();
        let made = robots(&own, &declared, Some(SITEMAP));
        longest = longest.max(made.text.len());
        assert!(made.text.len() < 500 * 1024, "{}", made.text.len());
        let too_long = |one: &&domain::discovery::RuleLeftOut| one.reason == WhyLeftOut::TooLong;
        cut += made.left_out.iter().filter(too_long).count();
        let mut names = BTreeSet::new();
        for group in made.text.split("\n\n") {
            let mut lines = group.lines();
            let first = lines.next().unwrap();
            if first == format!("Sitemap: {SITEMAP}") {
                continue;
            }
            let agent = first.strip_prefix("User-agent: ").unwrap();
            assert!(names.insert(agent.to_lowercase()), "{agent}");
            let rules: Vec<_> = lines.collect();
            let good = |line: &&&str| {
                let path = { line.strip_prefix("Allow: ") }.or(line.strip_prefix("Disallow: "));
                path.is_some_and(|path| CrawlerPath::new(path).is_some())
            };
            assert_eq!(rules.iter().filter(good).count(), rules.len(), "{group}");
            assert!(rules.contains(&"Disallow: /_whisper/"), "{group}");
            for path in own.all().disallow() {
                assert!(
                    rules.contains(&format!("Disallow: {path}").as_str()),
                    "{group}"
                );
            }
        }
    }
    assert!(longest > 400 * 1024 && cut > 0, "{longest} {cut}");
}

#[test]
fn names_that_differ_only_in_case_are_one_also_in_a_set() {
    let names = HashSet::from([name("GPTBot"), name("gptbot"), name("CCBot")]);
    assert_eq!(names.len(), 2);
    assert!(names.contains(&name("GPTBOT")));
}
