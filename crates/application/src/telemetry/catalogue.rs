//! Every metric WhisperCMS records, and the rules their names follow. The table in
//! docs/contributing/observability.md lists the same metrics, which a test checks.

use std::collections::BTreeSet;

use super::{Counter, Gauge, Histogram, Metric, Unit};

/// Wall time of one `whisper` command; `outcome` is `success` or the failure kind.
pub const COMMAND_DURATION: Histogram = Histogram::new(
    "whisper.command.duration",
    Unit::Seconds,
    "Wall time of one whisper command.",
    &["command", "outcome"],
);

/// Time to load and validate configuration; `outcome` is `valid` or `invalid`.
pub const CONFIGURATION_LOAD_DURATION: Histogram = Histogram::new(
    "whisper.configuration.load.duration",
    Unit::Seconds,
    "Time to load and validate configuration.",
    &["outcome"],
);

/// Time to load and validate the policy set; `outcome` is `valid` or `invalid`.
pub const POLICY_LOAD_DURATION: Histogram = Histogram::new(
    "whisper.policy.load.duration",
    Unit::Seconds,
    "Time to load and validate the policy set.",
    &["outcome"],
);

/// Authorization decisions; `outcome` is `allow` or `deny`, `reason` why.
pub const POLICY_DECISIONS: Counter = Counter::new(
    "whisper.policy.decisions",
    Unit::Count,
    "Authorization decisions.",
    &["outcome", "reason"],
);

/// Operations on the secrets store; `operation` is `set`, `list`, `remove`, `read`, or `rekey`,
/// and `outcome` is `success` or the kind of error. Names and values are never labels.
pub const SECRETS_OPERATIONS: Counter = Counter::new(
    "whisper.secrets.operations",
    Unit::Count,
    "Operations on the secrets store.",
    &["operation", "outcome"],
);

/// Operations on the site repository; `operation` is `open`, `clone`, `pull`, `signers`,
/// `verify`, `read`, or `list`, and `outcome` is `success` or the kind of error. Paths and addresses are never
/// labels.
pub const GIT_OPERATIONS: Counter = Counter::new(
    "whisper.git.operations",
    Unit::Count,
    "Operations on the site repository.",
    &["operation", "outcome"],
);

/// Time to clone, pull, or verify the site repository; `operation` is `clone`, `pull`, `signers`
/// (verifying commit signatures), or `verify` (checking integrity).
pub const GIT_DURATION: Histogram = Histogram::new(
    "whisper.git.duration",
    Unit::Seconds,
    "Time to clone, pull, or verify the site repository.",
    &["operation"],
);

/// Commits whose signer was verified; `outcome` is `accepted` or `refused`, and `reason` is the
/// refusal reason or `none`. Commits, signers, and keys are never labels.
pub const GIT_COMMITS: Counter = Counter::new(
    "whisper.git.commits",
    Unit::Count,
    "Commits whose signer was verified.",
    &["outcome", "reason"],
);

/// Extension packages checked; `operation` is `validate`, `seal`, `install`, or `load`, `outcome` is
/// `accepted` or `refused`, and `reason` is the code of the first problem or `none`. Extensions and
/// publishers are never labels.
pub const EXTENSION_CHECKS: Counter = Counter::new(
    "whisper.extension.checks",
    Unit::Count,
    "Extension packages checked.",
    &["operation", "outcome", "reason"],
);

/// Time to check an extension package; `operation` as for [`EXTENSION_CHECKS`]. Packages that are
/// loaded share the check of their modules, so each time includes the wait for the others.
pub const EXTENSION_CHECK_DURATION: Histogram = Histogram::new(
    "whisper.extension.check.duration",
    Unit::Seconds,
    "Time to check an extension package.",
    &["operation"],
);

/// Invocations of extensions; `entry` is `start` or `event`, and `outcome` is `completed`, `fault`,
/// `out-of-work`, `out-of-time`, `busy`, or `quarantined`.
pub const EXTENSION_INVOCATIONS: Counter = Counter::new(
    "whisper.extension.invocations",
    Unit::Count,
    "Invocations of extensions.",
    &["entry", "outcome"],
);

