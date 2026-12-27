//! The `FrontMatter` and `ContentFiles` conformance suites against the real adapters
//! (contracts/library-api.md), and the file system cases only a real folder has.

use std::fs;
use std::path::{Path, PathBuf};

use adapter_config::{ContentDirectory, DocumentFrontMatter};
use application::configuration::ReadError;
use application::content::{ContentEntry, ContentFiles, EntryKind};
use testkit::conformance::content_files::{self, Tree};
use testkit::conformance::front_matter::{self, Samples};
use testkit::content::{sample_field_items, sample_items};

const SAME_TOML: &str = "title = \"Hello\"\ntags = [\"a\", \"b\"]\ncount = 3\nratio = 1.5\nsticky = true\ndate = 2026-12-17T00:00:00Z\n\n[extra]\nkey = \"v\"\n";
const SAME_YAML: &str = "title: Hello\ntags: [a, b]\ncount: 3\nratio: 1.5\nsticky: true\ndate: 2026-12-17T00:00:00Z\nextra:\n  key: v\n";

#[test]
fn the_document_front_matter_conforms() {
    let samples = Samples {
        same: [SAME_TOML, SAME_YAML],
        duplicate: ["a = 1\na = 2\n", "a: 1\na: 2\n"],
        broken: ["a = \n", "a: [1\n"],
        items: &[sample_items(), sample_field_items()].concat(),
    };
    front_matter::check(&DocumentFrontMatter, &samples).unwrap();
}

fn entry(path: &str, kind: EntryKind) -> ContentEntry {
    ContentEntry {
        path: PathBuf::from(path),
        kind,
    }
}

#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
/// Writes `bytes` at `root/path`, making its folders.
fn write(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn the_content_directory_conforms() {
    let site = tempfile::tempdir().unwrap();
    let root = site.path().join("content");
    let files = [
        ("posts/b.md", b"+++\n+++\n".as_slice()),
        ("posts/a-b.md", b"".as_slice()),
        ("posts/a/z.md", b"z".as_slice()),
        ("pages/about.md", "é".as_bytes()),
        (".hidden/x.md", b"x".as_slice()),
    ];
    for (path, bytes) in files {
        write(&root, path, bytes);
    }
    fs::create_dir_all(root.join("pages/empty")).unwrap();
    write(site.path(), "file", b"not a folder");
    let mut entries: Vec<ContentEntry> = files
        .iter()
        .map(|(path, _)| entry(path, EntryKind::File))
        .collect();
    let linked = site.path().join("linked");
    let linked_root = link(&root, &linked);
    if linked_root.is_some() {
        link(&root.join("pages/about.md"), &root.join("pages/linked.md"));
        entries.push(entry("pages/linked.md", EntryKind::Link));
    }
    let tree = Tree {
        root: &root,
        entries,
        files: files
            .iter()
            .map(|(path, bytes)| (PathBuf::from(path), bytes.to_vec()))
            .collect(),
        missing: &site.path().join("missing"),
        linked_root,
        file_root: &site.path().join("file"),
    };
    content_files::check(&ContentDirectory, &tree).unwrap();
}

/// Makes `link` a symbolic link to `target`, where the platform lets the tests make one.
pub fn link<'a>(target: &Path, link: &'a Path) -> Option<&'a Path> {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    };
    made.ok().map(|()| link)
}

#[test]
fn a_folder_has_no_beginning() {
    let site = tempfile::tempdir().unwrap();
    for most in [0, 1] {
        let found = ContentDirectory.beginning(site.path(), most);
        assert!(
            matches!(found, Err(ReadError::Unreadable { .. })),
            "{found:?}"
        );
    }
}

