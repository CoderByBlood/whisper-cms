//! Making one theme of a child and its parent (specs/033-child-themes contracts/configuration.md, *The
//! pair*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::configuration::{Invalid, Problem, ProblemCode};
use application::extensions::{CheckError, CheckedPackage, NoticeCode, Operation, check_package};
use application::themes::{
    Parts, ResolvedTheme, TakeError, Unfit, inherit, listed, parent_of, taken, without_parent,
};
use domain::extension::ExtensionVersion;
use domain::proposal::AcceptanceRule;
use domain::template::TemplateName;
use domain::theme::inheritance::Origin;
use testkit::fakes::{FakeCompiled, FakeConfigurationFiles, FakePackageFiles, FakeTemplates};
use testkit::packages::Package;

use crate::support::packages::{Shop, extension, signed};

/// The folder that has the packages.
pub const TOP: &str = "/x";
/// The child of these tests.
pub const CHILD: &str = "acme/harbour";
/// Its parent.
pub const PLAIN: &str = "acme/plain";

/// The child without anything of its own, with `more` at the end of its manifest.
pub fn child(more: &str) -> Package {
    Package::child(CHILD, "0.1.0", (PLAIN, "^1")).stating(more)
}

/// The parent, with `more` at the end of its manifest.
pub fn parent(more: &str) -> Package {
    let host = Package::theme(PLAIN, "1.2.3").manifest_with("\"^0.3\"", "\"^0.3.9\"");
    host.stating(more)
}

/// The two packages, checked, in a shop with the engine `templates`.
fn checked(packages: [Package; 2], templates: FakeTemplates) -> (Shop, [CheckedPackage; 2]) {
    let [one, other] = packages.map(signed);
    let folders = [CHILD, PLAIN].map(|id| Path::new(TOP).join(id));
    let files = one.add_to(FakePackageFiles::default(), &folders[0]);
    let mut shop = Shop::new(other.add_to(files, &folders[1]));
    let packages = folders.map(|folder| {
        let checked = check_package(&shop.ports(), &folder, None, None, Operation::Load);
        checked.unwrap()
    });
    shop.templates = templates;
    (shop, packages)
}

/// What is needed of `packages`, which are in `shop`.
fn parts(shop: &Shop, packages: &[CheckedPackage; 2]) -> [Parts; 2] {
    packages.each_ref().map(|package| {
        let folder = Path::new(TOP).join(package.manifest().id().to_string());
        Parts::read(&shop.files, &shop.documents, &folder, package).unwrap()
    })
}

/// The two packages as one theme, by an engine that finds what `templates` is told to.
fn joined_by(
    templates: FakeTemplates,
    child: Package,
    parent: Package,
) -> Result<ResolvedTheme<FakeCompiled>, Unfit> {
    let (shop, packages) = checked([child, parent], templates);
    let [child, parent] = parts(&shop, &packages);
    inherit(&shop.templates, &child, &parent)
}

fn joined(child: Package, parent: Package) -> Result<ResolvedTheme<FakeCompiled>, Unfit> {
    joined_by(FakeTemplates::default(), child, parent)
}

/// Every problem in `unfit`.
fn all(unfit: &Invalid) -> Vec<Problem> {
    let files = unfit.files.iter();
    files.flat_map(|(_, all)| all.iter().cloned()).collect()
}

/// The file below [`TOP`], the code, the setting, and the line of each problem of the two.
fn told(child: Package, parent: Package) -> Vec<(String, ProblemCode, String, u32)> {
    let unfit = joined(child, parent).unwrap_err();
    assert_eq!(unfit.child, extension(CHILD));
    let all = all(&unfit.problems).into_iter();
    let all = all.map(|one| {
        let line = one.position.map_or(0, |at| at.line);
        (
            within(&one),
            one.code,
            one.setting.unwrap_or_default(),
            line,
        )
    });
    all.collect()
}

