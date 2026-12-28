//! What a server remembers beside the repository, one small note for each purpose
//! (specs/039-live-content-updates research R14, specs/040-blue-green-swaps research R13).

/// Why a note could not be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoteError {
    /// It cannot be read or written.
    #[error("the note cannot be used: {reason}")]
    Unusable {
        /// Why.
        reason: String,
    },
    /// It is not what was written.
    #[error("the note is damaged: {reason}")]
    Damaged {
        /// What is wrong.
        reason: String,
    },
    /// A newer version of WhisperCMS wrote it.
    #[error("the note has the schema {found}, and this version of WhisperCMS knows {known}")]
    Newer {
        /// The schema that it has.
        found: u32,
        /// The newest that is known.
        known: u32,
    },
}
