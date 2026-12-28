//! Loading a child theme with its parent (specs/033-child-themes FR-015, FR-020, research R3, R9).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::configuration::ProblemCode;
use application::extensions::{
    Invocation, LoadPorts, LoadedChild, LoadedExtension, LoadedExtensions, check_installed,
    load_installed,
};
use application::serving::dropped;
use application::themes::{ActiveTheme, NotShown, check_site};
use domain::configuration::BaseAddress;
use domain::extension::{Capability, Ending, ModuleShape, PluginOrder};
use domain::policy::{Grants, PolicySet};
use domain::template::Value;
use testkit::fakes::{FakePackageFiles, FakeSandbox};
use testkit::packages::{Package, modules};

use crate::child_theme::{CHILD, PLAIN, child, parent};
use crate::support::packages::{Shop, all, extension, module, policy, signed};
use crate::support::settings::{Site, environment, with};

const TOP: &str = "/site/extensions";
/// A setting that a template can show, and the wish to read it.
const ACCENT: &str = "[settings.accent]\ntype = \"text\"\ndefault = \"blue\"\n[capabilities.read-settings]\nneed = \"optional\"\n";

/// Everything that a server for `production` reads.
struct Server {
    shop: Shop,
    site: Site,
    policy: PolicySet,
    sandbox: FakeSandbox,
}

/// A server with `packages`, each at the place of its id and with a module of its own unless it has none,
/// and these settings `files`.
fn server(packages: &[(&str, Package)], files: &[(&str, &str)]) -> Server {
    let folders = packages.iter();
    let folders = folders.fold(FakePackageFiles::default(), |files, (id, package)| {
        let is_child = package.text("extension.toml").contains("[parent]");
        let package = package.clone();
        let package = if is_child {
            package
        } else {
            package.with("module.wasm", &module(id))
        };
        signed(package).add_to(files, &Path::new(TOP).join(id))
    });
    let mut shop = Shop::new(with(folders, files));
    shop.modules = packages.iter().fold(shop.modules, |modules, (id, one)| {
        let theme = one.text("extension.toml").contains("\"theme\"");
        let shape = if theme {
            modules::answering_shape()
        } else {
            ModuleShape::default()
        };
        modules.shaping(&module(id), shape)
    });
    let grants = packages.iter().map(|(id, _)| {
        let capabilities = vec![Capability::ReadSettings];
        Grants::new(extension(id), capabilities).unwrap()
    });
    let policy = policy(&[("acme", &[1])]).with_grants(grants.collect());
    Server {
        shop,
        site: Site::new(&["production", "staging"]),
        policy: policy.unwrap(),
        sandbox: FakeSandbox::default(),
    }
}

impl Server {
    fn load(&self) -> LoadedExtensions<Vec<u8>> {
        let mut check = self.shop.ports();
        check.settings = Some(self.site.settings());
        let ports = LoadPorts {
            check,
            sandbox: &self.sandbox,
        };
        let order = PluginOrder::default();
        let theme = extension(CHILD);
        load_installed(&ports, Path::new(TOP), &self.policy, (Some(&theme), &order))
            .without_templates()
    }
}

/// What `found` refuses, with the reason and the setting of the first problem.
fn refused(found: &LoadedExtensions<Vec<u8>>) -> Vec<(&str, ProblemCode, String)> {
    let refused = found.refused.iter().map(|one| {
        let first = all(&one.problems).into_iter().next();
        let setting = first.and_then(|first| first.setting.clone());
        (&*one.place, one.reason, setting.unwrap_or_default())
    });
    refused.collect()
}

/// The names of the extensions that are loaded, and of those that are only installed.
fn names(found: &LoadedExtensions<Vec<u8>>) -> [Vec<String>; 2] {
    let loaded = found.loaded.iter().map(|one| one.id().to_string());
    let installed = found.installed.iter();
    let installed = installed.map(|one| one.manifest().id().to_string());
    [loaded.collect(), installed.collect()]
}

