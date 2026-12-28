/**
 * The data of each event of host interface 0.3.0, read value for value as the host sends it
 * (docs/guide/extensions.md, *The data of an event*), and the command `whispercms:events.read`.
 */

import { read as hostRead } from "./host";
import { Json, Kind, MAX_DATA, parse } from "./json";

/** Why a value cannot be read, as `<name> <what>`, or `null` while every value could be. */
class Problems {
  first: string | null = null;

  /** Notes that `name` is `what`, unless something was noted before. */
  note(name: string, what: string): void {
    if (this.first == null) this.first = name + " " + what;
  }

  /** The text named `name` of `object`. */
  text(object: Json, name: string): string {
    const value = object.get(name);
    if (value == null) {
      this.note(name, "is missing");
      return "";
    }
    if (value.kind != Kind.String) {
      this.note(name, "is not text");
      return "";
    }
    return value.text;
  }

  /** The text or `null` named `name` of `object`. */
  optionalText(object: Json, name: string): string | null {
    const value = object.get(name);
    if (value != null && value.kind == Kind.Null) return null;
    return this.text(object, name);
  }

  /** The whole number named `name` of `object`. */
  number(object: Json, name: string): u64 {
    const value = object.get(name);
    if (value == null) {
      this.note(name, "is missing");
      return 0;
    }
    if (value.kind != Kind.Number || !value.whole) {
      this.note(name, "is not a whole number of 0 or more");
      return 0;
    }
    return value.integer;
  }

  /** The format of the feed that `object` is about, if it is one. A host of before feeds does not say. */
  feed(object: Json): string | null {
    const value = object.get("feed");
    if (value == null || value.kind == Kind.Null) return null;
    const format = value.kind == Kind.String ? value.text : "";
    if (format != "rss" && format != "atom") this.note("feed", "is not a format of feeds");
    return format;
  }

  /** The status of `object`. */
  status(object: Json): u16 {
    const status = this.number(object, "status");
    if (status > 65535) {
      this.note("status", "is more than 65535");
      return 0;
    }
    return <u16>status;
  }

  /** The boolean named `name` of `object`. */
  boolean(object: Json, name: string): bool {
    const value = object.get(name);
    if (value == null) {
      this.note(name, "is missing");
      return false;
    }
    if (value.kind != Kind.Boolean) {
      this.note(name, "is not true or false");
      return false;
    }
    return value.boolean;
  }

  /** The changes of `object`. */
  changes(object: Json): ContentChange[] {
    const changes: ContentChange[] = [];
    const value = object.get("changes");
    if (value == null) {
      this.note("changes", "is missing");
      return changes;
    }
    if (value.kind != Kind.Array) this.note("changes", "is not a list");
    for (let index = 0; index < value.items.length; index++) {
      const told = value.items[index];
      if (told.kind != Kind.Object) this.note("changes", "has what is not an object");
      const change = new ContentChange();
      change.change = this.text(told, "change");
      if (change.change != "published" && change.change != "changed" && change.change != "removed") {
        this.note("change", "is not what can become of an item");
      }
      change.kind = this.text(told, "kind");
      change.address = this.text(told, "address");
      if (told.get("former") != null) change.former = this.text(told, "former");
      changes.push(change);
    }
    return changes;
  }

  /** The headers of `object`, or an empty object when they cannot be read. */
  headers(object: Json): Json {
    const value = object.get("headers");
    if (value == null) {
      this.note("headers", "is missing");
      return new Json();
    }
    if (value.kind != Kind.Object) {
      this.note("headers", "is not an object");
      return new Json();
    }
    return value;
  }

  /** The header `name` of `headers`, when it is there. */
  header(headers: Json, name: string): string | null {
    const value = headers.get(name);
    if (value == null) return null;
    if (value.kind != Kind.String) {
      this.note("headers." + name, "is not text");
      return null;
    }
    return value.text;
  }

