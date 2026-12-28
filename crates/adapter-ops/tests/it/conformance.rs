//! [`FileTold`] and [`FileServed`] keep the contracts of their ports.

use adapter_ops::{FileServed, FileTold};
use testkit::conformance::{served_store, told_store};

#[test]
fn the_file_keeps_the_contract() -> std::io::Result<()> {
    let folder = tempfile::tempdir()?;
    // Neither the folder nor its parent is there yet.
    let open = || FileTold::new(folder.path().join("site/ops"));
    assert_eq!(told_store::check(open), Ok(()));
    Ok(())
}

#[test]
fn the_file_of_what_was_served_keeps_the_contract() -> std::io::Result<()> {
    let folder = tempfile::tempdir()?;
    let open = || FileServed::new(folder.path().join("site/ops"));
    assert_eq!(served_store::check(open), Ok(()));
    Ok(())
}
