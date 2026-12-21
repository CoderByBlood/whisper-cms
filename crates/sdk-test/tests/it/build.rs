//! Building plugins, and finding `whisper`.

use std::path::Path;

use whispercms_test::{Error, Plugin, Whisper};

use crate::support::{built, fixture, whisper};

#[test]
fn a_project_builds_into_its_package_folder() {
    let plugin = built("rust", "hello");
    let package = fixture("rust", "hello").join("package");
    assert_eq!(plugin.package(), package);
    assert!(package.join("extension.toml").is_file());
    assert!(package.join("module.wasm").is_file());
}

#[test]
fn a_failed_build_carries_what_the_compiler_said() {
    let Err(Error::Failed { status, output }) =
        Plugin::build_with(whisper(), fixture("rust", "broken-unknown-event"))
    else {
        panic!("the broken project built");
    };
    assert_eq!(status, Some(65));
    assert!(output.contains("E0560"), "{output}");
}

#[test]
fn a_missing_whisper_says_how_to_find_one() {
    let nowhere = Whisper::at("/nowhere/whisper");
    let error = Plugin::build_with(nowhere.clone(), fixture("rust", "hello")).unwrap_err();
    let Error::WhisperNotFound { looked } = &error else {
        panic!("{error:?}");
    };
    assert!(looked.starts_with("/nowhere/whisper: "), "{looked}");
    assert!(
        error
            .to_string()
            .contains("set the environment variable `WHISPER`")
    );
    let run = Plugin::at_with(nowhere, "/nowhere/package").test("t").run();
    assert!(matches!(run, Err(Error::WhisperNotFound { .. })));
}

#[test]
fn whisper_is_what_the_environment_names_or_else_on_the_path() {
    let named = std::env::var_os(Whisper::VARIABLE).unwrap_or_else(|| "whisper".into());
    assert_eq!(Whisper::from_env().program(), Path::new(&named));
    // Whether a `whisper` is installed here or not, a folder that is no project does not build.
    assert!(Plugin::build("/nowhere/project").is_err());
    let package = Path::new("/somewhere/package");
    assert_eq!(Plugin::at(package).package(), package);
    assert_eq!(Whisper::at("/bin/w").program(), Path::new("/bin/w"));
}

#[test]
fn each_error_says_what_to_do() {
    let failed = Error::Failed {
        status: Some(65),
        output: "broken".to_owned(),
    };
    assert_eq!(
        failed.to_string(),
        "`whisper` ended with the status 65:\nbroken"
    );
    let signal = Error::Failed {
        status: None,
        output: String::new(),
    };
    assert_eq!(signal.to_string(), "`whisper` ended with a signal:\n");
    let unreadable = Error::Unreadable {
        reason: "no JSON".to_owned(),
    };
    assert_eq!(
        unreadable.to_string(),
        "the report of `whisper` cannot be read: no JSON; use a WhisperCMS of the same version as \
         whispercms-test"
    );
}
