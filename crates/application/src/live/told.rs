//! Up to where the plugins of a server were told of changed content (specs/039-live-content-updates research R14).

use domain::configuration::EnvironmentName;
use domain::repository::CommitId;
use jiff::Timestamp;

use crate::note::NoteError;

/// The state that plugins were told of last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// The environment that the server had.
    pub environment: EnvironmentName,
    /// The commit that it served.
    pub commit: CommitId,
    /// The moment at which it was compared with the state before.
    pub moment: Timestamp,
}

/// What a server that starts has to compare with what it serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Before {
    /// Nothing: it begins here.
    Nothing,
    /// The same commit at an earlier moment.
    Same(Timestamp),
    /// Another commit at a moment.
    Other(CommitId, Timestamp),
}

impl Before {
    /// What `noted` means for a server that serves `commit` in `environment`. What was told of another environment says
    /// nothing of this one.
    #[must_use]
    pub fn of(noted: Option<Told>, environment: &EnvironmentName, commit: &CommitId) -> Self {
        let noted = noted.filter(|told| told.environment == *environment);
        noted.map_or(Self::Nothing, |told| {
            if told.commit == *commit {
                Self::Same(told.moment)
            } else {
                Self::Other(told.commit, told.moment)
            }
        })
    }
}

/// Port: remembers what plugins were told last, for one server, which is the only one that writes it.
pub trait ToldStore {
    /// What was written last; `None` if nothing was.
    ///
    /// # Errors
    ///
    /// [`NoteError`].
    fn read(&self) -> Result<Option<Told>, NoteError>;

    /// Writes `told` instead of what there is, also if that could not be read. However this ends, also with the
    /// computer, the one before or `told` is there, whole; if it gives `Ok`, it is `told`.
    ///
    /// # Errors
    ///
    /// [`NoteError::Unusable`]; the one before is there then.
    fn write(&self, told: &Told) -> Result<(), NoteError>;
}
