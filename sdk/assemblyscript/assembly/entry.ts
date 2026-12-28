/**
 * What the entry that `whisper extension build` generates uses: the table of handlers, the
 * dispatcher, and `abort` (specs/024-extension-sdk research R5, R9). Not for plugins.
 */

import {
  ContentChanged,
  ContentResolved,
  RequestReceived,
  ResponseAnswering,
  ResponseSent,
  SystemStarted,
  SystemStopping,
  events,
  readObject,
} from "./events";
import { log } from "./log";
import { Answer } from "./answer";
import { Answer as EndpointAnswer, EndpointRequest, readEndpoint } from "./endpoint";
import { Request, readRequest } from "./theme";
import { sitemapAnswer, themeAnswer } from "./host";
import { Addition, Entry } from "./sitemap";
import { Outcome, readOutcome } from "./service";
import { PluginValues } from "./plugin-events";
import { Json, Kind, MAX_DATA } from "./json";
import { quoted, utf8 } from "./text";

/** The version of the generated entry that this SDK works with. */
export const ENTRY_VERSION: i32 = 1;

/** The handlers of a plugin: one for each event that it handles, and its start. */
export class Handlers {
  /** Called once when a server starts, before it listens. */
  start: (() => void) | null = null;
  /** `request.received`. */
  requestReceived: ((event: RequestReceived) => void) | null = null;
  /** `content.resolved`. */
  contentResolved: ((event: ContentResolved) => void) | null = null;
  /** `response.answering`. */
  responseAnswering: ((event: ResponseAnswering) => void) | null = null;
  /** `response.sent`. */
  responseSent: ((event: ResponseSent) => void) | null = null;
  /** `system.started`. */
  systemStarted: ((event: SystemStarted) => void) | null = null;
  /** `system.stopping`. */
  systemStopping: ((event: SystemStopping) => void) | null = null;
  /** `content.changed`. */
  contentChanged: ((event: ContentChanged) => void) | null = null;
}

/** Writes why `name` could not be handled at the error level, and traps. */
function fail(name: string): void {
  const reason = events.lastError;
  log.error("`" + name + "` could not be handled: " + (reason == null ? "" : reason));
  unreachable();
}

/**
 * Calls the handler of the event numbered `event`, whose data has `length` bytes. An event
 * without a handler makes no call to the host; one that cannot be read is written to the log, and
 * the invocation traps.
 */
export function dispatch(event: i32, length: i32, handlers: Handlers): void {
  if (event == RequestReceived.NUMBER) {
    const handler = handlers.requestReceived;
    if (handler == null) return;
    const data = events.readWith<RequestReceived>(length);
    if (data == null) return fail(RequestReceived.NAME);
    handler(data);
  } else if (event == ContentResolved.NUMBER) {
    const handler = handlers.contentResolved;
    if (handler == null) return;
    const data = events.readWith<ContentResolved>(length);
    if (data == null) return fail(ContentResolved.NAME);
    handler(data);
  } else if (event == ResponseAnswering.NUMBER) {
    const handler = handlers.responseAnswering;
    if (handler == null) return;
    const data = events.readWith<ResponseAnswering>(length);
    if (data == null) return fail(ResponseAnswering.NAME);
    handler(data);
  } else if (event == ResponseSent.NUMBER) {
    const handler = handlers.responseSent;
    if (handler == null) return;
    const data = events.readWith<ResponseSent>(length);
    if (data == null) return fail(ResponseSent.NAME);
    handler(data);
  } else if (event == SystemStarted.NUMBER) {
    const handler = handlers.systemStarted;
    if (handler == null) return;
    const data = events.readWith<SystemStarted>(length);
    if (data == null) return fail(SystemStarted.NAME);
    handler(data);
  } else if (event == SystemStopping.NUMBER) {
    const handler = handlers.systemStopping;
    if (handler == null) return;
    const data = events.readWith<SystemStopping>(length);
    if (data == null) return fail(SystemStopping.NAME);
    handler(data);
  } else if (event == ContentChanged.NUMBER) {
    const handler = handlers.contentChanged;
    if (handler == null) return;
    const data = events.readWith<ContentChanged>(length);
    if (data == null) return fail(ContentChanged.NAME);
    handler(data);
  }
}

