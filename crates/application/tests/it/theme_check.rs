//! Contract tests of the check of `site.theme` against the installed packages
//! (specs/025-theme-runtime US3, data-model.md *Problems*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::configuration::{Problem, ProblemCode};
use application::content::{Formats, SiteRules, check_content, review_templates};
use application::extensions::{LoadPorts, Notice, NoticeCode, check_installed, load_installed};
use application::index::CommitContent;
use application::themes::{
    NotShown, check_addresses, check_order, check_site, media_not_shown, never_accepted,
};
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
            // A child theme has no code of its own.
            let package = match *id {
                "acme/own" => package.clone(),
                _ => package.clone().with("module.wasm", &module(id)),
            };
            let package = signed(package);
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

/// Routes, the address of each that is something else, and what it is.
const TAKEN: &[(&str, &str, &str)] = &[
    (
        "/robots.txt/",
        "/robots.txt/",
        "is a file that WhisperCMS writes, `robots.txt`",
    ),
    (
        "/sitemap.xml/",
        "/sitemap.xml/",
        "is a file that WhisperCMS writes, `sitemap.xml`",
    ),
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
];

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
    for (route, address, why) in TAKEN {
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
        // There is no icon.
        "GET /favicon.ico/",
        "GET /{file}.xml/",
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
        .manifest_with("\"^0.3\"", "\"^0.3.12\"")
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

/// What a child of the site's theme accepts counts only where the site names the child.
#[test]
fn a_child_beside_the_theme_accepts_for_itself() {
    let child = Package::child("acme/own", "1.0.0", ("acme/plain", "^1"))
        .stating("[accepts]\nscripts = false\n");
    let adds = Package::plugin("acme/adds", "1.0.0")
        .requesting(Capability::ProposeResponses, Need::Optional)
        .requesting(Capability::AddScripts, Need::Optional);
    let mut shop = shop(&[
        ("acme/plain", Package::theme("acme/plain", "1.0.0")),
        ("acme/own", child),
        ("acme/adds", adds),
    ]);
    shop.modules = { shop.modules }.shaping(&module("acme/adds"), ModuleShape::default());
    let both = vec![Capability::ProposeResponses, Capability::AddScripts];
    let sources = ScriptSources::new(&["https://a.example/"]).unwrap();
    let grants = Grants::with_scripts(extension("acme/adds"), both, sources).unwrap();
    let policy = granting(&["acme/plain"]).with_grants(vec![grants]).unwrap();
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(&policy));
    assert_eq!(installed.refused.len(), 0, "{:?}", installed.refused);
    let told = |theme| {
        never_accepted(
            Path::new(FILE),
            Some(&extension(theme)),
            &installed,
            &policy,
        )
        .len()
    };
    assert_eq!((told("acme/plain"), told("acme/own")), (0, 1));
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

/// What is told of the items of a site whose page, post, recipe, and doc all ask for the template `landing`,
/// with the theme `theme`.
fn told_of_items(theme: Option<&str>, offers: &str) -> Vec<(String, String)> {
    let text = format!(
        "{SITE}[types.recipes]\nname = \"Recipes\"\n[types.docs]\nname = \"Docs\"\nhierarchical = true\n"
    );
    let asks = "template = \"landing\"";
    let dated = format!("{asks}\ndate = 2026-01-02T00:00:00Z");
    let files = [
        ("content/docs/d.md", published(asks, "a")),
        ("content/pages/p.md", published(asks, "a")),
        ("content/pages/plain.md", published("", "a")),
        ("content/posts/a.md", published(&dated, "a")),
        ("content/recipes/r.md", published(&dated, "a")),
    ];
    let mut all = vec![("site.toml", text.as_str())];
    all.extend(files.iter().map(|(path, text)| (*path, text.as_str())));
    let history = History::of(&[&all]);
    let site = settings(&text);
    let formats = Formats {
        front_matter: &history.front_matter,
        markup: &FakeMarkup,
    };
    let content = check_content(
        &CommitContent::new(&history.cloned(), history.commits().pop().unwrap()),
        formats,
        &FakeMetrics::default(),
        Path::new(""),
        SiteRules::of(&site),
        None,
    );
    assert_eq!(content.invalid, None);
    let package = Package::theme("acme/plain", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.9\"")
        .with("templates/landing.html", b"landing")
        .with("templates/wide.html", b"wide")
        .stating(offers);
    let shop = shop(&[("acme/plain", package)]);
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(&granting(&[])));
    assert_eq!(installed.loaded.len(), 1, "{:?}", installed.refused);
    let theme = theme.map(extension);
    let notices = review_templates(Path::new("/site"), theme.as_ref(), &installed, &content);
    let told = notices.into_iter().map(|notice| {
        assert_eq!(notice.code, NoticeCode::TemplateNotOffered);
        assert!(notice.message.contains("`landing`"), "{}", notice.message);
        let file = notice.file.strip_prefix("/site/content").unwrap();
        let file = file.to_string_lossy().replace('\\', "/");
        (file, notice.help)
    });
    told.collect()
}

