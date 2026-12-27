/**
 * What a handler of a theme is told: the request, what was found at its address, and what lookups give
 * (specs/025-theme-runtime/data-model.md, *The data that a theme gets*). What the host does not set is
 * `null`, and what this SDK does not know is left out.
 */

import { Fields, Values, encoded, reference } from "./answer";
import { RequestHeaders } from "./events";
import { themeRequest } from "./host";
import { Json, Kind, parse } from "./json";
import { decimal } from "./number";

/** The most bytes of what the host gives a theme at once. */
export const MAX_GIVEN: i32 = 16 << 20;

/** The text named `name` of `object`, or `null`. */
function optional(object: Json, name: string): string | null {
  const value = object.get(name);
  return value != null && value.kind == Kind.String ? value.text : null;
}

/** The text named `name` of `object`, or nothing. */
export function text(object: Json, name: string): string {
  const value = optional(object, name);
  return value == null ? "" : value;
}

/** The whole number named `name` of `object`, or 0. */
export function number(object: Json, name: string): i32 {
  const value = object.get(name);
  return value != null && value.kind == Kind.Number && value.whole ? <i32>value.integer : 0;
}

/** Whether the member `name` of `object` is true. */
function truth(object: Json, name: string): bool {
  const value = object.get(name);
  return value != null && value.boolean;
}

/** The object named `name` of `object`, or `null`. */
export function inner(object: Json, name: string): Json | null {
  const value = object.get(name);
  return value != null && value.kind == Kind.Object ? value : null;
}

/** The items of the list named `name` of `object`; none when there is no list. */
function list(object: Json, name: string): Json[] {
  const value = object.get(name);
  return value == null ? [] : value.items;
}

/** The texts of `items`. */
export function texts(items: Json[]): string[] {
  const texts: string[] = [];
  for (let index = 0; index < items.length; index++) texts.push(items[index].text);
  return texts;
}

/** Values by names, in the order that the host gives them. */
export class Named<T> {
  /** The names. */
  names: string[] = [];
  /** The value of each name. */
  values: T[] = [];

  /** The value called `name`, or `otherwise`. */
  get(name: string, otherwise: T): T {
    const index = this.names.indexOf(name);
    return index < 0 ? otherwise : this.values[index];
  }

  /** Whether there is a value called `name`. */
  has(name: string): bool {
    return this.names.includes(name);
  }

  /** Adds `value` as `name`. */
  add(name: string, value: T): void {
    this.names.push(name);
    this.values.push(value);
  }
}

/** The addresses of a feed in both formats, for a page to name. */
export class Feeds {
  /** In RSS, such as `/feed/`. */
  rss: string = "";
  /** In Atom, such as `/feed/atom/`. */
  atom: string = "";

  /** The addresses as JSON. */
  json(): string {
    return new Fields().set("rss", this.rss).set("atom", this.atom).json();
  }
}

/** The feeds that `object` names, if it does. */
function feeds(object: Json): Feeds | null {
  const named = inner(object, "feeds");
  if (named == null) return null;
  const feeds = new Feeds();
  feeds.rss = text(named, "rss");
  feeds.atom = text(named, "atom");
  return feeds;
}

/** The site that is shown. */
export class SiteFacts {
  /** Its title. */
  title: string = "";
  /** What it is about. */
  description: string | null = null;
  /** Its whole address, such as `https://example.com/`. */
  address: string = "";
  /** The path that all its addresses begin with, such as `/`. */
  home: string = "";
  /** Its time zone, such as `Europe/Lisbon`. */
  timeZone: string = "";
  /** Its language, such as `en` or `pt-BR`, if it names one. */
  language: string | null = null;
  /** The address of its search page, such as `/search/`, if it has one. */
  search: string | null = null;
  /** The addresses of the feeds of its posts, if it has feeds. */
  feeds: Feeds | null = null;

  /** The facts as JSON. */
  json(): string {
    return new Fields()
      .set("title", this.title)
      .set("description", this.description)
      .set("address", this.address)
      .set("home", this.home)
      .set("time_zone", this.timeZone)
      .set("language", this.language)
      .set("search", this.search)
      .set("feeds", this.feeds)
      .json();
  }
}