/// The file of `problem` below [`TOP`], with `/`.
fn within(problem: &Problem) -> String {
    let parts = problem.file.strip_prefix(TOP).unwrap().components();
    let parts: Vec<_> = parts
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

/// A problem with a setting in the manifest of the child.
fn said(code: ProblemCode, setting: &str, line: u32) -> (String, ProblemCode, String, u32) {
    let file = format!("{CHILD}/extension.toml");
    (file, code, setting.to_owned(), line)
}

fn name(name: &str) -> TemplateName {
    TemplateName::new(name).unwrap()
}

#[test]
fn an_empty_child_is_its_parent() {
    let theme = joined(child(""), parent("")).unwrap();
    assert_eq!(theme.child.0, extension(CHILD));
    assert_eq!(theme.child.1, ExtensionVersion::parse("0.1.0").unwrap());
    assert_eq!(theme.code.0, extension(PLAIN));
    assert_eq!(theme.code.1, ExtensionVersion::parse("1.2.3").unwrap());
    let origins: Vec<_> = theme.origins.iter().collect();
    assert_eq!(origins, [(&name("post"), &(), Origin::Parent)]);
    let assets: Vec<_> = theme.assets.iter().collect();
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].1, Origin::Parent);
    assert_eq!((theme.overrides.len(), theme.adds.len()), (0, 0));
    assert!(theme.templates.is_some());
    assert_eq!(theme.notices, []);
    let without: ResolvedTheme<()> = theme.clone().without_templates();
    assert_eq!((without.templates, without.origins), (None, theme.origins));
}

#[test]
fn what_the_child_has_takes_the_place_of_the_parents() {
    let own = child("[accepts]\nscripts = false\nstatus = true\n[templates.offers.wide]\nname = \"Wide\"\nkinds = [\"page\"]\n")
        .with("templates/post.html", b"mine")
        .with("templates/wide.html", b"wide")
        .with("assets/css/site.css", b"mine")
        .with("assets/new.css", b"new");
    let theirs = parent("[accepts]\nstatus = false\nheaders = false\n[templates]\nhierarchy = true\n[templates.offers.other]\nname = \"Other\"\nkinds = [\"post\"]\n")
        .with("templates/index.html", b"index")
        .with("templates/other.html", b"other");
    let (shop, packages) = checked([own, theirs], FakeTemplates::default());
    let [own, theirs] = parts(&shop, &packages);
    let theme = inherit(&shop.templates, &own, &theirs).unwrap();
    let names = ["index", "other", "post", "wide"].map(name);
    assert_eq!(shop.templates.compiled(), [names]);
    let whose: Vec<_> = theme.origins.iter().map(|(_, (), origin)| origin).collect();
    assert_eq!(
        whose,
        [Origin::Parent, Origin::Parent, Origin::Child, Origin::Child]
    );
    assert_eq!(theme.theme_of(Origin::Child), &extension(CHILD));
    assert_eq!(theme.theme_of(Origin::Parent), &extension(PLAIN));
    let paths = |all: &[domain::extension::PackagePath]| -> Vec<String> {
        all.iter().map(ToString::to_string).collect()
    };
    assert_eq!(
        paths(&theme.overrides),
        ["assets/css/site.css", "templates/post.html"]
    );
    assert_eq!(
        paths(&theme.adds),
        ["assets/new.css", "templates/wide.html"]
    );
    assert!(theme.said.hierarchy);
    let offers: Vec<_> = theme.said.offers.all().keys().cloned().collect();
    assert_eq!(offers, [name("other"), name("wide")]);
    let refused: Vec<_> = theme.accepts.refused().map(AcceptanceRule::key).collect();
    assert_eq!(refused, ["headers", "scripts"]);
    // The same packages give the same theme.
    assert_eq!(inherit(&shop.templates, &own, &theirs), Ok(theme));
}

#[test]
fn a_parent_that_can_be_none_is_the_only_problem() {
    // The other problem, a name that differs in capitals, is not told.
    let own = || child("").with("assets/css/Site.css", b"");
    let old = parent("").manifest_with("1.2.3", "2.0.0");
    assert_eq!(
        told(own(), old),
        [said(ProblemCode::ParentVersion, "parent.version", 9)]
    );
    let plugin = Package::plugin(PLAIN, "1.2.3");
    assert_eq!(
        told(own(), plugin),
        [said(ProblemCode::ParentNotATheme, "parent.id", 8)]
    );
    let grandchild = Package::child(PLAIN, "1.2.3", ("acme/grand", "^1"));
    let unfit = joined(own(), grandchild).unwrap_err();
    let [problem] = all(&unfit.problems).try_into().unwrap();
    assert_eq!(problem.code, ProblemCode::ParentHasParent);
    for id in [CHILD, PLAIN, "acme/grand"] {
        assert!(problem.message.contains(id), "{}", problem.message);
    }
    assert_eq!(
        unfit.to_string(),
        "the theme `acme/harbour` cannot be shown with its parent"
    );
}

