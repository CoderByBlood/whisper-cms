//! The conformance suite of the `ConfigurationFiles` port.

use std::path::Path;

use application::configuration::{
    ConfigurationFiles, Links, Overrides, Prepared, ReadError, WriteErrorKind, validate_settings,
    validate_site,
};
use application::policy::{
    IDENTITIES_FILE, Identities, POLICY_DIRECTORY, ROLES_FILE, SIGNERS_FILE, validate_policy_files,
};
use domain::configuration::{InstanceSettings, SiteConfiguration};
use domain::policy::PolicySet;

use super::verdict;

/// Checks through the port only, under `root`, an existing empty directory: reading a missing
/// file; preparing a new, an empty, and a non-empty directory, and one whose parent is missing;
/// creating a directory twice; writing `site` and `settings` (into missing parent directories),
/// reading each back to the same values, and refusing to write either again; and removing a file
/// and a directory tree. `settings` must name a site directory outside `root`'s `site`
/// subdirectory, as written files do not depend on it.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(
    files: &impl ConfigurationFiles,
    root: &Path,
    site: &SiteConfiguration,
    settings: &InstanceSettings,
) -> Result<(), String> {
    let missing = root.join("missing.toml");
    let directory = root.join("site");
    let orphan = root.join("absent").join("site");
    let repository = directory.join("repository");
    let site_file = repository.join("site.toml");
    let settings_file = root.join("config").join("nested").join("instance.toml");
    let kind = |e: application::configuration::WriteError| e.kind;

    let not_found = files.read(&missing, Links::Allowed) == Err(ReadError::NotFound);
    let absent = !files.exists(&missing);
    let created = files.prepare_directory(&directory) == Ok(Prepared::Created);
    let exists = files.exists(&directory);
    let empty = files.prepare_directory(&directory) == Ok(Prepared::ExistedEmpty);
    let orphan_refused = files.prepare_directory(&orphan).map_err(kind)
        == Err(WriteErrorKind::NotADirectory)
        && !files.exists(&orphan);
    let made = files.create_directory(&repository) == Ok(());
    let made_twice =
        files.create_directory(&repository).map_err(kind) == Err(WriteErrorKind::AlreadyExists);
    let not_empty =
        files.prepare_directory(&directory).map_err(kind) == Err(WriteErrorKind::NotEmpty);
    let site_written = files.write_site_configuration(&site_file, site) == Ok(());
    let site_read = files
        .read(&site_file, Links::Refused)
        .ok()
        .map(|file| validate_site(&file).ok())
        == Some(Some(site.clone()));
    let site_kept = files
        .write_site_configuration(&site_file, site)
        .map_err(kind)
        == Err(WriteErrorKind::AlreadyExists);
    let settings_written = files.write_settings(&settings_file, settings) == Ok(());
    let settings_read = files
        .read(&settings_file, Links::Allowed)
        .ok()
        .map(|file| validate_settings(Some(&file), &Overrides::default()).ok())
        == Some(Some(settings.clone()));
    let settings_kept = files.write_settings(&settings_file, settings).map_err(kind)
        == Err(WriteErrorKind::AlreadyExists);
    let file_removed = files.remove_file(&settings_file) == Ok(()) && !files.exists(&settings_file);
    let tree_removed = files.remove_directory(&directory) == Ok(())
        && !files.exists(&directory)
        && !files.exists(&site_file);

    verdict(
        "ConfigurationFiles",
        [
            (not_found, "reading a missing file must fail with NotFound"),
            (absent, "a missing file must not exist"),
            (created, "preparing a missing directory must create it"),
            (exists, "a prepared directory must exist"),
            (empty, "preparing an empty directory must accept it"),
            (
                orphan_refused,
                "preparing a directory whose parent is missing must fail with NotADirectory and create nothing",
            ),
            (made, "creating a new directory must succeed"),
            (
                made_twice,
                "creating a directory twice must fail with AlreadyExists",
            ),
            (
                not_empty,
                "preparing a non-empty directory must fail with NotEmpty",
            ),
            (
                site_written,
                "writing a new site configuration must succeed",
            ),
            (
                site_read,
                "a written site configuration must read back to the same values",
            ),
            (
                site_kept,
                "writing over a site configuration must fail with AlreadyExists",
            ),
            (
                settings_written,
                "writing new settings must create missing parent directories",
            ),
            (
                settings_read,
                "written settings must read back to the same values",
            ),
            (
                settings_kept,
                "writing over settings must fail with AlreadyExists",
            ),
            (file_removed, "a removed file must no longer exist"),
            (
                tree_removed,
                "a removed directory and its contents must no longer exist",
            ),
        ],
    )
}

