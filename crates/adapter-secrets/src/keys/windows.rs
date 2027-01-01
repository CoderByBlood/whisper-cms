//! Private files on Windows, whose access control lists safe Rust cannot reach: the programs of Windows do it
//! (specs/088-one-key-file/research.md R6).

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use application::secrets::SecretsError;

use super::{Rights, windows_rights};

/// How this system keeps files private: with `whoami` and `icacls`, from the folder of its programs.
#[derive(Clone, Debug)]
pub struct Privacy {
    programs: PathBuf,
}

impl Default for Privacy {
    fn default() -> Self {
        let usual = std::ffi::OsString::from(r"C:\Windows");
        let root = std::env::var_os("SystemRoot").unwrap_or(usual);
        Self::with_programs(&Path::new(&root).join("System32"))
    }
}

impl Privacy {
    /// With the programs in the folder `programs`.
    #[must_use]
    pub fn with_programs(programs: &Path) -> Self {
        Self {
            programs: programs.to_path_buf(),
        }
    }

    /// Creates a file at `path`, which its owner alone may use, failing if one exists. Nothing is left when its
    /// rights cannot be set.
    ///
    /// # Errors
    ///
    /// The system's, and one of kind `Other` when a program fails.
    pub fn create(&self, path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .and_then(|file| {
                self.user()
                    .and_then(|user| {
                        self.run(
                            Command::new(self.programs.join("icacls.exe"))
                                .arg(path)
                                .args(["/inheritance:r", "/grant:r"])
                                .arg(format!("*{user}:F")),
                        )
                    })
                    .map(|_| file)
                    .inspect_err(|_| {
                        let _ = fs::remove_file(path);
                    })
            })
    }

    /// Warns when others may read or change the key file at `path`, or when that cannot be told.
    ///
    /// # Errors
    ///
    /// None: the same signature as that of the other systems, which refuse.
    pub fn check(&self, _: &File, path: &Path) -> Result<(), SecretsError> {
        match self.rights(path) {
            Rights::Private => {}
            Rights::Unknown => tracing::warn!(
                path = %path.display(),
                "it cannot be told who may read the key file; see to it that nobody else can"
            ),
            _ => tracing::warn!(
                path = %path.display(),
                "the key file may be read by others; give only its owner access to it"
            ),
        }
        Ok(())
    }

    /// Who may read the file at `path`.
    #[must_use]
    pub fn rights(&self, path: &Path) -> Rights {
        self.user()
            .and_then(|user| self.list(path).map(|list| windows_rights(&list, &user)))
            .unwrap_or(Rights::Unknown)
    }

    /// The access control list of the file at `path`, in Microsoft's text form.
    fn list(&self, path: &Path) -> io::Result<String> {
        tempfile::NamedTempFile::new()
            .map(tempfile::NamedTempFile::into_temp_path)
            .and_then(|saved| {
                self.run(
                    Command::new(self.programs.join("icacls.exe"))
                        .arg(path)
                        .arg("/save")
                        .arg(&saved),
                )
                .and_then(|_| fs::read(&saved))
            })
            .map(|bytes| {
                let (units, _) = bytes.as_chunks::<2>();
                let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
                let text = String::from_utf16_lossy(&units);
                // The file's name, and then its list.
                text.lines()
                    .find(|line| line.starts_with("D:"))
                    .unwrap_or_default()
                    .to_owned()
            })
    }

    /// The number of the user that runs this.
    fn user(&self) -> io::Result<String> {
        self.run(
            Command::new(self.programs.join("whoami.exe")).args(["/user", "/fo", "csv", "/nh"]),
        )
        .and_then(|text| {
            text.rsplit('"')
                .find(|field| field.starts_with("S-1-"))
                .map(str::to_owned)
                .ok_or(io::ErrorKind::InvalidData.into())
        })
    }

    /// What `command` prints, if it succeeds.
    fn run(&self, command: &mut Command) -> io::Result<String> {
        command.output().and_then(|output| {
            if output.status.success() {
                Ok(String::from_utf8_lossy(&output.stdout).into_owned())
            } else {
                Err(io::Error::other(format!(
                    "{} failed: {}",
                    self.programs.display(),
                    String::from_utf8_lossy(&output.stderr).trim()
                )))
            }
        })
    }
}

/// The user that runs this, for people.
pub fn user() -> String {
    "the user that runs this".to_owned()
}
