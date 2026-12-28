//! [`FileTold`] keeps the contract of its port.

use adapter_ops::FileTold;
use testkit::conformance::told_store;

#[test]
fn the_file_keeps_the_contract() -> std::io::Result<()> {
    let folder = tempfile::tempdir()?;
    // Neither the folder nor its parent is there yet.
    let open = || FileTold::new(folder.path().join("site/ops"));
    assert_eq!(told_store::check(open), Ok(()));
    Ok(())
}