  /** The names of what was cut, which system events do not have. */
  cut(object: Json): string[] {
    const names: string[] = [];
    const value = object.get("cut");
    if (value == null) return names;
    if (value.kind != Kind.Array) {
      this.note("cut", "is not a list of names");
      return names;
    }
    for (let index = 0; index < value.items.length; index++) {
      const item = value.items[index];
      if (item.kind != Kind.String) {
        this.note("cut", "is not a list of names");
        return [];
      }
      names.push(item.text);
    }
    return names;
  }
}

/** Whether `cut` names `name`. */
function named(cut: string[], name: string): bool {
  return cut.includes(name);
}

/** The headers of a request that the host passes, each when the request has it. */
export class RequestHeaders {
  /** `accept`. */
  accept: string | null = null;
  /** `accept-language`. */
  acceptLanguage: string | null = null;
  /** `content-length`. */
  contentLength: string | null = null;
  /** `content-type`. */
  contentType: string | null = null;
  /** `if-modified-since`. */
  ifModifiedSince: string | null = null;
  /** `if-none-match`. */
  ifNoneMatch: string | null = null;
  /** `origin`. */
  origin: string | null = null;
  /** `referer`. */
  referer: string | null = null;
  /** `user-agent`. */
  userAgent: string | null = null;
}

/** The headers of a response that the host passes, each when the response has it. */
export class ResponseHeaders {
  /** `cache-control`. */
  cacheControl: string | null = null;
  /** `content-length`. */
  contentLength: string | null = null;
  /** `content-type`. */
  contentType: string | null = null;
  /** `etag`. */
  etag: string | null = null;
  /** `last-modified`. */
  lastModified: string | null = null;
  /** `location`. */
  location: string | null = null;
}

/** `request.received`: a visitor's request has arrived, before it is answered. */
export class RequestReceived {
  /** Its name, as a manifest's `events` has it. */
  static readonly NAME: string = "request.received";
  /** Its number. */
  static readonly NUMBER: i32 = 1;
  /** The method, such as `GET`. */
  method: string = "";
  /** The path, such as `/blog/`. */
  path: string = "";
  /** The query, without `?`, if there is one. */
  query: string | null = null;
  /** The format of the feed that is at the address, `rss` or `atom`, if it is one. */
  feed: string | null = null;
  /** The headers that the host passes. */
  headers: RequestHeaders = new RequestHeaders();
  /** The values that the host cut or changed, such as `path` or `headers.user-agent`. */
  cut: string[] = [];

  /** Whether the host cut or changed `name`. */
  wasCut(name: string): bool {
    return named(this.cut, name);
  }

  /** Reads the event from `object`, noting what cannot be read. */
  decode(object: Json, problems: Problems): void {
    this.method = problems.text(object, "method");
    this.path = problems.text(object, "path");
    this.query = problems.optionalText(object, "query");
    this.feed = problems.feed(object);
    const headers = problems.headers(object);
    this.headers.accept = problems.header(headers, "accept");
    this.headers.acceptLanguage = problems.header(headers, "accept-language");
    this.headers.contentLength = problems.header(headers, "content-length");
    this.headers.contentType = problems.header(headers, "content-type");
    this.headers.ifModifiedSince = problems.header(headers, "if-modified-since");
    this.headers.ifNoneMatch = problems.header(headers, "if-none-match");
    this.headers.origin = problems.header(headers, "origin");
    this.headers.referer = problems.header(headers, "referer");
    this.headers.userAgent = problems.header(headers, "user-agent");
    this.cut = problems.cut(object);
  }

  /** Its name. */
  name(): string {
    return RequestReceived.NAME;
  }
}

/** `content.resolved`: the request's address was found to be an item of content. */
export class ContentResolved {
  /** Its name, as a manifest's `events` has it. */
  static readonly NAME: string = "content.resolved";
  /** Its number. */
  static readonly NUMBER: i32 = 2;
  /** `post`, `page`, or the name of a declared type. */
  kind: string = "";
  /** The item's address. */
  address: string = "";
  /** The values that the host cut or changed. */
  cut: string[] = [];