/** The number by which the host tells of an event of another plugin. */
export const PLUGIN_EVENT: i32 = 7;

/** An event of another plugin, as the host tells of it. */
export class PluginEvent {
  constructor(
    /** Its full name, such as `acme/shop:product.viewed`. */
    public name: string,
    /** Its values. */
    public values: PluginValues,
  ) {}

  /** Goes on if every value could be read; otherwise says why at the error level, and traps. */
  check(): void {
    const problem = this.values.problem;
    if (problem != null) unhandled(this.name, "the event's data is malformed: " + problem);
  }
}

/** Reads the event of another plugin, whose data has `length` bytes, or traps when there is none. */
export function pluginEvent(length: i32): PluginEvent {
  // Its values have 16 KiB, and its name comes with them.
  const told = readObject(length, MAX_DATA + 1024);
  if (told != null) {
    const name = told.get("event");
    const data = told.get("data");
    if (name != null && name.kind == Kind.String && data != null && data.kind == Kind.Object) {
      return new PluginEvent(name.text, new PluginValues(data));
    }
  }
  unhandled("an event of a plugin", "the event's data is malformed: it does not tell of one");
  return new PluginEvent("", new PluginValues());
}

/** Writes why `event` could not be handled at the error level, and traps. */
function unhandled(event: string, why: string): void {
  log.error("`" + event + "` could not be handled: " + why);
  unreachable();
}

/** The number by which the host asks about entries of the sitemap. */
export const SITEMAP_ENTRIES: i32 = 8;

/** The number by which the host asks what to add to the sitemap. */
export const SITEMAP_ADDITIONS: i32 = 9;

/** The most addresses that are given at once. */
const AT_ONCE: i32 = 1000;

/** The text `name` of `object`, or `null` when there is none. */
function optional(object: Json, name: string): string | null {
  const value = object.get(name);
  return value != null && value.kind == Kind.String ? value.text : null;
}

/** The number `name` of `object`, or 0 when there is none. */
function count(object: Json, name: string): u64 {
  const value = object.get(name);
  return value != null && value.kind == Kind.Number && value.whole ? value.integer : 0;
}

/** Tells the host what is decided about the sitemap. */
function decided(answer: string): void {
  const bytes = utf8(answer);
  sitemapAnswer(changetype<usize>(bytes), bytes.byteLength);
}

/**
 * Asks `keep` about each entry in the question of `length` bytes, and tells the host which to leave out. A
 * question that cannot be read is written to the log, and the invocation traps.
 */
export function sitemapEntries(length: i32, keep: (entry: Entry) => bool): void {
  const asked = readObject(length);
  let entries: Json | null = null;
  if (asked != null) entries = asked.get("entries");
  if (entries == null || entries.kind != Kind.Array) {
    return unhandled("sitemap.entries", "the event's data is malformed: it tells of no entries");
  }
  const out: string[] = [];
  for (let number = 0; number < entries.items.length; number++) {
    const told = entries.items[number];
    const kind = optional(told, "kind");
    const type = optional(told, "type");
    const address = optional(told, "address");
    if (kind == null || address == null) {
      return unhandled("sitemap.entries", "the event's data is malformed: it tells of no entries");
    }
    const entry = new Entry(kind, type == null ? "" : type, address, number);
    entry.changed = optional(told, "changed");
    entry.items = count(told, "items");
    if (!keep(entry)) out.push(number.toString());
  }
  if (out.length > 0) decided("{\"leave_out\":[" + out.join(",") + "]}");
}

