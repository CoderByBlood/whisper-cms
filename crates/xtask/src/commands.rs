//! Running a planned list of commands, then deciding the outcome from their results without
//! generics, so every decision is measured by one coverage instantiation.

use std::path::Path;

use crate::report::{Finding, Outcome};
use crate::runner::{ToolError, ToolOutput, ToolRunner};
use crate::tools::failure_message;

/// A command a guardrail runs: the program, its arguments, and what to call it in findings.
#[derive(Clone, Debug)]
pub(crate) struct Planned {
    pub program: String,
    pub args: Vec<String>,
    pub label: String,
}

impl Planned {
    pub(crate) fn new(program: &str, args: Vec<String>, label: impl Into<String>) -> Self {
        Self {
            program: program.to_owned(),
            args,
            label: label.into(),
        }
    }

    /// The command line as a contributor would type it.
    pub(crate) fn command_line(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// A planned command with what running it produced.
pub(crate) type Ran = (Planned, Result<ToolOutput, ToolError>);

/// Runs every planned command in `dir`.
pub(crate) fn run_all<R: ToolRunner>(planned: Vec<Planned>, dir: &Path, runner: &R) -> Vec<Ran> {
    planned
        .into_iter()
        .map(|command| {
            let args: Vec<&str> = command.args.iter().map(String::as_str).collect();
            let result = runner.run(&command.program, &args, dir);
            (command, result)
        })
        .collect()
}

/// The output of a command that did not succeed, or `None` when it did.
pub(crate) fn failure(result: &Result<ToolOutput, ToolError>) -> Option<String> {
    match result {
        Err(error) => Some(error.to_string()),
        Ok(output) if output.success() => None,
        Ok(output) => Some(failure_message(output)),
    }
}

/// What a command that succeeded wrote to its standard output, or the output of one that did not.
pub(crate) fn printed(result: Result<ToolOutput, ToolError>) -> Result<String, String> {
    match result {
        Ok(output) if output.success() => Ok(output.stdout),
        Ok(output) => Err(failure_message(&output)),
        Err(error) => Err(error.to_string()),
    }
}

/// Passed when every command succeeded; otherwise one finding per failed command.
pub(crate) fn outcome_of_runs(rule: &str, ran: &[Ran]) -> Outcome {
    Outcome::from_findings(
        ran.iter()
            .filter_map(|(command, result)| {
                failure(result).map(|output| {
                    Finding::new(
                        rule,
                        command.label.clone(),
                        format!("`{}` failed:\n{output}", command.command_line()),
                    )
                })
            })
            .collect(),
    )
}