  /** Whether the host cut or changed `name`. */
  wasCut(name: string): bool {
    return named(this.cut, name);
  }

  /** Reads the event from `object`, noting what cannot be read. */
  decode(object: Json, problems: Problems): void {
    this.kind = problems.text(object, "kind");
    this.address = problems.text(object, "address");
    this.cut = problems.cut(object);
  }

  /** Its name. */
  name(): string {
    return ContentResolved.NAME;
  }
}

/** `response.answering`: the answer is ready, before it is sent. */
export class ResponseAnswering {
  /** Its name, as a manifest's `events` has it. */
  static readonly NAME: string = "response.answering";
  /** Its number. */
  static readonly NUMBER: i32 = 3;
  /** The status, such as `200`. */
  status: u16 = 0;
  /** The format of the feed that is at the address, `rss` or `atom`, if it is one. */
  feed: string | null = null;
  /** The headers that the host passes. */
  headers: ResponseHeaders = new ResponseHeaders();
  /** The values that the host cut or changed. */
  cut: string[] = [];

  /** Whether the host cut or changed `name`. */
  wasCut(name: string): bool {
    return named(this.cut, name);
  }

  /** Reads the event from `object`, noting what cannot be read. */
  decode(object: Json, problems: Problems): void {
    this.status = problems.status(object);
    this.feed = problems.feed(object);
    const headers = problems.headers(object);
    this.headers.cacheControl = problems.header(headers, "cache-control");
    this.headers.contentLength = problems.header(headers, "content-length");
    this.headers.contentType = problems.header(headers, "content-type");
    this.headers.etag = problems.header(headers, "etag");
    this.headers.lastModified = problems.header(headers, "last-modified");
    this.headers.location = problems.header(headers, "location");
    this.cut = problems.cut(object);
  }

  /** Its name. */
  name(): string {
    return ResponseAnswering.NAME;
  }
}

/** `response.sent`: the answer was sent, or the visitor went away. */
export class ResponseSent {
  /** Its name, as a manifest's `events` has it. */
  static readonly NAME: string = "response.sent";
  /** Its number. */
  static readonly NUMBER: i32 = 4;
  /** The status. */
  status: u16 = 0;
  /** The format of the feed that is at the address, `rss` or `atom`, if it is one. */
  feed: string | null = null;
  /** The bytes of the body that were sent. */
  bytes: u64 = 0;
  /** Whether the body was sent to its end. */
  complete: bool = false;
  /** The milliseconds from the request to the end. */
  milliseconds: u64 = 0;
  /** The values that the host cut or changed. */
  cut: string[] = [];

  /** Whether the host cut or changed `name`. */
  wasCut(name: string): bool {
    return named(this.cut, name);
  }

  /** Reads the event from `object`, noting what cannot be read. */
  decode(object: Json, problems: Problems): void {
    this.status = problems.status(object);
    this.feed = problems.feed(object);
    this.bytes = problems.number(object, "bytes");
    this.complete = problems.boolean(object, "complete");
    this.milliseconds = problems.number(object, "milliseconds");
    this.cut = problems.cut(object);
  }

  /** Its name. */
  name(): string {
    return ResponseSent.NAME;
  }
}

/** `system.started`: the server has started, before it listens. */
export class SystemStarted {
  /** Its name, as a manifest's `events` has it. */
  static readonly NAME: string = "system.started";
  /** Its number. */
  static readonly NUMBER: i32 = 5;
  /** The commit that the site is served from. */
  commit: string = "";
  /** The values that the host cut or changed; none, for a commit is never cut. */
  cut: string[] = [];

  /** Whether the host cut or changed `name`. */
  wasCut(name: string): bool {
    return named(this.cut, name);
  }

