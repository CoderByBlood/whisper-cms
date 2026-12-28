//! Process tests of `whisper extension install`
//! (specs/020-extension-packages/contracts/whisper-cli.md, US1).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::thread::sleep;
use std::time::Duration;

use adapter_config::{PackageFolder, TomlFiles};
use adapter_git::GixRepositories;
use adapter_policy::CedarEngine;
use adapter_signing::SshSignatures;
use adapter_wasm::WasmModules;
use application::extensions::{
    CheckPorts, InstallError, Installation, PackagePlace, install_package,
};
use application::repository::SiteRepositories;
use domain::extension::{Capability, Need};
use domain::repository::RepositoryPath;
use testkit::fakes::FakeMetrics;
use testkit::git::{Git, Signer};
use testkit::packages::Package;

use crate::extensions::{Shop, acme, contents, gallery, publishers};
use crate::process::{command, to_be_killed};
use crate::site_repository::{ONE, Site, assert_status};

const SITE: [&str; 2] = ["--site", "site/repository"];

/// `install folder args --site site/repository`.
fn install<'a>(folder: &'a str, args: &[&'a str]) -> Vec<&'a str> {
    [&["install", folder], args, &SITE].concat()
}

/// Asserts that `package` is at `folder`, file for file.
fn assert_is(folder: &Path, package: &Package) {
    let copy = tempfile::tempdir().unwrap();
    package.write(copy.path()).unwrap();
    let relative = |top: &Path| {
        let all = contents(top).into_iter();
        all.map(|(path, bytes)| (path.strip_prefix(top).unwrap().to_path_buf(), bytes))
            .collect::<Vec<_>>()
    };
    assert_eq!(relative(folder), relative(copy.path()));
}

#[test]
fn a_package_is_installed_replaced_and_left_alone() {
    let shop = Shop::new();
    let (first, second) = (gallery("1.2.0"), gallery("1.3.0"));
    let folder = shop.offer("gallery", &first);
    let signer = acme().key().fingerprint().to_string();
    let rest = |shop: &Shop| {
        format!(
            "in        {}\nIt takes effect once it is committed and a server starts with that \
             commit.\nA signature says who made an extension, not that it is safe.\n\
             routes\n  GET fallback\n",
            Shop::shown(&shop.installed())
        )
    };
    let (report, errors) = shop.run(&install(&folder, &[]), 0);
    assert_eq!(errors, "");
    let line = format!("installed acme/gallery 1.2.0, a theme by acme, signed by {signer}\n");
    assert_eq!(report, line + &rest(&shop));
    assert_is(&shop.installed(), &first);

    let before = contents(&shop.site());
    for args in [&[][..], &["--replace"]] {
        let (report, _) = shop.run(&install(&folder, args), 0);
        let same = "acme/gallery 1.2.0 is already installed; nothing was changed\n\
                    routes\n  GET fallback\n";
        assert_eq!(report, same);
    }
    assert_eq!(
        shop.report(&install(&folder, &[]), 0)["outcome"],
        "unchanged"
    );

    let folder = shop.offer("gallery", &second);
    let (_, errors) = shop.run(&install(&folder, &[]), 65);
    assert_eq!(
        errors,
        "error: acme/gallery 1.2.0 is installed; to install 1.3.0 in its place, add --replace\n"
    );
    let report = shop.report(&install(&folder, &[]), 65);
    assert_eq!(report["reason"], "already-installed");
    assert_eq!(contents(&shop.site()), before);

    let (report, _) = shop.run(&install(&folder, &["--replace"]), 0);
    let line =
        format!("replaced acme/gallery 1.2.0 with 1.3.0, a theme by acme, signed by {signer}\n");
    assert_eq!(report, line + &rest(&shop));
    assert_is(&shop.installed(), &second);

    // What is damaged has no version that is known.
    fs::write(shop.installed().join("module.wasm"), "").unwrap();
    let (report, _) = shop.run(&install(&folder, &["--replace"]), 0);
    assert!(report.starts_with("replaced acme/gallery (damaged) with 1.3.0, "));
    let folder = shop.offer("gallery", &first);
    let report = shop.report(&install(&folder, &["--replace"]), 0);
    assert_eq!(report["outcome"], "replaced");
    assert_eq!(report["replaced_version"], "1.3.0");
    assert_eq!(report["recovered"], false);
    assert_eq!(report["path"], Shop::shown(&shop.installed()));
    assert_eq!(report["extension"]["trusted"], true);
}

/// specs/021-extension-sandbox-host FR-024.
#[test]
fn what_is_not_granted_is_told_and_keeps_nothing_from_being_installed() {
    let shop = Shop::new();
    let package = Package::plugin("acme/gallery", "1.0.0")
        .requesting(Capability::Log, Need::Required)
        .signed(&acme())
        .unwrap();
    let folder = shop.offer("gallery", &package);
    for first in ["installed acme/gallery", "acme/gallery 1.0.0 is already"] {
        let (report, errors) = shop.run(&install(&folder, &[]), 0);
        assert!(report.starts_with(first), "{report}");
        let end = "site's log  not granted\nTo grant them, add this to policy/grants.toml and \
                   commit it:\n  schema = 1\n  kind = \"grants\"\n\n  [grants.\"acme/gallery\"]\n  \
                   capabilities = [\"log\"]\n";
        assert!(report.ends_with(end), "{report}");
        assert_eq!(errors, "");
    }
    let report = shop.report(&install(&folder, &[]), 0);
    assert_eq!(report["extension"]["capabilities"][0]["granted"], false);
    assert!(!shop.site().join("policy/grants.toml").exists());
}

/// specs/022-event-bus-phases contracts/whisper-cli.md: what an installed plugin subscribes to.
#[test]
fn the_events_of_an_installed_plugin_are_listed() {
    let shop = Shop::new();
    let package = Package::plugin("acme/stats", "1.0.0")
        .subscribing(&["system.stopping"])
        .requesting(Capability::Log, Need::Optional)
        .signed(&acme())
        .unwrap();
    let folder = shop.offer("stats", &package);
    let (report, _) = shop.run(&install(&folder, &[]), 0);
    let events = "events\n  system.stopping  that the server stops, and the commit it served\n";
    assert!(report.ends_with(events), "{report}");
    let report = shop.report(&install(&folder, &[]), 0);
    assert_eq!(report["extension"]["events"][0]["name"], "system.stopping");
}

#[test]
fn the_site_is_found_as_by_other_commands() {
    let shop = Shop::new();
    let folder = shop.offer("gallery", &gallery("1.0.0"));
    // `whisper init` wrote the default settings.
    let report = shop.report(&["install", &folder], 0);
    assert_eq!(report["outcome"], "installed");
    let report = shop.report(&["install", &folder, "--site-dir", "elsewhere"], 66);
    assert_eq!(report["reason"], "not-found");
    fs::write(shop.work().join("wrong.toml"), "schema = 1\n").unwrap();
    let report = shop.report(&["install", &folder, "--settings", "wrong.toml"], 78);
    assert_eq!(report["reason"], "invalid-settings");
    let output = command(&["extension", "install", &folder], &[])
        .output()
        .unwrap();
    assert_status(&output, 2);
    shop.run(&["install", &folder, "--site", "a", "--settings", "b"], 2);
}

#[test]
fn what_is_no_site_is_refused() {
    let shop = Shop::new();
    let folder = shop.offer("gallery", &gallery("1.0.0"));
    let report = shop.report(&["install", &folder, "--site", "site"], 66);
    assert_eq!(report["reason"], "no-site");
    let damaged = shop.work().join("damaged");
    fs::create_dir_all(damaged.join(".git")).unwrap();
    let report = shop.report(&["install", &folder, "--site", "damaged"], 66);
    assert_eq!(report["reason"], "no-site");
    let report = shop.report(&install("nothing", &[]), 66);
    assert_eq!(report["reason"], "not-found");
    shop.trust("schema = 1\nkind = \"publishers\"\n[publishers.Acme]\nkeys = []\n");
    let report = shop.report(&install(&folder, &[]), 78);
    assert_eq!(report["reason"], "invalid-policy");
}

#[test]
fn an_unknown_publisher_comes_with_the_lines_that_would_trust_it() {
    let shop = Shop::new();
    let (first, second) = (Signer::new(1).unwrap(), Signer::new(2).unwrap());
    for (signer, trusted) in [(&first, None), (&second, Some(&first))] {
        match trusted {
            None => fs::remove_file(shop.site().join("policy/publishers.toml")).unwrap(),
            Some(other) => shop.trust(&publishers(&[("other", other)])),
        }
        let package = Package::plugin("acme/gallery", "1.0.0")
            .signed(signer)
            .unwrap();
        let folder = shop.offer("gallery", &package);
        let before = contents(&shop.site());
        let (_, errors) = shop.run(&install(&folder, &[]), 65);
        assert_eq!(contents(&shop.site()), before);
        let first = "error[unknown-publisher]: the policy of this site does not trust the \
                     publisher `acme`\n";
        assert!(errors.starts_with(first), "{errors}");
        assert!(errors.contains("extension.toml:2:6\n"), "{errors}");
        assert!(errors.contains(&signer.key().fingerprint().to_string()));
        // The lines work as they are shown.
        let lines: Vec<&str> = errors
            .lines()
            .skip_while(|line| !line.contains("try again:"))
            .skip(1)
            .take_while(|line| !line.starts_with("error:"))
            .map(str::trim_start)
            .collect();
        let path = shop.site().join("policy/publishers.toml");
        let old = fs::read_to_string(&path).unwrap_or_default();
        shop.trust(&format!("{old}{}\n", lines.join("\n")));
        shop.run(&install(&folder, &["--replace"]), 0);
    }
    // A publisher with a new key: the key is shown as `keys` takes it.
    let package = Package::plugin("acme/gallery", "3.0.0")
        .signed(&first)
        .unwrap();
    let folder = shop.offer("gallery", &package);
    let (_, errors) = shop.run(&install(&folder, &["--replace"]), 65);
    assert!(errors.starts_with("error[untrusted-key]"), "{errors}");
    assert!(
        errors.contains(&format!("\n    \"{}\"\n", first.key())),
        "{errors}"
    );
}

#[test]
fn a_package_of_another_host_interface_is_not_installed() {
    let shop = Shop::new();
    for (range, who) in [("^0.4", "update WhisperCMS"), ("^0.0.9", "newer version")] {
        let package = Package::plugin("acme/gallery", "1.0.0")
            .manifest_with("^0.3", range)
            .signed(&acme())
            .unwrap();
        let folder = shop.offer("gallery", &package);
        let (_, errors) = shop.run(&install(&folder, &[]), 65);
        for part in ["error[incompatible-host]", range, "0.3.16", who] {
            assert!(errors.contains(part), "{part} in {errors}");
        }
        assert!(!shop.installed().exists());
    }
}

#[test]
fn an_installed_package_is_not_installed_from_its_own_place() {
    let shop = Shop::new();
    let folder = shop.offer("gallery", &gallery("1.0.0"));
    shop.run(&install(&folder, &[]), 0);
    let inside = "site/repository/extensions/acme/gallery";
    let report = shop.report(&install(inside, &[]), 2);
    assert_eq!(report["reason"], "inside-site");
}

#[test]
fn another_install_at_work_and_one_that_was_interrupted() {
    let shop = Shop::new();
    let folder = shop.offer("gallery", &gallery("1.0.0"));
    shop.run(&install(&folder, &[]), 0);
    let lock = shop.site().join(".git/whisper/install/lock");
    let held = fs::File::options().write(true).open(lock).unwrap();
    held.lock().unwrap();
    assert_eq!(shop.report(&install(&folder, &[]), 75)["reason"], "busy");
    drop(held);

    let interrupted = GixRepositories::default().interrupted(4);
    let repository = interrupted.open(&shop.site()).unwrap().unwrap();
    let place = RepositoryPath::new("extensions/acme/gallery").unwrap();
    assert!(repository.place(&place, std::iter::empty(), true).is_err());
    assert!(!shop.installed().exists());
    let (report, errors) = shop.run(&install(&folder, &[]), 0);
    assert!(report.contains("already installed"), "{report}");
    assert!(
        errors.starts_with("warning: an earlier install"),
        "{errors}"
    );
    assert_is(&shop.installed(), &gallery("1.0.0"));
}

#[test]
fn a_working_copy_that_cannot_be_written_is_named() {
    let shop = Shop::new();
    let folder = shop.offer("gallery", &gallery("1.0.0"));
    fs::write(shop.site().join("extensions"), "a file").unwrap();
    let before = contents(&shop.site().join("extensions"));
    let report = shop.report(&install(&folder, &["--replace"]), 73);
    assert_eq!(report["reason"], "unwritable");
    assert_eq!(contents(&shop.site().join("extensions")), before);
}

/// SC-001, with the real adapters, in this process for speed: changes every file in each way, and
/// each byte whose number `step` divides.
#[expect(
    clippy::indexing_slicing,
    reason = "a test helper: a failure fails the test"
)]
pub fn no_change_is_installed(step: usize) {
    let shop = Shop::new();
    let work = shop.work().canonicalize().unwrap();
    let (folder, site) = (work.join("offered"), work.join("site").join("repository"));
    let repository = GixRepositories::default().open(&site).unwrap().unwrap();
    let ports = CheckPorts {
        files: &PackageFolder,
        documents: &TomlFiles,
        verifier: &SshSignatures,
        modules: &WasmModules::default(),
        metrics: &FakeMetrics::default(),
        templates: &adapter_templates::Templates,
        settings: None,
    };
    let installation = Installation {
        folder: &folder,
        site: &site,
        replace: true,
    };
    let install = || install_package(&ports, &CedarEngine, &repository, installation);
    let good = gallery("1.2.0");
    good.write(&folder).unwrap();
    let before = contents(&site);
    let refused = |what: &str| {
        let error = install().err();
        assert!(
            matches!(error, Some(InstallError::Check(_))),
            "{what}: {error:?}"
        );
    };
    for (path, bytes) in good.files() {
        let file = folder.join(path);
        for index in (0..bytes.len()).step_by(step) {
            let mut changed = bytes.clone();
            changed[index] ^= 1;
            fs::write(&file, changed).unwrap();
            refused(&format!("byte {index} of {path}"));
        }
        fs::write(&file, &bytes[1..]).unwrap();
        refused(&format!("{path} shorter"));
        fs::write(&file, [bytes.as_slice(), b"\n"].concat()).unwrap();
        refused(&format!("{path} longer"));
        fs::remove_file(&file).unwrap();
        refused(&format!("{path} removed"));
        let renamed = file.with_file_name("renamed.css");
        fs::write(&renamed, bytes).unwrap();
        refused(&format!("{path} renamed"));
        fs::write(&file, bytes).unwrap();
        refused(&format!("{path} twice"));
        fs::remove_file(&renamed).unwrap();
    }
    for added in ["assets/new.css", "templates/new.html", "new", "LICENSE"] {
        fs::write(folder.join(added), "").unwrap();
        refused(added);
        fs::remove_file(folder.join(added)).unwrap();
    }
    assert!(contents(&site) == before, "the repository is as it was");
    assert!(install().is_ok());
}

