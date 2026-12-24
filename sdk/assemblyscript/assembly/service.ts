/**
 * The services of others that a plugin calls: what it asks of them, and what they answer
 * (docs/guide/extensions.md, *Calling services*). `whispercms.services` of `package.json` declares each by
 * its host, and `assembly/index.ts` exports `onOutcome(outcome: Outcome): void`, which is told what came of
 * the calls that `call` handed over.
 */

import { Fields } from "./answer";
import {
  servicesCall,
  servicesContent,
  servicesOutcome,
  servicesWait,
} from "./host";
import { isUtf8, quoted, utf8 } from "./text";
import { bytes, given, number, text } from "./theme";

/** Why the host did not take a call. */
export enum CallRefusal {
  /** It took the call. */
  None = 0,
  /** No service can be called where it was: in `start`, for example, or while the page is made. */
  Phase = -1,
  /** The site does not grant `call-services`, or `wait-for-services` for one that is waited for. */
  Capability = -2,
  /** The call is against the rules. */
  Malformed = -3,
  /** The service is not in the manifest, or the site does not grant it, or not for waiting. */
  Service = -4,
  /** Too many calls wait, are under way, or were handed over by this handler. */
  Room = -5,
  /** There were too many calls in this minute. */
  Minute = -6,
  /** Too many calls follow from each other, each made when the one before was answered. */
  Chain = -7,
  /** The time for waiting is used up. */
  Time = -8,
}

/** The names of the refusals, in the order of their numbers. */
const REFUSALS: StaticArray<string> = [
  "none",
  "phase",
  "capability",
  "malformed",
  "service",
  "room",
  "minute",
  "chain",
  "time",
];

/** The name of `refusal`, as test files and logs have it: `none` when there is none. */
export function refusalName(refusal: CallRefusal): string {
  const index = -(<i32>refusal);
  return index >= 0 && index < REFUSALS.length ? REFUSALS[index] : "other";
}

/** Why a call that was taken has no answer. */
export enum CallFailure {
  /** There is an answer. */
  None,
  /** The name leads only to addresses that the grant does not permit. */
  NotPermitted,
  /** The name leads nowhere. */
  NotFound,
  /** The server's proxy is not reached, or refuses the call. */
  NoProxy,
  /** Nobody answers at the addresses. */
  NoConnection,
  /** The service cannot prove its name, or cannot encrypt. */
  BadCertificate,
  /** The time was over. The service may have got the call. */
  TimedOut,
  /** The connection ended before the answer did. The service may have got the call. */
  BrokenOff,
  /** The answer is larger than one may be. */
  TooLarge,
  /** What came is no answer, or compressed. */
  BadAnswer,
  /** The key is in the answer, which is why nobody is told of it. */
  GaveKey,
  /** The server does not have the key. */
  NoKey,
  /** The service failed too often, and is left alone for a while. */
  Paused,
  /** Something that this version of the SDK does not know. */
  Other,
}

/** The names of the failures, in their order. */
const FAILURES: StaticArray<string> = [
  "none",
  "not-permitted",
  "not-found",
  "no-proxy",
  "no-connection",
  "bad-certificate",
  "timed-out",
  "broken-off",
  "too-large",
  "bad-answer",
  "gave-key",
  "no-key",
  "paused",
  "other",
];

/** The name of `failure`, as test files and logs have it, such as `timed-out`: `none` when there is none. */
export function failureName(failure: CallFailure): string {
  return FAILURES[failure];
}

/** The failure called `name`. */
function failureNamed(name: string): CallFailure {
  for (let index = 1; index < FAILURES.length; index++) {
    if (FAILURES[index] == name) return <CallFailure>index;
  }
  return CallFailure.Other;
}

/** The digits of `encoded`. */
const DIGITS: string = "0123456789ABCDEF";

