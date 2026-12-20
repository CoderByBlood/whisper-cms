//! The conformance suite of the `Sandbox` port.

use std::collections::BTreeMap;

use application::extensions::{Invocation, LineLevel, LogLine, Sandbox};
use domain::extension::{Access, Capability, Ending, EntryPoint, Need};

use super::verdict;
use crate::packages::modules;

/// The modules that [`check`] runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Samples {
    /// Has no entry point, and nothing else.
    pub silent: Vec<u8>,
    /// Writes the line `hello` as information when the server starts.
    pub writing: Vec<u8>,
    /// Does what WebAssembly does not allow when the server starts.
    pub faulty: Vec<u8>,
    /// Never comes to its end when the server starts.
    pub endless: Vec<u8>,
    /// Is no module.
    pub broken: Vec<u8>,
}

impl Default for Samples {
    fn default() -> Self {
        Self {
            silent: modules::small(),
            writing: modules::writing(1, "hello"),
            faulty: modules::text("(module (func (export \"whispercms_start\") unreachable))"),
            endless: modules::text("(module (func (export \"whispercms_start\") (loop br 0)))"),
            broken: b"nothing".to_vec(),
        }
    }
}

/// The access of an extension that requests to write to the log, and does or does not get it.
#[must_use]
pub fn log_access(granted: bool) -> Access {
    let requests = BTreeMap::from([(Capability::Log, Need::Optional)]);
    let grants = granted.then_some(Capability::Log).into_iter().collect();
    Access::decide(&requests, &grants).unwrap_or_default()
}

/// Checks through the port only that each of [`Samples::default`] ends as it must, each time.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(sandbox: &impl Sandbox) -> Result<(), String> {
    let samples = Samples::default();
    let run = |module: &[u8], granted| {
        sandbox.prepare(module).ok().and_then(|module| {
            let once = || sandbox.run(&module, EntryPoint::Start, &log_access(granted));
            let (first, second) = (once(), once());
            let late = [&first, &second].map(|one| one.ending == Ending::OutOfTime);
            // Time, unlike work, may run out on one machine and not on another.
            (first == second || late.contains(&true)).then_some(first)
        })
    };
    let ending = |module| run(module, true).map(|result: Invocation| result.ending);
    let hello = LogLine {
        level: LineLevel::Info,
        text: "hello".to_owned(),
    };
    let writing = run(&samples.writing, true);
    let denied = run(&samples.writing, false);
    verdict(
        "Sandbox",
        [
            (
                run(&samples.silent, true) == Some(Invocation::ended(Ending::Completed)),
                "a module without the entry point must come to its end without any work",
            ),
            (
                writing.as_ref().is_some_and(|result| {
                    result.ending == Ending::Completed
                        && result.lines == [hello]
                        && result.denied.is_empty()
                }),
                "a line of an extension that may write must be given back",
            ),
            (
                denied.as_ref().is_some_and(|result| {
                    result.ending == Ending::Completed
                        && result.lines.is_empty()
                        && result.denied == BTreeMap::from([(Capability::Log, 1)])
                }),
                "a line of an extension that may not write must be denied and counted",
            ),
            (
                matches!(ending(&samples.faulty), Some(Ending::Fault { .. })),
                "a fault must end the invocation as one",
            ),
            (
                matches!(
                    ending(&samples.endless),
                    Some(Ending::OutOfWork | Ending::OutOfTime)
                ),
                "a module that never ends must be stopped",
            ),
            (
                sandbox.prepare(&samples.broken).is_err(),
                "what is no module must not be accepted",
            ),
        ],
    )
}