/** A request that a route answers. It has nothing that tells who asked. */
export class Request {
  /** The route, without its method: a kind of page, `fallback`, or an address. */
  route: string = "";
  /** The method of the route, `GET`, also when a visitor asks only for the headers. */
  method: string = "";
  /** The path that was asked for, such as `/projects/boat/`. */
  path: string = "";
  /** The query, by names; a name may have several values. Use `query` for the first. */
  queries: Named<string[]> = new Named<string[]>();
  /** What the named segments of the route's address are, decoded. */
  segments: Named<string> = new Named<string>();
  /** The headers that the host passes. */
  headers: RequestHeaders = new RequestHeaders();
  /** The values that the host cut or left out, such as `query`. */
  cut: string[] = [];
  /**
   * The status that the page will have whatever the answer says, such as 410, because a plugin proposed
   * it and the theme accepts it; 0 when there is none. The route is then that of what was not found.
   */
  status: i32 = 0;
  /** When it arrived, such as `2026-12-21T09:00:00Z`. What is published is as of this moment. */
  moment: string = "";
  /** The site. */
  site: SiteFacts = new SiteFacts();
  /** What was found: a kind of page, or `address` for an address of the theme's own. */
  found: string = "";
  /** What each location that the theme declares has, by its name; nothing in a feed. */
  menus: Named<MenuState> = new Named<MenuState>();

  /** The first value called `name` in the query, or `null`. */
  query(name: string): string | null {
    const values = this.queries.get(name, []);
    return values.length > 0 ? values[0] : null;
  }

  /** The segment of the path that the route's address calls `name`, or `null`. */
  segment(name: string): string | null {
    return this.segments.has(name) ? this.segments.get(name, "") : null;
  }
}

/** Whether a route is answered. */
let answers: bool = false;

/** Whether this is a theme that answers a route, and no plugin. */
export function isTheme(): bool {
  return answers;
}

/** Reads the request, whose data has `length` bytes; `null` when no route is answered. */
export function readRequest(length: i32): Request | null {
  answers = true;
  const object = given(length, (address, capacity) => themeRequest(address, capacity));
  if (object == null) return null;
  const request = new Request();
  request.route = text(object, "route");
  request.method = text(object, "method");
  request.path = text(object, "path");
  request.status = number(object, "status");
  request.moment = text(object, "moment");
  request.found = text(object, "found");
  request.cut = texts(list(object, "cut"));
  const query = inner(object, "query");
  if (query != null) {
    for (let index = 0; index < query.names.length; index++) {
      request.queries.add(query.names[index], texts(query.values[index].items));
    }
  }
  const segments = inner(object, "segments");
  if (segments != null) {
    for (let index = 0; index < segments.names.length; index++) {
      request.segments.add(segments.names[index], segments.values[index].text);
    }
  }
  const headers = inner(object, "headers");
  if (headers != null) {
    request.headers.accept = optional(headers, "accept");
    request.headers.acceptLanguage = optional(headers, "accept-language");
    request.headers.contentLength = optional(headers, "content-length");
    request.headers.contentType = optional(headers, "content-type");
    request.headers.ifModifiedSince = optional(headers, "if-modified-since");
    request.headers.ifNoneMatch = optional(headers, "if-none-match");
    request.headers.origin = optional(headers, "origin");
    request.headers.referer = optional(headers, "referer");
    request.headers.userAgent = optional(headers, "user-agent");
  }
  const menus = inner(object, "menus");
  if (menus != null) {
    for (let index = 0; index < menus.names.length; index++) {
      const state = new MenuState();
      state.assigned = truth(menus.values[index], "assigned");
      state.entries = number(menus.values[index], "entries");
      request.menus.add(menus.names[index], state);
    }
  }
  const site = inner(object, "site");
  if (site != null) {
    request.site.title = text(site, "title");
    request.site.description = optional(site, "description");
    request.site.address = text(site, "address");
    request.site.home = text(site, "home");
    request.site.timeZone = text(site, "time_zone");
    request.site.language = optional(site, "language");
    request.site.search = optional(site, "search");
    request.site.feeds = feeds(site);
  }
  return request;
}