/** `text` as forms write it. */
function encoded(text: string): string {
  const bytes = Uint8Array.wrap(utf8(text));
  let out = "";
  for (let index = 0; index < bytes.length; index++) {
    const byte = <i32>bytes[index];
    const letter = (byte | 0x20) >= 0x61 && (byte | 0x20) <= 0x7a;
    const digit = byte >= 0x30 && byte <= 0x39;
    if (byte == 0x20) out += "+";
    else if (letter || digit || byte == 0x2a || byte == 0x2d || byte == 0x2e || byte == 0x5f) {
      out += String.fromCharCode(byte);
    } else out += "%" + DIGITS.charAt(byte >> 4) + DIGITS.charAt(byte & 15);
  }
  return out;
}

/**
 * What a plugin asks of a service. The server refuses what is against the rules: a path that does not begin
 * with `/`, headers that only the server sets, and more than there may be.
 */
export class ServiceRequest {
  /** Each header, as a pair of JSON. */
  private headers: string[] = [];
  /** The message. */
  private body: Uint8Array = new Uint8Array(0);
  /** What the plugin is told with the outcome. */
  private told: string = "";
  /** Whether it does no harm if the service gets it twice. */
  private twice: bool = false;
  /** The seconds that an attempt may take; 0 without a number of its own. */
  private time: i32 = 0;

  /** Only the functions below make requests. */
  private constructor(
    /** The method. */
    private method: string,
    /** The path, with the query. */
    private path: string,
  ) {}

  /** Gets `path`, which has the query. */
  static get(path: string): ServiceRequest {
    return new ServiceRequest("GET", path);
  }

  /** Asks only for the headers of `path`. */
  static head(path: string): ServiceRequest {
    return new ServiceRequest("HEAD", path);
  }

  /** Posts to `path`. */
  static post(path: string): ServiceRequest {
    return new ServiceRequest("POST", path);
  }

  /** Puts to `path`. */
  static put(path: string): ServiceRequest {
    return new ServiceRequest("PUT", path);
  }

  /** Patches `path`. */
  static patch(path: string): ServiceRequest {
    return new ServiceRequest("PATCH", path);
  }

  /** Deletes `path`. */
  static delete(path: string): ServiceRequest {
    return new ServiceRequest("DELETE", path);
  }

  /** The same with one more header. */
  header(name: string, value: string): ServiceRequest {
    this.headers.push("[" + quoted(name) + "," + quoted(value) + "]");
    return this;
  }

  /** The same with the message `text` of a `kind`. */
  private message(kind: string, text: string): ServiceRequest {
    return this.header("Content-Type", kind).bytes(Uint8Array.wrap(utf8(text)));
  }

  /** The same with the message `json`, which is JSON, and its `Content-Type`. */
  json(json: string): ServiceRequest {
    return this.message("application/json", json);
  }

  /** The same with the message `text`, and its `Content-Type`. */
  text(text: string): ServiceRequest {
    return this.message("text/plain; charset=utf-8", text);
  }

  /**
   * The same with a form as its message, and its `Content-Type`. `fields` are the names and values, each
   * name followed by its value.
   */
  form(fields: string[]): ServiceRequest {
    let form = "";
    for (let index = 0; index + 1 < fields.length; index += 2) {
      if (index > 0) form += "&";
      form += encoded(fields[index]) + "=" + encoded(fields[index + 1]);
    }
    return this.message("application/x-www-form-urlencoded", form);
  }

  /** The same with the message `bytes`; `header` says what they are. */
  bytes(bytes: Uint8Array): ServiceRequest {
    this.body = bytes;
    return this;
  }

  /** The same with a note, which the plugin is told with the outcome. The service never gets it. */
  note(note: string): ServiceRequest {
    this.told = note;
    return this;
  }

  /**
   * The same, which does no harm if the service gets it twice: the server also tries a `POST` or a `PATCH`
   * again then.
   */
  repeat(): ServiceRequest {
    this.twice = true;
    return this;
  }

  /** The same, of which an attempt may take this many seconds, from 1 to 30. */
  seconds(seconds: i32): ServiceRequest {
    this.time = seconds;
    return this;
  }

