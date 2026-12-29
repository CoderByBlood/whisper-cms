//! Contract tests of what authors and owners are told of the components that content uses
//! (specs/036-content-components contracts/configuration.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::path::Path;

use application::components::{components_of, review};
use application::configuration::{Position, Problem};
use application::content::{CheckedContent, Formats, SiteRules, check_content};
use application::extensions::{InstalledExtensions, check_installed};
use application::markup::{
    Bound, ContentMarkup, Excess, MarkupReport, MarkupRules, Rendered, Source, UseFault,
    UseProblem, Used,
};
use domain::component::{Component, ComponentName, ComponentTag, Components, OfferedComponents};
use domain::extension::ShownText;
use domain::policy::ExtensionId;
use testkit::components::of_plugins;
use testkit::fakes::{FakeContentFiles, FakeMarkup, FakeMetrics, FakePackageFiles};
use testkit::packages::Package;

use crate::history::{History, SITE, published, settings};
use crate::support::packages::{Shop, policy, signed};

/// Where the site is.
const TOP: &str = "/site";

/// A site with `files`, below `content/`; those of items are posts and pages with these bodies.
pub struct Uses {
    files: FakeContentFiles,
    pub checked: CheckedContent,
}

impl Uses {
    pub fn of(files: &[(&str, &str)]) -> Self {
        let files = files.iter().map(|(path, body)| {
            let is_item = path.starts_with("posts/") || path.starts_with("pages/");
            let date = if path.starts_with("posts/") {
                "date = 2026-01-01T00:00:00Z"
            } else {
                ""
            };
            let text = if is_item {
                published(date, body)
            } else {
                (*body).to_owned()
            };
            (format!("content/{path}"), text)
        });
        let files: Vec<_> = files.collect();
        let borrowed: Vec<_> = files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        let history = History::of(&[&borrowed]);
        let folder = files
            .iter()
            .fold(FakeContentFiles::default(), |folder, (path, text)| {
                folder.with_file(&Path::new(TOP).join(path), text.as_bytes())
            });
        let shop = of_plugins(&["acme/shop"]);
        let checked = check_content(
            &folder,
            Formats {
                front_matter: &history.front_matter,
                markup: &FakeMarkup,
            },
            &FakeMetrics::default(),
            Path::new(TOP),
            SiteRules::of(&settings(SITE)).with_components(&shop),
            None,
        );
        Self {
            files: folder,
            checked,
        }
    }

    /// The errors and the notices of a site with `components`, those of the plugins `installed`, a line for each.
    pub fn review(
        &self,
        markup: &impl ContentMarkup,
        components: &Components,
        installed: &InstalledExtensions,
    ) -> (Vec<String>, Vec<String>) {
        let site = settings(SITE);
        let rules = SiteRules::of(&site).with_components(components);
        let at = (&self.files, Path::new(TOP));
        let (problems, notices) = review(at, markup, rules, &self.checked, installed);
        let notices = notices.iter().map(|one| {
            let file = below_top(&one.file);
            format!("{file} {} {} | {}", one.code, one.message, one.help)
        });
        (problems.iter().map(line).collect(), notices.collect())
    }

    /// The same of a site with the plugin `acme/shop`.
    pub fn told(&self) -> (Vec<String>, Vec<String>) {
        self.review(
            &FakeMarkup,
            &of_plugins(&["acme/shop"]),
            &InstalledExtensions::default(),
        )
    }
}

/// `file` below the site, as every platform writes it.
fn below_top(file: &Path) -> String {
    let file = file.strip_prefix(TOP).unwrap();
    file.to_string_lossy().replace('\\', "/")
}

/// `problem` in a line, its file below the site.
pub fn line(problem: &Problem) -> String {
    let file = below_top(&problem.file);
    let Position { line, column } = problem.position.unwrap();
    let help = problem.help.as_deref().unwrap();
    format!(
        "{file}:{line}:{column} {} {} | {help}",
        problem.code, problem.message
    )
}

/// The errors of a post with `body`, without the notices, which are none.
fn errors(body: &str) -> Vec<String> {
    let uses = Uses::of(&[("posts/a.md", body), ("pages/about.md", "x\n")]);
    // None of them refuses a commit (FR-011).
    assert!(
        uses.checked.invalid.is_none(),
        "{body}: {:?}",
        uses.checked.invalid
    );
    let (errors, notices) = uses.told();
    assert_eq!(notices, Vec::<String>::new(), "{body}");
    errors
}

