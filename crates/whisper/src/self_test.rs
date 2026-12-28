//! The hidden `self-test` command: emits telemetry at every level and, on request, fails with a
//! three-level error chain (contracts/whisper-cli.md).

use domain::Sensitive;

use crate::cli::{FailKind, SelfTestArgs};
use crate::report::ExitStatus;
use crate::swap::told_of_a_fault;

/// The outermost error of a simulated failure.
#[derive(Debug, thiserror::Error)]
#[error("self-test failed ({kind})")]
pub struct SelfTestError {
    kind: Kind,
    #[source]
    source: StepError,
}

impl SelfTestError {
    /// The exit status for this failure.
    pub const fn status(&self) -> ExitStatus {
        match self.kind.0 {
            FailKind::Input => ExitStatus::InvalidInput,
            FailKind::Configuration => ExitStatus::InvalidConfiguration,
            FailKind::Unavailable => ExitStatus::Unavailable,
            FailKind::Internal => ExitStatus::Failure,
        }
    }
}

/// The middle layer: which step failed.
#[derive(Debug, thiserror::Error)]
#[error("self-test step {step} could not complete")]
pub struct StepError {
    step: u32,
    #[source]
    source: CheckError,
}

/// The innermost cause.
#[derive(Debug, thiserror::Error)]
#[error("simulated {kind} failure while checking the telemetry with secret {secret}")]
pub struct CheckError {
    kind: Kind,
    secret: Sensitive<&'static str>,
}

/// The value every self-test event and error carries, which must never appear in any output.
const SECRET: &str = "self-test-secret";

/// A failure kind, displayed as typed on the command line.
#[derive(Clone, Copy, Debug)]
struct Kind(FailKind);

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            FailKind::Input => "input",
            FailKind::Configuration => "configuration",
            FailKind::Unavailable => "unavailable",
            FailKind::Internal => "internal",
        })
    }
}

/// Runs the self-test: spans `whisper.self_test` and `whisper.self_test.step`, one event per
/// level, then the requested failure, if any.
///
/// # Errors
///
/// [`SelfTestError`] when `args.fail` names a failure kind.
pub fn run(args: &SelfTestArgs) -> Result<(), SelfTestError> {
    let _test = tracing::info_span!("whisper.self_test", check = "telemetry").entered();
    let _step = tracing::info_span!("whisper.self_test.step", step = 1).entered();
    let secret = Sensitive::new(SECRET);
    tracing::trace!(%secret, "self-test trace");
    tracing::debug!(%secret, "self-test debug");
    tracing::info!(%secret, "self-test info");
    tracing::warn!(%secret, "self-test warn");
    tracing::error!(%secret, "self-test error");
    if args.swap
        && let Some(failure) = told_of_a_fault()
    {
        let step = failure.step.as_str();
        tracing::warn!(step, reason = failure.reason, "self-test swap");
    }
    args.fail.map_or(Ok(()), |kind| {
        let kind = Kind(kind);
        Err(SelfTestError {
            kind,
            source: StepError {
                step: 1,
                source: CheckError { kind, secret },
            },
        })
    })
}
