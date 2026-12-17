//! Verdicts on commits (specs/008-commit-signer-verification/data-model.md "Repository").

use std::collections::BTreeMap;
use std::fmt;

use crate::configuration::BranchName;
use crate::policy::{IdentityName, KeyFingerprint, RuleId};

use super::CommitId;

/// Why a commit was refused. The order of the variants is the order the rules are checked in, so
/// a commit that breaks several is refused for the first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RefusalReason {
    /// It merges the branch's verified history in as another parent than the first, so it was
    /// not judged by the policy the branch had reached.
    ReversedMerge,
    /// None of its parents is the trusted commit or a verified one, so no policy governs it.
    UnrelatedHistory,
    /// It has no signature.
    Unsigned,
    /// Its signature is not an SSH signature by an accepted key type.
    UnsupportedSignature,
    /// Its signature does not match its content.
    BadSignature,
    /// No admin of its parent's policy holds the key.
    UnknownSigner,
    /// The admin holding the key is disabled.
    DisabledSigner,
    /// The policy that should govern it is itself invalid.
    InvalidParentPolicy,
    /// It changes a path that can never be part of a site.
    RefusedPath {
        /// The path, as far as it is text.
        path: String,
    },
    /// Its signer may not change one of the paths it changes.
    NotAuthorized {
        /// The first such path.
        path: String,
        /// The rule that forbids it, when one does rather than none allowing it.
        rule: Option<RuleId>,
    },
    /// It leaves the site with an invalid policy.
    InvalidPolicy,
}

impl RefusalReason {
    /// The reason's name in reports and metrics, such as `not_authorized`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::ReversedMerge => "reversed_merge",
            Self::UnrelatedHistory => "unrelated_history",
            Self::Unsigned => "unsigned",
            Self::UnsupportedSignature => "unsupported_signature",
            Self::BadSignature => "bad_signature",
            Self::UnknownSigner => "unknown_signer",
            Self::DisabledSigner => "disabled_signer",
            Self::InvalidParentPolicy => "invalid_parent_policy",
            Self::RefusedPath { .. } => "refused_path",
            Self::NotAuthorized { .. } => "not_authorized",
            Self::InvalidPolicy => "invalid_policy",
        }
    }
}

/// A refused commit: who signed it, as far as that is known, and why it was refused. `Display`
/// writes the reason as a sentence about the commit, with control characters escaped.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Refusal {
    /// The commit.
    pub commit: CommitId,
    /// The admin whose key signed it.
    pub signer: Option<IdentityName>,
    /// The key that signed it.
    pub key: Option<KeyFingerprint>,
    /// Why it was refused.
    pub reason: RefusalReason,
}

impl Refusal {
    /// The signer and their key as reports name them.
    fn signer_and_key(&self) -> (String, &str) {
        (
            self.signer.as_ref().map_or_else(
                || "an unknown signer".to_owned(),
                |name| format!("admin:{name}"),
            ),
            self.key.as_ref().map_or("unknown", KeyFingerprint::as_str),
        )
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (signer, key) = self.signer_and_key();
        match &self.reason {
            RefusalReason::ReversedMerge => f.write_str(
                "it merges the branch into another line of history; rebase, or merge into the \
                 branch instead",
            ),
            RefusalReason::UnrelatedHistory => {
                f.write_str("it does not descend from the trusted commit or a verified commit")
            }
            RefusalReason::Unsigned => f.write_str("it is not signed"),
            RefusalReason::UnsupportedSignature => {
                f.write_str("its signature is not an SSH signature by a supported key type")
            }
            RefusalReason::BadSignature => {
                f.write_str("its signature is not valid for its content")
            }
            RefusalReason::UnknownSigner => {
                write!(f, "key {key} belongs to no admin in the policy")
            }
            RefusalReason::DisabledSigner => write!(f, "{signer} is disabled (key {key})"),
            RefusalReason::InvalidParentPolicy => {
                f.write_str("the trusted commit's policy is invalid")
            }
            RefusalReason::RefusedPath { path } => write!(
                f,
                "it changes {}, which cannot be part of a site",
                printable(path)
            ),
            RefusalReason::NotAuthorized { path, rule } => {
                let by = rule
                    .as_ref()
                    .map_or_else(String::new, |rule| format!(" by {rule}"));
                write!(
                    f,
                    "{signer} may not change {} (key {key}){by}",
                    printable(path)
                )
            }
            RefusalReason::InvalidPolicy => f.write_str("its policy is invalid"),
        }
    }
}

/// `text` with control characters escaped, so a hostile path cannot drive a terminal.
fn printable(text: &str) -> String {
    text.chars()
        .fold(String::with_capacity(text.len()), |mut shown, c| {
            if c.is_control() {
                shown.extend(c.escape_default());
            } else {
                shown.push(c);
            }
            shown
        })
}

/// What verifying one commit found.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CommitVerdict {
    /// An enabled admin signed it, and may change every path it changes.
    Accepted {
        /// The admin.
        signer: IdentityName,
        /// The key they signed it with.
        key: KeyFingerprint,
    },
    /// It must not be served.
    Refused(Refusal),
}

impl CommitVerdict {
    /// The refusal, when the commit was refused.
    #[must_use]
    pub const fn refusal(&self) -> Option<&Refusal> {
        match self {
            Self::Accepted { .. } => None,
            Self::Refused(refusal) => Some(refusal),
        }
    }
}

/// The newest verified commit of each environment branch. Every commit in the history of one of
/// them was verified by this instance, or comes before its trusted commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerifiedRecord(BTreeMap<BranchName, CommitId>);

impl VerifiedRecord {
    /// The newest verified commit of `branch`.
    #[must_use]
    pub fn get(&self, branch: &BranchName) -> Option<&CommitId> {
        self.0.get(branch)
    }

    /// This record with `commit` as the newest verified commit of `branch`.
    #[must_use]
    pub fn with(mut self, branch: BranchName, commit: CommitId) -> Self {
        self.0.insert(branch, commit);
        self
    }

    /// Every branch and its commit, in branch-name order.
    pub fn iter(&self) -> impl Iterator<Item = (&BranchName, &CommitId)> {
        self.0.iter()
    }
}