/// SC-004: each mistake with its place, what is allowed, and what to do. The front matter has six lines.
#[test]
fn each_mistake_is_told_at_its_place_with_what_is_allowed() {
    for (body, expected) in [
        (
            "<acme-shop-fact time=\"5\" />",
            "unknown-component the plugin `acme/shop` has no component `<acme-shop-fact>` | did you mean \
             `<acme-shop-facts>`?",
        ),
        (
            // Only what follows the name of the plugin counts: `data` is not like `day`.
            "<acme-shop-data />",
            "unknown-component the plugin `acme/shop` has no component `<acme-shop-data>` | it has ",
        ),
        (
            "<acme-shop-timetable />",
            "unknown-component the plugin `acme/shop` has no component `<acme-shop-timetable>` | it has \
             `<acme-shop-button>`, `<acme-shop-day>`, `<acme-shop-facts>`, `<acme-shop-key>`, `<acme-shop-notice>`, \
             or `<acme-shop-picture>`",
        ),
        (
            "<acme-shop-facts time=\"5\" dificulty=\"easy\" />",
            "unknown-value `<acme-shop-facts>` has no value `dificulty` | did you mean `difficulty`?",
        ),
        (
            "<acme-shop-facts time=\"5\" servings=\"4\" />",
            "unknown-value `<acme-shop-facts>` has no value `servings` | take it away, or write `time` or `difficulty`",
        ),
        (
            "<acme-shop-key big=\"x\">K</acme-shop-key>",
            "unknown-value `<acme-shop-key>` has no value `big` | take it away: this component has no values",
        ),
        (
            "<acme-shop-facts time=\"5\" time=\"6\" />",
            "unknown-value `time` of `<acme-shop-facts>` is given twice | take one of them away",
        ),
        (
            "<acme-shop-facts time=\"5\" difficulty=\"esay\" />",
            "invalid-component-value `difficulty` of `<acme-shop-facts>` must be one of `easy` or `hard` | it can be: \
             easy or hard",
        ),
        (
            "<acme-shop-facts time=\"soon\" />",
            "invalid-component-value `time` of `<acme-shop-facts>` must be an integer | it can be: whole number, from \
             1 to 100",
        ),
        (
            "<acme-shop-facts time=\"101\" />",
            "invalid-component-value `time` of `<acme-shop-facts>` is above the maximum, 100 | it can be: whole number, \
             from 1 to 100",
        ),
        (
            "<acme-shop-button to=\"javascript:x\" label=\"x\" />",
            "invalid-component-value `to` of `<acme-shop-button>` ",
        ),
        (
            "<acme-shop-button to=\"gone.md\" label=\"x\" />",
            "invalid-component-value `to` of `<acme-shop-button>` names no item of the site | it can be: address, as \
             of a link",
        ),
        (
            "<acme-shop-picture file=\"../../media/gone.jpg\" alt=\"x\" />",
            "unknown-media ",
        ),
        (
            "<acme-shop-picture file=\"library:photos/a.jpg\" alt=\"x\" />",
            "unknown-library ",
        ),
        (
            "<acme-shop-picture file=\"library:photos\" alt=\"x\" />",
            "invalid-component-value `file` of `<acme-shop-picture>` ",
        ),
        (
            "<acme-shop-facts />",
            "missing-value `time` of `<acme-shop-facts>` is required | it can be: whole number, from 1 to 100",
        ),
        (
            "<acme-shop-notice>\n\nx",
            "misplaced-component `<acme-shop-notice>` is not closed where it was begun | end it by \
             `</acme-shop-notice>` in the same paragraph",
        ),
        (
            "</acme-shop-notice>",
            "misplaced-component `</acme-shop-notice>` has no beginning | take it away",
        ),
        (
            "<acme-shop-facts time=\"5\">\nx\n</acme-shop-facts>",
            "misplaced-component nothing can stand inside `<acme-shop-facts>` | end its tag by `/>`",
        ),
    ] {
        let found = errors(&format!("Text\n\n{body}\n"));
        assert_eq!(found.len(), 1, "{body}: {found:?}");
        let expected = format!("content/posts/a.md:9:1 {expected}");
        assert!(
            found.iter().all(|one| one.starts_with(&expected)),
            "{found:?}\n{expected}"
        );
    }
    // A file that names a value's item, also when it is not valid itself, is there.
    assert_eq!(
        errors("<acme-shop-button to=\"../pages/about.md\" label=\"x\" />\n"),
        [""; 0]
    );
    assert_eq!(errors("Only text\n"), [""; 0]);
}

#[test]
fn several_mistakes_are_told_in_the_order_of_the_file() {
    let body = "<acme-shop-facts difficulty=\"x\" />\n<acme-shop-nothing />\n<acme-shop-facts time=\"5\" />\n\
                <acme-shop-button />\n";
    let codes: Vec<_> = errors(body)
        .iter()
        .map(|one| {
            let mut parts = one.split(' ');
            format!("{} {}", parts.next().unwrap(), parts.next().unwrap())
        })
        .collect();
    assert_eq!(
        codes,
        [
            "content/posts/a.md:7:1 missing-value",
            "content/posts/a.md:7:1 invalid-component-value",
            "content/posts/a.md:8:1 unknown-component",
            "content/posts/a.md:10:1 missing-value",
            "content/posts/a.md:10:1 missing-value",
        ]
    );
}

