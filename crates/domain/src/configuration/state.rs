//! The fingerprint of everything a server's answers come from
//! (specs/018-server-runtime research R5).

use std::fmt;

use super::{EnvironmentName, Fingerprint};
use crate::policy::PolicyFingerprint;
use crate::repository::CommitId;

/// Identifies the state a server serves: two servers with the same fingerprint give the same answers
/// at the same moment, on any platform. Displayed as `sha256:` and 64 lowercase hexadecimal digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StateFingerprint(Fingerprint);

impl StateFingerprint {
    /// The fingerprint of serving `environment` at `commit`, whose site configuration, policy,
    /// and installed extensions have these fingerprints, from an index whose content has the digest
    /// `index`.
    #[must_use]
    pub fn of(
        environment: &EnvironmentName,
        commit: &CommitId,
        configuration: &Fingerprint,
        policy: &PolicyFingerprint,
        extensions: &Fingerprint,
        index: &Fingerprint,
    ) -> Self {
        let lines = [
            ("environment", environment.to_string()),
            ("commit", commit.to_string()),
            ("configuration", configuration.to_string()),
            ("policy", policy.to_string()),
            ("extensions", extensions.to_string()),
            ("index", index.to_string()),
        ];
        Self(Fingerprint::of_lines(
            b"whispercms-served-state\n",
            lines
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value)),
        ))
    }
}

impl fmt::Display for StateFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