/// specs/032-default-theme FR-037.
#[test]
fn an_item_that_asks_for_a_template_which_is_not_offered_is_worth_a_notice() {
    let offer = |name: &str, kinds: &str| {
        format!("[templates.offers.{name}]\nname = \"N\"\nkinds = [{kinds}]\n")
    };
    let told = |theme, offers: &str| -> Vec<String> {
        let told = told_of_items(theme, offers);
        told.into_iter().map(|(file, _)| file).collect()
    };
    let theme = Some("acme/plain");
    let every = ["posts/a.md", "pages/p.md", "docs/d.md", "recipes/r.md"];
    assert_eq!(told(theme, ""), every);
    let all = offer("landing", "\"post\", \"page\", \"item\"");
    assert_eq!(told(theme, &all), [""; 0]);
    let some = offer("landing", "\"page\", \"item:docs\"");
    assert_eq!(told(theme, &some), ["posts/a.md", "recipes/r.md"]);
    // Without a theme, or with one that is not there, nothing can be said.
    assert_eq!(told(None, ""), [""; 0]);
    assert_eq!(told(Some("acme/gone"), ""), [""; 0]);
    let help = |offers: &str| told_of_items(theme, offers).remove(0).1;
    let none = help(&offer("landing", "\"page\""));
    assert!(none.contains("offers none"), "{none}");
    let wide = help(&offer("wide", "\"post\""));
    assert!(wide.contains("one of these: `wide`"), "{wide}");
}

/// What is told of the galleries and attachments of a site with the files `items`, whose theme `theme` is one of
/// `packages`: the file and the message of each notice.
fn told_of_lists(
    items: &[(&str, &str)],
    packages: &[(&str, Package)],
    theme: Option<&str>,
) -> Vec<(String, String)> {
    let texts: Vec<_> = { items.iter() }
        .map(|(path, fields)| (format!("content/{path}.md"), published(fields, "a")))
        .collect();
    let mut all = vec![
        ("site.toml", SITE),
        ("media/a.png", "x"),
        ("media/b.pdf", "x"),
    ];
    all.extend(
        texts
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str())),
    );
    let history = History::of(&[&all]);
    let site = settings(SITE);
    let formats = Formats {
        front_matter: &history.front_matter,
        markup: &FakeMarkup,
    };
    let content = check_content(
        &CommitContent::new(&history.cloned(), history.commits().pop().unwrap()),
        formats,
        &FakeMetrics::default(),
        Path::new(""),
        SiteRules::of(&site),
        None,
    );
    assert_eq!(content.invalid, None);
    let shop = shop(packages);
    let trusted = granting(&["acme/plain"]);
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(&trusted));
    assert_eq!(installed.refused.len(), 0, "{:?}", installed.refused);
    let theme = theme.map(extension);
    let notices = media_not_shown(Path::new("/site"), theme.as_ref(), &installed, &content);
    let told = notices.into_iter().map(|notice| {
        assert_eq!(notice.code, NoticeCode::MediaNotShown);
        assert_eq!(notice.code.as_str(), "media-not-shown");
        assert!(notice.help.contains("docs/guide/templates.md"));
        let file = notice.file.strip_prefix(TOP).unwrap().to_string_lossy();
        (file.replace('\\', "/"), notice.message)
    });
    told.collect()
}

