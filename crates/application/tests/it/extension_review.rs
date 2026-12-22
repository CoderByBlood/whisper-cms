//! What a policy and the installed packages say about each other
//! (specs/021-extension-sandbox-host FR-013, FR-024, FR-025).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::HashSet;
use std::path::Path;

use application::configuration::ProblemCode;
use application::extensions::{Notice, NoticeCode, check_installed, grant_advice, review_grants};
use domain::extension::{
    Capability, ExtensionKind, ExtensionVersion, HostRequirement, Manifest, Need,
};
use domain::policy::{Grants, PolicySet};
use domain::proposal::ScriptSources;
use testkit::fakes::FakePackageFiles;
use testkit::packages::Package;

use crate::support::packages::{Shop, extension, granting, signed};

const TOP: &str = "/site/extensions";

/// The codes of the problems and the notices, with a file and the notice itself, that `packages` give
/// with `policy`.
fn review(packages: &[Package], policy: &PolicySet) -> (Vec<ProblemCode>, Vec<Notice>) {
    let ids = ["acme/a", "acme/b", "acme/c"];
    let files = ids.iter().zip(packages);
    let files = files.fold(FakePackageFiles::default(), |files, (id, package)| {
        signed(package.clone()).add_to(files, &Path::new(TOP).join(id))
    });
    let shop = Shop::new(files);
    let installed = check_installed(&shop.ports(), Path::new(TOP), Some(policy));
    let (problems, notices) = review_grants(&installed, Path::new(TOP), policy);
    for problem in &problems {
        assert!(problem.file.ends_with("extension.toml"));
        assert!(
            problem
                .help
                .iter()
                .any(|help| help.contains("[grants.\"acme/"))
        );
    }
    (problems.iter().map(|one| one.code).collect(), notices)
}

/// The manifest of `acme/a`, which requests `capabilities`, and scripts from `sources`.
fn requesting(capabilities: &[(Capability, Need)], sources: &[&str]) -> Manifest {
    let mut manifest = Manifest::new(
        extension("acme/a"),
        ExtensionVersion::parse("1.0.0").unwrap(),
        ExtensionKind::Plugin,
        HostRequirement::parse("^0.3").unwrap(),
    )
    .unwrap();
    manifest.capabilities = capabilities.iter().copied().collect();
    manifest.scripts = ScriptSources::new(sources).unwrap();
    manifest
}

fn plugin(id: &str) -> Package {
    Package::plugin(id, "1.0.0")
}

fn asking(id: &str, need: Need) -> Package {
    plugin(id).requesting(Capability::Log, need)
}

#[test]
fn what_is_requested_and_granted_gives_nothing_to_say() {
    let policy = granting(&["acme/a", "acme/b"]);
    let packages = [
        asking("acme/a", Need::Required),
        asking("acme/b", Need::Optional),
        plugin("acme/c"),
    ];
    assert_eq!(review(&packages, &policy), (vec![], vec![]));
}

#[test]
fn a_required_request_without_a_grant_is_a_problem_and_an_optional_one_a_notice() {
    let packages = [
        asking("acme/a", Need::Required),
        asking("acme/b", Need::Optional),
    ];
    let (problems, notices) = review(&packages, &granting(&[]));
    assert_eq!(problems, [ProblemCode::CapabilityNotGranted]);
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].code, NoticeCode::OptionalNotGranted);
    assert!(notices[0].message.contains("`acme/b`"));
    assert!(notices[0].message.contains("write lines to the site's log"));
    assert!(notices[0].help.contains("[grants.\"acme/b\"]"));
    assert!(notices[0].file.ends_with("extension.toml"));
}

#[test]
fn grants_that_nobody_needs_are_told_of() {
    // `acme/b` is there, but not a good package: its grant is not for nothing.
    let packages = [plugin("acme/a"), plugin("acme/wrong")];
    let policy = granting(&["acme/a", "acme/b", "acme/gone"]);
    let (problems, notices) = review(&packages, &policy);
    assert_eq!(problems, []);
    let found: Vec<_> = notices.iter().map(|one| one.code).collect();
    assert_eq!(
        found,
        [NoticeCode::NeedlessGrant, NoticeCode::GrantWithoutExtension]
    );
    assert!(notices[0].message.contains("`acme/a`"));
    assert!(notices[1].message.contains("`acme/gone`"));
    assert_eq!(notices[1].file, Path::new(TOP));
}

