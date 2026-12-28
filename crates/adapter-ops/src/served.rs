//! The commit that a server served last (specs/040-blue-green-swaps research R13).

use std::path::PathBuf;

use application::note::NoteError;
use application::serving::{Served, ServedStore};
use domain::configuration::EnvironmentName;
use domain::repository::CommitId;
use serde::{Deserialize, Serialize};

use crate::note::{Note, damaged};

/// The note of one server, in a file that only its owner can read. It is backed up and restored as
/// [`FileTold`](crate::FileTold) is. Without it, a server does not start when the newest commit cannot be served.
#[derive(Clone, Debug)]
pub struct FileServed(Note);

/// What is in the file.
#[derive(Serialize, Deserialize)]
struct Written {
    environment: String,
    commit: String,
}

impl FileServed {
    /// The note in `folder`, which is made when something is written.
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        let about = "the commit that this server served last";
        Self(Note::new(folder.into(), "served.toml", about))
    }
}

fn served(written: &Written) -> Result<Served, NoteError> {
    let environment = EnvironmentName::new(&written.environment).map_err(damaged)?;
    let commit = CommitId::parse(&written.commit).map_err(damaged)?;
    Ok(Served {
        environment,
        commit,
    })
}

impl ServedStore for FileServed {
    fn read(&self) -> Result<Option<Served>, NoteError> {
        let written: Option<Written> = self.0.read()?;
        written.as_ref().map(served).transpose()
    }

    fn write(&self, served: &Served) -> Result<(), NoteError> {
        self.0.write(&Written {
            environment: served.environment.to_string(),
            commit: served.commit.to_string(),
        })
    }
}
