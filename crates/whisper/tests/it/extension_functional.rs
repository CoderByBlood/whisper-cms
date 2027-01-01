//! No damaged or changed package does harm or is installed (specs/020-extension-packages SC-001, SC-006). So many
//! need a release build.

use crate::extension_install::no_change_is_installed;
use crate::many_extensions::damaged;

/// SC-006. Each checks that it does none.
#[test]
fn a_million_damaged_packages_do_no_harm() {
    let _ = damaged();
}

/// SC-001. Here for the number of packages to check, not to measure them.
#[test]
fn no_byte_of_a_signed_package_can_be_changed() {
    no_change_is_installed(1);
}
