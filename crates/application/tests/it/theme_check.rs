//! Contract tests of the check of `site.theme` against the installed packages
//! (specs/025-theme-runtime US3, data-model.md *Problems*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::configuration::{Problem, ProblemCode};
use application::content::{Formats, SiteRules, check_content};
use application::extensions::{LoadPorts, Notice, NoticeCode, check_installed, load_installed};
use application::index::CommitContent;
use application::themes::{NotShown, check_addresses, check_order, check_site, never_accepted};
use domain::extension::{Capability, ModuleShape, Need, PluginOrder};
use domain::policy::Grants;
use domain::proposal::{AcceptanceRule, ScriptSources};
use testkit::fakes::{FakeMarkup, FakeMetrics, FakePackageFiles, FakeSandbox};
use testkit::packages::{Package, modules};

use crate::history::{History, SITE, post, published, settings};
use crate::support::packages::{Shop, extension, granting, module, signed};

const TOP: &str = "/site/extensions";
const FILE: &str = "/site/site.toml";

/// The folder `extensions` with `packages`, each at the place of its name.
fn shop(packages: &[(&str, Package)]) -> Shop {
    let files = packages.iter();
    let mut shop = Shop::new(
        files.fold(FakePackageFiles::default(), |files, (id, package)| {
            let package = signed(package.clone().with("module.wasm", &module(id)));
            package.add_to(files, &Path::new(TOP).join(id))
        }),
    );
    let modules = packages.iter().fold(shop.modules, |modules, (id, _)| {
        modules.shaping(&module(id), modules::answering_shape())
    });
    shop.modules = modules.shaping(&module("acme/log"), ModuleShape::default());
    shop
}

/// Two themes, a plugin, and a theme whose package is another's.
fn some() -> Shop {
    shop(&[
        ("acme/dark", Package::theme("acme/dark", "1.0.0")),
        ("acme/log", Package::plugin("acme/log", "1.0.0")),
        ("acme/plain", Package::theme("acme/plain", "1.0.0")),
        ("acme/wrong", Package::theme("acme/moved", "1.0.0")),
    ])
}

fn checked(shop: &Shop, theme: Option<&str>) -> (Option<Problem>, Option<Notice>) {
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(&granting(&[])));
    let theme = theme.map(extension);
    check_site(Path::new(FILE), theme.as_ref(), &installed)
}

/// Why a server of `shop` does not show the site through `theme`.
fn at_start(shop: &Shop, theme: &str) -> Option<NotShown> {
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    let theme = extension(theme);
    let found = load_installed(
        &ports,
        Path::new(TOP),
        &granting(&[]),
        (Some(&theme), &PluginOrder::default()),
    );
    NotShown::at_start(&theme, &found)
}

#[test]
fn a_theme_that_is_installed_is_right() {
    assert_eq!(checked(&some(), Some("acme/plain")), (None, None));
    assert_eq!(at_start(&some(), "acme/plain"), None);
}

#[test]
fn what_cannot_show_the_site_is_a_problem_of_the_setting() {
    let themes = "`acme/dark`, `acme/plain`";
    for (theme, code, why, help) in [
        (
            "acme/none",
            ProblemCode::ThemeNotInstalled,
            NotShown::NotInstalled,
            themes,
        ),
        (
            "acme/log",
            ProblemCode::ThemeNotATheme,
            NotShown::NotATheme,
            themes,
        ),
        (
            "acme/wrong",
            ProblemCode::ThemeRefused,
            NotShown::Refused,
            "correct",
        ),
    ] {
        let (problem, notice) = checked(&some(), Some(theme));
        let problem = problem.unwrap();
        assert_eq!((problem.code, notice), (code, None), "{theme}");
        assert_eq!(problem.file, Path::new(FILE));
        assert_eq!(problem.setting.as_deref(), Some("site.theme"));
        assert!(problem.message.contains(theme), "{}", problem.message);
        assert!(problem.help.unwrap().contains(help), "{theme}");
        assert_eq!(at_start(&some(), theme), Some(why), "{theme}");
    }
    let (problem, _) = checked(&shop(&[]), Some("acme/plain"));
    let help = problem.unwrap().help.unwrap();
    assert!(help.contains("whisper extension install"), "{help}");
}

