//! Contract tests of `TomlFiles::read`: the file rules (research R10).

use std::fs;
use std::path::Path;

use adapter_config::{MAX_FILE_SIZE, MAX_SITE_FILE_SIZE, TomlFiles};
use application::configuration::{ConfigurationFiles, Links, Position, ReadError, Value};

fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<std::path::PathBuf> {
    let path = dir.join(name);
    fs::write(&path, bytes).map(|()| path)
}

#[test]
fn a_missing_file_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        TomlFiles.read(&dir.path().join("absent.toml"), Links::Allowed),
        Err(ReadError::NotFound)
    );
    assert!(!TomlFiles.exists(&dir.path().join("absent.toml")));
}

#[test]
fn a_valid_file_is_parsed_with_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.toml", b"schema = 1\n").unwrap();
    let file = TomlFiles.read(&path, Links::Refused).unwrap();
    assert_eq!(file.path, path);
    assert!(matches!(file.root.value, Value::Table(entries) if entries.len() == 1));
    assert!(TomlFiles.exists(&path));
}

#[test]
fn files_up_to_one_mebibyte_are_read_and_larger_ones_refused() {
    let dir = tempfile::tempdir().unwrap();
    let size = usize::try_from(MAX_FILE_SIZE).unwrap();
    let mut at_limit = b"a = 1\n".to_vec();
    at_limit.resize(size, b'#');
    let path = write(dir.path(), "at.toml", &at_limit).unwrap();
    assert!(TomlFiles.read(&path, Links::Allowed).is_ok());
    at_limit.push(b'#');
    let path = write(dir.path(), "over.toml", &at_limit).unwrap();
    assert_eq!(
        TomlFiles.read(&path, Links::Allowed),
        Err(ReadError::TooLarge {
            limit: MAX_FILE_SIZE
        })
    );
}

#[test]
fn the_site_configuration_may_have_four_mebibytes() {
    assert_eq!(MAX_SITE_FILE_SIZE, 4 * MAX_FILE_SIZE);
    let dir = tempfile::tempdir().unwrap();
    let limit = MAX_SITE_FILE_SIZE;
    let mut bytes = b"a = 1\n".to_vec();
    bytes.resize(usize::try_from(limit).unwrap(), b'#');
    let path = write(dir.path(), "site.toml", &bytes).unwrap();
    assert!(TomlFiles.read(&path, Links::Refused).is_ok());
    assert!(TomlFiles.read_text(&path, Links::Refused).is_ok());
    assert!(TomlFiles.parse(Path::new("site.toml"), &bytes).is_ok());
    bytes.push(b'#');
    write(dir.path(), "site.toml", &bytes).unwrap();
    let refused = Some(ReadError::TooLarge { limit });
    assert_eq!(TomlFiles.read(&path, Links::Refused).err(), refused);
    assert_eq!(TomlFiles.read_text(&path, Links::Refused).err(), refused);
    assert_eq!(
        TomlFiles.parse(Path::new("site.toml"), &bytes).err(),
        refused
    );
}

#[test]
fn ten_thousand_redirects_are_read() {
    use std::fmt::Write as _;
    let mut entries = String::new();
    for at in 0..10_000 {
        let from = format!("/2019/07/an-old-address-{at}/");
        writeln!(
            entries,
            "[[redirects]]\nfrom = {from:?}\nto = \"/new/{at}/\""
        )
        .unwrap();
    }
    let text = format!(
        "schema = 1\n[site]\ntitle = \"a\"\nbase_address = \"https://example.com/\"\n\
         [environments]\nproduction = \"main\"\n{entries}"
    );
    let file = TomlFiles
        .parse(Path::new("site.toml"), text.as_bytes())
        .unwrap();
    let site = application::configuration::validate_site(&file).unwrap();
    assert_eq!(site.redirects().declared().len(), 10_000);
}

#[test]
fn text_that_is_not_utf8_is_refused_with_its_position() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.toml", b"a = 1\nb = \"\xC3\xA9\xFF\"\n").unwrap();
    assert_eq!(
        TomlFiles.read(&path, Links::Allowed),
        Err(ReadError::NotUtf8 {
            position: Position::new(2, 7)
        })
    );
}

#[test]
fn a_byte_order_mark_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.toml", b"\xEF\xBB\xBFschema = 1\n").unwrap();
    assert_eq!(
        TomlFiles.read(&path, Links::Allowed),
        Err(ReadError::ByteOrderMark)
    );
}

#[test]
fn syntax_errors_are_returned_with_positions() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.toml", b"a = 1\nb = \n").unwrap();
    let error = TomlFiles.read(&path, Links::Allowed).unwrap_err();
    assert!(
        matches!(&error, ReadError::Syntax(errors) if errors[0].0.line == 2),
        "{error:?}"
    );
}

#[test]
fn a_directory_is_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        TomlFiles.read(dir.path(), Links::Allowed),
        Err(ReadError::Unreadable { reason }) if !reason.is_empty()
    ));
}

/// Makes a link at `link` to `target`, or returns `false` where links cannot be made, as on
/// Windows without the privilege.
fn link(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    made.is_ok()
}

#[test]
fn a_link_is_refused_only_when_links_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let target = write(dir.path(), "target.toml", b"schema = 1\n").unwrap();
    let path = dir.path().join("link.toml");
    if !link(&target, &path) {
        return;
    }
    assert_eq!(
        TomlFiles.read(&path, Links::Refused),
        Err(ReadError::IsLink)
    );
    assert!(TomlFiles.read(&path, Links::Allowed).is_ok());
}
