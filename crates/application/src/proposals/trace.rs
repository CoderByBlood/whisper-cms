//! What a developer is shown of a request, in headers of its answer
//! (specs/026-plugin-response-proposals research R13, contracts/http.md).

use std::time::Duration;

use domain::policy::ExtensionId;
use domain::proposal::{Proposal, ProposalRefusal};

use super::{Collected, Made};
use crate::extensions::{Invocation, TraceHeaders};
use crate::themes::Chosen;

/// The most bytes of each header.
const LIMIT: usize = 4_096;

/// Which handlers ran for one request, and what they proposed that was refused. There is one in
/// development mode only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RequestTrace {
    handlers: Vec<String>,
    refused: Vec<String>,
}

impl RequestTrace {
    /// Adds that the handler of `extension` for the event named `event` ended as `outcome` after `time`, and what the
    /// sandbox gave of it, if it ran.
    pub(crate) fn add(
        &mut self,
        (extension, event): (&ExtensionId, &str),
        (outcome, time): (&str, Duration),
        result: Option<&Invocation>,
    ) {
        let time = time.as_secs_f64() * 1_000.0;
        let handler = format!("{extension} {event} {outcome} {time:.1}ms");
        self.handlers.push(handler);
        let refused = result.into_iter().flat_map(|result| &result.refused);
        self.refused
            .extend(refused.map(|(reason, times)| refusal(extension, *reason, *times)));
    }

    /// The headers for an answer that was `made`, for which plugins proposed `collected`. An answer
    /// that is neither the theme's nor that of an endpoint has none.
    pub(crate) fn headers(&self, made: &Made<'_>, collected: &Collected) -> TraceHeaders {
        let route = match made {
            Made::Page(page) => page.route.as_deref(),
            Made::Detour(route) => *route,
            Made::Endpoint => None,
            Made::Other => return Vec::new(),
        };
        let templates = match made {
            Made::Page(page) => page.chosen.as_deref().map_or_default(tried),
            _ => Vec::new(),
        };
        let of = match made {
            Made::Page(page) => page
                .chosen
                .as_deref()
                .map(|chosen| chosen.theme.to_string()),
            _ => None,
        };
        let decided = collected.decided().map(|(plugin, proposal, decision)| {
            let (kind, what) = (proposal.kind().as_str(), subject(proposal));
            format!("{plugin} {kind}{what} {}", decision.as_str())
        });
        let proposals: Vec<_> = decided.chain(self.refused.iter().cloned()).collect();
        let headers = [
            ("x-whisper-route", route.map(str::to_owned)),
            ("x-whisper-template", listed(&templates)),
            ("x-whisper-template-theme", of),
            ("x-whisper-handlers", listed(&self.handlers)),
            ("x-whisper-proposals", listed(&proposals)),
        ];
        let there = |(name, value): (_, Option<String>)| value.map(|value| (name, value));
        headers.into_iter().filter_map(there).collect()
    }
}

/// The names of templates that were tried for `chosen`, each with what came of it.
fn tried(chosen: &Chosen) -> Vec<String> {
    let names = chosen.tried.iter();
    names
        .map(|name| {
            let used = *name == chosen.template;
            format!("{name} {}", if used { "used" } else { "-" })
        })
        .collect()
}

/// A proposal of `extension` that was refused for `reason`, so many `times`.
fn refusal(extension: &ExtensionId, reason: ProposalRefusal, times: u64) -> String {
    let more = if times > 1 {
        format!(" {times}x")
    } else {
        String::new()
    };
    format!("{extension} refused:{}{more}", reason.as_str())
}

/// Which header `proposal` adds, where it inserts or adds an entry, or which widget it gives, and never what.
fn subject(proposal: &Proposal) -> String {
    match proposal {
        Proposal::Detour(_) => String::new(),
        Proposal::Header(header) => format!(" {}", header.name()),
        Proposal::Insertion(one) => format!(" {}", one.place().as_str()),
        Proposal::Menu(one) => format!(" {}", one.location()),
        Proposal::Widget(one) => format!(" {}", one.name()),
    }
}

/// `entries` in a header, as many as fit, and how many do not. `None` when there are none.
fn listed(entries: &[String]) -> Option<String> {
    let room = LIMIT - format!(", +{} more", entries.len()).len();
    let mut text = String::new();
    let mut shown = 0;
    for entry in entries {
        let between = if text.is_empty() { "" } else { ", " };
        if text.len() + between.len() + entry.len() > room {
            break;
        }
        text.push_str(between);
        text.push_str(entry);
        shown += 1;
    }
    let left = entries.len() - shown;
    if left > 0 {
        text.push_str(", +");
        text.push_str(&left.to_string());
        text.push_str(" more");
    }
    (!text.is_empty()).then_some(text)
}