#[test]
fn only_the_pair_that_shows_the_site_is_made_one_and_only_its_code_runs() {
    let other = |id: &str| (Package::child(id, "1.0.0", (PLAIN, "^1")), id.to_owned());
    // Before and after the parent in the order of names, and one that would not fit.
    let (early, late) = (other("acme/aaa"), other("acme/zzz"));
    let odd = Package::child("acme/odd", "1.0.0", (PLAIN, "^9"));
    let server = server(
        &[
            (&early.1, early.0),
            (CHILD, child("")),
            ("acme/odd", odd),
            (PLAIN, parent("")),
            ("acme/plugin", Package::plugin("acme/plugin", "1.0.0")),
            ("acme/spare", Package::theme("acme/spare", "1.0.0")),
            (&late.1, late.0),
        ],
        &[],
    );
    let found = server.load();
    assert_eq!(refused(&found), []);
    assert_eq!(
        names(&found),
        [
            vec![PLAIN, "acme/plugin"],
            vec!["acme/aaa", "acme/odd", "acme/spare", "acme/zzz"]
        ]
    );
    let LoadedChild { package, theme, .. } = found.child.as_ref().unwrap();
    assert_eq!(package.manifest().id(), &extension(CHILD));
    assert_eq!(theme.code.0, extension(PLAIN));
    let mut run: Vec<_> = server.sandbox.runs().into_iter().map(|run| run.0).collect();
    run.sort();
    let mut expected = [module(PLAIN), module("acme/plugin")];
    expected.sort();
    assert_eq!(run, expected);
    // The engine compiled the pair, and the spare theme.
    assert_eq!(server.shop.templates.compiled().len(), 3);
    assert_eq!(
        found.showing(&extension(CHILD)).map(LoadedExtension::id),
        Some(&extension(PLAIN))
    );
    assert_eq!(found.showing(&extension("acme/spare")), None);
    assert_eq!(NotShown::at_start(&extension(CHILD), &found), None);
}

#[test]
fn the_fingerprint_tells_what_shows_the_site() {
    let print = |child: Package, parent: Package, files: &[(&str, &str)]| {
        let found = server(&[(CHILD, child), (PLAIN, parent)], files).load();
        assert_eq!(refused(&found), []);
        found.fingerprint()
    };
    let own = || child(ACCENT);
    let first = print(own(), parent(""), &[]);
    assert_eq!(print(own(), parent(""), &[]), first);
    let asset = |package: Package| package.with("assets/a.css", b"a");
    assert_ne!(print(asset(own()), parent(""), &[]), first);
    assert_ne!(print(own(), asset(parent("")), &[]), first);
    let settings = "schema = 1\n[settings]\naccent = \"red\"\n";
    let set = [("acme/harbour/settings.toml", settings)];
    assert_ne!(print(own(), parent(""), &set), first);
    assert_eq!(server(&[], &[]).load(), LoadedExtensions::default());
}

#[test]
fn a_parent_that_cannot_be_used_keeps_the_child_from_being_shown() {
    let place = format!("extensions/{CHILD}");
    let under = format!("extensions/{PLAIN}");
    let host = |package: Package| package.manifest_with("\"^0.3.9\"", "\"^9\"");
    let needing = "[capabilities.log]\nneed = \"required\"\n";
    let cases = [
        (None, ProblemCode::ParentNotInstalled, None),
        (
            Some(host(parent(""))),
            ProblemCode::ParentRefused,
            Some(ProblemCode::IncompatibleHost),
        ),
        (
            Some(parent(needing)),
            ProblemCode::ParentRefused,
            Some(ProblemCode::CapabilityNotGranted),
        ),
        (
            Some(parent("").manifest_with("1.2.3", "2.0.0")),
            ProblemCode::ParentVersion,
            None,
        ),
        (
            Some(Package::child(PLAIN, "1.2.3", ("acme/grand", "^1"))),
            ProblemCode::ParentHasParent,
            None,
        ),
        (
            Some(Package::plugin(PLAIN, "1.2.3")),
            ProblemCode::ParentNotATheme,
            None,
        ),
    ];
    for (parent, code, its_own) in cases {
        let plugin = parent.as_ref().is_some_and(|one| {
            let text = one.text("extension.toml");
            text.contains("kind = \"plugin\"")
        });
        let mut packages = vec![(CHILD, child(""))];
        packages.extend(parent.map(|parent| (PLAIN, parent)));
        let server = server(&packages, &[]);
        let found = server.load();
        let codes: Vec<_> = refused(&found)
            .into_iter()
            .map(|(place, code, _)| (place.to_owned(), code))
            .collect();
        let mut expected = vec![(place.clone(), code)];
        expected.extend(its_own.map(|code| (under.clone(), code)));
        assert_eq!(codes, expected);
        assert_eq!(found.child, None);
        // A plugin handles its events whoever names it. Nothing else runs.
        assert_eq!(server.sandbox.runs().len(), usize::from(plugin), "{code}");
        assert_eq!(found.loaded.len(), usize::from(plugin), "{code}");
        let theme = extension(CHILD);
        assert_eq!(NotShown::at_start(&theme, &found), Some(NotShown::Refused));
        // The check before a commit tells the same, with the parent.
        let top = Path::new(TOP);
        let installed = check_installed(&server.shop.ports(), top, Some(&server.policy));
        let (problem, _) = check_site(Path::new("site.toml"), Some(&theme), &installed);
        if its_own != Some(ProblemCode::CapabilityNotGranted) {
            let problem = problem.unwrap();
            assert_eq!(problem.code, ProblemCode::ThemeRefused, "{code}");
            assert!(problem.message.contains(PLAIN), "{}", problem.message);
        }
    }
}