/// The component `name` without values, of the plugin `id`.
fn one(id: &str, name: &str) -> (ExtensionId, OfferedComponents) {
    let about = ShownText::new("x", ShownText::DESCRIPTION).unwrap();
    let name = ComponentName::new(name).unwrap();
    let component = Component::new(name, about, Vec::new(), (false, false), "<hr>");
    let all = OfferedComponents::new(component.into_iter().collect());
    (ExtensionId::parse(id).unwrap(), all.unwrap())
}

/// Two plugins whose names join to one tag.
#[test]
fn a_component_of_two_plugins_names_both() {
    let both = Components::new([one("acme/shop-key", "it"), one("acme/shop", "key-it")]);
    let uses = Uses::of(&[("posts/a.md", "<acme-shop-key-it />\n")]);
    let (errors, notices) = uses.review(&FakeMarkup, &both, &InstalledExtensions::default());
    assert_eq!(notices, [""; 0]);
    assert_eq!(
        errors,
        [
            "content/posts/a.md:7:1 component-taken `<acme-shop-key-it>` could be of each of these plugins: \
             `acme/shop`, `acme/shop-key` | remove all but one of them; until then only what stands inside is shown"
        ]
    );
}

/// Markdown that finds the mistakes it is told to.
struct Finds(RefCell<Vec<UseProblem>>);

impl ContentMarkup for Finds {
    fn inspect(&self, body: &str, rules: MarkupRules<'_>) -> MarkupReport {
        FakeMarkup.inspect(body, rules)
    }

    fn render(&self, _: &str, _: MarkupRules<'_>, _: impl Source) -> Result<Rendered, Excess> {
        Ok(Rendered {
            problems: self.0.take(),
            ..Rendered::default()
        })
    }
}

/// What the fake of Markdown knows nothing of: places in a sentence, and the bounds of a body.
#[test]
fn what_is_out_of_place_or_too_much_is_told_with_what_to_do() {
    let uses = Uses::of(&[("posts/a.md", "<acme-shop-key>K</acme-shop-key>\n")]);
    let tag = Used::Component(ComponentTag::parse("acme-shop-notice").unwrap());
    let nested = Excess::Nesting;
    for (used, fault, expected) in [
        (
            tag.clone(),
            UseFault::InText,
            "misplaced-component `<acme-shop-notice>` cannot stand here, as it is for whole blocks | put it on lines of \
             its own",
        ),
        (
            tag.clone(),
            UseFault::Bound(Bound::Components),
            "too-many-components more than 16 components are inside each other | put fewer of them inside each other",
        ),
        (
            Used::Pattern(None),
            UseFault::Bound(Bound::Patterns),
            "too-many-components more than 4 patterns are inside each other | put fewer of them inside each other",
        ),
        (
            tag.clone(),
            UseFault::Bound(Bound::Uses),
            "too-many-components there are more than 1000 components and patterns | split the text into several items",
        ),
        (
            tag.clone(),
            UseFault::Bound(Bound::Bytes),
            "too-many-components components and patterns add more than 1 MiB | split the text into several items",
        ),
        (
            tag.clone(),
            UseFault::Bound(Bound::Body(nested)),
            "too-many-components with its components and patterns, the body ",
        ),
        // What no reading of Markdown finds is told all the same.
        (
            tag,
            UseFault::Unknown,
            "unknown-component there is no component `<acme-shop-notice>` | ",
        ),
        (
            Used::Pattern(None),
            UseFault::Unknown,
            "unknown-component there is no component `<use-pattern>` | ",
        ),
    ] {
        let finds = Finds(RefCell::new(vec![UseProblem {
            used,
            position: Position::new(1, 3),
            fault,
        }]));
        let shop = of_plugins(&["acme/shop"]);
        let (errors, _) = uses.review(&finds, &shop, &InstalledExtensions::default());
        let start = format!("content/posts/a.md:7:3 {expected}");
        assert!(
            errors.iter().all(|one| one.starts_with(&start)),
            "{errors:?}\n{start}"
        );
        assert_eq!(errors.len(), 1);
    }
}

/// A file that is gone since it was checked is no mistake of a component.
#[test]
fn a_file_that_cannot_be_read_any_more_has_no_mistakes() {
    let mut uses = Uses::of(&[("posts/a.md", "<acme-shop-facts />\n")]);
    assert_eq!(uses.told().0.len(), 1);
    uses.files = FakeContentFiles::default();
    assert_eq!(uses.told().0, [""; 0]);
}