/**
 * What `read` copies, asked for with room for `length` bytes first: an object of JSON, or `null` when
 * there is none.
 */
export function given(length: i32, read: (address: usize, capacity: i32) => i32): Json | null {
  const data = bytes(length, read);
  if (data == null) return null;
  const object = parse(data, MAX_GIVEN);
  return object != null && object.kind == Kind.Object ? object : null;
}

/** The bytes that `read` copies, asked for with room for `length` first; `null` when it has none. */
export function bytes(length: i32, read: (address: usize, capacity: i32) => i32): Uint8Array | null {
  const room = max(length, 0);
  let data = new Uint8Array(room);
  const size = read(data.dataStart, room);
  if (size < 0) return null;
  if (size > room) {
    data = new Uint8Array(size);
    read(data.dataStart, size);
  }
  return data.subarray(0, size);
}

/**
 * HTML of the site, such as the body of a post. It stays with the host, which puts it in its place when
 * the template is rendered: a handler can only pass it on.
 */
export class Html {
  constructor(
    /** Where the host has it. */
    private path: string,
  ) {}

  /** The reference as JSON. */
  json(): string {
    return reference(this.path);
  }
}

/** The HTML that `object` has as `name`, or `null`. */
function html(object: Json, name: string): Html | null {
  const held = inner(object, name);
  return held != null ? new Html(text(held, "$value")) : null;
}

/** An item or a page that something refers to. */
export class Link {
  /** Its title. */
  title: string = "";
  /** Its address. */
  address: string | null = null;

  /** The link as JSON. */
  json(): string {
    return new Fields().set("title", this.title).set("address", this.address).json();
  }
}

/** The link that `object` is. */
function link(object: Json): Link {
  const link = new Link();
  link.title = text(object, "title");
  link.address = optional(object, "address");
  return link;
}

/** A term of a taxonomy, such as a category. */
export class Term {
  /** Its taxonomy, such as `categories`; only what an archive is of has it. */
  taxonomy: string | null = null;
  /** Its name for people. */
  name: string = "";
  /** Its name in addresses. */
  slug: string = "";
  /** Its path in its taxonomy, such as `guides/rust`. */
  path: string = "";
  /** What it is about. */
  description: string | null = null;
  /** The address of its archive. */
  address: string = "";
  /** The terms above it, the highest first. */
  parents: Term[] = [];

  /** The term as JSON. */
  json(): string {
    return new Fields()
      .set("taxonomy", this.taxonomy)
      .set("name", this.name)
      .set("slug", this.slug)
      .set("path", this.path)
      .set("description", this.description)
      .set("address", this.address)
      .set("parents", all<Term>(this.parents))
      .json();
  }
}

/** The list of `values`. */
function all<T>(values: T[]): Values {
  const all = new Values();
  for (let index = 0; index < values.length; index++) all.add<T>(values[index]);
  return all;
}

/** The term that `object` is. */
function term(object: Json): Term {
  const term = new Term();
  term.taxonomy = optional(object, "taxonomy");
  term.name = text(object, "name");
  term.slug = text(object, "slug");
  term.path = text(object, "path");
  term.description = optional(object, "description");
  term.address = text(object, "address");
  term.parents = terms(list(object, "parents"));
  return term;
}

/** The terms that `objects` are. */
function terms(objects: Json[]): Term[] {
  const terms: Term[] = [];
  for (let index = 0; index < objects.length; index++) terms.push(term(objects[index]));
  return terms;
}

/** The period of an archive. */
export class Period {
  /** The year. */
  year: i32 = 0;
  /** The month, from 1; 0 in the archive of a year. */
  month: i32 = 0;
  /** The day, from 1; 0 in the archive of a year or a month. */
  day: i32 = 0;