#[test]
fn themes_of_which_none_is_chosen_are_worth_a_notice() {
    let (problem, notice) = checked(&some(), None);
    let notice = notice.unwrap();
    assert_eq!((problem, notice.code), (None, NoticeCode::ThemeNotChosen));
    assert_eq!(notice.file, Path::new(FILE));
    assert!(notice.help.contains("theme = \"acme/dark\""));
    assert!(notice.help.contains("`acme/dark`, `acme/plain`"));
    let plugin = [("acme/log", Package::plugin("acme/log", "1.0.0"))];
    assert_eq!(checked(&shop(&plugin), None), (None, None));
}

/// The clashes of a theme with `routes` with the site that has `more` settings and `files`: the code
/// and the message of each.
fn clashes(routes: &[&str], more: &str, files: &[(&str, &str)]) -> Vec<(ProblemCode, String)> {
    let id = "acme/plain";
    let package = Package::theme(id, "1.0.0").routing(routes, &module(id));
    let shop = shop(&[(id, package)]);
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(&granting(&[])));
    let named = format!("time_zone = \"UTC\"\ntheme = \"{id}\"");
    let text = SITE.replace("time_zone = \"UTC\"", &named) + more;
    let site = settings(&text);
    let mut all = vec![("site.toml", text.as_str())];
    all.extend_from_slice(files);
    let history = History::of(&[&all]);
    let formats = Formats {
        front_matter: &history.front_matter,
        markup: &FakeMarkup,
    };
    let clone = history.cloned();
    let commit = history.commits().pop().unwrap();
    let content = check_content(
        &CommitContent::new(&clone, commit),
        formats,
        &FakeMetrics::default(),
        Path::new(""),
        SiteRules::of(&site),
        None,
    );
    assert_eq!(content.invalid, None);
    let places = (Path::new(FILE), Path::new(""));
    let found = check_addresses(places, &site, &installed, &content);
    found
        .into_iter()
        .map(|problem| {
            assert_eq!(problem.file, Path::new(FILE));
            assert_eq!(problem.setting.as_deref(), Some("site.theme"));
            assert!(problem.help.unwrap().contains("another address"));
            (problem.code, problem.message)
        })
        .collect()
}

