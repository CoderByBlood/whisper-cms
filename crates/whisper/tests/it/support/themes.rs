//! Sites that are shown through a theme, for the process tests of specs/025-theme-runtime.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::extension::{Capability, Need};
use testkit::packages::{Package, modules};

use crate::extension_load::site;
use crate::extensions::acme;
use crate::site_repository::{ONE, Site, site_toml};

/// The theme of these sites.
pub const THEME: &str = "acme/plain";

/// Where the scripts of the plugins on these sites may come from.
pub const SCRIPTS: &str = "https://stats.example/js/";

/// A route for every page kind that [`CONTENT`] has, and the fallback.
pub const ROUTES: [&str; 11] = [
    "GET home",
    "GET post",
    "GET page",
    "GET item:recipes",
    "GET listing:recipes",
    "GET archive:categories",
    "GET archive:tags",
    "GET author-archive",
    "GET date-archive",
    "GET not-found",
    "GET fallback",
];

/// An address of each kind of page, with its status, its route in [`ROUTES`], and a title that is on it.
pub const ADDRESSES: [(&str, u16, usize, &str); 12] = [
    ("/", 200, 0, "Second"),
    ("/page/2/", 200, 0, "First"),
    ("/2025/12/17/first/", 200, 1, "First"),
    ("/about/", 200, 2, "About"),
    ("/recipes/soup/", 200, 3, "Soup"),
    ("/recipes/", 200, 4, "Soup"),
    ("/category/guides/", 200, 5, "Second"),
    ("/tag/release/", 200, 6, "First"),
    ("/author/ana/", 200, 7, "Second"),
    ("/2025/12/", 200, 8, "Second"),
    ("/nothing/", 404, 9, ""),
    ("/draft/", 404, 9, ""),
];

/// One item for each page, a type of content, and a redirect.
const SETTINGS: &str = "\n[permalinks]\nper_page = 1\n\n[types.recipes]\nname = \"Recipes\"\n\n\
    [fields.recipes.secret]\ntype = \"text\"\n\n[[redirects]]\nfrom = \"/old/\"\nto = \"/about/\"\n\n\
    [rate_limit]\nrequests_per_minute = 1000000\nburst = 1000000\n";

/// The content of these sites: two posts, a page, a recipe, and a draft; and a media file.
pub const CONTENT: [(&str, &str); 7] = [
    (
        "content/posts/2025/first.md",
        "---\ntitle: First\nauthor: ana\nstatus: published\ndate: 2025-12-17T00:00:00Z\ncategories: [guides]\n\
         tags: [release]\n---\nThe *first* one\n",
    ),
    (
        "content/posts/2025/second.md",
        "---\ntitle: Second\nauthor: ana\nstatus: published\ndate: 2025-12-18T00:00:00Z\n\
         categories: [guides]\n---\nThe second one\n",
    ),
    (
        "content/pages/about.md",
        "---\ntitle: About <us>\nauthor: ana\nstatus: published\n---\nWho we are\n",
    ),
    (
        "content/recipes/2025/soup.md",
        "---\ntitle: Soup\nauthor: ana\nstatus: published\ndate: 2025-12-16T00:00:00Z\n\
         fields:\n  secret: hush\n---\nHot\n",
    ),
    (
        "content/pages/draft.md",
        "---\ntitle: Draft\nauthor: ana\n---\nNot yet\n",
    ),
    (
        "content/taxonomies/categories.toml",
        "[[terms]]\npath = \"guides\"\nname = \"Guides\"\n",
    ),
    ("media/a.txt", "some text"),
];

/// The template of [`answering`]: the route, the page kind, and what was found.
const TEMPLATE: &str = "<!DOCTYPE html>\n<title>{{ site.title }}</title>\n\
    <p>{{ route }}, {{ found.kind }}</p>\n\
    {%- if found.item %}\n<h1>{{ found.item.title }}</h1>\n{{ found.item.body }}{% endif %}\n\
    {%- for item in found.items %}\n<a href=\"{{ item.address }}\">{{ item.title }}</a>{% endfor %}\n";