#[test]
fn a_parent_that_is_not_there_or_refused_is_told_at_its_name() {
    // Another theme than the one that the child names is not its parent.
    let other = child("").manifest_with(PLAIN, "acme/other");
    assert_eq!(
        told(other, parent("")),
        [said(ProblemCode::ParentNotInstalled, "parent.id", 8)]
    );
    // Nor is there one for a theme that names none.
    let none = Package::theme(CHILD, "1.0.0");
    assert_eq!(
        told(none, parent("")),
        [said(ProblemCode::ParentNotInstalled, "parent.id", 0)]
    );
    let (shop, packages) = checked([child(""), parent("")], FakeTemplates::default());
    let [own, _] = parts(&shop, &packages);
    let unfit = without_parent(&own, &[]);
    assert_eq!(
        all(&unfit.problems)[0].code,
        ProblemCode::ParentNotInstalled
    );
}

#[test]
fn everything_else_is_told_at_once() {
    let own = child("[defaults]\nmotto = 1\nmoto = \"x\"\n[settings.accent]\ntype = \"text\"\n[templates.offers.gone]\nname = \"Gone\"\nkinds = [\"page\"]\n[capabilities.read-settings]\nneed = \"optional\"\n")
        .with("assets/css/Site.css", b"")
        .with("templates/feed.xml", b"<feed/>")
        .with("templates/Post.html", b"");
    let theirs = parent(
        "[settings.accent]\ntype = \"text\"\n[settings.motto]\ntype = \"text\"\n[capabilities.read-settings]\nneed = \"optional\"\n",
    );
    let file = |path: &str, code| (format!("{CHILD}/{path}"), code, String::new(), 0);
    let mut found = told(own, theirs);
    found.sort();
    let mut expected = [
        file("assets/css/Site.css", ProblemCode::CaseDiffers),
        file("templates/Post.html", ProblemCode::CaseDiffers),
        file("templates/feed.xml", ProblemCode::FeedTemplate),
        said(ProblemCode::WrongType, "defaults.motto", 12),
        said(ProblemCode::UnknownSetting, "defaults.moto", 13),
        said(ProblemCode::SettingTaken, "settings.accent", 14),
        said(
            ProblemCode::OfferWithoutTemplate,
            "templates.offers.\"gone\"",
            0,
        ),
    ];
    expected.sort();
    assert_eq!(found, expected);
}

#[test]
fn a_child_can_use_a_route_for_feeds_of_its_parent() {
    let theirs = parent("")
        .manifest_with("[\"GET fallback\"]", "[\"GET feed\", \"GET fallback\"]")
        .with("templates/feed.xml", b"<feed/>");
    let own = child("").with("templates/feed.xml", b"<rss/>");
    assert!(joined(own, theirs).is_ok());
}

#[test]
fn templates_need_one_language_that_either_names() {
    // The parent names one, and has templates.
    assert!(joined(child("").with("templates/a.html", b""), parent("")).is_ok());
    let bare = || {
        parent("")
            .manifest_with("template_language = \"jinja\"\n", "")
            .without("templates/post.html")
    };
    let theme = joined(child(""), bare()).unwrap();
    assert!(theme.templates.is_none() && theme.origins.is_empty() && theme.notices.is_empty());
    let own = child("").with("templates/a.html", b"");
    assert_eq!(
        told(own.clone(), bare()),
        [said(ProblemCode::TemplateLanguage, "template_language", 0)]
    );
    let host = "host_interface = \"^0.3.10\"\n";
    let naming = own.manifest_with(host, &format!("{host}template_language = \"jinja\"\n"));
    assert!(joined(naming, bare()).is_ok());
}

/// The problems that the engine finds in the templates of the two.
fn found(templates: FakeTemplates, child: Package, parent: Package) -> Vec<Problem> {
    all(&joined_by(templates, child, parent).unwrap_err().problems)
}

