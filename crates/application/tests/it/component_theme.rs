//! A theme's own forms of components, put into what a page shows (specs/036-content-components US6,
//! contracts/host-interface.md).

#![expect(
    clippy::unreachable,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use std::path::Path;

use application::content::{Formats, SiteRules};
use application::extensions::{InstalledExtensions, NoticeCode, check_installed};
use application::index::rebuild_index;
use application::serving::Answer;
use application::themes::unused_forms;
use domain::component::Components;
use domain::extension::{Capability, Need};
use domain::template::{RenderReason, TemplateLimits, TemplateName, Value};
use testkit::components::of_plugins;
use testkit::fakes::{
    FakeIndexStore, FakeMarkup, FakeMetrics, FakePackageFiles, FakeSandbox, FakeTemplates,
};
use testkit::packages::Package;
use testkit::telemetry::capture;

use crate::feed_theme::rss;
use crate::history::{History, SITE, settings};
use crate::served::themes;
use crate::served::{Served, ask, serve};
use crate::support::packages::{Shop, extension, granting, signed};
use crate::themed::{PLAIN, activated, now, post, says, theme_module};

const NOTICE: &str = "components/acme-shop-notice";
const FACTS: &str = "components/acme-shop-facts";

/// A component in another, and one more after them.
const BODY: &str = "Before\n\n<acme-shop-notice kind=\"warning\">\n\nMind\n\n<acme-shop-facts time=\"25\" />\n\n\
    </acme-shop-notice>\n\n<acme-shop-facts time=\"5\" difficulty=\"easy\" />\n\nAfter\n";

/// Their plain forms.
const PLAIN_NOTICE: (&str, &str) = (
    "<div>\n<p><strong>Warning</strong></p>\n<p>Mind</p>\n",
    "\n\n</div>\n",
);
const PLAIN_25: &str = "<ul>\n<li>Time: 25</li>\n</ul>";
const PLAIN_5: &str = "<ul>\n<li>Time: 5</li>\n<li>easy</li>\n</ul>";

fn name(name: &str) -> TemplateName {
    TemplateName::new(name).unwrap()
}

/// The site with a post for each of `bodies`, whose theme has the page `post`, the feed `feed.xml`, and `forms`: the
/// name of a template and what `engine` renders it as.
fn served(bodies: &[&str], engine: FakeTemplates, forms: &[(&str, &str)]) -> Served {
    let posts: Vec<_> = { (1_u8..).zip(bodies) }
        .map(|(day, body)| (format!("content/posts/p{day}.md"), post("P", day, "", body)))
        .collect();
    let mut files = vec![("site.toml", SITE)];
    files.extend(
        posts
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str())),
    );
    let history = History::of(&[&files]);
    let (site, store) = (settings(SITE), FakeIndexStore::default());
    let components = of_plugins(&["acme/shop"]);
    rebuild_index(
        &history.cloned(),
        &history.configurations,
        Formats {
            front_matter: &history.front_matter,
            markup: &FakeMarkup,
        },
        &store,
        &FakeMetrics::default(),
        SiteRules::of(&site).with_components(&components),
        None,
    )
    .unwrap();
    let mut served = serve(&store, site);
    let package = Package::theme(PLAIN, "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.8\"")
        .routing(&["GET fallback", "GET feed:rss"], &theme_module())
        .requesting(Capability::Log, Need::Optional)
        .with("templates/feed.xml", b"feed");
    let package = forms.iter().fold(package, |package, (name, text)| {
        package.with(&format!("templates/{name}.html"), text.as_bytes())
    });
    let engine = engine.rendering(&name("feed.xml"), &rss(&[]));
    themes(&mut served).active = Some(activated(package, &engine, served.site.base_address()));
    themes(&mut served).engine = engine;
    let page = r#"{"template":"post","context":{"found":{"$value":"found"}}}"#;
    themes(&mut served).sandbox = FakeSandbox::default().running(&theme_module(), [says(page)]);
    served
}

