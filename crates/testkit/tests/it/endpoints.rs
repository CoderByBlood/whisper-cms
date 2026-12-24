//! Contract test of the endpoints of plugins that tests of a server use.

use domain::endpoint::WrittenEndpoint;
use testkit::endpoints::registered;

#[test]
fn only_what_a_manifest_could_have_is_registered() {
    let read = |path| WrittenEndpoint {
        method: Some("GET"),
        path: Some(path),
        ..WrittenEndpoint::default()
    };
    let has = |plugin, all: &[_]| registered(plugin, all, None).is_some();
    assert!(has("acme/shop", &[("a", read("a")), ("b", read("b"))]));
    assert!(!has("shop", &[("a", read("a"))]));
    assert!(!has("acme/shop", &[("A", read("a"))]));
    assert!(!has("acme/shop", &[("a", read("/a"))]));
    assert!(!has("acme/shop", &[("a", read("a")), ("b", read("a"))]));
}