  /** The period as JSON. */
  json(): string {
    const fields = new Fields().set("year", this.year);
    if (this.month > 0) fields.set("month", this.month);
    if (this.day > 0) fields.set("day", this.day);
    return fields.json();
  }
}

/** The page that the owner of the site chose for the latest posts. */
export class PostsPage {
  /** Its title. */
  title: string = "";
  /** Its address, which is that of the first page of the posts. */
  address: string = "";
  /** Its body: on the first page of the posts only. */
  body: Html | null = null;

  /** The page as JSON. */
  json(): string {
    return new Fields()
      .set("title", this.title)
      .set("address", this.address)
      .set("body", this.body)
      .json();
  }
}

/** The value of a field that the site declares for a type. */
export class FieldValue {
  constructor(
    /** The value as the host gave it. */
    private value: Json,
  ) {}

  /** The value as text: text itself, and a number or a boolean as it is written. */
  text(): string {
    const value = this.value;
    if (value.kind == Kind.Boolean) return value.boolean ? "true" : "false";
    if (value.kind == Kind.Number && value.whole) return value.integer.toString();
    return value.text;
  }

  /** The value as a number; `NaN` when it is none. */
  number(): f64 {
    const value = this.value;
    if (value.kind != Kind.Number) return NaN;
    return value.whole ? <f64>value.integer : decimal(value.text);
  }

  /** Whether it is true. */
  boolean(): bool {
    return this.value.boolean;
  }

  /** The values of a list; none when it is no list. */
  items(): FieldValue[] {
    const values: FieldValue[] = [];
    const items = this.value.items;
    for (let index = 0; index < items.length; index++) values.push(new FieldValue(items[index]));
    return values;
  }

  /** The item that it refers to, or `null`. */
  link(): Link | null {
    return this.value.kind == Kind.Object ? link(this.value) : null;
  }

  /** The value as JSON. */
  json(): string {
    const value = this.value;
    if (value.kind == Kind.String) return encoded<string>(value.text);
    if (value.kind == Kind.Array) return all<FieldValue>(this.items()).json();
    if (value.kind == Kind.Object) return link(value).json();
    return this.text();
  }
}

/** A form of a picture with another width, as a service offers it. */
export class Variant {
  /** Where visitors get it. */
  address: string = "";
  /** Its width in pixels. */
  width: i32 = 0;

  /** The variant as JSON. */
  json(): string {
    return new Fields().set("address", this.address).set("width", this.width).json();
  }
}

/**
 * A picture, a sound, a video, or another file that an item has: one of the site, of a service, or of any
 * address. In a template, the filter `picture` makes the whole `<img>` of it.
 */
export class Medium {
  /** Where visitors get it; `null` while the service that has it cannot be used. */
  address: string | null = null;
  /**
   * What a picture shows, for those who do not see it; empty if it is decorative, and `null` for what is no
   * picture.
   */
  alt: string | null = null;
  /** Whether a picture only decorates. */
  decorative: bool = false;
  /** What stands below it. */
  caption: string | null = null;
  /** Its name for people; that of its file if the author gave none. */
  name: string = "";
  /** What it is, such as `image/jpeg`. */
  type: string | null = null;
  /** Its size in bytes: only for a file of the site, and otherwise -1. */
  size: i64 = -1;
  /** The width of a picture in pixels; 0 if it is not known. */
  width: i32 = 0;
  /** Its height in pixels; 0 if it is not known. */
  height: i32 = 0;
  /** The same picture in other widths, the narrowest first. */
  variants: Variant[] = [];

  /** The medium as JSON. */
  json(): string {
    const medium = new Fields().set("address", this.address).set("alt", this.alt);
    if (this.alt != null) medium.set("decorative", this.decorative);
    medium.set("caption", this.caption).set("name", this.name).set("type", this.type);
    if (this.size >= 0) medium.set("size", this.size);
    if (this.width > 0) medium.set("width", this.width);
    if (this.height > 0) medium.set("height", this.height);
    if (this.variants.length > 0) medium.set("variants", all<Variant>(this.variants));
    return medium.json();
  }
}