#[test]
fn a_file_is_read_at_its_limit_and_refused_one_byte_over() {
    let site = tempfile::tempdir().unwrap();
    let path = site.path().join("post.md");
    fs::write(&path, vec![b'a'; 4096]).unwrap();
    assert_eq!(
        ContentDirectory.read(&path, 4096).map(|b| b.len()),
        Ok(4096)
    );
    assert_eq!(
        ContentDirectory.read(&path, 4095),
        Err(ReadError::TooLarge { limit: 4095 })
    );
    assert!(matches!(
        ContentDirectory.read(site.path(), 10),
        Err(ReadError::Unreadable { .. })
    ));
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_is_listed_and_not_entered() {
    use std::os::unix::fs::PermissionsExt;
    let site = tempfile::tempdir().unwrap();
    let root = site.path().join("content");
    write(&root, "pages/locked/inside.md", b"x");
    write(&root, "pages/open.md", b"x");
    let locked = root.join("pages/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let listed = ContentDirectory.entries(&root);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let listed = listed.unwrap();
    // A user who may read anything, such as root, enters the folder anyway.
    if listed.iter().any(|e| e.path.ends_with("inside.md")) {
        return;
    }
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].path, PathBuf::from("pages/locked"));
    assert!(matches!(listed[0].kind, EntryKind::Unreadable(_)));
    assert_eq!(listed[1], entry("pages/open.md", EntryKind::File));
}

#[cfg(windows)]
#[test]
fn an_unreadable_folder_is_listed_and_not_entered() {
    let site = tempfile::tempdir().unwrap();
    let root = site.path().join("content");
    write(&root, "pages/locked/inside.md", b"x");
    write(&root, "pages/open.md", b"x");
    let locked = root.join("pages/locked");
    // Everyone (S-1-1-0) may not list the folder; a deny entry applies to administrators too.
    let icacls = |args: &[&str]| {
        std::process::Command::new("icacls")
            .arg(&locked)
            .args(args)
            .status()
            .is_ok_and(|status| status.success())
    };
    if !icacls(&["/deny", "*S-1-1-0:(RD)"]) {
        return;
    }
    let listed = ContentDirectory.entries(&root);
    assert!(icacls(&["/remove:d", "*S-1-1-0"]));
    let listed = listed.unwrap();
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert_eq!(listed[0].path, PathBuf::from("pages/locked"));
    assert!(matches!(listed[0].kind, EntryKind::Unreadable(_)));
    assert_eq!(listed[1], entry("pages/open.md", EntryKind::File));
}

#[cfg(unix)]
#[test]
fn a_pipe_is_something_else() {
    let site = tempfile::tempdir().unwrap();
    let root = site.path().join("content");
    fs::create_dir_all(root.join("posts")).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(root.join("posts/pipe"))
        .status();
    if made.is_ok_and(|status| status.success()) {
        assert_eq!(
            ContentDirectory.entries(&root),
            Ok(vec![entry("posts/pipe", EntryKind::Other)])
        );
    }
}

/// `café.md` with the `é` written so that the name is not valid Unicode on this platform.
fn not_unicode() -> std::ffi::OsString {
    #[cfg(unix)]
    let name = {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::OsStr::from_bytes(b"caf\xE9.md").to_owned()
    };
    #[cfg(windows)]
    let name = {
        use std::os::windows::ffi::OsStringExt;
        let mut wide: Vec<u16> = "caf".encode_utf16().collect();
        wide.push(0xD800);
        wide.extend(".md".encode_utf16());
        std::ffi::OsString::from_wide(&wide)
    };
    name
}

#[test]
fn a_name_that_is_not_unicode_is_refused_by_the_content_check() {
    use application::content::check_content;
    use domain::configuration::TimeZoneName;
    use testkit::fakes::{FakeContentFiles, FakeFrontMatter, FakeMetrics};
    let name = not_unicode();
    assert!(name.to_str().is_none());
    let files =
        FakeContentFiles::default().with_file(&Path::new("/site/content/posts").join(name), "x");
    let checked = check_content(
        &files,
        application::content::Formats {
            front_matter: &FakeFrontMatter::default(),
            markup: &testkit::fakes::FakeMarkup,
        },
        &FakeMetrics::default(),
        Path::new("/site"),
        application::content::SiteRules {
            zone: &TimeZoneName::utc(),
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &domain::content::ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        None,
    );
    let invalid = checked.invalid.unwrap();
    let codes: Vec<&str> = invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter().map(|p| p.code.as_str()))
        .collect();
    assert_eq!(codes, ["invalid-value"]);
}
