//! The policy adapter: implements the `PolicyEngine` port with Cedar. It translates the validated
//! TOML policy set into Cedar policies and entities, checks the owner's `.cedar` files against a
//! schema generated from the action catalogue, and evaluates every question with both sets
//! together; a `forbid` overrides any `permit` (specs/005-policy-engine, research R1, R6, R7).
//!
//! It builds for macOS, Windows, and Linux. It does not yet build for the mobile targets without
//! their platform SDKs, because Cedar depends on `stacker` (technical debt TD-15).

mod compile;
mod evaluate;
mod schema;
mod translate;

use application::configuration::Invalid;
use application::policy::{CedarSource, EngineVerdict, PolicyEngine};
use domain::policy::{PolicySet, Question};

pub use compile::CedarPolicies;
pub use schema::cedar_schema;

/// The Cedar policy engine.
#[derive(Clone, Copy, Debug, Default)]
pub struct CedarEngine;

impl PolicyEngine for CedarEngine {
    type Compiled = CedarPolicies;

    fn compile(&self, set: &PolicySet, cedar: &[CedarSource]) -> Result<CedarPolicies, Invalid> {
        compile::compile(set, cedar)
    }

    fn canonical(&self, compiled: &CedarPolicies) -> Vec<String> {
        compiled.canonical.clone()
    }

    fn evaluate(
        &self,
        compiled: &CedarPolicies,
        set: &PolicySet,
        question: &Question,
    ) -> EngineVerdict {
        evaluate::evaluate(compiled, set, question)
    }
}