  /** Gives it to the host for `service`, which is waited for or not. Only `call` and `wait` call it. */
  send(service: string, waits: bool): CallRefusal {
    const head = new Fields()
      .set("service", service)
      .set("method", this.method)
      .set("path", this.path);
    if (this.headers.length > 0) head.written("headers", "[" + this.headers.join(",") + "]");
    if (this.told.length > 0) head.set("note", this.told);
    if (this.twice) head.set("repeat", true);
    if (this.time != 0) head.set("seconds", this.time);
    const json = utf8(head.json());
    const at = changetype<usize>(json);
    const body = this.body;
    return <CallRefusal>(waits
      ? servicesWait(at, json.byteLength, body.dataStart, body.length)
      : servicesCall(at, json.byteLength, body.dataStart, body.length));
  }
}

/** What a service answered. Whatever its status is, it is an answer, and what it says is not to be trusted. */
export class ServiceAnswer {
  /** The names of the headers, in lower case. */
  names: string[] = [];
  /** The value of each header. */
  values: string[] = [];

  constructor(
    /** Its status, from 200 to 599. */
    public status: i32,
    /** The content, byte for byte. */
    public content: Uint8Array,
  ) {}

  /** The first value of the header `name`, in any case, or `null`. */
  header(name: string): string | null {
    const index = this.names.indexOf(name.toLowerCase());
    return index < 0 ? null : this.values[index];
  }

  /** The content, if it is UTF-8, or `null`. */
  text(): string | null {
    const content = this.content;
    return isUtf8(content) ? String.UTF8.decodeUnsafe(content.dataStart, content.length) : null;
  }
}

/** What came of a call: an answer, or the reason why there is none. */
export class Outcome {
  constructor(
    /** The host of the service. */
    public service: string,
    /** The note of the call. */
    public note: string,
    /** What the service answered, or `null`. */
    public answer: ServiceAnswer | null,
    /** Why there is no answer. */
    public failure: CallFailure,
  ) {}

  /** Whether it is of a call to `service`, a host as `package.json` declares it. */
  isFrom(service: string): bool {
    return this.service == service;
  }
}

/** Reads what came of a call, whose data has `length` bytes; `null` when there is nothing. */
export function readOutcome(length: i32): Outcome | null {
  const told = given(length, (address, capacity) => servicesOutcome(address, capacity));
  if (told == null) return null;
  const service = text(told, "service");
  const note = text(told, "note");
  if (told.get("failure") != null) {
    return new Outcome(service, note, null, failureNamed(text(told, "failure")));
  }
  const status = number(told, "status");
  const content = bytes(number(told, "content"), (address, capacity) =>
    servicesContent(address, capacity));
  if (status == 0 || content == null) return null;
  const answer = new ServiceAnswer(status, content);
  const headers = told.get("headers");
  if (headers != null) {
    for (let index = 0; index < headers.items.length; index++) {
      const pair = headers.items[index].items;
      if (pair.length != 2) continue;
      answer.names.push(pair[0].text);
      answer.values.push(pair[1].text);
    }
  }
  return new Outcome(service, note, answer, CallFailure.None);
}

/**
 * Hands over a call to `service`, a host as `package.json` declares it, which the server makes after all
 * handlers of the current event have run. `onOutcome` is told what came of it. If this handler fails, the
 * call is not made.
 */
export function call(service: string, request: ServiceRequest): CallRefusal {
  return request.send(service, false);
}

/** What came of a call that was waited for: an answer, a failure, or a refusal of the host. */
export class Waited {
  constructor(
    /** What the service answered, or `null`. */
    public answer: ServiceAnswer | null,
    /** Why the host did not take the call. */
    public refusal: CallRefusal,
    /** Why the service did not answer. */
    public failure: CallFailure,
  ) {}
}

/**
 * Calls `service`, which `package.json` declares with `"wait": true`, and waits for its answer, which only
 * the function of an endpoint may, for 2.5 seconds in all. The call is not repeated.
 */
export function wait(service: string, request: ServiceRequest): Waited {
  const refusal = request.send(service, true);
  if (refusal != CallRefusal.None) return new Waited(null, refusal, CallFailure.None);
  const outcome = readOutcome(0);
  if (outcome == null) return new Waited(null, CallRefusal.None, CallFailure.Other);
  return new Waited(outcome.answer, CallRefusal.None, outcome.failure);
}