/// Every byte is changed among the timing tests, which run in a release build.
#[test]
fn no_change_to_a_signed_package_is_installed() {
    no_change_is_installed(16);
}

#[test]
fn an_install_that_is_killed_loses_neither_package() {
    let shop = Shop::new();
    let large = |version: &str| {
        let theme = (0..400).fold(Package::theme("acme/gallery", version), |theme, number| {
            theme.with(&format!("assets/{number}.css"), version.as_bytes())
        });
        theme.signed(&acme()).unwrap()
    };
    let (old, new) = (large("1.0.0"), large("2.0.0"));
    let (first, second) = (shop.offer("old", &old), shop.offer("new", &new));
    let covered = tempfile::tempdir().unwrap();
    for moment in 0..12 {
        shop.run(&install(&first, &["--replace"]), 0);
        let all = [&["extension"][..], &install(&second, &["--replace"])].concat();
        let mut child = to_be_killed(&mut command(&all, &[]), covered.path())
            .current_dir(shop.work())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        sleep(Duration::from_millis(moment * 12));
        let _ = child.kill();
        child.wait().unwrap();
        let repository = GixRepositories::default().open(&shop.site()).unwrap();
        let repository = repository.unwrap();
        let recovered = repository.recover().unwrap();
        let is_new = !recovered
            && fs::read(shop.installed().join("extension.toml")).unwrap()
                == new.files()["extension.toml"];
        assert_is(&shop.installed(), if is_new { &new } else { &old });
    }
}

