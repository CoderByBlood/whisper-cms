//! `whisper theme parts`: every template, asset, and setting of a child theme, and whose it is, for its author
//! (specs/033-child-themes/contracts/whisper-cli.md).

use std::fmt::Write as _;

use application::telemetry::Metrics;
use application::themes::listed;
use serde_json::{Value, json};

use crate::cli::ThemePartsArgs;
use crate::extension::report::{Done, Refusal, finish};
use crate::parent::{joined, project};
use crate::report::ExitStatus;

/// `whisper theme parts`.
pub fn run(args: &ThemePartsArgs, metrics: &impl Metrics) -> ExitStatus {
    finish(args.format, list(args, metrics))
}

/// The list.
fn list(args: &ThemePartsArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let (child, found) = project(&args.project, &args.parent, metrics)?;
    let theme = joined(&child, &found.parts)?;
    let parts = listed(&theme, &found.parts);
    let mut text = found.line();
    for part in &parts {
        let share = part.share.as_str();
        // A path tells what it is; the name of a setting does not.
        let kind = if part.kind == "setting" {
            "setting "
        } else {
            ""
        };
        let _ = writeln!(text, "{share:<10} {kind}{}", part.name);
    }
    let parts = parts
        .iter()
        .map(|part| json!({ "kind": part.kind, "name": part.name, "state": part.share.as_str() }));
    Ok(Done {
        text,
        outcome: "listed",
        fields: json!({
            "id": theme.child.0.to_string(),
            "parent": found.json(),
            "parts": parts.collect::<Vec<Value>>(),
        }),
    })
}
