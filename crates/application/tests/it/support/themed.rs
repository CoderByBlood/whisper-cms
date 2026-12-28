//! A site written as text, shown through a theme that does what a test says.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::extensions::{Call, Invocation, LoadPorts, load_installed};
use application::index::IndexStore as _;
use application::serving::Answer;
use application::themes::ActiveTheme;
use domain::configuration::BaseAddress;
use domain::content::ContentKind;
use domain::extension::{Capability, Ending, Need, PluginOrder};
use domain::template::{TemplateName, Value};
use jiff::Timestamp;
use testkit::fakes::{FakeCompiled, FakeIndex, FakePackageFiles, FakeSandbox, FakeTemplates};
use testkit::packages::{Package, modules};

use crate::history::{History, SITE, published, settings};
use crate::nth::Nth;
use crate::served::themes;
use crate::served::{Served, ask, serve};
use crate::support::packages::{Shop, extension, granting, module, signed};

/// The theme of these tests.
pub const PLAIN: &str = "acme/plain";

/// The settings of the site: a type with fields, one with parents, and a taxonomy of every kind.
pub const SETTINGS: &str = "[types.recipes]
name = \"Recipes\"
[types.docs]
name = \"Docs\"
hierarchical = true
[taxonomies.topics]
name = \"Topics\"
hierarchical = true
kinds = [\"posts\", \"pages\", \"recipes\"]
[fields.recipes.servings]
type = \"integer\"
queryable = true
[fields.recipes.rating]
type = \"decimal\"
queryable = true
[fields.recipes.cuisine]
type = \"choice\"
values = [\"thai\", \"french\"]
default = \"thai\"
queryable = true
[fields.recipes.vegan]
type = \"boolean\"
queryable = true
[fields.recipes.season]
type = \"date\"
queryable = true
[fields.recipes.subtitle]
type = \"text\"
queryable = true
[fields.recipes.ingredients]
type = \"text\"
list = true
queryable = true
[fields.recipes.notes]
type = \"long_text\"
[fields.recipes.source]
type = \"address\"
[fields.recipes.photo]
type = \"media\"
[fields.recipes.more]
type = \"media\"
list = true
[fields.recipes.related]
type = \"reference\"
kinds = [\"recipes\"]
list = true
[fields.recipes.best]
type = \"reference\"
kinds = [\"recipes\"]
";

/// The moment that requests are answered for: the start of June 2026.
pub fn now() -> Timestamp {
    "2026-06-01T00:00:00Z".parse().unwrap()
}

/// The site at `base` with `files`, each a path and a text, without a theme.
pub fn site_at(base: &str, files: &[(&str, &str)]) -> Served {
    site_with(&SITE.replace("https://example.com/", base), "", files)
}

/// The site whose settings begin with `first` and end with `last`, with `files`.
pub fn site_with(first: &str, last: &str, files: &[(&str, &str)]) -> Served {
    let text = format!("{first}{SETTINGS}{last}");
    let mut all = vec![("site.toml", text.as_str())];
    all.extend_from_slice(files);
    let history = History::of(&[&all]);
    let (store, _) = history.index(&text);
    serve(&store, settings(&text))
}

/// The site with `files` at the top of its host.
pub fn site(files: &[(&str, &str)]) -> Served {
    site_at("https://example.com/", files)
}

/// A post of the day `day` of January 2026 with `title` and `fields`, a line each.
pub fn post(title: &str, day: u8, fields: &str, body: &str) -> String {
    let fields = format!("date = 2026-01-{day:02}T00:00:00Z\n{fields}");
    published(fields.trim_end(), body).replace("title = \"T\"", &format!("title = \"{title}\""))
}

/// The bytes of the theme's module.
pub fn theme_module() -> Vec<u8> {
    module(PLAIN)
}

/// An invocation that answers `json`.
pub fn says(json: &str) -> Invocation {
    Invocation {
        answer: Some(json.as_bytes().to_vec()),
        ..Invocation::ended(Ending::Completed)
    }
}

/// An answer with the template `post` and `context`, which is JSON.
pub fn with_context(context: &str) -> Invocation {
    says(&format!(r#"{{"template":"post","context":{context}}}"#))
}

/// The theme with `routes` and the templates `post`, `other`, and `broken`, compiled by `engine`.
pub fn theme(
    routes: &[&str],
    engine: &FakeTemplates,
    base: &BaseAddress,
) -> ActiveTheme<Vec<u8>, FakeCompiled> {
    let package = Package::theme(PLAIN, "1.0.0")
        .routing(routes, &theme_module())
        .requesting(Capability::Log, Need::Optional)
        .with("templates/other.html", b"other")
        .with("templates/broken.html", b"broken");
    activated(package, engine, base)
}

/// `served` through a theme that leaves the choice to the host, with `routes`, one template for each of
/// `templates`, which shows its own name, and `more` at the end of its manifest.
pub fn choosing(served: Served, routes: &[&str], templates: &[&str], more: &str) -> Served {
    let answer = says(r#"{"hierarchy":true}"#);
    let sandbox = FakeSandbox::default().running(&theme_module(), [answer]);
    let package = Package::theme(PLAIN, "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.9\"")
        .routing(routes, &theme_module())
        .without("templates/post.html")
        .stating(more);
    let package = templates.iter().fold(package, |package, name| {
        package.with(&format!("templates/{name}.html"), name.as_bytes())
    });
    let mut served = served;
    let base = served.site.base_address();
    themes(&mut served).active = Some(activated(package, &served.themes.engine, base));
    themes(&mut served).sandbox = sandbox;
    served
}

/// The theme in `package`, whose id is [`PLAIN`].
pub fn activated(
    package: Package,
    engine: &FakeTemplates,
    base: &BaseAddress,
) -> ActiveTheme<Vec<u8>, FakeCompiled> {
    shown([(PLAIN, package)], engine, base)
}

/// The theme that the site at `base` shows, which is the first of `packages`, each with its id. The others
/// are installed too, and may use what they ask for.
pub fn shown<const N: usize>(
    packages: [(&str, Package); N],
    engine: &FakeTemplates,
    base: &BaseAddress,
) -> ActiveTheme<Vec<u8>, FakeCompiled> {
    let ids = packages.each_ref().map(|(id, _)| *id);
    let files = packages.into_iter();
    let files = files.fold(FakePackageFiles::default(), |files, (id, package)| {
        signed(package).add_to(files, &Path::new("/x").join(id))
    });
    let mut shop = Shop::new(files);
    shop.modules = shop
        .modules
        .shaping(&theme_module(), modules::answering_shape());
    shop.templates = engine.clone();
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    let id = extension(ids.first().unwrap());
    let mut loaded = load_installed(
        &ports,
        Path::new("/x"),
        &granting(&ids),
        (Some(&id), &PluginOrder::default()),
    );
    let theme = ActiveTheme::of(&mut loaded, &id, base).unwrap();
    // What events need of it stays.
    assert_eq!(loaded.loaded.len(), 1);
    theme
}

/// `served`, shown through the theme with `routes`, whose module `sandbox` runs.
pub fn themed(mut served: Served, routes: &[&str], sandbox: FakeSandbox) -> Served {
    themes(&mut served).active = Some(theme(
        routes,
        &served.themes.engine,
        served.site.base_address(),
    ));
    themes(&mut served).sandbox = sandbox;
    served
}

/// `served` through a theme with only the fallback, which answers `{}` as the context, and asks for
/// `lookups` before.
pub fn asking(served: Served, lookups: &[&str]) -> Served {
    let sandbox = FakeSandbox::default()
        .asking(&theme_module(), lookups)
        .running(&theme_module(), [with_context("{}")]);
    themed(served, &["GET fallback"], sandbox)
}

/// What the theme of `served` was called with last: the route's number, the request, and what was
/// found, both as JSON.
pub fn called(served: &Served) -> (usize, String, String) {
    let call: Call = served.themes.sandbox.calls().pop().unwrap();
    let route = call.route.unwrap();
    (route.number, route.request, route.found)
}

/// What the theme of `served` is told was found at `request`.
pub fn found(served: &Served, request: &str) -> String {
    let answer = ask(served, request, now()).unwrap();
    assert!(matches!(answer, Answer::Page(_)), "{request}: {answer:?}");
    called(served).2
}

/// The template and the context of the last rendering of `served`.
pub fn rendered(served: &Served) -> (TemplateName, Value) {
    served.themes.engine.rendered().pop().unwrap()
}

/// The index of the site with `files`, in which the post `path` cannot be read.
pub fn damaged(files: &[(&str, String)], path: &str) -> Nth<FakeIndex> {
    let text = format!("{SITE}{SETTINGS}");
    let mut all = vec![("site.toml", text.as_str())];
    all.extend(files.iter().map(|(path, text)| (*path, text.as_str())));
    let (store, _) = History::of(&[&all]).index(&text);
    let post = crate::served::id(ContentKind::Post, path);
    Nth::never(store.failing_get(post).open().unwrap())
}
