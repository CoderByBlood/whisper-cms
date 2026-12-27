//! The two SDKs make the same themes (specs/025-theme-runtime SC-009, FR-025, FR-028).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::{Path, PathBuf};

use adapter_wasm::WasmModules;
use application::extensions::ModuleReader as _;
use domain::extension::{Capability, ExtensionKind, HostInterface, Need};
use serde_json::Value;
use testkit::git::Signer;
use testkit::packages::Package;

use crate::extension_load::commit;
use crate::extensions::{Shop, acme, publishers};
use crate::library::provider;
use crate::sdk::{LANGUAGES, build, fixture, test_report, tests_project};
use crate::sdk_serve::{files_of, signed};
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::{ONE, Site};

/// The folder of the site that the fixture themes show.
pub fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk/site")
}

/// The site in `folder`, shown through the theme `id`, which is `package` and is granted `grants`.
pub fn site_of(folder: &Path, id: &str, package: &Package, grants: &str) -> Site {
    site_with(folder, id, &[(id, package, grants)])
}

/// The site in `folder`, shown through `theme`, with `extensions`, each of another publisher, with its package,
/// which is signed again by a key of that publisher, and with what it is granted.
pub fn site_with(folder: &Path, theme: &str, extensions: &[(&str, &Package, &str)]) -> Site {
    let site = Site::new(ONE);
    extend(&site, files_of(folder), theme, extensions);
    site
}

/// Commits `files`, `site.toml` among them, to `site`, shown through the theme `theme`, with `extensions`.
pub fn extend(
    site: &Site,
    mut files: Vec<(String, Vec<u8>)>,
    theme: &str,
    extensions: &[(&str, &Package, &str)],
) {
    // A key is of one publisher only.
    let keys = (7..).map(|seed| Signer::new(seed).unwrap());
    let keys: Vec<_> = keys.take(extensions.len()).collect();
    let owners = extensions
        .iter()
        .map(|(id, ..)| id.split_once('/').unwrap().0);
    let trusted = publishers(&owners.zip(&keys).collect::<Vec<_>>());
    let grants = extensions
        .iter()
        .map(|(id, _, grants)| format!("\n[grants.\"{id}\"]\ncapabilities = [{grants}]\n"));
    let grants = format!(
        "schema = 1\nkind = \"grants\"\n{}",
        grants.collect::<String>()
    );
    for (path, bytes) in &mut files {
        if path == "site.toml" {
            let text = String::from_utf8(bytes.clone()).unwrap();
            let named = format!("[site]\ntheme = \"{theme}\"\n");
            *bytes = text.replace("[site]\n", &named).into_bytes();
        }
    }
    files.push(("policy/publishers.toml".to_owned(), trusted.into_bytes()));
    files.push(("policy/grants.toml".to_owned(), grants.into_bytes()));
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
    for ((id, package, _), key) in extensions.iter().zip(&keys) {
        commit(site, id, &(*package).clone().signed(key).unwrap());
    }
}

const PARITY: &str = "fixtures/theme-parity";

/// The `theme-parity` fixture of `language`, built beside the site, and its report.
fn parity(shop: &Shop, language: &str) -> (PathBuf, Value) {
    let out = format!("parity-{language}");
    let report = build(shop, &fixture(language, "theme-parity"), &out, 0);
    (shop.work().join(out), report)
}

/// The pages that both themes show, and that were compared by hand with the files of the site: each
/// after a line with its address, status, and `Location`. The line with the moment is left out.
const PAGES: &str = include_str!("../fixtures/sdk/theme-parity.txt");

/// Each address of [`PAGES`] with its status, its `Location`, and its page.
fn pages() -> Vec<(&'static str, u16, Option<&'static str>, &'static str)> {
    PAGES
        .split("######## ")
        .skip(1)
        .map(|part| {
            let (head, page) = part.split_once('\n').unwrap();
            let mut words = head.split(' ');
            let address = words.next().unwrap();
            let status = words.next().unwrap().parse().unwrap();
            (address, status, words.next(), page.trim_end())
        })
        .collect()
}