/// Every HTML in `value`.
fn all_html(value: &Value) -> Vec<String> {
    match value {
        Value::Html(html) => vec![html.as_str().to_owned()],
        Value::List(items) => items.iter().flat_map(all_html).collect(),
        Value::Fields(fields) => fields.values().flat_map(all_html).collect(),
        _ => Vec::new(),
    }
}

/// The field `path` of `value`.
fn at(value: &Value, path: &[&str]) -> Option<Value> {
    path.iter()
        .try_fold(value.clone(), |value, name| match value {
            Value::Fields(fields) => fields.get(*name).cloned(),
            _ => None,
        })
}

/// What the page at `path` was rendered with, after the components were.
fn page_of(served: &Served, path: &str) -> (Vec<(TemplateName, Value)>, Value) {
    let answer = ask(served, path, now()).unwrap();
    assert!(matches!(answer, Answer::Page(_)), "{answer:?}");
    let mut rendered = served.themes.engine.rendered();
    let (template, context) = rendered.pop().unwrap();
    assert_eq!(template, name("post"));
    // What the page tells search engines is HTML of the host as well, and has no components.
    let context = context.and(&Value::fields([("discovery", Value::Bool(true))]));
    (rendered, context)
}

/// The body of the first post with `forms`, and how many components were rendered for it.
fn body_with(engine: FakeTemplates, forms: &[(&str, &str)]) -> (String, usize) {
    let served = served(&[BODY], engine, forms);
    let (rendered, context) = page_of(&served, "/2026/01/01/p1/");
    (all_html(&context).concat(), rendered.len())
}

/// The post with `notice` for the outer one, of which `within` is the inside, and `five` for the last.
fn whole((open, close): (&str, &str), within: &str, five: &str) -> String {
    format!("<p>Before</p>\n{open}{within}{close}{five}\n<p>After</p>\n")
}

#[test]
fn each_component_has_the_form_of_the_theme_if_there_is_one() {
    let plain = whole(PLAIN_NOTICE, PLAIN_25, PLAIN_5);
    let none = body_with(FakeTemplates::default(), &[]);
    assert_eq!(none, (plain.clone(), 0));
    // One for a component that is not used.
    let other = body_with(
        FakeTemplates::default(),
        &[("components/acme-shop-key", "K")],
    );
    assert_eq!(other, (plain, 0));
    let inner = body_with(FakeTemplates::default(), &[(FACTS, "F")]);
    assert_eq!(inner, (whole(PLAIN_NOTICE, "F", "F"), 2));
    let outer = body_with(FakeTemplates::default(), &[(NOTICE, "N")]);
    let expected = format!("<p>Before</p>\nN\n{PLAIN_5}\n<p>After</p>\n");
    assert_eq!(outer, (expected, 1));
    let both = body_with(FakeTemplates::default(), &[(NOTICE, "N"), (FACTS, "F")]);
    assert_eq!(both, ("<p>Before</p>\nN\nF\n<p>After</p>\n".to_owned(), 3));
}

#[test]
fn a_form_gets_the_values_the_inside_and_the_plain_form() {
    let served = served(
        &[BODY],
        FakeTemplates::default(),
        &[(NOTICE, "N"), (FACTS, "F")],
    );
    let (rendered, _) = page_of(&served, "/2026/01/01/p1/");
    let names: Vec<_> = rendered.iter().map(|(name, _)| name.as_str()).collect();
    // From the inside out.
    assert_eq!(names, [FACTS, NOTICE, FACTS]);
    let text = |value: &Value, path: &[&str]| all_html(&at(value, path).unwrap()).concat();
    let [(_, first), (_, outer), (_, last)] = rendered.as_slice() else {
        unreachable!("three were rendered")
    };
    assert_eq!(at(first, &["values", "time"]), Some(Value::Integer(25)));
    // One that is not given is missing, and so is the inside of a component that has none.
    assert_eq!(at(first, &["values", "difficulty"]), None);
    assert_eq!(at(first, &["inside"]), None);
    assert_eq!(text(first, &["html"]), PLAIN_25);
    assert_eq!(at(outer, &["values", "kind"]), Some(Value::text("warning")));
    // Those within already have their own forms, also in the plain form.
    let inside = text(outer, &["inside"]);
    assert!(inside.contains("<p>Mind</p>\nF"), "{inside}");
    let (open, close) = PLAIN_NOTICE;
    let plain = format!("{open}F{}", close.trim_end());
    assert_eq!(text(outer, &["html"]), plain);
    assert_eq!(
        at(last, &["values", "difficulty"]),
        Some(Value::text("easy"))
    );
    // It gets nothing of the page.
    let Value::Fields(fields) = outer else {
        unreachable!("a context has fields")
    };
    assert_eq!(
        fields.keys().collect::<Vec<_>>(),
        ["html", "inside", "values"]
    );
}

