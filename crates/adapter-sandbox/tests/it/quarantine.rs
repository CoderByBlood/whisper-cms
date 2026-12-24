//! An extension that always fails is left alone, and its neighbours do not notice
//! (specs/021-extension-sandbox-host US3, SC-003).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use adapter_sandbox::{MemoryStates, WasmSandbox};
use application::extensions::{
    Call, CheckPorts, InvokePorts, Invoked, LoadPorts, LoadedExtensions, invoke, load_installed,
};
use domain::extension::{Health, PluginOrder};
use domain::policy::{AdminIdentity, DisplayName, ExtensionId, IdentityName, PolicySet, Publisher};
use testkit::fakes::{
    FakeConfigurationFiles, FakeMetrics, FakeModuleReader, FakePackageFiles, FakeSignatures,
};
use testkit::git::Signer;
use testkit::packages::Package;

use crate::support::{PATIENT, module};

/// Always faults. It would not be loaded, so the test puts it in the place of a good one.
const FAULTY: &str = "(func $start unreachable)";

/// `acme/bad` and `acme/good`, loaded.
fn loaded(
    sandbox: &WasmSandbox,
) -> LoadedExtensions<<WasmSandbox as application::extensions::Sandbox>::Module> {
    let signer = Signer::new(1).unwrap();
    let files = ["acme/bad", "acme/good"];
    let files = files.iter().fold(FakePackageFiles::default(), |files, id| {
        let package = Package::plugin(id, "1.0.0").signed_for_fakes(signer.key());
        package.add_to(files, &Path::new("/x").join(id))
    });
    let name = |name: &str| IdentityName::new(name).unwrap();
    let administrator = domain::policy::RoleName::new("administrator").unwrap();
    let admin = AdminIdentity::new(
        name("ana"),
        DisplayName::new("Ana").unwrap(),
        [administrator].into(),
        false,
    );
    let acme = Publisher::new(name("acme"), vec![signer.key().clone()]).unwrap();
    let policy = PolicySet::new(
        application::policy::default_roles(),
        vec![admin],
        [].into(),
        [].into(),
        Vec::new(),
    )
    .and_then(|policy| policy.with_publishers(vec![acme]))
    .unwrap();
    let ports = LoadPorts {
        check: CheckPorts {
            files: &files,
            documents: &FakeConfigurationFiles::default().with_flat_documents(),
            verifier: &FakeSignatures,
            modules: &FakeModuleReader::default(),
            metrics: &FakeMetrics::default(),
            templates: &testkit::fakes::FakeTemplates::default(),
            settings: None,
        },
        sandbox,
    };
    load_installed(
        &ports,
        Path::new("/x"),
        &policy,
        (None, &PluginOrder::default()),
    )
    .without_templates()
}

#[test]
fn an_extension_that_always_fails_is_invoked_ten_times_in_an_hour_and_others_go_on() {
    use application::extensions::Sandbox;
    let sandbox = WasmSandbox::new(PATIENT);
    let found = loaded(&sandbox);
    let [mut bad, good] = <[_; 2]>::try_from(found.loaded).unwrap();
    assert_eq!(bad.id(), &ExtensionId::parse("acme/bad").unwrap());
    bad.module = sandbox.prepare(&module(FAULTY)).unwrap();
    bad.access = testkit::conformance::sandbox::log_access(true);
    let states = MemoryStates::default();
    let metrics = FakeMetrics::default();
    let ports = InvokePorts {
        sandbox: &sandbox,
        states: &states,
        metrics: &metrics,
    };
    let failed = AtomicUsize::new(0);
    // Every second of an hour, on several threads at once.
    for second in 0..3_600 {
        let now = Duration::from_secs(second);
        if second % 200 == 0 {
            thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| {
                        let result = invoke(&ports, &good, &Call::start(&PATIENT), now);
                        assert_eq!(result, Invoked::Completed);
                        if let Invoked::Failed(_) =
                            invoke(&ports, &bad, &Call::start(&PATIENT), now)
                        {
                            failed.fetch_add(1, Ordering::SeqCst);
                        }
                    });
                }
            });
        }
        if let Invoked::Failed(_) = invoke(&ports, &bad, &Call::start(&PATIENT), now) {
            failed.fetch_add(1, Ordering::SeqCst);
        }
    }
    let failed = failed.into_inner();
    assert!((Health::FAILURES..=11).contains(&failed), "{failed}");
}