#[test]
fn an_inside_that_is_not_formatted_is_told() {
    let body = "<acme-shop-notice>*x*</acme-shop-notice>\n<acme-shop-notice>\n*x*\n</acme-shop-notice>\n\
                <other-shop-notice>*x*</other-shop-notice>\n";
    let (errors, notices) = Uses::of(&[("posts/a.md", body)]).told();
    assert_eq!(errors, [""; 0]);
    let own = notices
        .iter()
        .filter(|one| !one.contains(" missing-component "));
    let own: Vec<_> = own.collect();
    assert_eq!(
        own,
        [
            "content/posts/a.md inside-not-formatted the text inside `<acme-shop-notice>` at \
             content/posts/a.md:8:1 is shown as it is written, and not read as Markdown | leave an empty line after \
             the tag, and one before its end"
        ]
    );
}

/// The packages of a site: the folder of each, and the package, which is signed.
fn installed(packages: Vec<(&str, Package)>) -> InstalledExtensions {
    let top = Path::new("/site/extensions");
    let files = packages
        .into_iter()
        .fold(FakePackageFiles::default(), |files, (place, package)| {
            package.add_to(files, &top.join(place))
        });
    let acme = policy(&[("acme", &[1])]);
    check_installed(&Shop::new(files).ports(), top, Some(&acme))
}

/// Scenario 3 of US3: once for each, with where and how often, and the site is valid.
#[test]
fn a_missing_component_is_told_once_with_the_places_that_use_it() {
    let twelve: Vec<_> = (0..12).map(|n| format!("posts/p{n:02}.md")).collect();
    let body = "<old-gallery-row />\n<acme-shop-key>K</acme-shop-key>\n";
    let mut files: Vec<_> = twelve.iter().map(|path| (path.as_str(), body)).collect();
    files.push(("pages/one.md", "<acmee-shop-key>K</acmee-shop-key>\n"));
    files.push((
        "patterns/hours.md",
        "<old-gallery-row />\n\n<old-gallery-row />\n",
    ));
    files.push(("posts/p99.md", "<use-pattern name=\"hours\" />\n"));
    let uses = Uses::of(&files);
    assert!(uses.checked.invalid.is_none());
    let (errors, notices) = uses.told();
    assert_eq!(errors, [""; 0]);
    let places: Vec<_> = (0..9)
        .map(|n| format!("content/posts/p{n:02}.md:7:1"))
        .collect();
    let expected = [
        "content/pages/one.md missing-component 1 file uses the component `<acmee-shop-key>`, and no plugin of the \
         site has it: content/pages/one.md:7:1 | did you mean `<acme-shop-key>`? install the plugin, or take the tags \
         away; until then only what stands inside them is shown"
            .to_owned(),
        format!(
            "content/patterns/hours.md missing-component 13 files use the component `<old-gallery-row>`, and no plugin \
             of the site has it: content/patterns/hours.md:1:1, content/patterns/hours.md:3:1, {}, and 4 more | \
             install the plugin, or take the tags away; until then only what stands inside them is shown",
            places.iter().take(8).cloned().collect::<Vec<_>>().join(", ")
        ),
    ];
    assert_eq!(notices, expected);
}

/// FR-012: a plugin that is there and was refused is said to be the reason.
#[test]
fn a_component_of_a_refused_plugin_names_the_plugin() {
    let refused = signed(Package::plugin("old/gallery", "1.0.0")).with("module.wasm", b"changed");
    let sound = signed(Package::plugin("acme/plain", "1.0.0"));
    let installed = installed(vec![("old/gallery", refused), ("acme/plain", sound)]);
    assert_eq!(installed.refused.len(), 1);
    let components = components_of(&installed.loaded);
    let uses = Uses::of(&[
        ("posts/a.md", "<old-gallery-row />\n"),
        ("posts/b.md", "<acme-plain-row />\n"),
    ]);
    let (errors, notices) = uses.review(&FakeMarkup, &components, &installed);
    assert_eq!(errors, [""; 0]);
    let short: Vec<_> = notices
        .iter()
        .map(|one| one.split(" missing-component ").nth(1).unwrap())
        .collect();
    assert_eq!(
        short,
        [
            "1 file uses the component `<acme-plain-row>`, and no plugin of the site has it: content/posts/b.md:7:1 | \
             install the plugin, or take the tags away; until then only what stands inside them is shown",
            "1 file uses the component `<old-gallery-row>`, and the plugin in `extensions/old/gallery` cannot be \
             loaded: content/posts/a.md:7:1 | solve the problems of the plugin, or take the tags away; until then only \
             what stands inside them is shown",
        ]
    );
}
