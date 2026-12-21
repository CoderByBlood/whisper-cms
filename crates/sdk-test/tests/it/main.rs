//! Contract tests of `whispercms-test`, against the real `whisper` (specs/024-extension-sdk
//! contracts/sdk-rust.md).

#![expect(clippy::panic, reason = "a test fails by panicking")]

mod build;
mod run;
mod support;
