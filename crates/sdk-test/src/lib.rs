//! Native Rust tests of WhisperCMS plugins: build a plugin, and run it in the harness of
//! `whisper extension test`, which runs it as a server would (specs/024-extension-sdk
//! contracts/sdk-rust.md).
//!
//! Nothing here decides an outcome: each test is written as a test file and run by `whisper`, and
//! a [`Report`] is what `whisper` reported.
//!
//! ```no_run
//! use whispercms_test::{Expect, Level, Outcome, Plugin, Step};
//!
//! let plugin = Plugin::build("plugins/hello")?;
//! plugin
//!     .test("logs the path")
//!     .send(
//!         Step::request("GET", "/hello").expect(
//!             Expect::outcome(Outcome::Completed).line(Level::Info, "/hello"),
//!         ),
//!     )
//!     .run()?
//!     .assert_passed();
//! # Ok::<(), whispercms_test::Error>(())
//! ```

mod process;
mod report;
mod test;
mod toml;

pub use process::{Error, Whisper};
pub use report::{Difference, Level, Line, Outcome, Report, StepResult};
pub use test::{Expect, Plugin, Step, Test};