/// Time that an invocation took, with the wait for a free place; `entry` as for
/// [`EXTENSION_INVOCATIONS`]. Those in quarantine do not take place.
pub const EXTENSION_INVOCATION_DURATION: Histogram = Histogram::new(
    "whisper.extension.invocation.duration",
    Unit::Seconds,
    "Time that an invocation of an extension took.",
    &["entry"],
);

/// Calls that were denied, as the policy does not grant the `capability`.
pub const EXTENSION_DENIALS: Counter = Counter::new(
    "whisper.extension.denials",
    Unit::Count,
    "Calls of extensions that were denied.",
    &["capability"],
);

/// Calls that the phase of an invocation does not allow, by the `call`, such as `events.read`
/// (specs/022-event-bus-phases research R6).
pub const EXTENSION_OUT_OF_PHASE: Counter = Counter::new(
    "whisper.extension.out_of_phase",
    Unit::Count,
    "Calls of extensions that their phase does not allow.",
    &["call"],
);

/// What became of the proposals that were taken from plugins, by `kind`, such as `header`, and
/// `decision`, such as `applied` (specs/026-plugin-response-proposals contracts/library-api.md).
pub const PROPOSALS: Counter = Counter::new(
    "whisper.proposals",
    Unit::Count,
    "Proposals of plugins, by what became of them.",
    &["kind", "decision"],
);

/// Proposals that were refused when they were made, by the `reason`, such as `too-large`.
pub const PROPOSALS_REFUSED: Counter = Counter::new(
    "whisper.proposals.refused",
    Unit::Count,
    "Proposals of plugins that were refused.",
    &["reason"],
);

/// Events that plugins emitted and that were taken; `outcome` is `sent`, `unheard` when nobody may
/// receive it, or `discarded` when its handler failed or left too little for the calls that it would
/// cause (specs/081-plugin-events contracts/configuration.md).
pub const EVENTS_EMITTED: Counter = Counter::new(
    "whisper.events.emitted",
    Unit::Count,
    "Events that plugins emitted.",
    &["outcome"],
);

/// Calls of plugins to services by the `outcome`: `answered`, the kind of the failure, `refused`,
/// `dropped`, or `lost`. Services and plugins are never labels.
pub const SERVICE_CALLS: Counter = Counter::new(
    "whisper.service.calls",
    Unit::Count,
    "Calls of plugins to services.",
    &["outcome"],
);

/// Time from the first attempt of a call to the end of its last one.
pub const SERVICE_DURATION: Histogram = Histogram::new(
    "whisper.service.duration",
    Unit::Seconds,
    "Time that a call of a plugin to a service took, with its repeats.",
    &[],
);

/// Attempts after the first one of a call.
pub const SERVICE_REPEATS: Counter = Counter::new(
    "whisper.service.repeats",
    Unit::Count,
    "Attempts to repeat a call to a service that failed.",
    &[],
);

/// The calls that wait to be made.
pub const SERVICE_WAITING: Gauge = Gauge::new(
    "whisper.service.waiting",
    Unit::Count,
    "Calls to services that wait to be made.",
    &[],
);

/// The bytes that calls hold until their plugins are told.
pub const SERVICE_HELD: Gauge = Gauge::new(
    "whisper.service.held",
    Unit::Bytes,
    "Messages and notes of calls to services that are held.",
    &[],
);

/// Events that were refused when they were emitted, by the `reason`, such as `values`.
pub const EVENTS_REFUSED: Counter = Counter::new(
    "whisper.events.refused",
    Unit::Count,
    "Events of plugins that were refused.",
    &["reason"],
);

/// Handlers that a dispatch of an `event` reached, which is `plugin` for every event of a plugin;
/// `outcome` is `completed`, `failed`, `quarantined`, or `busy` (specs/022-event-bus-phases research
/// R11), or for an event of a plugin also `used-up` or `too-little`.
pub const EXTENSION_HANDLED: Counter = Counter::new(
    "whisper.extension.handled",
    Unit::Count,
    "Handlers of events that were run or skipped.",
    &["event", "outcome"],
);

/// Time that the handlers of an `event` took together.
pub const EXTENSION_DISPATCH_DURATION: Histogram = Histogram::new(
    "whisper.extension.dispatch.duration",
    Unit::Seconds,
    "Time that the handlers of an event took together.",
    &["event"],
);

