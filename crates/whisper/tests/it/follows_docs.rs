//! What docs/guide/extensions.md says of following content is true: its plugin builds and passes its tests in both
//! languages (specs/039-live-content-updates US6, contracts/sdk.md).

use std::fs;

use crate::extensions::Shop;
use crate::site::arg;
use crate::starter::{build, project};
use crate::theme_docs::write;

const DOCS: &str = include_str!("../../../../docs/guide/extensions.md");

#[test]
fn the_plugin_that_reports_changes_is_built_and_tested_in_both_languages() {
    for language in ["rust", "assemblyscript"] {
        let shop = Shop::new();
        let folder = project(&shop, "plugin", language);
        // What the documentation says to replace.
        for name in ["hello.toml", "hello.rs"] {
            let _ = fs::remove_file(folder.join("tests").join(name));
        }
        write(DOCS, "follows", language, &folder);
        build(&shop, &folder);
        let tested = shop.tested(&[&arg(&folder)], 0);
        assert!(tested.ends_with("4 tests, 0 failed\n"), "{tested}");
        let manifest = fs::read_to_string(folder.join("package/extension.toml")).unwrap();
        let events = "events = [\"content.changed\"]";
        let needs = "[capabilities.follow-content]\nneed = \"required\"";
        for part in ["host_interface = \"^0.3.16\"", events, needs] {
            assert!(manifest.contains(part), "{language}: {part}: {manifest}");
        }
    }
}
