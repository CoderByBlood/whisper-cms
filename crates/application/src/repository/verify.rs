//! Verifying the new commits of a history, each by the policy of its first parent
//! (specs/008-commit-signer-verification, research R3 to R5).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use domain::repository::{CommitId, CommitVerdict, Refusal, RefusalReason};

use super::{
    ChangedPath, CommitRecord, Evidence, GitError, SignatureVerifier, SignedContent,
    SiteRepository, judge,
};
use crate::configuration::ConfigurationFiles;
use crate::policy::{LoadedPolicy, POLICY_DIRECTORY, PolicyEngine, load_policy_at};
use crate::telemetry::catalogue::GIT_COMMITS;
use crate::telemetry::{Label, Metrics};

/// What verifying commits needs.
#[derive(Debug)]
pub struct Verification<'a, S, F, E, M> {
    /// Verifies signatures.
    pub verifier: &'a S,
    /// Parses the policy files of commits.
    pub files: &'a F,
    /// Decides who may change which paths.
    pub engine: &'a E,
    /// The commit trusted as-is, with its history.
    pub trusted: &'a CommitId,
    /// Where commits and operations are counted.
    pub metrics: &'a M,
}

/// How far a branch may follow a history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stop {
    /// The newest commit on the first-parent line whose new history is all accepted; `None` when
    /// there is none.
    pub commit: Option<CommitId>,
    /// How many new commits its history has, all accepted.
    pub verified: usize,
    /// The first refused commit beyond it, parents first; `None` when the branch may follow the
    /// history to its end.
    pub refusal: Option<Refusal>,
}

/// A new commit and its verdict.
#[derive(Clone, Debug)]
struct Judged {
    parents: Vec<CommitId>,
    /// `None` when it was not judged, because a commit in its history was refused.
    verdict: Option<CommitVerdict>,
}

impl Judged {
    /// Whether it, and so every new commit in its history, was accepted.
    const fn accepted(&self) -> bool {
        matches!(self.verdict, Some(CommitVerdict::Accepted { .. }))
    }
}

/// The verdicts on the new commits of one or more histories.
#[derive(Clone, Debug, Default)]
pub struct Chain {
    judged: BTreeMap<CommitId, Judged>,
    /// Every new commit, parents first.
    order: Vec<CommitId>,
}

impl Chain {
    /// How far a branch may follow the history of `tip`, one of the commits verified.
    #[must_use]
    pub fn stop(&self, tip: &CommitId) -> Stop {
        let mut line = Some(tip);
        while let Some(judged) = line
            .and_then(|commit| self.judged.get(commit))
            .filter(|judged| !judged.accepted())
        {
            line = judged.parents.first();
        }
        let beyond = self.history(tip);
        let refusal = self
            .order
            .iter()
            .filter(|commit| beyond.contains(commit))
            .filter_map(|commit| self.judged.get(commit))
            .find_map(|judged| judged.verdict.as_ref().and_then(CommitVerdict::refusal))
            .cloned();
        Stop {
            commit: line.cloned(),
            verified: line.map_or(0, |commit| self.history(commit).len()),
            refusal,
        }
    }

    /// The new commits that are `tip` or in its history.
    fn history<'a>(&'a self, tip: &'a CommitId) -> BTreeSet<&'a CommitId> {
        let mut found = BTreeSet::new();
        let mut pending = vec![tip];
        while let Some(commit) = pending.pop() {
            if let Some(judged) = self.judged.get(commit)
                && found.insert(commit)
            {
                pending.extend(&judged.parents);
            }
        }
        found
    }
}

/// A policy, or `None` when it is invalid, shared by the commits it governs.
type Policy<C> = Rc<Option<LoadedPolicy<C>>>;

/// Judges every commit that is one of `tips` or in their histories, but neither one of `hidden`
/// nor in the history of one: parents before children, each once, and each by the policy of its
/// first parent. A commit that changes the policy must leave it valid. Nothing that descends from
/// a refused commit is judged.
///
/// Counts each verdict in `whisper.git.commits` and emits a `WARN` event for each refusal.
///
/// # Errors
///
/// The errors of the [`SiteRepository`] operations it uses.
pub fn verify_commits<S, F, E, M>(
    repository: &impl SiteRepository,
    verification: &Verification<'_, S, F, E, M>,
    hidden: &[CommitId],
    tips: &[CommitId],
) -> Result<Chain, GitError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    let mut known = hidden.to_vec();
    let mut records = BTreeMap::new();
    for tip in tips {
        let found = repository.commits(&known, tip)?;
        records.extend(found.into_iter().map(|record| (record.id.clone(), record)));
        known.push(tip.clone());
    }
    let mut policies = BTreeMap::new();
    let mut chain = Chain::default();
    for record in parents_first(&records, tips) {
        let stopped = record
            .parents
            .iter()
            .filter_map(|parent| chain.judged.get(parent))
            .any(|parent| !parent.accepted());
        let verdict = if stopped {
            None
        } else {
            Some(verdict(repository, verification, record, &mut policies)?)
        };
        if let Some(verdict) = &verdict {
            report(verification.metrics, verdict.refusal());
        }
        chain.order.push(record.id.clone());
        chain.judged.insert(
            record.id.clone(),
            Judged {
                parents: record.parents.clone(),
                verdict,
            },
        );
    }
    Ok(chain)
}