/** The medium that `object` is. */
function medium(object: Json): Medium {
  const medium = new Medium();
  medium.address = optional(object, "address");
  medium.alt = optional(object, "alt");
  medium.decorative = truth(object, "decorative");
  medium.caption = optional(object, "caption");
  medium.name = text(object, "name");
  medium.type = optional(object, "type");
  const size = object.get("size");
  if (size != null && size.kind == Kind.Number && size.whole) medium.size = <i64>size.integer;
  medium.width = number(object, "width");
  medium.height = number(object, "height");
  const variants = list(object, "variants");
  for (let index = 0; index < variants.length; index++) {
    const variant = new Variant();
    variant.address = text(variants[index], "address");
    variant.width = number(variants[index], "width");
    medium.variants.push(variant);
  }
  return medium;
}

/** The media that `objects` are. */
function media(objects: Json[]): Medium[] {
  const media: Medium[] = [];
  for (let index = 0; index < objects.length; index++) media.push(medium(objects[index]));
  return media;
}

/** What a field of the type `media` has. */
export class Media {
  constructor(
    /** Each of them: one, if the field is no list. */
    public all: Medium[],
    /** Whether the field is a list. */
    public list: bool,
  ) {}

  /** The media as JSON. */
  json(): string {
    return this.list ? all<Medium>(this.all).json() : this.all[0].json();
  }
}

/** A published item: a post, a page, or an item of a type that the site declares. */
export class Item {
  /** `post`, `page`, or `item`. */
  kind: string = "";
  /** `post`, `page`, or the name of its type. */
  type: string = "";
  /** Its title. */
  title: string = "";
  /** Its address. */
  address: string | null = null;
  /** Its name in its address. */
  slug: string = "";
  /** When it was published, such as `2026-12-21T09:00:00Z`. */
  date: string | null = null;
  /** When it was changed. */
  updated: string | null = null;
  /** Who wrote it. */
  author: string = "";
  /** The address of the listing of its author, if there is one: only the item of its own page has it. */
  authorAddress: string | null = null;
  /** Its beginning, as text. */
  excerpt: string | null = null;
  /** Whether it is kept before others. */
  sticky: bool = false;
  /** The address of its image. */
  image: string | null = null;
  /** Its image, with its text and all that is known of it. */
  picture: Medium | null = null;
  /** Its gallery, which has pictures: only the item of its own page has it. */
  gallery: Medium[] = [];
  /** Its attachments: only the item of its own page has them. */
  attachments: Medium[] = [];
  /** Those of its fields that are media, with all that is known of them. */
  media: Named<Media> = new Named<Media>();
  /** The page above it. */
  parent: Link | null = null;
  /** All pages above it, the highest first: only the item of its own page has them. */
  parents: Link[] = [];
  /** Its terms, by taxonomy. */
  terms: Named<Term[]> = new Named<Term[]>();
  /** The fields that the site declares for its type. */
  fields: Named<FieldValue> = new Named<FieldValue>();
  /**
   * What it is known by, which never changes, whatever its address: only for a feed, where the entry of the
   * item must have it.
   */
  identity: string | null = null;
  /** Its excerpt, or its beginning, as HTML: only for a feed. */
  summary: Html | null = null;
  /**
   * Its body: that of the item at the address, and of items that were looked up with it. For a feed, it is
   * missing if the owner of the site chose summaries, or if the feed would be too large.
   */
  body: Html | null = null;
  /**
   * The text of its body without markup, its words one space apart, up to 64 KiB: only of what was looked up
   * with it. It is plain text, and has to be escaped wherever it is shown.
   */
  text: string | null = null;
  /** Whether its text is longer than that. */
  textCut: bool = false;

