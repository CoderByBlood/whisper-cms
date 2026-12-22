//! A sandbox and a template engine that are lent do what they do themselves.

use application::extensions::Sandbox;
use testkit::conformance::template_engine;
use testkit::fakes::{FakeSandbox, FakeTemplates};

fn prepared<S: Sandbox>(sandbox: S, module: &[u8]) -> Result<S::Module, String> {
    sandbox.prepare(module).map_err(|error| error.reason)
}

#[test]
fn a_lent_sandbox_prepares_and_refuses_as_itself() {
    let sandbox = FakeSandbox::default().refusing(b"bad", "no");
    assert_eq!(prepared(&sandbox, b"good"), Ok(b"good".to_vec()));
    assert_eq!(prepared(&sandbox, b"bad"), Err("no".to_owned()));
    assert_eq!(sandbox.prepared(), [b"good".to_vec()]);
}

#[test]
fn a_lent_template_engine_conforms_as_itself() {
    assert_eq!(template_engine::check(&&FakeTemplates::default()), Ok(()));
}
