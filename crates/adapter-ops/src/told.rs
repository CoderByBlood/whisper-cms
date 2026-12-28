//! Up to where the plugins of a server were told of changed content (specs/039-live-content-updates research R14).

use std::path::PathBuf;

use application::live::{Told, ToldStore};
use application::note::NoteError;
use domain::configuration::EnvironmentName;
use domain::repository::CommitId;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::note::{Note, damaged};

/// The note of one server, in a file that only its owner can read. To back it up, copy its folder; to restore it, put the
/// copy back while no server runs. Without it, plugins are not told what changed while the server did not run.
#[derive(Clone, Debug)]
pub struct FileTold(Note);

/// What is in the file.
#[derive(Serialize, Deserialize)]
struct Written {
    environment: String,
    commit: String,
    moment: String,
}

impl FileTold {
    /// The note in `folder`, which is made when something is written.
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        let about = "up to where the plugins of this server were told of changed content";
        Self(Note::new(folder.into(), "told.toml", about))
    }
}

fn told(written: &Written) -> Result<Told, NoteError> {
    let environment = EnvironmentName::new(&written.environment).map_err(damaged)?;
    let commit = CommitId::parse(&written.commit).map_err(damaged)?;
    let moment: Timestamp = written.moment.parse().map_err(damaged)?;
    Ok(Told {
        environment,
        commit,
        moment,
    })
}

impl ToldStore for FileTold {
    fn read(&self) -> Result<Option<Told>, NoteError> {
        let written: Option<Written> = self.0.read()?;
        written.as_ref().map(told).transpose()
    }

    fn write(&self, told: &Told) -> Result<(), NoteError> {
        self.0.write(&Written {
            environment: told.environment.to_string(),
            commit: told.commit.to_string(),
            moment: told.moment.to_string(),
        })
    }
}
