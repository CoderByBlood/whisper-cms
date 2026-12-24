//! Native Rust tests of WhisperCMS plugins and themes: build one, and run it in the harness of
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
//!
//! A theme is asked for the addresses of a site, which is a folder beside its tests:
//!
//! ```no_run
//! use whispercms_test::{Expect, Plugin, Step};
//!
//! let theme = Plugin::build("themes/plain")?;
//! theme
//!     .test("a post")
//!     .site("themes/plain/tests/site")
//!     .moment("2026-12-21T09:00:00Z")
//!     .send(Step::get("/2026/12/hello/").expect(
//!         Expect::nothing().route("post").status(200).page("<h1>Hello</h1>"),
//!     ))
//!     .run()?
//!     .assert_passed();
//! # Ok::<(), whispercms_test::Error>(())
//! ```

mod process;
mod report;
mod test;
mod toml;

pub use process::{Error, Whisper};
pub use report::{Answer, Difference, Level, Line, Outcome, Reply, Report, StepResult};
pub use test::{Expect, Given, Plugin, Step, Test};