/// `page` without the line that says the moment.
fn timeless(page: &str) -> String {
    let lines: Vec<&str> = page
        .lines()
        .filter(|line| !line.starts_with("moment="))
        .collect();
    lines.join("\n").trim_end().to_owned()
}

/// Whether the theme answers `address`, and not the host.
fn themed(address: &str) -> bool {
    address != "/old/"
}

/// A test file that expects [`PAGES`] of the harness.
fn harness_file() -> String {
    let quoted = |text: &str| serde_json::to_string(text).unwrap();
    let steps: Vec<String> = pages()
        .iter()
        .map(|(address, status, to, page)| {
            let expect = match to {
                _ if !themed(address) => "outcome = \"not-called\"".to_owned(),
                Some(to) => format!("status = {status}\nredirect = {}", quoted(to)),
                // The page before the moment, and after it.
                None => {
                    let parts: Vec<String> = page
                        .split("\nfound=")
                        .enumerate()
                        .map(|(at, part)| {
                            if at == 0 {
                                quoted(part)
                            } else {
                                quoted(&format!("\nfound={part}"))
                            }
                        })
                        .collect();
                    format!(
                        "status = {status}\npage = [{}]\n\
                         headers = {{ cache-control = \"no-cache\" }}",
                        parts.join(", ")
                    )
                }
            };
            format!(
                "\n[[test.step]]\nget = {}\n[test.step.expect]\n{expect}\n",
                quoted(address)
            )
        })
        .collect();
    format!(
        "format = 1\nsite = {}\n\n[[test]]\nname = \"every page\"\n\
         moment = 2026-12-21T09:00:00Z\n{}",
        quoted(&example().display().to_string()),
        steps.concat()
    )
}

/// SC-009, and FR-028: what the harness shows is what a server shows.
#[test]
fn both_languages_show_the_same_pages_in_a_server_and_in_the_harness() {
    let shop = Shop::new();
    let project = tests_project(&shop, "every", &[("every.toml", &harness_file())]);
    for language in LANGUAGES {
        let (folder, _) = parity(&shop, language);
        let args = [&arg(&project), "--package", &arg(&folder)];
        let report = test_report(&shop, &args, 0);
        assert_eq!(report["passed"], true, "{language}: {report}");
        let site = site_of(
            &example(),
            PARITY,
            &signed(&folder),
            "\"log\", \"read-content\"",
        );
        let server = Serving::start(&site, &[]);
        for (address, status, to, page) in pages() {
            let reply = server.get_in_time(address, |reply| {
                reply.status == status && timeless(&reply.text()) == page
            });
            let log = server.log();
            assert_eq!(reply.status, status, "{language} {address}: {log}");
            assert_eq!(reply.header("location"), to, "{language} {address}");
            assert_eq!(timeless(&reply.text()), page, "{language} {address}: {log}");
        }
        let gone = server.get_in_time("/ask/status/", |reply| reply.status == 410);
        assert_eq!(gone.header("content-language"), Some("pt"), "{language}");
        assert_eq!(gone.header("x-robots-tag"), Some("none"), "{language}");
    }
}