/// The theme with `routes`, which `module` answers, not signed.
pub fn theme(routes: &[&str], module: &[u8]) -> Package {
    Package::theme(THEME, "1.0.0")
        .routing(routes, module)
        .with("templates/page.html", TEMPLATE.as_bytes())
}

/// The answer that shows everything that was found, and says that it is of `route`.
pub fn everything(route: &str) -> String {
    format!(r#"{{"template":"page","context":{{"route":"{route}","found":{{"$value":"found"}}}}}}"#)
}

/// The theme that answers each of [`ROUTES`] with [`everything`], signed.
pub fn answering() -> Package {
    let answers = ROUTES.map(everything);
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let theme = theme(&ROUTES, &modules::answering(&[], &answers));
    theme.signed(&acme()).unwrap()
}

/// A theme with only the fallback, which `module` answers, signed.
pub fn only(module: &[u8]) -> Package {
    theme(&["GET fallback"], module).signed(&acme()).unwrap()
}

/// A module whose handler does what `body` says; its parameter is `$route`.
pub fn handling(body: &str) -> Vec<u8> {
    modules::text(&format!(
        "(module (memory (export \"memory\") 1)
            (func (export \"whispercms_route\") (param $route i32) (param i32) {body}))"
    ))
}

/// The text of `site.toml` of a site that names `theme`, if any.
pub fn configuration(theme: Option<&str>) -> String {
    let named = theme.map(|theme| format!("theme = \"{theme}\"\n"));
    let named = format!("[site]\n{}", named.unwrap_or_default());
    site_toml(ONE).replace("[site]\n", &named) + SETTINGS
}

/// A site with [`CONTENT`] and `packages`, each granted everything, that names `theme`.
pub fn shown(theme: Option<&str>, packages: &[(&str, &Package)]) -> Site {
    let site = site(packages);
    let grants: Vec<_> = packages
        .iter()
        .map(|(id, package)| {
            let services = services(package);
            // These need hosts, and only plugins with services can have any; none here provides media.
            let all = Capability::ALL.iter().filter(|one| match one {
                Capability::CallServices => !services.is_empty(),
                Capability::WaitForServices => services.contains("wait = true"),
                Capability::ServeMedia => false,
                _ => true,
            });
            let all: Vec<_> = all.map(|one| format!("\"{one}\"")).collect();
            format!(
                "\n[grants.\"{id}\"]\ncapabilities = [{}]\nscripts = [\"{SCRIPTS}\"]\n{services}",
                all.join(", ")
            )
        })
        .collect();
    let grants = format!("schema = 1\nkind = \"grants\"\n{}", grants.concat());
    let toml = configuration(theme);
    let mut files = vec![("site.toml", toml.as_bytes())];
    files.extend(CONTENT.map(|(path, text)| (path, text.as_bytes())));
    // A policy without any grants is not valid.
    if !packages.is_empty() {
        files.push(("policy/grants.toml", grants.as_bytes()));
    }
    site.commit("main", &files);
    site
}

/// The line that grants `package` every service that it declares, as tests have them: internal, not
/// encrypted, and to be waited for if it says so. Nothing for a package without services.
fn services(package: &Package) -> String {
    let manifest = package.text("extension.toml");
    let tables = manifest.split("\n[").filter_map(|table| {
        let (host, rest) = table.strip_prefix("services.\"")?.split_once("\"]")?;
        let wait = if rest.contains("\nwait = true") {
            ", wait = true"
        } else {
            ""
        };
        Some(format!(
            "{{ host = \"{host}\", internal = true, encrypted = false{wait} }}"
        ))
    });
    let services: Vec<_> = tables.collect();
    if services.is_empty() {
        String::new()
    } else {
        format!("services = [{}]\n", services.join(", "))
    }
}

/// `package`, which also writes to the log.
pub fn logging(package: Package) -> Package {
    package.requesting(Capability::Log, Need::Required)
}