/**
 * Tells the host the part of what `more` adds that the question of `length` bytes asks for. A question that
 * cannot be read is written to the log, and the invocation traps.
 */
export function sitemapAdditions(length: i32, more: () => Addition[]): void {
  const asked = readObject(length);
  if (asked == null || asked.get("number") == null) {
    return unhandled("sitemap.additions", "the event's data is malformed: it asks for no part");
  }
  const all = more();
  const first = <i32>count(asked, "number") * AT_ONCE;
  const end = min(first + AT_ONCE, all.length);
  if (first >= end) return;
  const out: string[] = [];
  for (let index = first; index < end; index++) {
    const changed = all[index].changed;
    const told = changed == null ? "" : ",\"changed\":" + quoted(changed);
    out.push("{\"address\":" + quoted(all[index].address) + told + "}");
  }
  decided("{\"add\":[" + out.join(",") + "],\"more\":" + (end < all.length).toString() + "}");
}

/** The function of a theme that answers a route. */
export type RouteHandler = (request: Request) => Answer;

/**
 * Answers the request, whose data has `length` bytes, with the handler numbered `number` of
 * `handlers`. A request that cannot be read is written to the log, and the invocation traps.
 */
export function route(number: i32, length: i32, handlers: RouteHandler[]): void {
  if (number < 0 || number >= handlers.length) return refuse(number, "the theme has no such route");
  const request = readRequest(length);
  if (request == null) return refuse(number, "its request cannot be read");
  const answer = utf8(handlers[number](request).json());
  themeAnswer(changetype<usize>(answer), answer.byteLength);
}

/** Writes why the route `number` could not be answered at the error level, and traps. */
function refuse(number: i32, why: string): void {
  log.error("route " + number.toString() + " could not be answered: " + why);
  unreachable();
}

/** The function of a plugin that answers at an endpoint. */
export type EndpointHandler = (request: EndpointRequest) => EndpointAnswer;

/**
 * Answers the request to the endpoint numbered `number`, whose data has `length` bytes, with its handler of
 * `handlers`. A request that cannot be read is written to the log, and the invocation traps.
 */
export function endpoint(number: i32, length: i32, handlers: EndpointHandler[]): void {
  if (number < 0 || number >= handlers.length) {
    return unanswered(number, "the plugin has no such endpoint");
  }
  const request = readEndpoint(length);
  if (request == null) return unanswered(number, "its request cannot be read");
  handlers[number](request).send();
}

/** Writes why the endpoint `number` could not be answered at the error level, and traps. */
function unanswered(number: i32, why: string): void {
  log.error("endpoint " + number.toString() + " could not be answered: " + why);
  unreachable();
}

/** The function of a plugin that is told what came of its calls to services. */
export type OutcomeHandler = (outcome: Outcome) => void;

/**
 * Tells `handler` what came of a call to the service numbered `number`, whose data has `length` bytes. What
 * cannot be read is written to the log, and the invocation traps.
 */
export function outcome(number: i32, length: i32, handler: OutcomeHandler): void {
  const told = readOutcome(length);
  if (told == null) {
    log.error("what came of a call to service " + number.toString() + " could not be read");
    return unreachable();
  }
  handler(told);
}

/** Calls the handler of start, if there is one. */
export function start(handlers: Handlers): void {
  const handler = handlers.start;
  if (handler != null) handler();
}

/**
 * Writes an abort, a failed `assert`, or a `throw` as `<message> at <file>:<line>` at the error
 * level, and traps (research R9). The build passes it to the compiler as `--use abort=…`.
 */
export function abort(
  message: string | null,
  fileName: string | null,
  lineNumber: u32,
  // The column is left out of the line, as Rust's panics leave it out.
  columnNumber: u32,
): void {
  const text = (message == null ? "aborted" : message) +
    " at " + (fileName == null ? "<unknown>" : fileName) +
    ":" + lineNumber.toString();
  log.error(text);
  unreachable();
}