/// Checks `list` and `read_text` through the port only. `directory` must hold exactly the text
/// files `files` (path and text) and, if given, the link `link`, which must be among `files`'
/// paths or point to a text file; `missing` must not exist. Listing `missing` fails with
/// `NotFound`; listing `directory` gives exactly its entries, sorted; each file reads back as its
/// text; reading `link` with links refused fails with `IsLink`, and with links allowed succeeds.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_listing(
    files: &impl ConfigurationFiles,
    directory: &Path,
    entries: &[(&Path, &str)],
    link: Option<&Path>,
    missing: &Path,
) -> Result<(), String> {
    let mut expected: Vec<std::path::PathBuf> = entries
        .iter()
        .map(|(path, _)| path.to_path_buf())
        .chain(link.map(Path::to_path_buf))
        .collect();
    expected.sort();
    expected.dedup();
    let listed = files.list(directory) == Ok(expected);
    let not_found = files.list(missing) == Err(ReadError::NotFound)
        && files.read_text(missing, Links::Allowed) == Err(ReadError::NotFound);
    let texts = entries
        .iter()
        .all(|(path, text)| files.read_text(path, Links::Refused).as_deref() == Ok(*text));
    let links = link.is_none_or(|link| {
        files.read_text(link, Links::Refused) == Err(ReadError::IsLink)
            && files.read_text(link, Links::Allowed).is_ok()
    });
    verdict(
        "ConfigurationFiles",
        [
            (
                listed,
                "listing a directory must give exactly its entries, in order",
            ),
            (
                not_found,
                "listing or reading a missing path must fail with NotFound",
            ),
            (texts, "a text file must read back as its text"),
            (
                links,
                "reading a link as text must fail with IsLink when links are refused, and succeed when allowed",
            ),
        ],
    )
}

/// Checks `parse` and `parse_text` through the port only. `path` must hold the file `text`:
/// parsing the bytes of a file gives what reading it gives; text that is not a document is a
/// syntax error; and a byte-order mark and bytes that are not UTF-8 are refused.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_parsing(
    files: &impl ConfigurationFiles,
    path: &Path,
    text: &str,
) -> Result<(), String> {
    let bytes = text.as_bytes();
    let marked = [b"\xEF\xBB\xBF", bytes].concat();
    let invalid = [bytes, b"\xFF"].concat();
    let read = files.read(path, Links::Refused);
    verdict(
        "ConfigurationFiles",
        [
            (
                read.is_ok() && files.parse(path, bytes) == read,
                "parsing the bytes of a file must give what reading it gives",
            ),
            (
                files.parse_text(bytes).as_deref() == Ok(text),
                "parsing text must give the text",
            ),
            (
                matches!(
                    files.parse(path, b"= not a document"),
                    Err(ReadError::Syntax(_))
                ),
                "parsing something else must be a syntax error",
            ),
            (
                files.parse(path, &marked) == Err(ReadError::ByteOrderMark)
                    && files.parse_text(&marked) == Err(ReadError::ByteOrderMark),
                "parsing must refuse a byte-order mark",
            ),
            (
                matches!(files.parse(path, &invalid), Err(ReadError::NotUtf8 { .. }))
                    && matches!(files.parse_text(&invalid), Err(ReadError::NotUtf8 { .. })),
                "parsing must refuse bytes that are not UTF-8",
            ),
        ],
    )
}