#[test]
fn a_parent_whose_code_does_not_start_is_told_at_both() {
    let packages = [(CHILD, child("")), (PLAIN, parent(""))];
    let mut server = server(&packages, &[]);
    let ended = Invocation::ended(Ending::OutOfWork);
    server.sandbox = FakeSandbox::default().running(&module(PLAIN), [ended]);
    let found = server.load();
    assert_eq!(
        refused(&found),
        [
            (
                "extensions/acme/harbour",
                ProblemCode::ParentRefused,
                "parent.id".to_owned()
            ),
            (
                "extensions/acme/plain",
                ProblemCode::FailedStart,
                String::new()
            ),
        ]
    );
    assert_eq!(names(&found), [Vec::<String>::new(), Vec::new()]);
}

#[test]
fn a_child_that_is_refused_itself_leaves_its_parent_installed() {
    let needing =
        "[capabilities.read-settings]\nneed = \"required\"\n[settings.accent]\ntype = \"text\"\n";
    let mut server = server(&[(CHILD, child(needing)), (PLAIN, parent(""))], &[]);
    server.policy = policy(&[("acme", &[1])]);
    let found = server.load();
    let [(place, code, _)] = refused(&found).try_into().unwrap();
    assert_eq!(
        (place, code),
        ("extensions/acme/harbour", ProblemCode::CapabilityNotGranted)
    );
    assert_eq!(names(&found), [vec![], vec![PLAIN.to_owned()]]);
    // So does one that fails a check of its own.
    let broken = child("").with("module.wasm", b"code");
    let server = self::server(&[(CHILD, broken), (PLAIN, parent(""))], &[]);
    let found = server.load();
    assert_eq!(refused(&found).len(), 1);
    assert_eq!(names(&found), [vec![], vec![PLAIN.to_owned()]]);
    assert_eq!(server.sandbox.runs(), []);
}

#[test]
fn what_changes_between_the_check_and_the_use_is_refused() {
    let own = child("").with("templates/a.html", b"a");
    let mut server = server(&[(CHILD, own), (PLAIN, parent(""))], &[]);
    let path = Path::new(TOP).join(CHILD).join("templates/a.html");
    let files = std::mem::take(&mut server.shop.files);
    server.shop.files = files.changing(&path, "changed");
    let found = server.load();
    let [(place, code, _)] = refused(&found).try_into().unwrap();
    assert_eq!(place, "extensions/acme/harbour");
    assert_eq!(code, ProblemCode::ChangedFile);
}

/// The parent is read once more too.
#[test]
fn what_changes_in_the_parent_after_its_check_is_refused_at_the_child() {
    let changing = || {
        let mut server = server(&[(CHILD, child("")), (PLAIN, parent(""))], &[]);
        let path = Path::new(TOP).join(PLAIN).join("templates/post.html");
        let files = std::mem::take(&mut server.shop.files);
        server.shop.files = files.changing(&path, "changed");
        server
    };
    let found = changing().load();
    let [(place, code, _)] = refused(&found).try_into().unwrap();
    assert_eq!(place, "extensions/acme/harbour");
    assert_eq!(code, ProblemCode::ChangedFile);
    let server = changing();
    let top = Path::new(TOP);
    let found = check_installed(&server.shop.ports(), top, Some(&server.policy));
    let [refused] = found.refused.try_into().unwrap();
    assert_eq!(refused.place, "extensions/acme/harbour");
    assert_eq!(refused.reason, ProblemCode::ChangedFile);
}