/// Requests whose handlers took longer by the clock than the processor time that they have together, as the
/// computer was busy.
pub const EXTENSION_DELAYS: Counter = Counter::new(
    "whisper.extension.delays",
    Unit::Count,
    "Requests that waited long for their handlers, as the computer was busy.",
    &[],
);

/// Changes of quarantine; `change` is `began`, `extended`, or `ended`.
pub const EXTENSION_QUARANTINES: Counter = Counter::new(
    "whisper.extension.quarantines",
    Unit::Count,
    "Quarantines of extensions that began, were extended, or ended.",
    &["change"],
);

/// Lines that extensions wrote for the log; `outcome` is `written` or `left-out`.
pub const EXTENSION_LINES: Counter = Counter::new(
    "whisper.extension.lines",
    Unit::Count,
    "Lines of extensions for the log.",
    &["outcome"],
);

/// Content items checked; `kind` is `post` or `page`, and `outcome` is `valid` or `invalid`.
/// Paths, titles, and authors are never labels.
pub const CONTENT_ITEMS: Counter = Counter::new(
    "whisper.content.items",
    Unit::Count,
    "Content items checked.",
    &["kind", "outcome"],
);

/// Items written to the content index by a rebuild; `kind` is `post` or `page`. Paths, titles,
/// slugs, and commits are never labels.
pub const INDEX_ITEMS: Counter = Counter::new(
    "whisper.index.items",
    Unit::Count,
    "Items written to the content index.",
    &["kind"],
);

/// Time to rebuild the content index from a commit.
pub const INDEX_REBUILD_DURATION: Histogram = Histogram::new(
    "whisper.index.rebuild.duration",
    Unit::Seconds,
    "Time to rebuild the content index.",
    &[],
);

/// Requests answered by the web server, by method and how they were answered.
pub const HTTP_REQUESTS: Counter = Counter::new(
    "whisper.http.requests",
    Unit::Count,
    "Requests answered by the web server.",
    &["method", "outcome", "protocol"],
);

/// Time until the answer to a request was ready to be sent.
pub const HTTP_REQUEST_DURATION: Histogram = Histogram::new(
    "whisper.http.request.duration",
    Unit::Seconds,
    "Time until the answer to a request was ready to be sent.",
    &["outcome"],
);

/// Connections that the web server closed, by why: their visitor had too many (`too_many`), they
/// came neither from a trusted proxy nor from this machine (`not_a_proxy`), or they did what no
/// browser does (`abusive`).
pub const HTTP_CONNECTIONS_REFUSED: Counter = Counter::new(
    "whisper.http.connections.refused",
    Unit::Count,
    "Connections closed because of what their visitor did.",
    &["reason"],
);

/// Handshakes of encrypted connections, by how they ended.
pub const TLS_HANDSHAKES: Counter = Counter::new(
    "whisper.tls.handshakes",
    Unit::Count,
    "Handshakes of encrypted connections.",
    &["outcome"],
);

/// Time until the certificate in use ends; below 0 when it has ended.
pub const CERTIFICATE_REMAINING: Gauge = Gauge::new(
    "whisper.certificate.remaining",
    Unit::Seconds,
    "Time until the certificate in use ends.",
    &[],
);

/// The certificate in use: 1 for it, and 0 for those before it.
pub const CERTIFICATE_IN_USE: Gauge = Gauge::new(
    "whisper.certificate.in_use",
    Unit::Count,
    "The certificate in use: 1 for it, and 0 for those before it.",
    &["names", "issuer"],
);

/// Attempts to obtain a certificate, by how they ended.
pub const CERTIFICATE_ATTEMPTS: Counter = Counter::new(
    "whisper.certificate.attempts",
    Unit::Count,
    "Attempts to obtain a certificate.",
    &["outcome"],
);

/// Asks for an item's rendered content while serving, by whether it was kept in memory, stored in the
/// index, or had to be made.
pub const CONTENT_RENDERS: Counter = Counter::new(
    "whisper.content.renders",
    Unit::Count,
    "Asks for rendered content while serving.",
    &["outcome"],
);

/// Writings of the sitemap; `outcome` is `stored` or `failed`.
pub const SITEMAP_WRITTEN: Counter = Counter::new(
    "whisper.sitemap.written",
    Unit::Count,
    "Writings of the sitemap.",
    &["outcome"],
);