#[test]
fn a_mistake_that_shows_in_the_parent_names_the_file_of_the_child() {
    let theirs = parent("")
        .with("templates/layout.html", b"{% block main %}{% endblock %}")
        .with("templates/base.html", b"{% extends \"layout\" %} \"alone\"")
        .with(
            "templates/page.html",
            b"{% extends 'base' %}{% include \"bad:name\" %}",
        )
        .with("templates/alone.html", b"")
        // Two ways lead from this to the layout.
        .with(
            "templates/both.html",
            b"{% include \"base\" %}{% include \"page\" %}",
        );
    let own = child("").with("templates/layout.html", b"");
    let missing = |name_: &str| {
        let code = ProblemCode::TemplateMissing;
        FakeTemplates::default().finding(&name(name_), code, 1, 2)
    };
    let [problem] = found(missing("page"), own.clone(), theirs.clone())
        .try_into()
        .unwrap();
    assert_eq!(within(&problem), format!("{PLAIN}/templates/page.html"));
    assert_eq!(
        problem.help.as_deref(),
        Some(
            "change the template; this file of the parent was made for the parent's \
             `templates/layout.html`, which this theme has its own of"
        )
    );
    // Nothing of the child leads there, and its own file needs no more words.
    for (at, file) in [("alone", PLAIN), ("layout", CHILD)] {
        let [problem] = found(missing(at), own.clone(), theirs.clone())
            .try_into()
            .unwrap();
        assert_eq!(within(&problem), format!("{file}/templates/{at}.html"));
        assert_eq!(problem.help.as_deref(), Some("change the template"));
    }
    // One beyond the limit is no fault of the file at which counting ended.
    let many = FakeTemplates::default().finding(&name("page"), ProblemCode::TemplateTooMany, 0, 0);
    let [problem] = found(many, own, theirs).try_into().unwrap();
    assert_eq!(within(&problem), CHILD);
}

#[test]
fn notices_are_for_new_files_of_the_child_only() {
    let theirs = parent("[templates]\nhierarchy = true\n")
        .with("templates/index.html", b"")
        .with("templates/tag-Boats.html", b"");
    let own = child("[templates.offers.offered]\nname = \"One\"\nkinds = [\"page\"]\n")
        .with("templates/tag-Boats.html", b"")
        .with("templates/category-Boats.html", b"")
        .with("templates/part.html", b"")
        .with("templates/offered.html", b"")
        .with("templates/page.html", b"");
    let engine = FakeTemplates::default().including(&name("part"));
    let theme = joined_by(engine, own, theirs).unwrap();
    let files: Vec<_> = theme
        .notices
        .iter()
        .map(|notice| notice.file.clone())
        .collect();
    let folder = Path::new(TOP).join("acme").join("harbour");
    assert_eq!(
        files,
        [folder.join("templates").join("category-Boats.html")]
    );
}

/// specs/034-navigation-menus FR-019, specs/035-theme-regions-widgets FR-003: a place counts for the theme that is
/// made of the two, and each is told of its own templates only.
#[test]
fn a_child_is_told_of_places_that_neither_declares() {
    let locations = NoticeCode::UndeclaredLocation;
    told_of_places("locations", "menus", "location", "^0.3.11", locations);
    let regions = NoticeCode::UndeclaredRegion;
    told_of_places("regions", "regions", "region", "^0.3.12", regions);
}

/// Checks it for the table `places` of host interface `since`, whose places templates read from `value` and
/// notices with `code` call `what`.
fn told_of_places(places: &str, value: &str, what: &str, since: &str, code: NoticeCode) {
    let place = |name: &str| format!("[templates.{places}.{name}]\ndescription = \"x\"\n");
    let read = |text: &str| text.replace("menus", value).into_bytes();
    let theirs = parent(&place("primary"))
        .manifest_with("^0.3.9", since)
        .with(
            "templates/index.html",
            &read("{{ menus.primary }} {{ menus.side }} {{ menus.lost }}"),
        );
    let own = child(&place("side")).manifest_with("^0.3.10", since).with(
        "templates/page.html",
        &read("{{ menus.primary }} {{ menus.side }}\n  {{ menus.foot }} {{ menus.foot }}"),
    );
    let theme = joined(own, theirs.clone()).unwrap();
    assert_eq!(theme.notices.len(), 1, "{:?}", theme.notices);
    let notice = theme.notices.first().unwrap();
    assert_eq!(notice.code, code);
    let page = Path::new(TOP).join(CHILD).join("templates/page.html");
    assert_eq!(notice.file, page);
    let at = format!("`{value}.foot` at 2:");
    assert!(notice.message.contains(&at), "{}", notice.message);
    let help = format!("[templates.{places}.foot]");
    assert!(notice.help.contains(&help), "{}", notice.help);
    // The parent alone is told of what it does not declare, once for each name.
    let shop = Shop::new(signed(theirs).add_to(FakePackageFiles::default(), Path::new(TOP)));
    let alone = check_package(&shop.ports(), Path::new(TOP), None, None, Operation::Load).unwrap();
    let told = alone
        .notices()
        .iter()
        .map(|notice| (notice.code, notice.message.as_str()));
    let told: Vec<_> = told.collect();
    assert_eq!(told.len(), 2, "{told:?}");
    for ((found, message), name) in told.iter().zip(["side", "lost"]) {
        assert_eq!(*found, code);
        let none = format!("no {what} `{name}`");
        assert!(message.contains(&none), "{message}");
    }
}