  /** The item as JSON. */
  json(): string {
    const terms = new Fields();
    for (let index = 0; index < this.terms.names.length; index++) {
      terms.set(this.terms.names[index], all<Term>(this.terms.values[index]));
    }
    const fields = new Fields();
    for (let index = 0; index < this.fields.names.length; index++) {
      fields.set(this.fields.names[index], this.fields.values[index]);
    }
    const item = new Fields().set("kind", this.kind);
    if (this.gallery.length > 0) item.set("gallery", all<Medium>(this.gallery));
    if (this.attachments.length > 0) item.set("attachments", all<Medium>(this.attachments));
    if (this.media.names.length > 0) {
      const media = new Fields();
      for (let index = 0; index < this.media.names.length; index++) {
        media.set(this.media.names[index], this.media.values[index]);
      }
      item.set("media", media);
    }
    if (this.date != null) item.set("sticky", this.sticky);
    if (this.textCut) item.set("text_cut", true);
    return item
      .set("type", this.type)
      .set("title", this.title)
      .set("address", this.address)
      .set("slug", this.slug)
      .set("date", this.date)
      .set("updated", this.updated)
      .set("author", this.author)
      .set("author_address", this.authorAddress)
      .set("excerpt", this.excerpt)
      .set("image", this.image)
      .set("picture", this.picture)
      .set("parent", this.parent)
      .set("parents", all<Link>(this.parents))
      .set("terms", terms)
      .set("fields", fields)
      .set("identity", this.identity)
      .set("summary", this.summary)
      .set("body", this.body)
      .set("text", this.text)
      .json();
  }
}

/** The item that `object` is. */
export function item(object: Json): Item {
  const item = new Item();
  item.kind = text(object, "kind");
  item.type = text(object, "type");
  item.title = text(object, "title");
  item.address = optional(object, "address");
  item.slug = text(object, "slug");
  item.date = optional(object, "date");
  item.updated = optional(object, "updated");
  item.author = text(object, "author");
  item.authorAddress = optional(object, "author_address");
  item.excerpt = optional(object, "excerpt");
  item.sticky = truth(object, "sticky");
  item.image = optional(object, "image");
  const picture = inner(object, "picture");
  if (picture != null) item.picture = medium(picture);
  item.gallery = media(list(object, "gallery"));
  item.attachments = media(list(object, "attachments"));
  const named = inner(object, "media");
  if (named != null) {
    for (let index = 0; index < named.names.length; index++) {
      const value = named.values[index];
      const isList = value.kind == Kind.Array;
      item.media.add(named.names[index], new Media(isList ? media(value.items) : [medium(value)], isList));
    }
  }
  const parent = inner(object, "parent");
  if (parent != null) item.parent = link(parent);
  const parents = list(object, "parents");
  for (let index = 0; index < parents.length; index++) item.parents.push(link(parents[index]));
  const held = inner(object, "terms");
  if (held != null) {
    for (let index = 0; index < held.names.length; index++) {
      item.terms.add(held.names[index], terms(held.values[index].items));
    }
  }
  const fields = inner(object, "fields");
  if (fields != null) {
    for (let index = 0; index < fields.names.length; index++) {
      item.fields.add(fields.names[index], new FieldValue(fields.values[index]));
    }
  }
  item.identity = optional(object, "identity");
  item.summary = html(object, "summary");
  item.body = html(object, "body");
  item.text = optional(object, "text");
  item.textCut = truth(object, "text_cut");
  return item;
}

/** A page of items: a listing, an archive, or what a lookup gave. */
export class Listing {
  /** The items. */
  items: Item[] = [];
  /** Which page it is, from 1. */
  page: i32 = 0;
  /** How many pages there are. */
  pages: i32 = 0;
  /** How many items there are on all pages. */
  total: i32 = 0;
  /** The address of the first page, on any other. */
  first: string | null = null;
  /** The address of the page before. */
  previous: string | null = null;
  /** The address of the page after. */
  next: string | null = null;
  /** The address of the last page, on any other. */
  last: string | null = null;
  /** The type of the items, in a listing. */
  type: string | null = null;
  /** The term, in an archive of one. */
  term: Term | null = null;
  /** The author, in an archive of one. */
  author: string | null = null;
  /** The period, in an archive of one. */
  date: Period | null = null;
  /** The page that has the latest posts, if the owner of the site chose one. */
  postsPage: PostsPage | null = null;