/// Renderings of templates; `outcome` is `rendered` or `failed`, and `reason` is `none` or why it
/// failed: `no-template`, `wrong-kind`, `too-much-work`, or `too-large`.
pub const TEMPLATE_RENDERINGS: Counter = Counter::new(
    "whisper.template.renderings",
    Unit::Count,
    "Renderings of templates.",
    &["outcome", "reason"],
);

/// Time that a rendering of a template took; `outcome` as for [`TEMPLATE_RENDERINGS`].
pub const TEMPLATE_RENDER_DURATION: Histogram = Histogram::new(
    "whisper.template.render.duration",
    Unit::Seconds,
    "Time that a rendering of a template took.",
    &["outcome"],
);

/// Pages that a theme was wanted for; `outcome` is `page`, `redirect`, `unread` (the site itself could
/// not be read), or why a built-in page or none was shown: `no-theme`, `failed`, `quarantined`, or
/// `busy`.
pub const THEME_ANSWERS: Counter = Counter::new(
    "whisper.theme.answers",
    Unit::Count,
    "Pages that a theme was wanted for.",
    &["outcome"],
);

/// Time until such a page was ready; `outcome` as for [`THEME_ANSWERS`].
pub const THEME_ANSWER_DURATION: Histogram = Histogram::new(
    "whisper.theme.answer.duration",
    Unit::Seconds,
    "Time until a page that a theme was wanted for was ready.",
    &["outcome"],
);

/// What handlers of themes and plugins asked of the site; `asker` is `theme`, `plugin`, or `sitemap` (a
/// handler of either that is asked about the sitemap), and `outcome` is `found`, `nothing`, `refused`, or `failed`.
pub const EXTENSION_LOOKUPS: Counter = Counter::new(
    "whisper.extension.lookups",
    Unit::Count,
    "What handlers of themes and plugins asked of the site.",
    &["asker", "outcome"],
);

/// Searches of the site; `outcome` is `found`, `nothing`, `busy` (too many others searched), or `failed`
/// (the index could not be read). What was searched for is never recorded.
pub const SEARCHES: Counter = Counter::new(
    "whisper.search.searches",
    Unit::Count,
    "Searches of the site.",
    &["outcome"],
);

/// Time that a search took, its wait for a place included.
pub const SEARCH_DURATION: Histogram = Histogram::new(
    "whisper.search.duration",
    Unit::Seconds,
    "Time that a search took, its wait for a place included.",
    &["outcome"],
);

/// Requests to endpoints of plugins; `outcome` is `answered`, `not-modified`, `failed`, `quarantined`,
/// `busy`, `no-secret`, `unproven`, `too-large`, `too-slow`, `no-room`, or `left`.
pub const ENDPOINT_REQUESTS: Counter = Counter::new(
    "whisper.endpoint.requests",
    Unit::Count,
    "Requests to endpoints of plugins.",
    &["outcome"],
);

/// Time until such a request was answered; `outcome` as for [`ENDPOINT_REQUESTS`].
pub const ENDPOINT_DURATION: Histogram = Histogram::new(
    "whisper.endpoint.duration",
    Unit::Seconds,
    "Time until a request to an endpoint of a plugin was answered.",
    &["outcome"],
);

/// Requests to endpoints without the right proof; `reason` is `missing`, `malformed`, `repeated`,
/// `time`, or `wrong`.
pub const ENDPOINT_UNPROVEN: Counter = Counter::new(
    "whisper.endpoint.unproven",
    Unit::Count,
    "Requests to endpoints of plugins without the right proof.",
    &["reason"],
);

/// Notices of the host of the site's repository that something was pushed; `outcome` is `taken`, `missing`,
/// `malformed`, `repeated`, `time`, `wrong`, `too_large`, `too_slow`, `busy`, or `left`.
pub const GIT_NOTICES: Counter = Counter::new(
    "whisper.git.notices",
    Unit::Count,
    "Notices of new commits, taken or refused.",
    &["outcome"],
);

/// Fetches after a notice; `outcome` is `fetched`, or why nothing came, as in `whisper.git.operations`.
pub const GIT_FETCHES: Counter = Counter::new(
    "whisper.git.fetches",
    Unit::Count,
    "Fetches from the remote after a notice of new commits.",
    &["outcome"],
);

