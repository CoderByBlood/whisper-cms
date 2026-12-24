/**
 * Addresses at which a plugin answers: what a handler is told of a request, and what it answers
 * (docs/guide/extensions.md, *Endpoints*). `whispercms.endpoints` of `package.json` declares each, and
 * `assembly/index.ts` exports a function for it, named after it: `orderPaid` for `order-paid`. Themes
 * have an `Answer` of their own in `@whispercms/sdk`.
 */

import { Fields } from "./answer";
import { endpointAnswer, endpointMessage, endpointRequest } from "./host";
import { isUtf8, quoted, utf8 } from "./text";
import { Named, given, inner, number, text, texts } from "./theme";

/** The type of what an endpoint answers. `text/html` is not among them: pages are the theme's. */
export enum ContentType {
  /** `text/plain`. */
  Text,
  /** `text/csv`. */
  Csv,
  /** `text/calendar`. */
  Calendar,
  /** `application/json`. */
  Json,
  /** `application/problem+json`. */
  Problem,
  /** `application/feed+json`. */
  JsonFeed,
  /** `application/rss+xml`. */
  Rss,
  /** `application/atom+xml`. */
  Atom,
  /** `image/svg+xml`. */
  Svg,
  /** `image/png`. */
  Png,
  /** `image/jpeg`. */
  Jpeg,
  /** `image/gif`. */
  Gif,
  /** `image/webp`. */
  Webp,
  /** `image/avif`. */
  Avif,
}

/** The names of the types, in their order. */
const TYPES: StaticArray<string> = [
  "text/plain",
  "text/csv",
  "text/calendar",
  "application/json",
  "application/problem+json",
  "application/feed+json",
  "application/rss+xml",
  "application/atom+xml",
  "image/svg+xml",
  "image/png",
  "image/jpeg",
  "image/gif",
  "image/webp",
  "image/avif",
];

/** A header that an endpoint may set. */
export enum EndpointHeader {
  /**
   * `Cache-Control`; without it, nobody keeps the answer. It is not sent when the endpoint needs a proof.
   */
  CacheControl,
  /** `Content-Language`. */
  ContentLanguage,
  /** `Retry-After`. */
  RetryAfter,
  /** `Vary`. */
  Vary,
  /** `X-Robots-Tag`. */
  RobotsTag,
}

/** The names of the headers, in their order. */
const HEADERS: StaticArray<string> = [
  "cache-control",
  "content-language",
  "retry-after",
  "vary",
  "x-robots-tag",
];

/** A request to an endpoint. What proved who sent it is not in it. */
export class EndpointRequest {
  /** Its method: `GET`, also when a caller asks only for the headers, or `POST`. */
  method: string = "";
  /** The path, as the caller wrote it. */
  path: string = "";
  /** When it arrived, such as `2026-12-23T10:00:00Z`. */
  moment: string = "";
  /** What the parts of the path in braces are, decoded. */
  segments: Named<string> = new Named<string>();
  /** The query: every value of each name. */
  values: Named<string[]> = new Named<string[]>();
  /** The headers that the endpoint asks for and the caller sent, by their names in lower case. */
  headers: Named<string> = new Named<string>();
  /** The message, byte for byte. */
  message: Uint8Array = new Uint8Array(0);

  /** The segment of the path that the endpoint calls `name`, or `null`. */
  segment(name: string): string | null {
    return this.segments.has(name) ? this.segments.get(name, "") : null;
  }

  /** The first value called `name` in the query, or `null`. */
  query(name: string): string | null {
    const values = this.queries(name);
    return values.length > 0 ? values[0] : null;
  }

  /** Every value called `name` in the query. */
  queries(name: string): string[] {
    return this.values.get(name, []);
  }

  /** The header `name`, in any case, if the endpoint asks for it and the caller sent it, or `null`. */
  header(name: string): string | null {
    const lower = name.toLowerCase();
    return this.headers.has(lower) ? this.headers.get(lower, "") : null;
  }

  /** The message, if it is UTF-8, or `null`. */
  text(): string | null {
    const message = this.message;
    return isUtf8(message) ? String.UTF8.decodeUnsafe(message.dataStart, message.length) : null;
  }
}