#[test]
fn each_kind_of_notice_has_a_name_of_its_own() {
    let names: HashSet<_> = NoticeCode::ALL.iter().map(ToString::to_string).collect();
    assert_eq!(names.len(), NoticeCode::ALL.len());
    assert!(names.contains("needless-grant"));
}

#[test]
fn the_lines_grant_everything_and_say_what_can_be_left_out() {
    let lines = |policy: &PolicySet, need| {
        grant_advice(policy, &requesting(&[(Capability::Log, need)], &[]))
    };
    assert_eq!(lines(&granting(&["acme/a"]), Need::Required), None);
    assert_eq!(grant_advice(&granting(&[]), &requesting(&[], &[])), None);
    let required = lines(&granting(&[]), Need::Required).unwrap().to_string();
    assert!(!required.contains("optional"));
    let optional = lines(&granting(&["acme/b"]), Need::Optional)
        .unwrap()
        .to_string();
    assert_eq!(
        optional,
        "add this to policy/grants.toml and commit it:\n\n\
         # `log` is optional: the extension also runs without it.\n\
         [grants.\"acme/a\"]\ncapabilities = [\"log\"]"
    );
}

/// specs/022-event-bus-phases US4: `observe-requests` is granted as `log` is, and an optional one
/// says what the extension does without.
#[test]
fn observe_requests_is_reviewed_and_granted_as_any_capability() {
    let observing = |id: &str, need| plugin(id).requesting(Capability::ObserveRequests, need);
    let packages = [
        observing("acme/a", Need::Required),
        observing("acme/b", Need::Optional),
    ];
    let (problems, notices) = review(&packages, &granting(&[]));
    assert_eq!(problems, [ProblemCode::CapabilityNotGranted]);
    assert_eq!(notices.len(), 1);
    assert!(notices[0].message.contains("method, path, query"));
    let requests = [
        (Capability::Log, Need::Required),
        (Capability::ObserveRequests, Need::Optional),
    ];
    let lines = grant_advice(&granting(&["acme/b"]), &requesting(&requests, &[])).unwrap();
    assert_eq!(
        lines.to_string(),
        "add this to policy/grants.toml and commit it:\n\n\
         # `observe-requests` is optional: the extension also runs without it.\n\
         [grants.\"acme/a\"]\ncapabilities = [\"log\", \"observe-requests\"]"
    );
}

/// specs/026-plugin-response-proposals contracts/configuration.md: the lines name the addresses that
/// the site grants already, else those that the plugin asks for, and say so when it asks for none.
#[test]
fn the_lines_that_grant_scripts_name_their_addresses() {
    let requests = [
        (Capability::AddScripts, Need::Optional),
        (Capability::Log, Need::Required),
        (Capability::ProposeResponses, Need::Required),
    ];
    let lines = |policy: &PolicySet, wanted: &[&str]| {
        let advice = grant_advice(policy, &requesting(&requests, wanted)).unwrap();
        advice
            .lines
            .split_once("capabilities = ")
            .unwrap()
            .1
            .to_owned()
    };
    let all = "[\"add-scripts\", \"log\", \"propose-responses\"]\n";
    let wanted = ["https://a.example/js/", "https://b.example/s.js"];
    assert_eq!(
        lines(&granting(&[]), &wanted),
        format!("{all}scripts = [\"https://a.example/js/\", \"https://b.example/s.js\"]")
    );
    let open = lines(&granting(&[]), &[]);
    assert!(
        open.starts_with(&format!("{all}# Name the addresses")),
        "{open}"
    );
    assert!(open.ends_with("\nscripts = []"), "{open}");
    let some = Grants::with_scripts(
        extension("acme/a"),
        vec![Capability::AddScripts, Capability::ProposeResponses],
        ScriptSources::new(&["https://own.example/"]).unwrap(),
    );
    let some = granting(&[]).with_grants(vec![some.unwrap()]).unwrap();
    assert_eq!(
        lines(&some, &wanted),
        format!("{all}scripts = [\"https://own.example/\"]")
    );
}
