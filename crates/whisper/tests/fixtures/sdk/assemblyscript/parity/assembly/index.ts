// Handles every event, uses every command, and logs each value it receives as `name=value`: an
// absent value is `null`, and `cut` is the names of what was cut, separated by commas. The values
// of an event are written one after another, each on a line of its own (`\n`), and the text is cut
// into log lines of at most `LINE` bytes of UTF-8, so that the most data an event has fits in the
// lines an invocation may write. The Rust fixture of the same name logs the same lines
// (specs/024-extension-sdk SC-003, FR-022).

import {
  ContentChanged,
  ContentResolved,
  HOST_INTERFACE,
  Level,
  RequestHeaders,
  RequestReceived,
  ResponseAnswering,
  ResponseHeaders,
  ResponseSent,
  SystemStarted,
  SystemStopping,
  events,
  log,
} from "@whispercms/sdk";
import { Settings } from "./settings";

// The most bytes of a log line here, within the 1,000 that the host takes.
const LINE: i32 = 990;

// The values of an event, as text.
class Values {
  text: string = "";

  say(name: string, value: string): void {
    if (this.text.length > 0) this.text += "\n";
    this.text += name + "=" + value;
  }

  optional(name: string, value: string | null): void {
    this.say(name, value != null ? value : "null");
  }

  header(name: string, value: string | null): void {
    if (value != null) this.say("headers." + name, value);
  }

  // `known` is whether the event's `wasCut` knows the first of `names`.
  cut(names: string[], known: bool): void {
    this.say(known ? "cut" : "cut, but not known", names.join(","));
  }

  // Writes the text in lines of at most `LINE` bytes of UTF-8, each cut at a character.
  write(): void {
    const text = this.text;
    let start = 0;
    while (start < text.length) {
      let end = start;
      let bytes = 0;
      while (end < text.length) {
        const unit = text.charCodeAt(end);
        let size = 3;
        let units = 1;
        if (unit < 0x80) {
          size = 1;
        } else if (unit < 0x800) {
          size = 2;
        } else if (unit >= 0xd800 && unit <= 0xdbff && end + 1 < text.length) {
          size = 4;
          units = 2;
        }
        if (bytes + size > LINE) break;
        bytes += size;
        end += units;
      }
      log.info(text.substring(start, end));
      start = end;
    }
  }
}

function requestHeaders(values: Values, headers: RequestHeaders): void {
  values.header("accept", headers.accept);
  values.header("accept-language", headers.acceptLanguage);
  values.header("content-length", headers.contentLength);
  values.header("content-type", headers.contentType);
  values.header("if-modified-since", headers.ifModifiedSince);
  values.header("if-none-match", headers.ifNoneMatch);
  values.header("origin", headers.origin);
  values.header("referer", headers.referer);
  values.header("user-agent", headers.userAgent);
}

function responseHeaders(values: Values, headers: ResponseHeaders): void {
  values.header("cache-control", headers.cacheControl);
  values.header("content-length", headers.contentLength);
  values.header("content-type", headers.contentType);
  values.header("etag", headers.etag);
  values.header("last-modified", headers.lastModified);
  values.header("location", headers.location);
}

// Writes a line at each level, and the versions of the host interface that the SDK works with.
export function start(): void {
  const settings = Settings.read();
  if (settings != null) settings.word;
  log.write(Level.Debug, "start=debug");
  log.info("start=info");
  log.warning("start=warning");
  log.error("start=error");
  log.info("host_interface=" + HOST_INTERFACE);
}

export function requestReceived(event: RequestReceived): void {
  // Reading the event again, with room for less than all of it, gives the same.
  const again = events.readWith<RequestReceived>(16);
  if (again == null || again.path != event.path || again.cut.length != event.cut.length) {
    log.error("read again, the event differs");
  }
  const values = new Values();
  values.say("method", event.method);
  values.say("path", event.path);
  values.optional("query", event.query);
  values.optional("feed", event.feed);
  requestHeaders(values, event.headers);
  values.cut(event.cut, event.cut.length == 0 || event.wasCut(event.cut[0]));
  values.write();
}

export function contentResolved(event: ContentResolved): void {
  const values = new Values();
  values.say("kind", event.kind);
  values.say("address", event.address);
  values.cut(event.cut, event.cut.length == 0 || event.wasCut(event.cut[0]));
  values.write();
}

export function responseAnswering(event: ResponseAnswering): void {
  const values = new Values();
  values.say("status", event.status.toString());
  values.optional("feed", event.feed);
  responseHeaders(values, event.headers);
  values.cut(event.cut, event.cut.length == 0 || event.wasCut(event.cut[0]));
  values.write();
}

export function responseSent(event: ResponseSent): void {
  const values = new Values();
  values.say("status", event.status.toString());
  values.optional("feed", event.feed);
  values.say("bytes", event.bytes.toString());
  values.say("complete", event.complete ? "true" : "false");
  values.say("milliseconds", event.milliseconds.toString());
  values.cut(event.cut, event.cut.length == 0 || event.wasCut(event.cut[0]));
  values.write();
}

export function systemStarted(event: SystemStarted): void {
  const values = new Values();
  values.say("commit", event.commit);
  values.cut(event.cut, event.cut.length == 0 || event.wasCut(event.cut[0]));
  values.write();
}

export function contentChanged(event: ContentChanged): void {
  const changes: string[] = [];
  for (let index = 0; index < event.changes.length; index++) {
    const one = event.changes[index];
    const former = one.former;
    changes.push(one.change + " " + one.kind + " " + one.address + " " + (former == null ? "null" : former));
  }
  const values = new Values();
  values.say("changes", changes.join(","));
  values.say("part", event.part.toString());
  values.say("parts", event.parts.toString());
  values.write();
}

export function systemStopping(event: SystemStopping): void {
  const values = new Values();
  values.say("commit", event.commit);
  values.cut(event.cut, event.cut.length == 0 || event.wasCut(event.cut[0]));
  values.write();
}