/** Reads the request, whose data has `length` bytes; `null` when no endpoint is asked. */
export function readEndpoint(length: i32): EndpointRequest | null {
  const object = given(length, (address, capacity) => endpointRequest(address, capacity));
  if (object == null) return null;
  const request = new EndpointRequest();
  request.method = text(object, "method");
  request.path = text(object, "path");
  request.moment = text(object, "moment");
  const segments = inner(object, "segments");
  if (segments != null) {
    for (let index = 0; index < segments.names.length; index++) {
      request.segments.add(segments.names[index], segments.values[index].text);
    }
  }
  const query = inner(object, "query");
  if (query != null) {
    for (let index = 0; index < query.names.length; index++) {
      request.values.add(query.names[index], texts(query.values[index].items));
    }
  }
  const headers = inner(object, "headers");
  if (headers != null) {
    for (let index = 0; index < headers.names.length; index++) {
      request.headers.add(headers.names[index], headers.values[index].text);
    }
  }
  request.message = new Uint8Array(number(object, "message"));
  endpointMessage(request.message.dataStart, request.message.length);
  return request;
}

/**
 * What the handler of an endpoint answers: content of one of the types that the host sends, only a status,
 * or another address of the site. The host checks it, and an answer that it refuses is the plugin's failure.
 */
export class Answer {
  /** The names of the headers. */
  private names: string[] = [];
  /** The value of each header. */
  private values: string[] = [];

  /** Only the functions below make answers. */
  private constructor(
    /** The status. */
    private code: i32,
    /** The type of the content, if there is any. */
    private type: string | null,
    /** The content. */
    private bytes: Uint8Array,
    /** The address to go to, if there is one. */
    private to: string | null,
  ) {}

  /** The bytes `content` of the type `kind`, with the status 200. What is text must be UTF-8. */
  static content(kind: ContentType, content: Uint8Array): Answer {
    return new Answer(200, TYPES[kind], content, null);
  }

  /** The JSON `text`. */
  static json(text: string): Answer {
    return Answer.content(ContentType.Json, Uint8Array.wrap(utf8(text)));
  }

  /** The plain `text`. */
  static text(text: string): Answer {
    return Answer.content(ContentType.Text, Uint8Array.wrap(utf8(text)));
  }

  /** The iCalendar `text`. */
  static calendar(text: string): Answer {
    return Answer.content(ContentType.Calendar, Uint8Array.wrap(utf8(text)));
  }

  /** The SVG picture `text`. */
  static svg(text: string): Answer {
    return Answer.content(ContentType.Svg, Uint8Array.wrap(utf8(text)));
  }

  /** Only a status, such as 202 or 400. */
  static status(status: i32): Answer {
    return new Answer(status, null, new Uint8Array(0), null);
  }

  /** Another address of the site to go to, such as `/thanks/`, with the status 303. */
  static redirect(address: string): Answer {
    return new Answer(303, null, new Uint8Array(0), address);
  }

  /** The same answer with `status`. */
  withStatus(status: i32): Answer {
    this.code = status;
    return this;
  }

  /** The same answer, which everybody may keep for so many `seconds`. */
  cacheFor(seconds: u32): Answer {
    return this.withHeader(EndpointHeader.CacheControl, "public, max-age=" + seconds.toString());
  }

  /** The same answer with `header`, in the place of one that it had. */
  withHeader(header: EndpointHeader, value: string): Answer {
    const name = HEADERS[header];
    const index = this.names.indexOf(name);
    if (index < 0) {
      this.names.push(name);
      this.values.push(value);
    } else {
      this.values[index] = value;
    }
    return this;
  }

  /** Gives it to the host. Only the entry that the build writes calls it. */
  send(): void {
    const head = new Fields().set("status", this.code);
    const type = this.type;
    if (type != null) head.set("type", type);
    const to = this.to;
    if (to != null) head.set("redirect", to);
    if (this.names.length > 0) {
      const headers: string[] = [];
      for (let index = 0; index < this.names.length; index++) {
        headers.push("[" + quoted(this.names[index]) + "," + quoted(this.values[index]) + "]");
      }
      head.written("headers", "[" + headers.join(",") + "]");
    }
    const json = utf8(head.json());
    const bytes = this.bytes;
    endpointAnswer(changetype<usize>(json), json.byteLength, bytes.dataStart, bytes.length);
  }
}