#[test]
fn a_form_that_fails_costs_that_component_alone() {
    let forms = [(NOTICE, "N"), (FACTS, "F")];
    let wrong = FakeTemplates::default().failing(&name(FACTS), RenderReason::WrongKind);
    let ((body, tried), captured) = capture(|_| body_with(wrong, &forms));
    // The log names the theme and the template.
    let logged = format!("{captured:?}");
    assert!(logged.contains("a template failed to render"), "{logged}");
    assert!(logged.contains(PLAIN) && logged.contains(FACTS), "{logged}");
    let expected = format!("<p>Before</p>\nN\n{PLAIN_5}\n<p>After</p>\n");
    assert_eq!((body, tried), (expected.clone(), 3));
    // One that took more than it may is not tried again for the page.
    for reason in [RenderReason::TooMuchWork, RenderReason::TooLarge] {
        let engine = FakeTemplates::default().failing(&name(FACTS), reason);
        assert_eq!(body_with(engine, &forms), (expected.clone(), 2));
    }
}

/// All forms of a page together write no more than one rendering may.
#[test]
fn what_the_forms_of_a_page_write_is_bounded() {
    let large = "x".repeat(TemplateLimits::OUTPUT / 2 + 1);
    let engine = FakeTemplates::default().rendering(&name(FACTS), &large);
    let (body, tried) = body_with(engine, &[(FACTS, "F")]);
    assert_eq!(tried, 2);
    // Not told in full, as it is large.
    let is_as_expected = body == whole(PLAIN_NOTICE, &large, PLAIN_5);
    assert!(is_as_expected);
}