#[test]
fn each_parity_theme_has_every_kind_of_route_and_imports_every_function() {
    let shop = Shop::new();
    let mut functions: Vec<(&str, &str)> = HostInterface::FUNCTIONS
        .iter()
        .filter(|function| {
            function.only == Some(ExtensionKind::Theme)
                || matches!(
                    function.capability,
                    Some(Capability::Log | Capability::ReadContent)
                )
        })
        .map(|function| (function.module, function.name))
        .collect();
    functions.sort_unstable();
    let mut routes = Vec::new();
    for language in LANGUAGES {
        let (folder, report) = parity(&shop, language);
        let module = fs::read(folder.join("module.wasm")).unwrap();
        let shape = WasmModules::default().check(&[&module]).remove(0).unwrap();
        let mut imports: Vec<(&str, &str)> = shape
            .imports
            .iter()
            .map(|import| (import.module.as_str(), import.name.as_str()))
            .collect();
        imports.sort_unstable();
        assert_eq!(imports, functions, "{language}");
        let mut listed: Vec<String> = report["manifest"]["routes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|route| route.as_str().unwrap().to_owned())
            .collect();
        listed.sort();
        routes.push(listed);
    }
    let expected = [
        "GET /ask/{what}/",
        "GET archive:categories",
        "GET author-archive",
        "GET date-archive",
        "GET fallback",
        "GET feed:atom",
        "GET home",
        "GET item:recipes",
        "GET listing:recipes",
        "GET not-found",
        "GET page",
        "GET post",
        "GET search",
    ];
    assert_eq!(routes, [expected, expected]);
}

/// A theme that may not look content up still has what was found (FR-011).
#[test]
fn a_denied_lookup_is_told_to_both_languages() {
    let shop = Shop::new();
    let text = format!(
        "format = 1\nsite = {}\n\n[[test]]\nname = \"denied\"\ngrants = [\"log\"]\n\
         moment = 2026-12-21T09:00:00Z\n\n\
         [[test.step]]\nget = \"/ask/items/\"\nexpect.denied = {{ read-content = 8 }}\n\
         expect.page = [\"\\nfields=refused\\n\", \"\\nunknown=refused\\n\"]\n\n\
         [[test.step]]\nget = \"/about/\"\nexpect.denied = {{}}\n\
         expect.page = [\"\\nitem.title=About\\n\"]\n",
        serde_json::to_string(&example().display().to_string()).unwrap()
    );
    let project = tests_project(&shop, "denied", &[("denied.toml", &text)]);
    for language in LANGUAGES {
        let (folder, _) = parity(&shop, language);
        let args = [&arg(&project), "--package", &arg(&folder)];
        test_report(&shop, &args, 0);
    }
}

/// What the code of a theme sees of the menus is what its templates have (specs/034-navigation-menus FR-021).
#[test]
fn both_languages_know_what_their_locations_have() {
    let shop = Shop::new();
    let menus = "\n[menus]\nmain = [{ item = \"pages/about\", below = [{ address = \"/ask/menus/\", label = \"A & \\\"b\\\"\" }] }, \
                 { label = \"More\", below = [{ listing = \"posts\" }] }]\n[menu_locations]\nprimary = \"main\"\n";
    let site = example_with(&shop, "with-menus", menus);
    let told = "menus.footer.assigned=false\nmenus.footer.entries=0\n\
                menus.primary.assigned=true\nmenus.primary.entries=2\n\
                primary.label=About\nprimary.address=/about/\nprimary.current=false\nprimary.above_current=true\n\
                primary.below.label=A &amp; &quot;b&quot;\nprimary.below.address=/ask/menus/\n\
                primary.below.current=true\nprimary.below.above_current=false\n\
                primary.label=More\nprimary.address=null\nprimary.current=false\nprimary.above_current=false\n\
                primary.below.label=Posts\nprimary.below.address=/\n\
                primary.below.current=false\nprimary.below.above_current=false\n\
                footer=0\nno location=true\n";
    let shown = "<p>About, /about/, False, True</p>\n<p>A &amp; &quot;b&quot;, /ask/menus/, True, False</p>";
    let same = "<p>True</p>";
    let quoted = |text: &str| serde_json::to_string(text).unwrap();
    let text = format!(
        "format = 1\nsite = {}\n\n[[test]]\nname = \"menus\"\nmoment = 2026-12-21T09:00:00Z\n\n\
         [[test.step]]\nget = \"/ask/menus/\"\nexpect.page = [{}]\n",
        quoted(&site.display().to_string()),
        [told, shown, same].map(quoted).join(", ")
    );
    let project = tests_project(&shop, "menus", &[("menus.toml", &text)]);
    for language in LANGUAGES {
        let (package, _) = parity(&shop, language);
        let args = [&arg(&project), "--package", &arg(&package)];
        test_report(&shop, &args, 0);
    }
}

/// The site of the fixtures in the folder `name`, with `more` in its settings.
fn example_with(shop: &Shop, name: &str, more: &str) -> PathBuf {
    let folder = shop.work().join(name);
    for (path, bytes) in files_of(&example()) {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let site = folder.join("site.toml");
    let text = fs::read_to_string(&site).unwrap();
    fs::write(&site, text + more).unwrap();
    folder
}

/// The posts page, and the posts where they are then (specs/032-default-theme FR-015).
#[test]
fn both_languages_know_the_front_page_and_the_posts_page() {
    let shop = Shop::new();
    let front = "\n[front_page]\npage = \"about\"\nposts = \"team\"\n";
    let folder = example_with(&shop, "with-a-front-page", front);
    let text = format!(
        "format = 1\nsite = {}\n\n[[test]]\nname = \"front\"\nmoment = 2026-12-21T09:00:00Z\n\n\
         [[test.step]]\nget = \"/\"\n\
         expect.page = [\"\\nfound.kind=page\\nfound.front=true\\n\"]\n\n\
         [[test.step]]\nget = \"/about/team/\"\n\
         expect.page = [\"\\nfound.kind=home\\nfound.front=false\\n\", \
         \"\\nlisting.last=/about/team/page/2/\\n\", \"\\nlisting.posts_page.title=Team\\n\
         listing.posts_page.address=/about/team/\\nlisting.posts_page.body=true\\n\"]\n\n\
         [[test.step]]\nget = \"/about/team/page/2/\"\n\
         expect.page = [\"\\nlisting.first=/about/team/\\n\", \"\\nlisting.posts_page.body=false\\n\"]\n\n\
         [[test.step]]\nget = \"/ask/links/\"\n\
         expect.page = [\"\\nlistings.name=Team\\nlistings.address=/about/team/\\n\"]\n",
        serde_json::to_string(&folder.display().to_string()).unwrap()
    );
    let project = tests_project(&shop, "front", &[("front.toml", &text)]);
    for language in LANGUAGES {
        let (package, _) = parity(&shop, language);
        let args = [&arg(&project), "--package", &arg(&package)];
        test_report(&shop, &args, 0);
    }
}

/// The variants that a service offers, which only a site with a library has
/// (specs/037-media-references contracts/host-interface.md).
#[test]
fn both_languages_have_the_variants_of_a_picture() {
    let shop = Shop::new();
    for language in LANGUAGES {
        let (folder, _) = parity(&shop, language);
        let grants = "\"log\", \"read-content\"]\n\n[grants.\"fixtures/cloud\"]\nmedia = [\"a.cloud.example\"]\n\
                      capabilities = [\"serve-media\"";
        let site = site_of(&example(), PARITY, &signed(&folder), grants);
        let cloud = provider("fixtures/cloud", "1.0.0", "cloud.example", Need::Required);
        commit(&site, "fixtures/cloud", &cloud.signed(&acme()).unwrap());
        let settings = fs::read_to_string(example().join("site.toml"))
            .unwrap()
            .replace("[site]\n", &format!("[site]\ntheme = \"{PARITY}\"\n"))
            + "\n[library.photos]\nplugin = \"fixtures/cloud\"\nvalues = { account = \"a\" }\n";
        let boat = "---\ntitle: Boat\nauthor: ana\nstatus: published\n\
                    featured_image: { file: library:photos/b.jpg, alt: B }\n---\n";
        site.commit(
            "main",
            &[
                ("site.toml", settings.as_bytes()),
                ("content/pages/boat.md", boat.as_bytes()),
            ],
        );
        let server = Serving::start(&site, &[]);
        let page = server
            .get_in_time("/boat/", |reply| reply.status == 200)
            .text();
        let said = "\nitem.picture.variants.320=https://a.cloud.example/w320/b.jpg\n\
                    item.picture.variants.640=https://a.cloud.example/w640/b.jpg\n";
        assert!(page.contains(said), "{language}: {page}");
        let shown = "<img src=\"https://a.cloud.example/b.jpg\" alt=\"B\" srcset=\"https://a.cloud.example/w320/b.jpg \
                     320w, https://a.cloud.example/w640/b.jpg 640w\" sizes=\"50vw\">";
        assert!(page.contains(shown), "{language}: {page}");
    }
}
