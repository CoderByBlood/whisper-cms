//! A runner of external programs that answers as a test says.

use std::path::Path;
use std::sync::Mutex;

use xtask::{ToolError, ToolOutput, ToolRunner};

use crate::locked::locked;

pub(crate) type Answer = fn(&str, &[&str]) -> Result<ToolOutput, ToolError>;

/// Answers with a function of the program and its arguments, and records every call.
pub(crate) struct Fake {
    answer: Answer,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Fake {
    pub(crate) fn new(answer: Answer) -> Self {
        Self {
            answer,
            calls: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn calls(&self) -> Vec<Vec<String>> {
        locked(&self.calls).clone()
    }
}

impl ToolRunner for Fake {
    fn run(&self, program: &str, args: &[&str], _dir: &Path) -> Result<ToolOutput, ToolError> {
        locked(&self.calls).push(
            std::iter::once(program)
                .chain(args.iter().copied())
                .map(str::to_owned)
                .collect(),
        );
        (self.answer)(program, args)
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "fake runners return this directly as their answer"
)]
pub(crate) fn out(status: i32, stdout: &str) -> Result<ToolOutput, ToolError> {
    Ok(ToolOutput {
        status,
        stdout: stdout.into(),
        stderr: if status == 0 {
            String::new()
        } else {
            "boom".into()
        },
    })
}