/// US6, FR-007.
#[test]
fn a_route_that_could_match_an_address_of_the_site_is_a_problem() {
    let settings = "[types.recipes]\nname = \"Recipes\"\n[[redirects]]\nfrom = \"/old/\"\n\
                    to = \"/about/\"\n[[redirects]]\nfrom = \"/moved/\"\nto = \"/about/\"\n\
                    below = true\n";
    let page = published("slug = \"about\"", "a");
    let first = post("first", "a").replace("date", "tags = [\"news\"]\ndate");
    let files = [
        ("content/pages/about.md", page.as_str()),
        ("content/posts/first.md", &first),
    ];
    for (route, address, why) in [
        (
            "/About/",
            "/about/",
            "is the address of `content/pages/about.md`",
        ),
        (
            "/{one}/",
            "/about/",
            "is the address of `content/pages/about.md`",
        ),
        (
            "/2025/{m}/{d}/first/",
            "/2025/01/02/first/",
            "is the address of `content/posts/first.md`",
        ),
        ("/recipes/", "/recipes/", "is the listing of `recipes`"),
        (
            "/tag/{name}/",
            "/tag/news/",
            "is the archive of the tag `news`",
        ),
        ("/old/", "/old/", "is redirected (`redirects`)"),
        (
            "/moved/{to}/",
            "/moved/{to}/",
            "is redirected (`redirects`)",
        ),
        (
            "/category/{name}/x/",
            "/category/{name}/x/",
            "is reserved for term archives (`permalinks.category_base`)",
        ),
        (
            "/author/{name}/",
            "/author/{name}/",
            "is reserved for author archives (`permalinks.author_base`)",
        ),
        ("/search/", "/search/", "is the search page (`search.base`)"),
        (
            "/search/{name}/",
            "/search/{name}/",
            "is reserved for the search page (`search.base`)",
        ),
        (
            "/feed/",
            "/feed/",
            "is the address of a feed (`feeds.base`)",
        ),
        (
            "/feed/{format}/",
            "/feed/atom/",
            "is the address of a feed (`feeds.base`)",
        ),
        (
            "/recipes/{x}/rdf/",
            "/recipes/feed/rdf/",
            "is the address of a feed (`feeds.base`)",
        ),
        (
            "/projects/page/{n}/",
            "/projects/page/2/",
            "has the shape of a numbered page (`permalinks.page_base`)",
        ),
        (
            "/recipes/{year}/{month}/",
            "/recipes/2026/01/",
            "has the shape of a date archive",
        ),
        (
            "/media/{file}/",
            "/media/{file}/",
            "is below the address of the site's media",
        ),
    ] {
        let route = format!("GET {route}");
        let address = address.replace("{to}", "to").replace("{file}", "file");
        let address = address.replace("{name}", "name");
        let expected = format!("the theme's route `{route}` could match `{address}`, which {why}");
        assert_eq!(
            clashes(&["GET fallback", &route], settings, &files),
            [(ProblemCode::RouteTaken, expected)]
        );
    }
    let free = [
        "GET fallback",
        "GET /projects/{name}/",
        "GET /projects/",
        "GET /2025/x/",
    ];
    assert_eq!(clashes(&free, settings, &files), []);
}

/// The edge case of a page `assets`.
#[test]
fn content_at_the_address_of_the_theme_s_files_is_a_problem() {
    let page = published("slug = \"assets\"", "a");
    let files = [("content/pages/assets.md", page.as_str())];
    let message = "the files of the theme are below `/assets/`, and `/assets/` is the address of \
                   `content/pages/assets.md`";
    let expected = [(ProblemCode::AssetsTaken, message.to_owned())];
    assert_eq!(clashes(&["GET fallback"], "", &files), expected);
}

#[test]
fn a_site_without_a_theme_has_no_clashes() {
    let site = settings(SITE);
    let installed = check_installed(&some().ports(), Path::new(TOP), Some(&granting(&[])));
    let content = check_content(
        &testkit::fakes::FakeContentFiles::default(),
        Formats {
            front_matter: &testkit::fakes::FakeFrontMatter::default(),
            markup: &FakeMarkup,
        },
        &FakeMetrics::default(),
        Path::new(""),
        SiteRules::of(&site),
        None,
    );
    let places = (Path::new(FILE), Path::new(""));
    assert_eq!(check_addresses(places, &site, &installed, &content), []);
}

/// specs/026-plugin-response-proposals FR-033: whom of `acme/adds`, which adds scripts, and
/// `acme/says`, which only proposes, the theme that refuses `refused` never listens to, and to what.
fn never(refused: &[AcceptanceRule], theme: Option<&str>, granted: bool) -> Vec<String> {
    never_of(refused, true, theme, granted)
}