  /** The listing as JSON. */
  json(): string {
    return new Fields()
      .set("items", all<Item>(this.items))
      .set("page", this.page)
      .set("pages", this.pages)
      .set("total", this.total)
      .set("first", this.first)
      .set("previous", this.previous)
      .set("next", this.next)
      .set("last", this.last)
      .set("type", this.type)
      .set("term", this.term)
      .set("author", this.author)
      .set("date", this.date)
      .set("posts_page", this.postsPage)
      .json();
  }
}

/** The listing that `object` is. */
export function listing(object: Json): Listing {
  const listing = new Listing();
  const items = list(object, "items");
  for (let index = 0; index < items.length; index++) listing.items.push(item(items[index]));
  listing.page = number(object, "page");
  listing.pages = number(object, "pages");
  listing.total = number(object, "total");
  listing.first = optional(object, "first");
  listing.previous = optional(object, "previous");
  listing.next = optional(object, "next");
  listing.last = optional(object, "last");
  listing.type = optional(object, "type");
  listing.author = optional(object, "author");
  const about = inner(object, "term");
  if (about != null) listing.term = term(about);
  const date = inner(object, "date");
  if (date != null) {
    const period = new Period();
    period.year = number(date, "year");
    period.month = number(date, "month");
    period.day = number(date, "day");
    listing.date = period;
  }
  const posts = inner(object, "posts_page");
  if (posts != null) {
    const page = new PostsPage();
    page.title = text(posts, "title");
    page.address = text(posts, "address");
    page.body = html(posts, "body");
    listing.postsPage = page;
  }
  return listing;
}

/** The items just before and after one, as `site.around` gives them. */
export class Around {
  /** The one that was published before it. */
  older: Item | null = null;
  /** The one that was published after it. */
  newer: Item | null = null;

  /** The items as JSON. */
  json(): string {
    return new Fields().set("older", this.older).set("newer", this.newer).json();
  }
}

/** What is around an item, which `object` is. */
export function around(object: Json): Around {
  const around = new Around();
  const older = inner(object, "older");
  if (older != null) around.older = item(older);
  const newer = inner(object, "newer");
  if (newer != null) around.newer = item(newer);
  return around;
}

/** The name and address of a listing, as `site.listings` gives them. */
export class ListingLink {
  /** The type of its items: `post`, or the name of a declared type. */
  type: string = "";
  /** The name of the type for people; that of the page where the posts are, if the owner chose one. */
  name: string = "";
  /** Its address. */
  address: string = "";

  /** The listing as JSON. */
  json(): string {
    return new Fields()
      .set("type", this.type)
      .set("name", this.name)
      .set("address", this.address)
      .json();
  }
}

/** The listings that `objects` are. */
export function listings(objects: Json[]): ListingLink[] {
  const listings: ListingLink[] = [];
  for (let index = 0; index < objects.length; index++) {
    const listing = new ListingLink();
    listing.type = text(objects[index], "type");
    listing.name = text(objects[index], "name");
    listing.address = text(objects[index], "address");
    listings.push(listing);
  }
  return listings;
}

/** Whether a location of the theme has a menu, and how much is in it. */
export class MenuState {
  /** Whether the site assigned a menu to it. */
  assigned: bool = false;
  /** How many entries are at the top, those that plugins add included. */
  entries: i32 = 0;
}

/** An entry of a menu, as `site.menu` gives it and as templates have it. */
export class MenuEntry {
  /** What visitors read. */
  label: string = "";
  /** Where it leads; `null` for a heading. */
  address: string | null = null;
  /** Whether it leads to the page that is shown. */
  current: bool = false;
  /** Whether an entry below it does. */
  aboveCurrent: bool = false;
  /** The entries below it. */
  below: MenuEntry[] = [];

  /** The entry as JSON. */
  json(): string {
    return new Fields()
      .set("label", this.label)
      .set("address", this.address)
      .set("current", this.current)
      .set("above_current", this.aboveCurrent)
      .set("below", all<MenuEntry>(this.below))
      .json();
  }
}

