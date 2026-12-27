//! Contract tests of what the owner says that crawlers may read: `[robots]`
//! (specs/038-sitemaps-discovery contracts/configuration.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::{Path, PathBuf};

use adapter_config::parse;
use application::configuration::{Problem, SourceFile, validate_site};
use application::discovery::review_robots;
use domain::configuration::{CrawlerPath, CrawlerRules, Rules, SiteConfiguration};

const SITE: &str = "schema = 1
[site]
title = \"Example\"
base_address = \"https://example.com/\"
[environments]
production = \"main\"
";

/// `text` as `site.toml`.
fn document(text: &str) -> SourceFile {
    SourceFile {
        path: PathBuf::from("site.toml"),
        root: parse(text).unwrap(),
    }
}

/// `site.toml` with `more` tables.
fn read(more: &str) -> Result<SiteConfiguration, Vec<Problem>> {
    let text = format!("{SITE}{more}");
    validate_site(&document(&text)).map_err(|invalid| {
        let files = invalid.files.into_iter();
        files
            .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
            .collect()
    })
}

/// Each problem of the site with `more`: its code, setting, line below those of the site, and words.
fn refused(more: &str) -> Vec<(&'static str, String, usize, String)> {
    let before = SITE.lines().count();
    let problems = read(more).unwrap_err().into_iter();
    let told = problems.map(|one| {
        let line = usize::try_from(one.position.unwrap().line).unwrap();
        let help = one.help.unwrap_or_default();
        let setting = one.setting.unwrap_or_default();
        (
            one.code.as_str(),
            setting,
            line - before,
            format!("{} | {help}", one.message),
        )
    });
    told.collect()
}

/// The paths that `rules` allow and disallow.
fn paths(rules: &Rules) -> (Vec<&str>, Vec<&str>) {
    (
        rules.allow().iter().map(CrawlerPath::as_str).collect(),
        rules.disallow().iter().map(CrawlerPath::as_str).collect(),
    )
}

#[test]
fn every_rule_is_read() {
    assert_eq!(read("").unwrap().crawlers(), &CrawlerRules::default());
    let site = read(
        "[robots]\ndisallow = [\"/b/\", \"/a/\", \"/a/\"]\nallow = [\"/a/b$\"]\n\
         [robots.crawlers.GPTBot]\ndisallow = [\"/\"]\n[robots.crawlers.other]\n",
    )
    .unwrap();
    let rules = site.crawlers();
    assert_eq!(paths(rules.all()), (vec!["/a/b$"], vec!["/a/", "/b/"]));
    let named: Vec<_> = { rules.named().iter() }
        .map(|(name, rules)| (name.as_str(), paths(rules)))
        .collect();
    assert_eq!(
        named,
        [("GPTBot", (vec![], vec!["/"])), ("other", (vec![], vec![]))]
    );
}

#[test]
fn a_mistake_is_told_with_its_place() {
    let path = "must have paths that begin with `/` and have at most 500 visible ASCII characters, \
                without `#`, and with `$` only at the end | write other characters as browsers do, such as \
                `%20` for a space; `*` stands for anything, and `$` for the end";
    for (more, expected) in [
        (
            "[robots]\ndisallow = [\n\"/a/\",\n\"b\"]\n",
            vec![("invalid-value", "robots.disallow", 4, format!("`robots.disallow` {path}"))],
        ),
        (
            "[robots]\nallow = \"/a/\"\ndisallow = [1]\n",
            vec![
                ("wrong-type", "robots.allow", 2, String::new()),
                ("wrong-type", "robots.disallow", 3, String::new()),
            ],
        ),
        (
            "[robots.crawlers.GPTBot]\ndisallow = [\"b\"]\nallows = []\n",
            vec![
                (
                    "invalid-value",
                    "robots.crawlers.GPTBot.disallow",
                    2,
                    format!("`robots.crawlers.GPTBot.disallow` {path}"),
                ),
                ("unknown-setting", "robots.crawlers.GPTBot.allows", 3, String::new()),
            ],
        ),
        (
            "[robots.crawlers]\nGPTBot = [\"/\"]\n",
            vec![(
                "wrong-type",
                "robots.crawlers.GPTBot",
                2,
                "`robots.crawlers.GPTBot` must be a table, but is an array | a crawler has `disallow` and \
                 `allow`, each a list of paths such as `/drafts/`"
                    .to_owned(),
            )],
        ),
        (
            "[robots]\ncrawlers = 1\n",
            vec![("wrong-type", "robots.crawlers", 2, String::new())],
        ),
        (
            "[robots.crawlers.\"*\"]\ndisallow = [\"/\"]\n",
            vec![(
                "invalid-value",
                "robots.crawlers.*",
                1,
                "the name of `robots.crawlers.*` must have 1 to 64 letters, `_`, and `-` | write what the \
                 crawler calls itself in robots.txt, such as `GPTBot`; rules for all are directly in `[robots]`"
                    .to_owned(),
            )],
        ),
        (
            "[robots.crawlers.GPTBot]\n[robots.crawlers.gptbot]\n",
            vec![(
                "invalid-value",
                "robots.crawlers.gptbot",
                2,
                "`robots.crawlers.gptbot` is the crawler `GPTBot` again: capitals make no difference | write \
                 its rules in one table"
                    .to_owned(),
            )],
        ),
    ] {
        let found = refused(more);
        assert_eq!(found.len(), expected.len(), "{more}: {found:?}");
        for (found, expected) in found.iter().zip(&expected) {
            let (code, setting, line, words) = expected;
            assert_eq!((found.0, found.1.as_str(), found.2), (*code, *setting, *line), "{found:?}");
            assert!(words.is_empty() || *words == found.3, "{found:?}");
        }
    }
}

