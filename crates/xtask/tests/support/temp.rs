//! Scratch workspaces in the temporary directory. Helpers return errors instead of panicking,
//! because only `#[test]` functions may panic (AD-036).

use std::fs;
use std::path::PathBuf;

/// Creates a fresh workspace in the temporary directory containing `files` as
/// `(relative path, contents)` pairs, and returns its root.
pub fn temp_workspace(name: &str, files: &[(&str, &[u8])]) -> Result<PathBuf, String> {
    let root = std::env::temp_dir().join(format!("xtask-tests-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    files.iter().try_for_each(|(path, contents)| {
        let file = root.join(path);
        let parent = file.parent().unwrap_or(&root);
        fs::create_dir_all(parent)
            .and_then(|()| fs::write(&file, contents))
            .map_err(|e| format!("{}: {e}", file.display()))
    })?;
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    Ok(root)
}
