//! The policy evaluator port (contracts/library-api.md). Its conformance suite is in
//! `testkit::conformance::policy_engine`.

use std::path::PathBuf;

use domain::policy::{PolicySet, Question, RuleId};

use crate::configuration::Invalid;

/// The text of one of the owner's Cedar policy files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CedarSource {
    /// The file's path, as problems name it.
    pub path: PathBuf,
    /// The file's text.
    pub text: String,
}

/// What the evaluator decided, before the constitution's rules and attribution are added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineVerdict {
    /// A `permit` rule applies and no `forbid` rule does; `rule` is the first deciding rule in
    /// byte order of identifiers.
    Permit {
        /// The deciding rule.
        rule: RuleId,
    },
    /// A `forbid` rule applies; `rule` is the first such rule in byte order of identifiers.
    Forbid {
        /// The deciding rule.
        rule: RuleId,
    },
    /// No rule applies.
    NoDecision,
}

/// Evaluates policy. The compiled form is the adapter's own type, so dispatch is static.
pub trait PolicyEngine {
    /// The policies ready to evaluate.
    type Compiled;

    /// Translates the validated `set` into the evaluator's rules and checks the owner's `cedar`
    /// files against the action catalogue, together.
    ///
    /// # Errors
    ///
    /// [`Invalid`] with every problem in the Cedar files, each with its file and, when known,
    /// its position.
    fn compile(&self, set: &PolicySet, cedar: &[CedarSource]) -> Result<Self::Compiled, Invalid>;

    /// The canonical forms of the policies of the Cedar files, one string each, in any order:
    /// they ignore comments and formatting and change when a rule changes (research R9).
    fn canonical(&self, compiled: &Self::Compiled) -> Vec<String>;

    /// Answers `question` with the compiled policies of `set`. The same inputs always give the
    /// same verdict.
    fn evaluate(
        &self,
        compiled: &Self::Compiled,
        set: &PolicySet,
        question: &Question,
    ) -> EngineVerdict;
}