/// specs/038-sitemaps-discovery contracts/host-interface.md: a theme for older hosts is told once for each
/// template, a child of its own only.
#[test]
fn a_theme_for_older_hosts_is_told_that_they_have_no_discovery() {
    let head = b"x {{ discovery.head }} {{ discovery.icon }}";
    let notices = |own: &str, theirs: &str| {
        let theirs = parent("")
            .manifest_with("^0.3.9", theirs)
            .with("templates/index.html", head)
            .with("templates/page.html", b"");
        let own = child("")
            .manifest_with("^0.3.10", own)
            .with("templates/page.html", head);
        let theme = joined(own, theirs.clone()).unwrap();
        let shop = Shop::new(signed(theirs).add_to(FakePackageFiles::default(), Path::new(TOP)));
        let alone =
            check_package(&shop.ports(), Path::new(TOP), None, None, Operation::Load).unwrap();
        [theme.notices, alone.notices().to_vec()]
    };
    assert_eq!(notices("^0.3.15", "^0.3.15"), [vec![], vec![]]);
    let [own, theirs] = notices("^0.3.10", "^0.3.9");
    let places = [
        Path::new(TOP).join(CHILD).join("templates/page.html"),
        Path::new(TOP).join("templates/index.html"),
    ];
    let told = [own, theirs];
    for ((told, place), host) in { told.iter().zip(places) }.zip(["^0.3.10", "^0.3.9"]) {
        let [notice] = told.as_slice() else {
            panic!("{told:?}");
        };
        assert_eq!(
            (notice.code, &notice.file),
            (NoticeCode::LaterValue, &place)
        );
        assert_eq!(
            notice.message,
            format!(
                "the template reads `discovery.head` at 1:6, which came with host interface 0.3.15, and the theme \
                 says that it works with `{host}`"
            )
        );
        assert!(
            notice.help.contains("`host_interface = \"^0.3.15\"`"),
            "{}",
            notice.help
        );
    }
}

#[test]
fn the_limits_of_one_theme_hold_for_the_two() {
    let filled = |package: Package, prefix: &str, count: usize| {
        (0..count).fold(package, |package, at| {
            package.with(&format!("assets/{prefix}{at}.css"), b"")
        })
    };
    let code = |found: Vec<(String, ProblemCode, String, u32)>| -> Vec<(String, ProblemCode)> {
        found
            .into_iter()
            .map(|(file, code, _, _)| (file, code))
            .collect()
    };
    let one = |code| vec![(CHILD.to_owned(), code)];
    // The parent has four files, of which the manifest is in the place of the child's.
    let theirs = filled(parent(""), "p", 996);
    assert!(joined(filled(child(""), "c", 1_000), theirs.clone()).is_ok());
    let more = told(filled(child(""), "c", 1_001), theirs);
    assert_eq!(code(more), one(ProblemCode::TooManyFiles));
    let large = vec![b' '; 8 << 20];
    let heavy = |package: Package, prefix: &str| {
        (0..4).fold(package, |package, at| {
            package.with(&format!("assets/{prefix}{at}.css"), &large)
        })
    };
    // A file in the place of another does not count twice.
    assert!(joined(heavy(child(""), "a"), heavy(parent(""), "a")).is_ok());
    let more = told(heavy(child(""), "a"), heavy(parent(""), "b"));
    assert_eq!(code(more), one(ProblemCode::TooLarge));
}