/** The entries of a menu that `objects` are. */
export function menuEntries(objects: Json[]): MenuEntry[] {
  const entries: MenuEntry[] = [];
  for (let index = 0; index < objects.length; index++) {
    const entry = new MenuEntry();
    entry.label = text(objects[index], "label");
    entry.address = optional(objects[index], "address");
    entry.current = truth(objects[index], "current");
    entry.aboveCurrent = truth(objects[index], "above_current");
    entry.below = menuEntries(list(objects[index], "below"));
    entries.push(entry);
  }
  return entries;
}

/** The feed that is asked for. Every address in it is a whole one. */
export class Feed {
  /** Its format: `rss` or `atom`. */
  format: string = "";
  /**
   * What it lists: `site` for the posts, `term`, `author`, `type`, or `address` for one of the theme's own,
   * which has no items, title, or description.
   */
  of: string = "";
  /** The title of what it lists. */
  title: string | null = null;
  /** What it is about; the title if nobody wrote more. */
  description: Html | null = null;
  /** The address of the page with the same items. */
  address: string | null = null;
  /** The address of the feed itself. */
  ownAddress: string = "";
  /** What the feed is known by, which never changes: the `id` of a feed in Atom must be it. */
  identity: string = "";
  /** When one of its items was last published or changed, if it has any. */
  updated: string | null = null;
  /** The type of the items, in the feed of one. */
  type: string | null = null;
  /** The term, in the feed of one. */
  term: Term | null = null;
  /** The author, in the feed of one. */
  author: string | null = null;
  /** The newest items, as many as the owner of the site chose. */
  items: Item[] = [];

  /** The feed as JSON. */
  json(): string {
    return new Fields()
      .set("format", this.format)
      .set("of", this.of)
      .set("title", this.title)
      .set("description", this.description)
      .set("address", this.address)
      .set("self", this.ownAddress)
      .set("identity", this.identity)
      .set("updated", this.updated)
      .set("type", this.type)
      .set("term", this.term)
      .set("author", this.author)
      .set("items", all<Item>(this.items))
      .json();
  }
}

/** The feed that `object` is. */
function feed(object: Json): Feed {
  const feed = new Feed();
  feed.format = text(object, "format");
  feed.of = text(object, "of");
  feed.title = optional(object, "title");
  feed.description = html(object, "description");
  feed.address = optional(object, "address");
  feed.ownAddress = text(object, "self");
  feed.identity = text(object, "identity");
  feed.updated = optional(object, "updated");
  feed.type = optional(object, "type");
  feed.author = optional(object, "author");
  const about = inner(object, "term");
  if (about != null) feed.term = term(about);
  const items = list(object, "items");
  for (let index = 0; index < items.length; index++) feed.items.push(item(items[index]));
  return feed;
}

/** What was found at the address. */
export class Found {
  /**
   * The kind of page: `home`, `post`, `page`, `item`, `listing`, `archive`, `author-archive`,
   * `date-archive`, `search`, `feed`, `not-found`, or `address` for an address of the theme's own.
   */
  kind: string = "";
  /** Whether it is the front page of the site: the latest posts, or the page that the owner chose. */
  front: bool = false;
  /**
   * What the visitor searches for, as it was typed, on the page of a search. Templates escape it, as every
   * value.
   */
  search: string | null = null;
  /** The item, on a page of one. */
  item: Item | null = null;
  /** The listing, on a page of one. */
  listing: Listing | null = null;
  /** The feed, at the address of one. */
  feed: Feed | null = null;
  /**
   * The addresses of the feeds of what was found: of the front page, a listing, a term, and an author, if
   * the site has feeds.
   */
  feeds: Feeds | null = null;
}

/** What was found, which `object` is. */
export function found(object: Json): Found {
  const found = new Found();
  found.kind = text(object, "kind");
  found.front = truth(object, "front");
  found.search = optional(object, "search");
  const one = inner(object, "item");
  if (one != null) found.item = item(one);
  if (found.kind == "feed") found.feed = feed(object);
  else if (object.get("items") != null) found.listing = listing(object);
  found.feeds = feeds(object);
  return found;
}
