//! What services do with the calls of a plugin in a test
//! (specs/028-outbound-network/contracts/test-file.md).

use application::configuration::{Key, Node};
use domain::extension::trial::MadeUpAnswer;
use domain::proposal::{Proposal, ProposalRefusal};
use domain::service::{CallFailure, ServiceAnswer, ServiceHost, ServiceMethod};

use super::{Reader, WrittenProposal, get, listed};

/// What an entry has.
const KEYS: [&str; 12] = [
    "host",
    "method",
    "path",
    "headers",
    "message",
    "note",
    "status",
    "fails",
    "type",
    "answer_headers",
    "content",
    "content_file",
];

/// What only an answer has, and no failure.
const OF_ANSWERS: [&str; 4] = ["type", "answer_headers", "content", "content_file"];

impl<L, C> Reader<'_, L, C>
where
    L: FnMut(&str) -> Result<Vec<u8>, String>,
    C: FnMut(&WrittenProposal<'_>) -> Option<Result<Proposal, ProposalRefusal>>,
{
    /// The answers that a step with `entries` has for calls to services.
    pub(super) fn services(&mut self, entries: &[(Key, Node)]) -> Vec<MadeUpAnswer> {
        let items = get(entries, "services").map(|node| self.array(node, "`services`"));
        let items = items.into_iter().flatten();
        items.filter_map(|item| self.made_up(item)).collect()
    }

    /// The answer of `entry`.
    fn made_up(&mut self, entry: &Node) -> Option<MadeUpAnswer> {
        let entries = self.table(entry, "an entry of `services`");
        self.keys(entries, &KEYS, "an entry of `services`");
        let missing = "an entry of `services` must have the `host` of the service, as in \
                       `host = \"api.mail.example\"`";
        let host = self
            .required(entries, "host", entry.position, missing)
            .and_then(|host| self.host(host));
        let methods = ServiceMethod::ALL.map(ServiceMethod::as_str);
        let method = |name: &str| {
            let mut all = ServiceMethod::ALL.into_iter();
            all.find(|one| one.as_str() == name)
        };
        let method =
            get(entries, "method").and_then(|node| self.named(node, "`method`", &methods, method));
        let mut text = |name: &str| {
            get(entries, name).and_then(|node| self.string(node, &format!("`{name}`")))
        };
        let (path, message, told) = (text("path"), text("message"), text("note"));
        let headers = get(entries, "headers").map_or_default(|node| self.headers(node));
        let gives = self.gives(entry, entries);
        Some(MadeUpAnswer {
            host: host?,
            method,
            path,
            headers,
            message: message.map(String::into_bytes),
            note: told,
            gives: gives?,
        })
    }

    /// The service that `node` names, which is one that the manifest declares.
    fn host(&mut self, node: &Node) -> Option<ServiceHost> {
        let text = self.string(node, "`host`")?;
        let services = self.manifest.services.all();
        let host = ServiceHost::parse(&text).ok();
        let host = host.filter(|host| services.contains_key(host));
        if host.is_none() {
            let names: Vec<&str> = services.keys().map(ServiceHost::as_str).collect();
            let message = format!(
                "the manifest does not declare the service `{text}`; those that it does are {}",
                listed(&names)
            );
            self.problem(node.position, message);
        }
        host
    }

    /// What comes of the call, as the `entries` of `node` say.
    fn gives(
        &mut self,
        node: &Node,
        entries: &[(Key, Node)],
    ) -> Option<Result<ServiceAnswer, CallFailure>> {
        let status = get(entries, "status");
        let Some(fails) = get(entries, "fails") else {
            let missing =
                "an entry of `services` must say what comes of the call, with `status` or `fails`";
            let status = self.required(entries, "status", node.position, missing)?;
            let status = self.integer(status, "`status`", 200, 599);
            let status = status.and_then(|status| u16::try_from(status).ok());
            let of = get(entries, "type").and_then(|node| self.string(node, "`type`"));
            let headers = get(entries, "answer_headers").map_or_default(|node| self.headers(node));
            let of = of.map(|of| ("content-type".to_owned(), of));
            let headers = headers.into_iter().chain(of);
            let headers = headers.map(|(name, value)| (name, value.into_bytes()));
            let content = self.bytes(entries, "content", "content_file");
            let answer =
                ServiceAnswer::new(status?, headers.collect(), content.unwrap_or_default());
            let answer = answer.map_err(|failure| {
                let message = format!(
                    "a plugin would never get this answer: the call would end as `{failure}`, which \
                     `fails = \"{failure}\"` says"
                );
                self.problem(node.position, message);
            });
            return answer.ok().map(Ok);
        };
        let beside = OF_ANSWERS.iter().filter_map(|name| get(entries, name));
        for other in status.into_iter().chain(beside) {
            let message = "a call that fails has no answer; delete this, or `fails`".to_owned();
            self.problem(other.position, message);
        }
        let names = CallFailure::ALL.map(CallFailure::as_str);
        self.named(fails, "`fails`", &names, CallFailure::named)
            .map(Err)
    }
}