#[test]
fn offers_places_and_settings_have_their_limits_together() {
    let locations = |prefix: &str, count: usize| -> String {
        let all = (0..count)
            .map(|at| format!("[templates.locations.{prefix}{at}]\ndescription = \"x\"\n"));
        all.collect()
    };
    let theirs = parent(&locations("p", 10)).manifest_with("^0.3.9", "^0.3.11");
    let own = |count| child(&locations("c", count)).manifest_with("^0.3.10", "^0.3.11");
    let both = joined(own(6), theirs.clone()).unwrap();
    assert_eq!(both.said.locations.all().len(), 16);
    assert_eq!(
        told(own(7), theirs),
        [said(ProblemCode::InvalidValue, "templates.locations", 11)]
    );
    let regions = |prefix, count| locations(prefix, count).replace("locations", "regions");
    let theirs = parent(&regions("p", 10)).manifest_with("^0.3.9", "^0.3.12");
    let own = |count| child(&regions("c", count)).manifest_with("^0.3.10", "^0.3.12");
    let both = joined(own(6), theirs.clone()).unwrap();
    assert_eq!(both.said.regions.all().len(), 16);
    assert_eq!(
        told(own(7), theirs),
        [said(ProblemCode::InvalidValue, "templates.regions", 11)]
    );
    let offers = |prefix: &str, count: usize| -> String {
        let all = (0..count).map(|at| {
            format!("[templates.offers.{prefix}{at}]\nname = \"One\"\nkinds = [\"page\"]\n")
        });
        all.collect()
    };
    let templates = |package: Package, prefix: &str, count: usize| {
        (0..count).fold(package, |package, at| {
            package.with(&format!("templates/{prefix}{at}.html"), b"")
        })
    };
    let theirs = templates(parent(&offers("p", 30)), "p", 30);
    let own = |count| templates(child(&offers("c", count)), "c", count);
    assert!(joined(own(20), theirs.clone()).is_ok());
    assert_eq!(
        told(own(21), theirs),
        [said(ProblemCode::InvalidValue, "templates.offers", 11)]
    );
    let settings = |prefix: &str, count: usize, more: &str| -> String {
        let all = (0..count).map(|at| format!("[settings.{prefix}{at}]\ntype = \"text\"\n{more}"));
        let all: String = all.collect();
        format!("{all}[capabilities.read-settings]\nneed = \"optional\"\n")
    };
    let theirs = parent(&settings("p", 60, ""));
    assert!(joined(child(&settings("c", 40, "")), theirs.clone()).is_ok());
    let many = told(child(&settings("c", 41, "")), theirs);
    assert_eq!(many[0].1, ProblemCode::TooManySettings);
    let long = format!("default = \"{}\"\n", "x".repeat(900));
    let theirs = parent(&settings("p", 40, &long));
    let large = told(child(&settings("c", 40, &long)), theirs);
    assert_eq!(large[0].1, ProblemCode::SettingsTooLarge);
}

#[test]
fn what_changed_after_the_check_is_not_used() {
    let package = || child("").with("templates/a.html", b"a");
    let (shop, [own, _]) = checked([package(), parent("")], FakeTemplates::default());
    let folder = Path::new(TOP).join(CHILD);
    let read = |files: &FakePackageFiles, documents: &FakeConfigurationFiles| {
        Parts::read(files, documents, &folder, &own).map(|_| ())
    };
    assert_eq!(read(&shop.files, &shop.documents), Ok(()));
    for path in ["extension.toml", "templates/a.html"] {
        let files = signed(package()).add_to(FakePackageFiles::default(), &folder);
        let files = files.with_file(&folder.join(path), "changed");
        let error = read(&files, &shop.documents).unwrap_err();
        assert_eq!(error.code(), ProblemCode::ChangedFile, "{path}");
    }
    // Whoever reads the manifest does not understand it any more.
    let error = read(&shop.files, &FakeConfigurationFiles::default()).unwrap_err();
    assert!(matches!(error, CheckError::Refused(_)), "{error:?}");
}

#[test]
fn the_parent_is_known_before_anything_is_checked() {
    let named = |package: Package| {
        let files = package.add_to(FakePackageFiles::default(), &Path::new(TOP).join(CHILD));
        let documents = FakeConfigurationFiles::default().with_flat_documents();
        parent_of(&files, &documents, Path::new(TOP), &extension(CHILD))
    };
    assert_eq!(named(child("")), Some(extension(PLAIN)));
    assert_eq!(named(Package::theme(CHILD, "1.0.0")), None);
    assert_eq!(named(child("").without("extension.toml")), None);
    assert_eq!(named(child("").manifest_with("\"acme/plain\"", "1")), None);
    assert_eq!(named(child("").manifest_with("acme/plain", "plain")), None);
    let files = child("").add_to(FakePackageFiles::default(), &Path::new(TOP).join(CHILD));
    let none = FakeConfigurationFiles::default();
    assert_eq!(
        parent_of(&files, &none, Path::new(TOP), &extension(CHILD)),
        None
    );
}