/// specs/037-media-references US3, scenario 3.
#[test]
fn a_theme_that_shows_no_gallery_and_no_attachments_is_told_of_once_for_each() {
    let gallery = "gallery = [{ file = \"a.png\", alt = \"A\" }]";
    let files = "attachments = [\"b.pdf\"]";
    let both = format!("{gallery}\n{files}");
    let items = [
        ("pages/a", gallery),
        ("pages/b", both.as_str()),
        ("pages/c", gallery),
        ("pages/plain", ""),
    ];
    let theme = |text: &str| {
        let theme = Package::theme("acme/plain", "1.0.0");
        (
            "acme/plain",
            theme.with("templates/index.html", text.as_bytes()),
        )
    };
    let plain = Some("acme/plain");
    let file = "acme/plain/extension.toml".to_owned();
    let gallery_told = "`content/pages/a.md` and 2 other items have a gallery, and no template of the theme `acme/plain` \
        names `gallery`, so visitors do not see it";
    let files_told = "`content/pages/b.md` has attachments, and no template of the theme `acme/plain` names \
        `attachments`, so visitors do not see it";
    let told = told_of_lists(&items, &[theme("a")], plain);
    let expected = [gallery_told, files_told].map(|told| (file.clone(), told.to_owned()));
    assert_eq!(told, expected);
    let two = told_of_lists(items.get(..2).unwrap(), &[theme("attachments")], plain);
    let [(_, two)] = <[_; 1]>::try_from(two).unwrap();
    assert!(
        two.starts_with("`content/pages/a.md` and one other item have a gallery"),
        "{two}"
    );

    let none: [(String, String); 0] = [];
    // A theme that names both; one without templates, which answers with its code; none; and one that is not there.
    let named = [theme("{{ item.gallery }}{{ item.attachments }}")];
    assert_eq!(told_of_lists(&items, &named, plain), none);
    let code = Package::theme("acme/plain", "1.0.0").without("templates/post.html");
    let code = [("acme/plain", code)];
    assert_eq!(told_of_lists(&items, &code, plain), none);
    assert_eq!(told_of_lists(&items, &[theme("a")], None), none);
    assert_eq!(
        told_of_lists(&items, &[theme("a")], Some("acme/gone")),
        none
    );
    // A site without either.
    assert_eq!(
        told_of_lists(&[("pages/plain", "")], &[theme("a")], plain),
        none
    );
}

/// A child theme shows what its own templates or those of its parent show.
#[test]
fn a_child_theme_is_told_of_what_neither_it_nor_its_parent_shows() {
    let items = [(
        "pages/a",
        "gallery = [{ file = \"a.png\", alt = \"A\" }]\nattachments = [\"b.pdf\"]",
    )];
    let told = |child: &str, parent: &str| -> Vec<String> {
        let parent = Package::theme("acme/plain", "1.0.0")
            .with("templates/index.html", b"index")
            .with("templates/page.html", parent.as_bytes());
        let child = Package::child("acme/own", "1.0.0", ("acme/plain", "^1"))
            .with("templates/single.html", child.as_bytes());
        let packages = [("acme/plain", parent), ("acme/own", child)];
        let told = told_of_lists(&items, &packages, Some("acme/own"));
        let told = told.into_iter().map(|(file, message)| {
            assert_eq!(file, "acme/own/extension.toml");
            message.rsplit('`').nth(1).unwrap().to_owned()
        });
        told.collect()
    };
    assert_eq!(told("a", "b"), ["gallery", "attachments"]);
    assert_eq!(told("item.gallery", "b"), ["attachments"]);
    assert_eq!(told("item.gallery", "item.attachments"), [""; 0]);
}

/// A site that shows a theme of which a child is installed too is told of what the theme itself shows.
#[test]
fn a_theme_with_a_child_beside_it_is_told_of_its_own_templates() {
    let items = [("pages/a", "gallery = [{ file = \"a.png\", alt = \"A\" }]")];
    let parent = Package::theme("acme/plain", "1.0.0").with("templates/index.html", b"index");
    let child = Package::child("acme/own", "1.0.0", ("acme/plain", "^1"))
        .with("templates/single.html", b"item.gallery");
    let packages = [("acme/plain", parent), ("acme/own", child)];
    let files = |theme| -> Vec<String> {
        let told = told_of_lists(&items, &packages, Some(theme));
        told.into_iter().map(|(file, _)| file).collect()
    };
    assert_eq!(files("acme/plain"), ["acme/plain/extension.toml"]);
    assert_eq!(files("acme/own"), [""; 0]);
}