#[test]
fn a_default_of_the_child_counts_unless_the_site_says_otherwise() {
    let own = child("[defaults]\naccent = \"green\"\n");
    let accent = |files: &[(&str, &str)]| {
        let found = server(&[(CHILD, own.clone()), (PLAIN, parent(ACCENT))], files).load();
        assert_eq!(refused(&found), []);
        let theme = found.showing(&extension(CHILD)).unwrap();
        let settings = theme.access.settings().unwrap().json().clone();
        let sources = theme.sources.settings(&environment("staging"));
        (settings, sources.unwrap().json().clone())
    };
    let is = |value: &str| format!("{{\"accent\":\"{value}\"}}");
    assert_eq!(accent(&[]), (is("green"), is("green")));
    let text = |value: &str| format!("schema = 1\n[settings]\naccent = \"{value}\"\n");
    let (shared, one) = (text("red"), text("pink"));
    let files = [("acme/plain/settings.toml", &*shared)];
    assert_eq!(accent(&files), (is("red"), is("red")));
    let files = [files[0], ("acme/plain/settings.production.toml", &one)];
    assert_eq!(accent(&files), (is("pink"), is("red")));
}

#[test]
fn a_setting_that_the_child_requires_is_told_when_it_is_missing() {
    let own = child(&ACCENT.replace("default = \"blue\"", "required = true"));
    let found = server(&[(CHILD, own), (PLAIN, parent(""))], &[]).load();
    let [(place, code, _)] = refused(&found).try_into().unwrap();
    assert_eq!(
        (place, code),
        ("extensions/acme/harbour", ProblemCode::MissingSetting)
    );
    assert_eq!(names(&found), [vec![], vec![PLAIN.to_owned()]]);
}

/// FR-016, SC-008.
#[test]
fn every_installed_child_is_checked_with_its_parent() {
    let second = Package::child("acme/second", "1.0.0", (PLAIN, "^9"));
    let server = server(
        &[
            (CHILD, child("")),
            (PLAIN, parent("")),
            ("acme/second", second),
        ],
        &[],
    );
    let top = Path::new(TOP);
    let installed = check_installed(&server.shop.ports(), top, Some(&server.policy));
    let children: Vec<_> = installed.children.iter().map(|one| &one.child.0).collect();
    assert_eq!(children, [&extension(CHILD)]);
    let [refused] = installed.refused.try_into().unwrap();
    assert_eq!(refused.place, "extensions/acme/second");
    assert_eq!(refused.reason, ProblemCode::ParentVersion);
    assert_eq!(refused.parent, Some(extension(PLAIN)));
    assert_eq!((installed.loaded.len(), installed.settings.len()), (2, 2));
}

#[test]
fn templates_see_the_settings_of_both() {
    let mine = ACCENT.replace("accent", "mine");
    let base = BaseAddress::parse("https://example.org/").unwrap();
    let settings = |own: &str, theirs: &str| {
        let packages = [(CHILD, child(own)), (PLAIN, parent(theirs))];
        let mut found = server(&packages, &[]).load();
        let theme = ActiveTheme::of(&mut found, &extension(CHILD), &base).unwrap();
        theme.settings().cloned()
    };
    let has = |names: &[&str]| {
        let fields = names.iter().map(|name| (*name, Value::text("blue")));
        Some(Value::fields(fields))
    };
    assert_eq!(settings(&mine, ACCENT), has(&["accent", "mine"]));
    assert_eq!(settings(&mine, ""), has(&["mine"]));
    assert_eq!(settings("", ACCENT), has(&["accent"]));
    assert_eq!(settings("", ""), None);
    // The child may not read its own, so its templates do not see them either.
    let mut alone = server(&[(CHILD, child(&mine)), (PLAIN, parent(ACCENT))], &[]);
    let grants = Grants::new(extension(PLAIN), vec![Capability::ReadSettings]).unwrap();
    let trusting = policy(&[("acme", &[1])]);
    alone.policy = trusting.with_grants([grants].into()).unwrap();
    let theme = ActiveTheme::of(&mut alone.load(), &extension(CHILD), &base).unwrap();
    assert_eq!(theme.settings().cloned(), has(&["accent"]));
}