  /** Reads the event from `object`, noting what cannot be read. */
  decode(object: Json, problems: Problems): void {
    this.commit = problems.text(object, "commit");
    this.cut = problems.cut(object);
  }

  /** Its name. */
  name(): string {
    return SystemStarted.NAME;
  }
}

/** `system.stopping`: the server was told to stop, before it closes. */
export class SystemStopping {
  /** Its name, as a manifest's `events` has it. */
  static readonly NAME: string = "system.stopping";
  /** Its number. */
  static readonly NUMBER: i32 = 6;
  /** The commit that the site was served from. */
  commit: string = "";
  /** The values that the host cut or changed; none, for a commit is never cut. */
  cut: string[] = [];

  /** Whether the host cut or changed `name`. */
  wasCut(name: string): bool {
    return named(this.cut, name);
  }

  /** Reads the event from `object`, noting what cannot be read. */
  decode(object: Json, problems: Problems): void {
    this.commit = problems.text(object, "commit");
    this.cut = problems.cut(object);
  }

  /** Its name. */
  name(): string {
    return SystemStopping.NAME;
  }
}

/** An item of `ContentChanged`. */
export class ContentChange {
  /** What became of it: `published`, `changed`, or `removed`. */
  change: string = "";
  /** `post`, `page`, or the name of a declared type. */
  kind: string = "";
  /** Where it is, or was if it was removed. */
  address: string = "";
  /** Where it was before, if a changed item is at another address now. */
  former: string | null = null;
}

/** `content.changed`: visitors find published content different from before. It names nothing that they cannot see. */
export class ContentChanged {
  /** Its name, as a manifest's `events` has it. */
  static readonly NAME: string = "content.changed";
  /** Its number. */
  static readonly NUMBER: i32 = 10;
  /** The items that are different, by kind and then by address: at most 50, as there are more parts for more. */
  changes: ContentChange[] = [];
  /** Which part of what was found different at once this is, from 1. A handler gets them one after the other. */
  part: u64 = 0;
  /** How many parts there are. */
  parts: u64 = 0;

  /** Reads the event from `object`, noting what cannot be read. */
  decode(object: Json, problems: Problems): void {
    this.changes = problems.changes(object);
    this.part = problems.number(object, "part");
    this.parts = problems.number(object, "parts");
  }

  /** Its name. */
  name(): string {
    return ContentChanged.NAME;
  }
}

/**
 * The data of the event being handled, first asking with room for `capacity` bytes, or `null` with
 * `events.lastError` saying why, also when it is longer than `most`.
 */
export function readObject(capacity: i32, most: i32 = MAX_DATA): Json | null {
  let data = new Uint8Array(capacity);
  const length = hostRead(data.dataStart, capacity);
  if (length < 0) {
    events.lastError = "out of phase";
    return null;
  }
  if (length > most) {
    events.lastError = "the data is longer than 16 KiB";
    return null;
  }
  if (length > capacity) {
    data = new Uint8Array(length);
    hostRead(data.dataStart, length);
  }
  const object = parse(data.subarray(0, length), most);
  if (object == null || object.kind != Kind.Object) {
    events.lastError = "the data is not a JSON object";
    return null;
  }
  return object;
}

/** Reading the event being handled: the command `whispercms:events.read`. */
export namespace events {
  /** Why the last `read` gave `null`: `"out of phase"`, or what was malformed. */
  export let lastError: string | null = null;

  /** The data of the event being handled, as `E`, or `null` with `lastError` saying why. */
  export function read<E>(): E | null {
    return readWith<E>(0);
  }

  /** As `read`, first asking with room for `capacity` bytes. */
  export function readWith<E>(capacity: i32): E | null {
    lastError = null;
    const object = readObject(capacity);
    if (object == null) return null;
    const problems = new Problems();
    const event = instantiate<E>();
    event.decode(object, problems);
    if (problems.first != null) {
      lastError = problems.first;
      return null;
    }
    return event;
  }
}
