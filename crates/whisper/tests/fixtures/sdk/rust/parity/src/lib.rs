//! Handles every event, uses every command, and logs each value it receives as `name=value`: an
//! absent value is `null`, and `cut` is the names of what was cut, separated by commas. The values
//! of an event are written one after another, each on a line of its own (`\n`), and the text is cut
//! into log lines of at most [`LINE`] bytes, so that the most data an event has fits in the lines
//! an invocation may write. The AssemblyScript fixture of the same name logs the same lines
//! (specs/024-extension-sdk SC-003, FR-022).

use whispercms::feed::Format;
use whispercms::{
    ContentChanged, ContentResolved, HOST_INTERFACE, Host, RequestHeaders, RequestReceived, ResponseAnswering,
    ResponseHeaders, ResponseSent, SystemStarted, SystemStopping,
};

/// The most bytes of a log line here, within the 1,000 that the host takes.
const LINE: usize = 990;

/// The values of an event, as text.
#[derive(Default)]
struct Values(String);

impl Values {
    fn say(&mut self, name: &str, value: &str) {
        if !self.0.is_empty() {
            self.0.push('\n');
        }
        self.0.push_str(name);
        self.0.push('=');
        self.0.push_str(value);
    }

    fn optional(&mut self, name: &str, value: Option<&String>) {
        self.say(name, value.map_or("null", String::as_str));
    }

    fn feed(&mut self, feed: Option<Format>) {
        self.say("feed", feed.map_or("null", Format::as_str));
    }

    fn header(&mut self, name: &str, value: Option<&String>) {
        if let Some(value) = value {
            self.say(&format!("headers.{name}"), value);
        }
    }

    fn cut(&mut self, cut: &[String]) {
        self.say("cut", &cut.join(","));
    }

    /// Writes the text in lines of at most [`LINE`] bytes, each cut at a character.
    fn write(self, host: &impl Host) {
        let mut rest = self.0.as_str();
        while !rest.is_empty() {
            let mut end = rest.len().min(LINE);
            while !rest.is_char_boundary(end) {
                end -= 1;
            }
            let (line, after) = rest.split_at(end);
            let _ = host.info(line);
            rest = after;
        }
    }
}

fn request_headers(values: &mut Values, headers: &RequestHeaders) {
    values.header("accept", headers.accept.as_ref());
    values.header("accept-language", headers.accept_language.as_ref());
    values.header("content-length", headers.content_length.as_ref());
    values.header("content-type", headers.content_type.as_ref());
    values.header("if-modified-since", headers.if_modified_since.as_ref());
    values.header("if-none-match", headers.if_none_match.as_ref());
    values.header("origin", headers.origin.as_ref());
    values.header("referer", headers.referer.as_ref());
    values.header("user-agent", headers.user_agent.as_ref());
}

fn response_headers(values: &mut Values, headers: &ResponseHeaders) {
    values.header("cache-control", headers.cache_control.as_ref());
    values.header("content-length", headers.content_length.as_ref());
    values.header("content-type", headers.content_type.as_ref());
    values.header("etag", headers.etag.as_ref());
    values.header("last-modified", headers.last_modified.as_ref());
    values.header("location", headers.location.as_ref());
}

/// Writes a line at each level, and the versions of the host interface that the SDK works with.
fn on_start(host: &impl Host) {
    let _ = host.setting(&Word);
    let _ = host.debug("start=debug");
    let _ = host.info("start=info");
    let _ = host.warning("start=warning");
    let _ = host.error("start=error");
    let _ = host.info(&format!("host_interface={HOST_INTERFACE}"));
}

fn on_request(event: &RequestReceived, host: &impl Host) {
    // Reading the event again gives the same.
    if host.event::<RequestReceived>().ok().as_ref() != Some(event) {
        let _ = host.error("read again, the event differs");
    }
    let mut values = Values::default();
    values.say("method", &event.method);
    values.say("path", &event.path);
    values.optional("query", event.query.as_ref());
    values.feed(event.feed);
    request_headers(&mut values, &event.headers);
    values.cut(&event.cut);
    values.write(host);
}

fn on_resolved(event: &ContentResolved, host: &impl Host) {
    let mut values = Values::default();
    values.say("kind", &event.kind);
    values.say("address", &event.address);
    values.cut(&event.cut);
    values.write(host);
}

fn on_answering(event: &ResponseAnswering, host: &impl Host) {
    let mut values = Values::default();
    values.say("status", &event.status.to_string());
    values.feed(event.feed);
    response_headers(&mut values, &event.headers);
    values.cut(&event.cut);
    values.write(host);
}

fn on_sent(event: &ResponseSent, host: &impl Host) {
    let mut values = Values::default();
    values.say("status", &event.status.to_string());
    values.feed(event.feed);
    values.say("bytes", &event.bytes.to_string());
    values.say("complete", &event.complete.to_string());
    values.say("milliseconds", &event.milliseconds.to_string());
    values.cut(&event.cut);
    values.write(host);
}

fn on_started(event: &SystemStarted, host: &impl Host) {
    let mut values = Values::default();
    values.say("commit", &event.commit);
    values.cut(&event.cut);
    values.write(host);
}

fn on_stopping(event: &SystemStopping, host: &impl Host) {
    let mut values = Values::default();
    values.say("commit", &event.commit);
    values.cut(&event.cut);
    values.write(host);
}

fn on_changed(event: &ContentChanged, host: &impl Host) {
    let mut values = Values::default();
    let changes = event.changes.iter().map(|one| {
        let former = one.former.as_deref().unwrap_or("null");
        let change = format!("{:?}", one.change).to_lowercase();
        format!("{change} {} {} {former}", one.kind, one.address)
    });
    let changes: Vec<String> = changes.collect();
    values.say("changes", &changes.join(","));
    values.say("part", &event.part.to_string());
    values.say("parts", &event.parts.to_string());
    values.write(host);
}

whispercms::setting! {
    /// A word.
    pub Word = "word": text { default: "hello" }
}

whispercms::plugin! {
    settings: [Word],
    start: on_start,
    request_received: on_request,
    content_resolved: on_resolved,
    response_answering: on_answering,
    response_sent: on_sent,
    system_started: on_started,
    system_stopping: on_stopping,
    content_changed: on_changed,
}
