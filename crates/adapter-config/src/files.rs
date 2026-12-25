//! `TomlFiles`, the `ConfigurationFiles` port on the local file system (research R10).

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use application::configuration::{
    ConfigurationFiles, Links, Prepared, ReadError, SourceFile, WriteError, WriteErrorKind,
};
use application::policy::Identities;
use domain::configuration::{InstanceSettings, SITE_CONFIGURATION_FILE, SiteConfiguration};
use domain::policy::{Role, SignerRule};

use crate::parse::{Lines, parse};
use crate::render::{
    render_identities, render_roles, render_settings, render_signers, render_site_configuration,
};

/// The largest configuration file read, other than `site.toml`, in bytes: 1 MiB.
pub const MAX_FILE_SIZE: u64 = 1024 * 1024;

/// The largest `site.toml` read, in bytes: 4 MiB, enough for 10,000 redirects
/// (specs/015-redirects research R1).
pub const MAX_SITE_FILE_SIZE: u64 = 4 * 1024 * 1024;

/// The most bytes the file at `path` may have.
fn limit(path: &Path) -> u64 {
    if path.file_name() == Some(SITE_CONFIGURATION_FILE.as_ref()) {
        MAX_SITE_FILE_SIZE
    } else {
        MAX_FILE_SIZE
    }
}

/// The UTF-8 byte-order mark, which configuration files must not start with.
const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

/// Configuration files on the local file system, in TOML.
///
/// New files are written in full under a temporary name in the same directory, then linked into
/// place, which fails if anything is already there: a file is never replaced, and never left
/// half-written.
#[derive(Clone, Copy, Debug, Default)]
pub struct TomlFiles;

impl ConfigurationFiles for TomlFiles {
    fn read(&self, path: &Path, links: Links) -> Result<SourceFile, ReadError> {
        read_bytes(path, links).and_then(|bytes| self.parse(path, &bytes))
    }

    fn read_text(&self, path: &Path, links: Links) -> Result<String, ReadError> {
        read_bytes(path, links).and_then(|bytes| text(&bytes, limit(path)).map(str::to_owned))
    }

    fn parse(&self, path: &Path, bytes: &[u8]) -> Result<SourceFile, ReadError> {
        text(bytes, limit(path)).and_then(|text| {
            parse(text)
                .map_err(ReadError::Syntax)
                .map(|root| SourceFile {
                    path: path.to_path_buf(),
                    root,
                })
        })
    }

    fn parse_text(&self, bytes: &[u8]) -> Result<String, ReadError> {
        text(bytes, MAX_FILE_SIZE).map(str::to_owned)
    }

    fn list(&self, directory: &Path) -> Result<Vec<PathBuf>, ReadError> {
        let mut paths = fs::read_dir(directory)
            .and_then(|entries| {
                entries
                    .map(|entry| entry.map(|entry| entry.path()))
                    .collect::<io::Result<Vec<_>>>()
            })
            .map_err(|e| read_error(&e))?;
        paths.sort();
        Ok(paths)
    }

    fn exists(&self, path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok()
    }

    fn prepare_directory(&self, path: &Path) -> Result<Prepared, WriteError> {
        match fs::create_dir(path) {
            Ok(()) => Ok(Prepared::Created),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => fs::read_dir(path)
                .map(|mut entries| entries.next().is_none())
                .map_err(|e| write_error(path, &e))
                .and_then(|empty| {
                    if empty {
                        Ok(Prepared::ExistedEmpty)
                    } else {
                        Err(error(path, WriteErrorKind::NotEmpty))
                    }
                }),
            Err(e) => Err(write_error(path, &e)),
        }
    }

    fn create_directory(&self, path: &Path) -> Result<(), WriteError> {
        fs::create_dir(path).map_err(|e| write_error(path, &e))
    }

    fn write_site_configuration(
        &self,
        path: &Path,
        site: &SiteConfiguration,
    ) -> Result<(), WriteError> {
        write_new(path, &render_site_configuration(site)).map_err(|e| write_error(path, &e))
    }

    fn write_settings(&self, path: &Path, settings: &InstanceSettings) -> Result<(), WriteError> {
        write_with_parent(path, &render_settings(settings))
    }

    fn write_roles(&self, path: &Path, roles: &[Role]) -> Result<(), WriteError> {
        write_with_parent(path, &render_roles(roles))
    }