/// FR-014: what a parent requires can come from its child, while that child shows the site.
#[test]
fn a_child_can_give_what_its_parent_requires_only_while_it_shows_the_site() {
    let needs = ACCENT.replace("default = \"blue\"", "required = true");
    let other = Package::child("acme/second", "1.0.0", (PLAIN, "^1"));
    let green = "[defaults]\naccent = \"green\"\n";
    let load = |own: &str, second: &str| {
        let packages = [
            (CHILD, child(own)),
            (PLAIN, parent(&needs)),
            ("acme/second", other.clone().stating(second)),
        ];
        server(&packages, &[]).load()
    };
    let found = load(green, "");
    assert_eq!(refused(&found), []);
    let theme = found.showing(&extension(CHILD)).unwrap();
    let settings = theme.access.settings().unwrap().json();
    assert_eq!(settings, r#"{"accent":"green"}"#);
    // The one that does not show the site gives nothing.
    let found = load("", green);
    let first = &refused(&found)[..];
    let missing = |(place, code, setting): &(&str, ProblemCode, String)| {
        *place == "extensions/acme/plain"
            && *code == ProblemCode::MissingSetting
            && setting.contains("accent")
    };
    assert!(first.iter().any(missing), "{first:?}");
    assert!(found.showing(&extension(CHILD)).is_none());
}

/// Dates are in UTC here as everywhere.
#[test]
fn a_date_of_a_child_is_in_utc() {
    let opens = ACCENT
        .replace("accent", "opens")
        .replace("\"text\"", "\"date\"")
        .replace("default = \"blue\"\n", "");
    let load = |moment: &str| {
        let own = child(&format!("[defaults]\nopens = {moment}\n"));
        let found = server(&[(CHILD, own), (PLAIN, parent(&opens))], &[]).load();
        let told = refused(&found).into_iter();
        let told: Vec<_> = told.map(|(place, _, at)| (place.to_owned(), at)).collect();
        told
    };
    assert_eq!(load("2026-03-28T08:00:00Z"), []);
    let place = "extensions/acme/harbour".to_owned();
    let wrong = [(place, "defaults.opens".to_owned())];
    assert_eq!(load("2026-03-28T08:00:00+02:00"), wrong);
}

/// A child is no way to have a site run what it does not trust.
#[test]
fn a_parent_of_a_publisher_that_the_site_does_not_trust_is_not_used() {
    let own = Package::child(CHILD, "0.1.0", ("evil/plain", "^1"));
    let theirs = Package::theme("evil/plain", "1.2.3");
    let found = server(&[(CHILD, own), ("evil/plain", theirs)], &[]).load();
    let told = refused(&found).into_iter();
    let told: Vec<_> = told.map(|(place, code, _)| (place, code)).collect();
    assert_eq!(
        told,
        [
            ("extensions/acme/harbour", ProblemCode::ParentRefused),
            ("extensions/evil/plain", ProblemCode::UnknownPublisher),
        ]
    );
    assert_eq!(names(&found), [Vec::<String>::new(), vec![]]);
}

/// A child goes with a parent that a commit withdraws, and so does one that loses its own right. A parent with a fault
/// takes nothing away (specs/040-blue-green-swaps FR-028).
#[test]
fn a_child_goes_with_a_parent_that_is_withdrawn() {
    let needing = "[capabilities.read-settings]\nneed = \"required\"\n[settings.accent]\ntype = \"text\"\ndefault = \"blue\"\n";
    let rights = |ids: &[&str]| {
        let grants = ids.iter().map(|id| {
            let read = vec![Capability::ReadSettings];
            Grants::new(extension(id), read).unwrap()
        });
        let policy = policy(&[("acme", &[1])]).with_grants(grants.collect());
        policy.unwrap()
    };
    let with = |policy: PolicySet, ending: Option<Ending>| {
        let packages = [
            (CHILD, child(needing)),
            (PLAIN, parent(&needing.replace("accent", "width"))),
        ];
        let mut server = server(&packages, &[]);
        server.policy = policy;
        if let Some(ending) = ending {
            let answers = [Invocation::ended(ending)];
            server.sandbox = FakeSandbox::default().running(&module(PLAIN), answers);
        }
        (server.load(), server.policy)
    };
    let (old, _) = with(rights(&[CHILD, PLAIN]), None);
    assert!(old.child.is_some() && old.refused.is_empty(), "{old:?}");
    let count = |(new, policy): (LoadedExtensions<Vec<u8>>, PolicySet)| {
        let found = dropped(&old, (&new, &policy));
        let gone = found.withdraws(&extension(CHILD));
        (found.withdrawn.len(), found.failed.len(), gone)
    };
    assert_eq!(count(with(rights(&[CHILD]), None)), (2, 0, true));
    assert_eq!(count(with(rights(&[PLAIN]), None)), (1, 0, true));
    let broken = Some(Ending::OutOfWork);
    assert_eq!(count(with(rights(&[CHILD, PLAIN]), broken)), (0, 2, false));
}