/// Checks `write_roles`, `write_identities`, and `write_signers` through the port only, under
/// `root`, an existing empty directory: each writes a new file in a missing `policy` directory,
/// the three read back and validate to `set`, and none may write over an existing file. `set`'s
/// roles must be defined in `policy/roles.toml`, and its signer rules, at least one, in
/// `policy/signers.toml`.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_policy_writes(
    files: &impl ConfigurationFiles,
    root: &Path,
    set: &PolicySet,
) -> Result<(), String> {
    let directory = root.join(POLICY_DIRECTORY);
    let roles_file = directory.join(ROLES_FILE);
    let identities_file = directory.join(IDENTITIES_FILE);
    let roles: Vec<_> = set.roles().cloned().collect();
    let identities = Identities::of(set);
    let signers_file = directory.join(SIGNERS_FILE);
    let signers = set.signer_rules();
    let kind = |e: application::configuration::WriteError| e.kind;
    let roles_written = files.write_roles(&roles_file, &roles) == Ok(());
    let identities_written = files.write_identities(&identities_file, &identities) == Ok(());
    let signers_written = files.write_signers(&signers_file, signers) == Ok(());
    let read: Result<Vec<_>, _> = [&roles_file, &identities_file, &signers_file]
        .into_iter()
        .map(|path| files.read(path, Links::Refused))
        .collect();
    let same = read
        .ok()
        .and_then(|read| validate_policy_files(&directory, &read).ok())
        .as_ref()
        == Some(set);
    let roles_kept =
        files.write_roles(&roles_file, &roles).map_err(kind) == Err(WriteErrorKind::AlreadyExists);
    let identities_kept = files
        .write_identities(&identities_file, &identities)
        .map_err(kind)
        == Err(WriteErrorKind::AlreadyExists);
    let signers_kept = files.write_signers(&signers_file, signers).map_err(kind)
        == Err(WriteErrorKind::AlreadyExists);
    verdict(
        "ConfigurationFiles",
        [
            (
                roles_written,
                "writing new roles must create a missing parent directory",
            ),
            (identities_written, "writing new identities must succeed"),
            (signers_written, "writing new signer rules must succeed"),
            (
                same,
                "written roles, identities, and signer rules must read back to the same policy set",
            ),
            (
                roles_kept,
                "writing over a roles file must fail with AlreadyExists",
            ),
            (
                identities_kept,
                "writing over an identities file must fail with AlreadyExists",
            ),
            (
                signers_kept,
                "writing over a signers file must fail with AlreadyExists",
            ),
        ],
    )
}

/// Checks `write_text` and `replace_text` through the port only, below `root`, an existing directory in
/// which there is no `texts`: a new text is written with its missing parent, never in the place of
/// another, and reads back; and only a text that is there is replaced.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_texts(files: &impl ConfigurationFiles, root: &Path) -> Result<(), String> {
    let path = root.join("texts").join("policy.toml");
    let missing = root.join("texts").join("missing.toml");
    let kind = |e: application::configuration::WriteError| e.kind;
    let text = |path: &Path| files.read_text(path, Links::Refused).ok();
    let written = files.write_text(&path, "# one\n") == Ok(());
    let reads = text(&path).as_deref() == Some("# one\n");
    let kept = files.write_text(&path, "# two\n").map_err(kind)
        == Err(WriteErrorKind::AlreadyExists)
        && text(&path).as_deref() == Some("# one\n");
    let replaced =
        files.replace_text(&path, "# two\n") == Ok(()) && text(&path).as_deref() == Some("# two\n");
    let nothing = files.replace_text(&missing, "# one\n").is_err() && !files.exists(&missing);
    verdict(
        "ConfigurationFiles",
        [
            (
                written,
                "writing a new text must create a missing parent directory",
            ),
            (reads, "a written text must read back"),
            (
                kept,
                "writing over a text must fail with AlreadyExists, and leave it",
            ),
            (
                replaced,
                "a text that is there must be replaced by the new one",
            ),
            (
                nothing,
                "replacing what is not there must fail, and create nothing",
            ),
        ],
    )
}