    fn write_identities(&self, path: &Path, identities: &Identities) -> Result<(), WriteError> {
        write_with_parent(path, &render_identities(identities))
    }

    fn write_signers(&self, path: &Path, rules: &[SignerRule]) -> Result<(), WriteError> {
        write_with_parent(path, &render_signers(rules))
    }

    fn write_text(&self, path: &Path, text: &str) -> Result<(), WriteError> {
        write_with_parent(path, text)
    }

    fn replace_text(&self, path: &Path, text: &str) -> Result<(), WriteError> {
        let temporary = temporary_path(path);
        let replaced = fs::metadata(path)
            .and_then(|before| {
                fs::write(&temporary, text)
                    .and_then(|()| fs::set_permissions(&temporary, before.permissions()))
            })
            .and_then(|()| fs::rename(&temporary, path));
        if replaced.is_err() {
            // The first error is the one to report.
            let _ = fs::remove_file(&temporary);
        }
        replaced.map_err(|e| write_error(path, &e))
    }

    fn remove_file(&self, path: &Path) -> Result<(), WriteError> {
        fs::remove_file(path).map_err(|e| write_error(path, &e))
    }

    fn remove_directory(&self, path: &Path) -> Result<(), WriteError> {
        fs::remove_dir_all(path).map_err(|e| write_error(path, &e))
    }
}

/// Writes `text` to a new file at `path`, creating missing parent directories.
fn write_with_parent(path: &Path, text: &str) -> Result<(), WriteError> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| write_new(path, text))
        .map_err(|e| write_error(path, &e))
}

/// The bytes of the file at `path`, refusing a link when `links` is [`Links::Refused`].
fn read_bytes(path: &Path, links: Links) -> Result<Vec<u8>, ReadError> {
    let metadata = fs::symlink_metadata(path).map_err(|e| read_error(&e))?;
    if links == Links::Refused && metadata.file_type().is_symlink() {
        return Err(ReadError::IsLink);
    }
    fs::File::open(path)
        .and_then(|file| read_limited(file, limit(path)))
        .map_err(|e| read_error(&e))
}

/// Reads at most one byte more than `limit`, enough to tell that a file is too large.
fn read_limited(file: fs::File, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).map(|_| bytes)
}

/// Checks the size, at most `limit`, byte-order mark, and encoding of `bytes`, and gives them as
/// text.
fn text(bytes: &[u8], limit: u64) -> Result<&str, ReadError> {
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
        return Err(ReadError::TooLarge { limit });
    }
    if bytes.starts_with(BYTE_ORDER_MARK) {
        return Err(ReadError::ByteOrderMark);
    }
    std::str::from_utf8(bytes).map_err(|e| {
        let valid = bytes.get(..e.valid_up_to()).unwrap_or_default();
        let prefix = String::from_utf8_lossy(valid);
        ReadError::NotUtf8 {
            position: Lines::new(&prefix).position(prefix.len()),
        }
    })
}

/// Writes `text` to a new file at `path`, through a temporary file beside it.
fn write_new(path: &Path, text: &str) -> io::Result<()> {
    let temporary = temporary_path(path);
    let result = fs::write(&temporary, text).and_then(|()| fs::hard_link(&temporary, path));
    // The temporary file is removed whether or not linking succeeded; if it cannot be, the
    // first error is still the one to report.
    let _ = fs::remove_file(&temporary);
    result
}

/// `<path>.<process id>.new`, a name no other writer uses.
fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.new", std::process::id()));
    PathBuf::from(name)
}

/// The [`ReadError`] for an input or output error.
pub(crate) fn read_error(e: &io::Error) -> ReadError {
    if e.kind() == io::ErrorKind::NotFound {
        ReadError::NotFound
    } else {
        ReadError::Unreadable {
            reason: e.to_string(),
        }
    }
}

/// The [`WriteError`] at `path` for an input or output error.
pub(crate) fn write_error(path: &Path, e: &io::Error) -> WriteError {
    let kind = match e.kind() {
        io::ErrorKind::AlreadyExists => WriteErrorKind::AlreadyExists,
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => WriteErrorKind::NotADirectory,
        _ => WriteErrorKind::Io {
            reason: e.to_string(),
        },
    };
    error(path, kind)
}

fn error(path: &Path, kind: WriteErrorKind) -> WriteError {
    WriteError {
        path: path.to_path_buf(),
        kind,
    }
}
