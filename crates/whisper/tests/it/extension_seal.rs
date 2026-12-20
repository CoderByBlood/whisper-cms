//! Process tests of `whisper extension seal`, with the `ssh-keygen` of this machine
//! (specs/020-extension-packages/contracts/whisper-cli.md, US5).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;
use std::process::Command;

use domain::policy::SigningKey;
use serde_json::json;
use testkit::packages::Package;

use crate::extensions::{Shop, contents};
use crate::process::text;

/// Makes a key at `path`, and gives the public one.
fn new_key(path: &Path) -> SigningKey {
    let output = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    let public = fs::read_to_string(path.with_extension("pub")).unwrap();
    SigningKey::parse(&public).unwrap()
}

/// Runs `line` in a shell of this platform, in `folder`.
fn in_shell(folder: &Path, line: &str) {
    #[cfg(unix)]
    let mut shell = Command::new("sh");
    #[cfg(unix)]
    shell.args(["-c", line]);
    #[cfg(windows)]
    let mut shell = Command::new("cmd");
    // As typed: `cmd` does not read arguments as other programs do.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut shell, format!("/C {line}"));
    let output = shell.current_dir(folder).output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
}

#[test]
fn a_publisher_who_follows_the_steps_has_a_package_that_installs() {
    let shop = Shop::new();
    let key = new_key(&shop.work().join("key"));
    shop.trust(&format!(
        "schema = 1\nkind = \"publishers\"\n\n[publishers.acme]\nkeys = [\"{key}\"]\n"
    ));
    for (version, name) in [("1.0.0", "gallery"), ("2.0.0", "my gallery, 'new'")] {
        let package = Package::theme("acme/gallery", version);
        let folder = shop.offer(name, &package);
        let (_, errors) = shop.run(&["validate", &folder], 65);
        assert!(errors.starts_with("error[unsigned]"), "{errors}");

        let (report, errors) = shop.run(&["seal", &folder], 0);
        assert_eq!(errors, "");
        let list = Shop::shown(&shop.work().join(name).join("files.sha256"));
        assert!(report.starts_with(&format!("wrote {list}, 4 files\nSign it")));
        let line = report.lines().find(|line| line.contains("-Y sign"));
        let line = line.unwrap().replace("~/.ssh/id_ed25519", "key");
        assert_eq!(line.contains(&format!(" {list}")), version == "1.0.0");
        in_shell(&shop.work(), &line);

        let (report, _) = shop.run(&["seal", &folder], 0);
        assert_eq!(report, "already sealed and signed\n");
        // Nothing but the list and the signature was written.
        let added = ["files.sha256", "files.sha256.sig"].map(|name| Path::new(&folder).join(name));
        for (path, bytes) in contents(Path::new(&folder)) {
            let name = path.strip_prefix(&folder).unwrap().to_string_lossy();
            let before = package.files().get(&name.replace('\\', "/"));
            assert!(path.is_dir() || added.contains(&path) || before == Some(&bytes));
        }
        shop.run(&["validate", &folder, "--site", "site/repository"], 0);
        let site = ["--replace", "--site", "site/repository"];
        shop.run(&[&["install", &folder][..], &site].concat(), 0);
    }
}

#[test]
fn a_signature_that_no_longer_fits_is_removed() {
    let shop = Shop::new();
    let changed = crate::extensions::gallery("1.0.0").with("assets/more.css", b"");
    let folder = shop.offer("gallery", &changed);
    let signature = shop.work().join("gallery").join("files.sha256.sig");
    let (report, _) = shop.run(&["seal", &folder], 0);
    let second = report.lines().nth(1);
    let removed = "removed the signature, which no longer fitted; sign it again";
    assert_eq!(second, Some(removed));
    assert!(!signature.exists());

    let folder = shop.offer("gallery", &changed);
    let list = Shop::shown(&shop.work().join("gallery").join("files.sha256"));
    let report = shop.report(&["seal", &folder], 0);
    assert_eq!(report["outcome"], "signature_removed");
    let sign = [
        "ssh-keygen",
        "-Y",
        "sign",
        "-f",
        "~/.ssh/id_ed25519",
        "-n",
        "whispercms-extension",
        &list,
    ];
    assert_eq!(report["sign"], json!(sign));
    assert_eq!(report["files"], 5);
    assert_eq!(shop.report(&["seal", &folder], 0)["outcome"], "sealed");
}

#[test]
fn a_package_with_problems_is_not_sealed() {
    let shop = Shop::new();
    let wrong = Package::plugin("acme/gallery", "1.0.0").with("module.wasm", b"");
    let folder = shop.offer("gallery", &wrong);
    let before = contents(Path::new(&folder));
    let report = shop.report(&["seal", &folder], 65);
    assert_eq!(report["reason"], "bad-module");
    assert_eq!(contents(Path::new(&folder)), before);
    assert_eq!(shop.report(&["seal", "none"], 66)["reason"], "not-found");
}

#[test]
fn a_list_that_cannot_be_written_is_named() {
    let shop = Shop::new();
    let folder = shop.offer("gallery", &Package::plugin("acme/gallery", "1.0.0"));
    shop.run(&["seal", &folder], 0);
    let list = Path::new(&folder).join("files.sha256");
    let before = fs::metadata(&list).unwrap().permissions();
    let mut kept = before.clone();
    kept.set_readonly(true);
    fs::set_permissions(&list, kept).unwrap();
    // The superuser may write everywhere.
    if fs::OpenOptions::new().write(true).open(&list).is_err() {
        let report = shop.report(&["seal", &folder], 73);
        assert_eq!(report["reason"], "unwritable");
    }
    fs::set_permissions(&list, before).unwrap();
}
