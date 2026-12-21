//! A native test of the plugin, run as a server would run it: `whispercms-test` builds it with
//! `whisper extension build` and runs it with `whisper extension test`. `whisper` is the program
//! that the environment variable `WHISPER` names, or else the one on the `PATH`.

use std::sync::OnceLock;

use whispercms_test::{Expect, Level, Outcome, Plugin, Step};

/// The plugin, built once for every test.
fn plugin() -> &'static Plugin {
    static PLUGIN: OnceLock<Plugin> = OnceLock::new();
    PLUGIN.get_or_init(|| Plugin::build(env!("CARGO_MANIFEST_DIR")).unwrap())
}

#[test]
fn logs_the_path_of_each_request() {
    plugin()
        .test("logs the path")
        .send(
            Step::request("GET", "/hello")
                .expect(Expect::outcome(Outcome::Completed).line(Level::Info, "/hello")),
        )
        .run()
        .unwrap()
        .assert_passed();
}

#[test]
fn is_left_out_without_the_log() {
    plugin()
        .test("is left out")
        .grant("observe-requests")
        .send(Step::request("GET", "/hello").expect(Expect::outcome(Outcome::NotLoaded)))
        .run()
        .unwrap()
        .assert_passed();
}
