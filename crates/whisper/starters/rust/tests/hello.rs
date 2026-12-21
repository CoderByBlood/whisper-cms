//! The same test in Rust, run by `cargo test`: it builds the plugin with `whisper extension build`
//! and runs it with `whisper extension test`. It runs the `whisper` that the environment variable
//! `WHISPER` names, or else the one on the `PATH`.

use whispercms_test::{Expect, Level, Outcome, Plugin, Step};

#[test]
fn logs_the_path_of_each_request() {
    let plugin = Plugin::build(env!("CARGO_MANIFEST_DIR")).unwrap();
    plugin
        .test("logs the path of each request")
        .send(
            Step::request("GET", "/hello")
                .expect(Expect::outcome(Outcome::Completed).line(Level::Info, "/hello")),
        )
        .run()
        .unwrap()
        .assert_passed();
}