/// The same, where a theme that refuses all for pages refuses all for feeds too, or says nothing about them.
fn never_of(
    refused: &[AcceptanceRule],
    nothing_for_feeds: bool,
    theme: Option<&str>,
    granted: bool,
) -> Vec<String> {
    let refusals = refused
        .iter()
        .map(|rule| format!("{} = false\n", rule.key()));
    let refusals: String = refusals.collect();
    let no_feeds = refused == AcceptanceRule::ALL && nothing_for_feeds;
    let feeds = AcceptanceRule::FEEDS.iter().filter(|_| no_feeds);
    let feeds: Vec<String> = feeds
        .map(|rule| format!("{} = false\n", rule.key()))
        .collect();
    let feeds = feeds.concat();
    let accepts = format!("\n[accepts]\n{refusals}\n[accepts.feeds]\n{feeds}");
    let language = "routes = [\"GET fallback\"]\n";
    let plain = Package::theme("acme/plain", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.8\"")
        .manifest_with(language, &format!("{language}{accepts}"));
    let says = |id: &str| {
        Package::plugin(id, "1.0.0").requesting(Capability::ProposeResponses, Need::Optional)
    };
    let adds = says("acme/adds").requesting(Capability::AddScripts, Need::Optional);
    let mut shop = shop(&[
        ("acme/plain", plain),
        ("acme/adds", adds.clone()),
        ("acme/says", says("acme/says")),
        ("acme/quiet", Package::plugin("acme/quiet", "1.0.0")),
    ]);
    for id in ["acme/adds", "acme/says", "acme/quiet"] {
        shop.modules = shop.modules.shaping(&module(id), ModuleShape::default());
    }
    let grants = |id: &str| {
        let both = vec![Capability::ProposeResponses, Capability::AddScripts];
        let sources = ScriptSources::new(&["https://a.example/"]).unwrap();
        Grants::with_scripts(extension(id), both, sources).unwrap()
    };
    // What is granted and not requested is no use.
    let ids = ["acme/adds", "acme/says", "acme/quiet"];
    let grants = ids.map(grants).into_iter().filter(|_| granted).collect();
    let policy = granting(&[]).with_grants(grants).unwrap();
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(&policy));
    assert_eq!(installed.refused.len(), 0, "{:?}", installed.refused);
    let theme = theme.map(extension);
    let notices = never_accepted(Path::new(FILE), theme.as_ref(), &installed, &policy);
    let told = notices.into_iter().map(|notice| {
        assert_eq!(notice.code, NoticeCode::NeverAccepted);
        assert_eq!(notice.file, Path::new(FILE));
        assert!(notice.help.contains("[grants.\"acme/"), "{}", notice.help);
        notice.message
    });
    told.collect()
}

#[test]
fn plugins_that_the_theme_never_listens_to_are_worth_a_notice() {
    let theme = Some("acme/plain");
    let nothing = |plugin: &str| {
        format!("the theme `acme/plain` accepts nothing of what the plugin `{plugin}` proposes")
    };
    let all = AcceptanceRule::ALL;
    assert_eq!(
        never(all, theme, true),
        [nothing("acme/adds"), nothing("acme/says")]
    );
    // It still takes what they add to feeds (specs/031-feeds).
    let scripts =
        "the theme `acme/plain` accepts none of the scripts that the plugin `acme/adds` proposes";
    assert_eq!(never_of(all, false, theme, true), [scripts]);
    assert_eq!(never(&[AcceptanceRule::Scripts], theme, true), [scripts]);
    assert_eq!(never(&[AcceptanceRule::Status], theme, true), [""; 0]);
    assert_eq!(never(all, theme, false), [""; 0]);
    assert_eq!(never(all, None, true), [""; 0]);
}

/// specs/026-plugin-response-proposals FR-020.
#[test]
fn an_order_names_plugins_that_are_installed() {
    let shop = some();
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(&granting(&[])));
    let of = |names: &[&str]| {
        let order = PluginOrder::new(names.iter().map(|name| extension(name)).collect());
        let problems = check_order(Path::new(FILE), &order.unwrap(), &installed);
        let told = problems.into_iter().map(|problem| {
            assert_eq!(problem.file, Path::new(FILE));
            assert!(problem.help.is_some());
            (problem.setting.unwrap(), problem.code)
        });
        told.collect::<Vec<_>>()
    };
    assert_eq!(of(&[]), []);
    // What is wrong with a package that is refused is told of it.
    assert_eq!(
        of(&["acme/log", "acme/gone", "acme/wrong", "acme/dark"]),
        [
            (
                "site.plugin_order[1]".to_owned(),
                ProblemCode::PluginNotInstalled
            ),
            ("site.plugin_order[3]".to_owned(), ProblemCode::NotAPlugin),
        ]
    );
}