/// `count` paths of `length` characters as TOML.
fn many(count: usize, length: usize) -> String {
    let path = |at: usize| format!("\"/{at:0>width$}\"", width = length - 1);
    (0..count).map(path).collect::<Vec<_>>().join(", ")
}

#[test]
fn too_much_is_told() {
    let few = many(60, 10);
    let both = format!("[robots]\ndisallow = [{few}]\nallow = [{few}]\n");
    let together =
        "must have at most 100 entries | `allow` and `disallow` can have 100 paths together";
    let expected = format!("`robots.disallow` {together}");
    assert_eq!(
        refused(&both),
        [("invalid-value", "robots.disallow".to_owned(), 2, expected)]
    );
    let allowed = format!("[robots.crawlers.a]\nallow = [{}]\n", many(101, 10));
    let expected = format!("`robots.crawlers.a.allow` {together}");
    let setting = "robots.crawlers.a.allow".to_owned();
    assert_eq!(refused(&allowed), [("invalid-value", setting, 2, expected)]);

    let letter = |at: usize| char::from(b'a' + u8::try_from(at).unwrap());
    let names = |count: usize| -> String {
        let table = |at| format!("[robots.crawlers.{}{}]\n", letter(at / 26), letter(at % 26));
        (0..count).map(table).collect()
    };
    assert!(read(&names(100)).is_ok());
    let expected = "`robots.crawlers` must have at most 100 entries | ".to_owned();
    let setting = "robots.crawlers".to_owned();
    assert_eq!(
        refused(&names(101)),
        [("invalid-value", setting, 1, expected)]
    );
    // The rules for all are repeated for each name.
    let long = format!("[robots]\ndisallow = [{}]\n", many(100, 500));
    assert!(read(&(long.clone() + &names(2))).is_ok());
    let found = refused(&(long + &names(4)));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].3.contains("longer than 200 KiB"), "{found:?}");
}

/// FR-028: what WhisperCMS writes would hide them.
#[test]
fn a_redirect_from_a_file_for_crawlers_is_a_problem() {
    let from = |address: &str, more: &str| {
        format!(
            "{more}[[redirects]]\nfrom = \"/old/\"\nto = \"/new/\"\n[[redirects]]\nfrom = \"{address}\"\nto = \"/new/\"\n"
        )
    };
    let icon = SITE.replacen("[site]\n", "[site]\nicon = \"icon.png\"\n", 1);
    for (address, help) in [
        (
            "/robots.txt",
            "redirect another address; what robots.txt says is in `[robots]`",
        ),
        (
            "/sitemap.xml",
            "redirect another address, or turn the sitemap off with `enabled = false` below a line `[sitemap]`",
        ),
    ] {
        let file = address.trim_start_matches('/');
        let expected = format!(
            "`redirects[1].from` is the address of a file that WhisperCMS writes, `{file}` | {help}"
        );
        let setting = "redirects[1].from".to_owned();
        assert_eq!(
            refused(&from(address, "")),
            [("reserved-address", setting, 4, expected)]
        );
    }
    let with_icon = document(&(icon + &from("/favicon.ico", "")));
    let told = format!("{:?}", validate_site(&with_icon).unwrap_err());
    assert!(told.contains("or remove `site.icon`"), "{told}");
    // Without the file the address is free, and WordPress's own always is.
    for free in [
        from("/favicon.ico", ""),
        from("/wp-sitemap.xml", ""),
        from("/sitemap.xml", "[sitemap]\nenabled = false\n"),
        from("/robots.txt/more/", ""),
    ] {
        assert!(read(&free).is_ok(), "{free}");
    }
}

/// FR-028: crawlers look for robots.txt at the top of a host only.
#[test]
fn a_site_below_a_path_is_told_what_to_add() {
    let told = |base: &str, more: &str| {
        let text = SITE.replace("https://example.com/", base) + more;
        let site = validate_site(&document(&text)).unwrap();
        let notice = review_robots(Path::new("site.toml"), &site)?;
        Some((notice.code.as_str(), notice.message, notice.help))
    };
    let rules = "[robots]\ndisallow = [\"/a/\"]\n";
    let off = "[sitemap]\nenabled = false\n";
    let blog = "https://example.com/blog/";
    let line = "`Sitemap: https://example.com/blog/sitemap.xml`";
    let message = "crawlers look for robots.txt only at `https://example.com/robots.txt`, and this site is below \
                   `/blog/`";
    for (more, help) in [
        (
            String::new(),
            format!("add this line to the robots.txt of the host: {line}"),
        ),
        (
            rules.to_owned(),
            format!(
                "add this line to the robots.txt of the host, {line}, and the rules of `[robots]`, which nobody \
                 reads here"
            ),
        ),
        (
            format!("{off}{rules}"),
            "add the rules of `[robots]` to the robots.txt of the host, as nobody reads them here"
                .to_owned(),
        ),
    ] {
        let expected = Some(("robots-elsewhere", message.to_owned(), help));
        assert_eq!(told(blog, &more), expected);
        assert_eq!(told("https://example.com/", &more), None);
    }
    assert_eq!(told(blog, off), None);
    assert_eq!(told(blog, "[discovery]\nsearch_engines = false\n"), None);
}