/// SC-003 and FR-020: one install and one commit, and the install changes nothing of Git's.
#[test]
fn an_install_and_a_commit_are_all_it_takes() {
    let site = Site::new(ONE);
    let trusted = publishers(&[("acme", &acme())]);
    site.commit("main", &[("policy/publishers.toml", trusted.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    let folder = site.work.join("gallery");
    gallery("1.0.0").write(&folder).unwrap();
    let top = site.repository();
    let git = |args: &[&str]| site.git.run(&top, args).unwrap();
    let state = || {
        let index = fs::read(top.join(".git/index")).unwrap_or_default();
        (git(&["rev-parse", "HEAD"]), git(&["show-ref"]), index)
    };
    let before = state();
    let output = site.whisper(&["extension", "install", "gallery"], &[], None);
    assert_status(&output, 0);
    assert_eq!(state(), before);
    let status = git(&["status", "--porcelain", "--untracked-files=all"]);
    assert!(
        status
            .lines()
            .all(|line| line.starts_with("?? extensions/")),
        "{status}"
    );
    assert_eq!(status.lines().count(), 6 + 2);
    git(&["add", "extensions"]);
    git(&["commit", "-q", "-m", "Install the gallery"]);
    assert_eq!(git(&["status", "--porcelain"]), "");
    // Another clone has the very package.
    let other = site.work.join("other");
    let plain = Git::new(&site.work).unwrap();
    let source = top.display().to_string();
    plain
        .run(&site.work, &["clone", "-q", &source, "other"])
        .unwrap();
    assert_is(&other.join("extensions/acme/gallery"), &gallery("1.0.0"));
}