/// The records of `records` in the histories of `tips`, parents before children.
fn parents_first<'a>(
    records: &'a BTreeMap<CommitId, CommitRecord>,
    tips: &'a [CommitId],
) -> Vec<&'a CommitRecord> {
    let mut order = Vec::new();
    let mut done = BTreeSet::new();
    let mut pending: Vec<(&CommitId, bool)> = tips.iter().rev().map(|tip| (tip, false)).collect();
    while let Some((id, parents_done)) = pending.pop() {
        if let Some(record) = records.get(id).filter(|_| !done.contains(id)) {
            if parents_done {
                done.insert(id);
                order.push(record);
            } else {
                pending.push((id, true));
                pending.extend(record.parents.iter().rev().map(|parent| (parent, false)));
            }
        }
    }
    order
}

/// The verdict on `record`, whose new parents were all accepted; `policies` holds the policies
/// loaded so far, by commit, and gains this commit's when it is accepted.
fn verdict<S, F, E, M>(
    repository: &impl SiteRepository,
    verification: &Verification<'_, S, F, E, M>,
    record: &CommitRecord,
    policies: &mut BTreeMap<CommitId, Policy<E::Compiled>>,
) -> Result<CommitVerdict, GitError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    let load = |commit| load_policy_at(repository, verification.files, verification.engine, commit);
    let Some(parent) = record.parents.first() else {
        return Ok(CommitVerdict::Refused(Refusal {
            commit: record.id.clone(),
            signer: None,
            key: None,
            reason: RefusalReason::UnrelatedHistory,
        }));
    };
    let policy = if let Some(policy) = policies.get(parent) {
        Rc::clone(policy)
    } else {
        let loaded = Rc::new(load(parent)?.ok());
        policies.insert(parent.clone(), Rc::clone(&loaded));
        loaded
    };
    let mut evidence = Evidence {
        signature: record.signature.as_ref().map(|signature| {
            verification
                .verifier
                .verify(SignedContent::Commit, signature, &record.payload)
        }),
        policy: policy.as_ref().as_ref(),
        paths: &[],
    };
    let judged = |evidence: &Evidence<'_, E::Compiled>| {
        judge(
            verification.engine,
            verification.metrics,
            &record.id,
            evidence,
        )
    };
    // Only a signer's commit has its trees read: they can be made costly to compare.
    let signer = judged(&evidence);
    if signer.refusal().is_some() {
        return Ok(signer);
    }
    let paths = repository.changed_paths(&record.id)?;
    evidence.paths = &paths;
    let verdict = judged(&evidence);
    let CommitVerdict::Accepted { signer, key } = &verdict else {
        return Ok(verdict);
    };
    if paths.iter().any(changes_policy) {
        match load(&record.id)? {
            Ok(own) => policies.insert(record.id.clone(), Rc::new(Some(own))),
            Err(_) => {
                return Ok(CommitVerdict::Refused(Refusal {
                    commit: record.id.clone(),
                    signer: Some(signer.clone()),
                    key: Some(key.clone()),
                    reason: RefusalReason::InvalidPolicy,
                }));
            }
        };
    } else {
        policies.insert(record.id.clone(), policy);
    }
    Ok(verdict)
}

/// Whether `path` is the policy directory or in it.
fn changes_policy(path: &ChangedPath) -> bool {
    matches!(path, ChangedPath::Valid(path) if path.components().next() == Some(POLICY_DIRECTORY))
}

/// Counts a verdict, and emits a `WARN` event when it is a `refusal` (FR-018).
pub(super) fn report(metrics: &impl Metrics, refusal: Option<&Refusal>) {
    let (outcome, reason) = refusal.map_or(("accepted", "none"), |refusal| {
        ("refused", refusal.reason.kind())
    });
    metrics.add(
        &GIT_COMMITS,
        1,
        &[Label::new("outcome", outcome), Label::new("reason", reason)],
    );
    if let Some(refusal) = refusal {
        warn(refusal);
    }
}

/// The `WARN` event for `refusal`.
fn warn(refusal: &Refusal) {
    let path = match &refusal.reason {
        RefusalReason::RefusedPath { path } | RefusalReason::NotAuthorized { path, .. } => {
            path.escape_debug().to_string()
        }
        _ => "-".to_owned(),
    };
    let signer = refusal
        .signer
        .as_ref()
        .map_or_else(|| "-".to_owned(), |name| format!("admin:{name}"));
    tracing::warn!(
        commit = %refusal.commit,
        identity = signer,
        key = refusal.key.as_ref().map_or("-", |key| key.as_str()),
        reason = refusal.reason.kind(),
        path,
        "commit refused"
    );
}