/// What an author can override, and whose it is now (FR-030).
#[test]
fn every_part_is_listed_with_whose_it_is() {
    let setting = |name: &str| format!("[settings.{name}]\ntype = \"text\"\ndefault = \"x\"\n");
    let reads = "[capabilities.read-settings]\nneed = \"optional\"\n";
    let parent = parent(&(setting("accent") + &setting("motto") + reads))
        .with("templates/index.html", b"theirs")
        .with("templates/post.html", b"theirs");
    let own = format!("[defaults]\naccent = \"y\"\n{}{reads}", setting("extra"));
    let own = child(&own)
        .with("assets/new.css", b"")
        .with("templates/post.html", b"mine");
    let (shop, packages) = checked([own, parent], FakeTemplates::default());
    let [child, parent] = parts(&shop, &packages);
    let theme = inherit(&shop.templates, &child, &parent).unwrap();
    let parts = listed(&theme, &parent);
    let parts = parts
        .iter()
        .map(|part| (part.kind, part.name.as_str(), part.share.as_str()));
    let expected = [
        ("asset", "assets/css/site.css", "inherited"),
        ("asset", "assets/new.css", "added"),
        ("template", "templates/index.html", "inherited"),
        ("template", "templates/post.html", "overridden"),
        ("setting", "extra", "added"),
        ("setting", "accent", "overridden"),
        ("setting", "motto", "inherited"),
    ];
    assert_eq!(parts.collect::<Vec<_>>(), expected);
}

#[test]
fn files_of_the_parent_are_taken_whole_or_not_at_all() {
    let theirs = parent("").with("templates/parts/footer.html", b"foot");
    let (shop, packages) = checked([child(""), theirs], FakeTemplates::default());
    let [_, parent] = parts(&shop, &packages);
    let take = |files: &[&str]| {
        let files: Vec<_> = files.iter().map(|file| (*file).to_owned()).collect();
        taken(&shop.files, &parent, &files)
    };
    let footer = "templates/parts/footer.html";
    let taken_files = take(&[footer, "assets/css/site.css", footer]).unwrap();
    let sizes: Vec<_> = taken_files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.len()))
        .collect();
    assert_eq!(sizes, [("assets/css/site.css", 19), (footer, 4)]);
    for (file, closest) in [
        ("templates/part/foter.html", footer),
        ("site.css", "assets/css/site.css"),
        ("post", "templates/post.html"),
        ("module.wasm", "templates/post.html"),
    ] {
        let error = take(&[footer, file]).unwrap_err();
        let says =
            format!("the parent has no template or asset `{file}`; the closest is `{closest}`");
        assert_eq!(error.to_string(), says);
    }
    // The file went away after the check.
    let files = vec![footer.to_owned()];
    let gone = taken(&FakePackageFiles::default(), &parent, &files).unwrap_err();
    assert_eq!(
        gone.to_string(),
        "a file of the parent cannot be read any more"
    );
    assert_eq!(gone.reason(), "not-found");
    let problems = gone.into_problems().unwrap();
    assert_eq!(within(&all(&problems)[0]), format!("{PLAIN}/{footer}"));
    assert_eq!(
        TakeError::Unread(Invalid::new(Vec::new())).reason(),
        "unreadable"
    );
    let none = take(&["nothing"]).unwrap_err();
    assert_eq!(none.reason(), "not-in-parent");
    assert_eq!(none.into_problems(), None);
}

#[test]
fn a_parent_without_files_has_none_that_is_like_another() {
    let bare = parent("")
        .without("templates/post.html")
        .without("assets/css/site.css");
    let (shop, packages) = checked([child(""), bare], FakeTemplates::default());
    let [_, parent] = parts(&shop, &packages);
    let error = taken(&shop.files, &parent, &["a".to_owned()]).unwrap_err();
    assert_eq!(error.to_string(), "the parent has no template or asset `a`");
}