/// How long such a fetch took.
pub const GIT_FETCH_DURATION: Histogram = Histogram::new(
    "whisper.git.fetch.duration",
    Unit::Seconds,
    "Time that a fetch after a notice took.",
    &["outcome"],
);

/// Whether the remote had commits, when the server started, that the site did not have.
pub const GIT_REMOTE_AHEAD: Gauge = Gauge::new(
    "whisper.git.remote.ahead",
    Unit::Count,
    "1 if the remote had commits at the start that were not here, otherwise 0.",
    &[],
);

/// Commits that a running server took up, and what kept it from doing so, once for each; `outcome` is `taken_up`,
/// `swap`, `invalid`, `refused`, `behind`, `rewritten`, `missing`, or `failed`.
pub const LIVE_UPDATES: Counter = Counter::new(
    "whisper.live.updates",
    Unit::Count,
    "Commits taken up by a running server, and what kept it from doing so.",
    &["outcome"],
);

/// How long the looks took that found this.
pub const LIVE_UPDATE_DURATION: Histogram = Histogram::new(
    "whisper.live.update.duration",
    Unit::Seconds,
    "Time that taking up a commit took, or finding out why not.",
    &["outcome"],
);

/// Instances made for another configuration; `outcome` is `swapped`, or the step at which it failed, as
/// [`Step`](crate::live::Step) names it.
pub const INSTANCE_SWAPS: Counter = Counter::new(
    "whisper.instance.swaps",
    Unit::Count,
    "New instances that took the place of the present one, or could not be made.",
    &["outcome"],
);

/// How long that took.
pub const INSTANCE_SWAP_DURATION: Histogram = Histogram::new(
    "whisper.instance.swap.duration",
    Unit::Seconds,
    "Time that making a new instance took, until it was present or failed.",
    &["outcome"],
);

/// The instances that answer requests: the present one, and those that finish theirs.
pub const INSTANCE_PRESENT: Gauge = Gauge::new(
    "whisper.instance.present",
    Unit::Count,
    "Instances in memory, with those that finish their requests.",
    &[],
);

/// Whether a commit waits; `reason` is that of `whisper.live.updates`, but for `taken_up` and `failed`.
pub const LIVE_WAITING: Gauge = Gauge::new(
    "whisper.live.waiting",
    Unit::Count,
    "1 for the reason that keeps the newest commit from being served, otherwise 0.",
    &["reason"],
);

/// Since when, or 0 if nothing waits.
pub const LIVE_WAITING_SINCE: Gauge = Gauge::new(
    "whisper.live.waiting.since",
    Unit::Seconds,
    "When it began that a commit waits, since 1970, or 0.",
    &[],
);

/// Changes of content that plugins were to be told of; `outcome` is `told`, or `failed` if what changed could not be found
/// out.
pub const LIVE_CHANGES_TOLD: Counter = Counter::new(
    "whisper.live.changes.told",
    Unit::Count,
    "Changes of content that plugins were told of.",
    &["outcome"],
);

/// The memory that messages to endpoints take now.
pub const ENDPOINT_MESSAGES_HELD: Gauge = Gauge::new(
    "whisper.endpoint.messages.held",
    Unit::Bytes,
    "Memory that messages to endpoints of plugins take.",
    &[],
);

