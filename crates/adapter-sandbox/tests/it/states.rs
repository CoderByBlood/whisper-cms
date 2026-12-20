//! What is remembered about extensions.

use adapter_sandbox::MemoryStates;
use domain::policy::ExtensionId;
use testkit::conformance::extension_states::check;

#[test]
fn the_states_conform() {
    let extensions = ["acme/one", "acme/two"].map(|id| ExtensionId::parse(id).unwrap());
    assert_eq!(check(&MemoryStates::default(), &extensions), Ok(()));
}