/// The items that a theme asks for with their bodies too; excerpts, and what a feed has, are made of the plain form.
#[test]
fn listings_have_the_forms_and_excerpts_and_feeds_the_plain_words() {
    let bodies = [BODY, "Nothing\n", "<acme-shop-facts time=\"7\" />\n"];
    let listed = |forms: &[(&str, &str)]| {
        let mut served = served(&bodies, FakeTemplates::default(), forms);
        let page = r#"{"template":"post","context":{"all":{"$value":"lookup.1"}}}"#;
        themes(&mut served).sandbox = FakeSandbox::default()
            .asking(&theme_module(), &[r#"{"items":"post","bodies":true}"#])
            .running(&theme_module(), [says(page)]);
        let (_, context) = page_of(&served, "/");
        let Some(Value::List(items)) = at(&context, &["all", "items"]) else {
            unreachable!("a listing has items: {context:?}")
        };
        let excerpts: Vec<_> = items.iter().map(|item| at(item, &["excerpt"])).collect();
        (all_html(&context).concat(), excerpts)
    };
    let (html, excerpts) = listed(&[(FACTS, "F")]);
    assert_eq!(html.matches('F').count(), 3, "{html}");
    let (plain, same) = listed(&[]);
    assert!(plain.contains(PLAIN_25) && !plain.contains('F'), "{plain}");
    assert_eq!(excerpts, same);
    assert!(excerpts.contains(&Some(Value::text("Time: 7"))));

    let mut served = served(&bodies, FakeTemplates::default(), &[(FACTS, "F")]);
    let feed = r#"{"template":"feed.xml","context":{"found":{"$value":"found"}}}"#;
    themes(&mut served).sandbox = FakeSandbox::default().running(&theme_module(), [says(feed)]);
    ask(&served, "/feed/", now()).unwrap();
    let rendered = served.themes.engine.rendered();
    let (template, context) = rendered.first().unwrap();
    assert_eq!(template, &name("feed.xml"));
    let html = all_html(context).concat();
    assert!(html.contains(PLAIN_25) && !html.contains('F'), "{html}");
}

/// The page that is shown when the theme fails has the plain forms (FR-024).
#[test]
fn a_built_in_page_has_the_plain_forms() {
    let mut served = served(&[BODY], FakeTemplates::default(), &[(FACTS, "F")]);
    themes(&mut served).sandbox = FakeSandbox::default().running(&theme_module(), [says("{}")]);
    ask(&served, "/2026/01/01/p1/", now()).unwrap();
    let rendered = served.themes.engine.rendered();
    let [(template, context)] = rendered.as_slice() else {
        unreachable!("only the page is rendered: {rendered:?}")
    };
    assert_eq!(template, &name("item"));
    assert!(all_html(context).concat().contains(PLAIN_25));
}

const TOP: &str = "/site/extensions";

/// The packages `all`, each at the place of its name, checked.
fn installed(all: &[(&str, Package)]) -> InstalledExtensions {
    let files = all
        .iter()
        .fold(FakePackageFiles::default(), |files, (id, package)| {
            signed(package.clone()).add_to(files, &Path::new(TOP).join(id))
        });
    let trusted = granting(&["acme/plain"]);
    let found = check_installed(&Shop::new(files).ports(), Path::new(TOP), Some(&trusted));
    assert_eq!(found.refused.len(), 0, "{:?}", found.refused);
    found
}

/// The files and the helps of the notices for `theme`, on a site with the components of `plugins`.
fn unused(
    theme: Option<&str>,
    all: &InstalledExtensions,
    plugins: &[&str],
) -> Vec<(String, String)> {
    let theme = theme.map(extension);
    let components: Components = of_plugins(plugins);
    let notices = unused_forms(Path::new("/site"), theme.as_ref(), all, &components);
    let told = notices.into_iter().map(|one| {
        assert_eq!(one.code, NoticeCode::ComponentFormNotUsed);
        assert_eq!(one.code.as_str(), "component-form-not-used");
        let file = one.file.strip_prefix(TOP).unwrap().to_string_lossy();
        (file.replace('\\', "/"), one.help)
    });
    told.collect()
}

#[test]
fn a_form_of_a_component_that_the_site_does_not_have_is_worth_a_notice() {
    let theme = Package::theme("acme/plain", "1.0.0")
        .with(&format!("templates/{NOTICE}.html"), b"N")
        .with("templates/components/acme-shop-fact.html", b"F")
        .with("templates/components/parts.html", b"P");
    let child = Package::child("acme/own", "1.0.0", ("acme/plain", "^1"))
        .with(&format!("templates/{NOTICE}.html"), b"O")
        .with("templates/components/acme-shop-day.html", b"D");
    let all = installed(&[("acme/plain", theme), ("acme/own", child)]);
    let shop = ["acme/shop"];
    let [(file, help)] = <[_; 1]>::try_from(unused(Some("acme/plain"), &all, &shop)).unwrap();
    assert_eq!(file, "acme/plain/templates/components/acme-shop-fact.html");
    assert!(
        help.starts_with("did you mean `acme-shop-facts`?"),
        "{help}"
    );
    // Without the plugin, those of a child and of its parent, each where it is.
    let files = |theme, plugins: &[&str]| -> Vec<String> {
        let told = unused(theme, &all, plugins).into_iter();
        told.map(|(file, _)| file).collect()
    };
    let own = [
        "acme/own/templates/components/acme-shop-day.html",
        "acme/plain/templates/components/acme-shop-fact.html",
        "acme/own/templates/components/acme-shop-notice.html",
    ];
    assert_eq!(files(Some("acme/own"), &[]), own);
    assert_eq!(files(Some("acme/plain"), &[]).len(), 2);
    assert_eq!(files(Some("acme/other"), &[]), Vec::<String>::new());
    assert_eq!(files(None, &[]), Vec::<String>::new());
}