/// Every metric. A metric not listed here is not exported.
pub const CATALOGUE: &[Metric] = &[
    COMMAND_DURATION.metric(),
    CONFIGURATION_LOAD_DURATION.metric(),
    POLICY_LOAD_DURATION.metric(),
    POLICY_DECISIONS.metric(),
    SECRETS_OPERATIONS.metric(),
    GIT_OPERATIONS.metric(),
    GIT_DURATION.metric(),
    GIT_COMMITS.metric(),
    EXTENSION_CHECKS.metric(),
    EXTENSION_CHECK_DURATION.metric(),
    EXTENSION_INVOCATIONS.metric(),
    EXTENSION_INVOCATION_DURATION.metric(),
    EXTENSION_DENIALS.metric(),
    EXTENSION_QUARANTINES.metric(),
    EXTENSION_LINES.metric(),
    EXTENSION_OUT_OF_PHASE.metric(),
    EVENTS_EMITTED.metric(),
    EVENTS_REFUSED.metric(),
    SERVICE_CALLS.metric(),
    SERVICE_DURATION.metric(),
    SERVICE_REPEATS.metric(),
    SERVICE_WAITING.metric(),
    SERVICE_HELD.metric(),
    EXTENSION_HANDLED.metric(),
    EXTENSION_DISPATCH_DURATION.metric(),
    EXTENSION_DELAYS.metric(),
    CONTENT_ITEMS.metric(),
    INDEX_ITEMS.metric(),
    INDEX_REBUILD_DURATION.metric(),
    HTTP_REQUESTS.metric(),
    HTTP_REQUEST_DURATION.metric(),
    HTTP_CONNECTIONS_REFUSED.metric(),
    TLS_HANDSHAKES.metric(),
    CERTIFICATE_REMAINING.metric(),
    CERTIFICATE_IN_USE.metric(),
    CERTIFICATE_ATTEMPTS.metric(),
    CONTENT_RENDERS.metric(),
    SITEMAP_WRITTEN.metric(),
    TEMPLATE_RENDERINGS.metric(),
    TEMPLATE_RENDER_DURATION.metric(),
    THEME_ANSWERS.metric(),
    THEME_ANSWER_DURATION.metric(),
    EXTENSION_LOOKUPS.metric(),
    SEARCHES.metric(),
    SEARCH_DURATION.metric(),
    ENDPOINT_REQUESTS.metric(),
    ENDPOINT_DURATION.metric(),
    ENDPOINT_UNPROVEN.metric(),
    ENDPOINT_MESSAGES_HELD.metric(),
    GIT_NOTICES.metric(),
    GIT_FETCHES.metric(),
    GIT_FETCH_DURATION.metric(),
    GIT_REMOTE_AHEAD.metric(),
    LIVE_UPDATES.metric(),
    LIVE_UPDATE_DURATION.metric(),
    INSTANCE_SWAPS.metric(),
    INSTANCE_SWAP_DURATION.metric(),
    INSTANCE_PRESENT.metric(),
    LIVE_WAITING.metric(),
    LIVE_WAITING_SINCE.metric(),
    LIVE_CHANGES_TOLD.metric(),
];

/// Name endings that repeat the unit, which the unit field already gives.
const UNIT_SUFFIXES: [&str; 3] = ["_seconds", "_bytes", "_total"];

/// Problems with the metrics in `catalogue`, one message per problem, each naming the metric:
/// a name that does not start with `whisper.`, a segment that is not lowercase letters, digits,
/// and `_` starting with a letter, a name ending in a unit, an empty description, a name used
/// more than once, and label keys that break the segment rule or repeat.
#[must_use]
pub fn catalogue_findings(catalogue: &[Metric]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    catalogue
        .iter()
        .flat_map(|metric| {
            let repeated = (!seen.insert(metric.name()))
                .then(|| format!("`{}` is declared more than once", metric.name()));
            metric_findings(metric).into_iter().chain(repeated)
        })
        .collect()
}

/// The problems with one metric, apart from repetition.
fn metric_findings(metric: &Metric) -> Vec<String> {
    let name = metric.name();
    let shape = match name.strip_prefix("whisper.") {
        None => Some(format!("`{name}` must start with `whisper.`")),
        Some(rest) => (!rest.split('.').all(is_segment)).then(|| {
            format!(
                "`{name}` has a segment that is not lowercase letters, digits, and `_` starting \
                 with a letter"
            )
        }),
    };
    let unit = UNIT_SUFFIXES
        .iter()
        .find(|suffix| name.ends_with(*suffix))
        .map(|suffix| format!("`{name}` ends in `{suffix}`; give the unit in the unit field"));
    let description = metric
        .description()
        .trim()
        .is_empty()
        .then(|| format!("`{name}` needs a description"));
    let mut keys = BTreeSet::new();
    let labels = metric.labels().iter().filter_map(|key| {
        if !is_segment(key) {
            Some(format!(
                "`{name}` has label `{key}`, which is not lowercase letters, digits, and `_`"
            ))
        } else if !keys.insert(*key) {
            Some(format!("`{name}` has label `{key}` more than once"))
        } else {
            None
        }
    });
    shape
        .into_iter()
        .chain(unit)
        .chain(description)
        .chain(labels)
        .collect()
}

/// A name segment or label key: lowercase ASCII letters, digits, and `_`, starting with a letter.
fn is_segment(text: &str) -> bool {
    text.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}
