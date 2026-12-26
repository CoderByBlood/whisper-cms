/** What a handler of a theme can ask the host for: what was found, published content, and assets. */

import { Fields, encoded } from "./answer";
import { contentFind, contentRead, themeAsset, themeFound } from "./host";
import { log } from "./log";
import { Json, Kind, parse } from "./json";
import { quoted, utf8 } from "./text";
import {
  Around,
  Found,
  Item,
  Listing,
  ListingLink,
  MAX_GIVEN,
  around as readAround,
  bytes,
  found as readFound,
  given,
  item as readItem,
  listing as readListing,
  listings as readListings,
  MenuEntry,
  menuEntries,
} from "./theme";

/**
 * A question for a page of published items, as `site.items` asks it. Only one of a term, an author, a
 * date, what is below an item, and fields can be asked for; the host refuses more, and ends the call.
 */
export class Items {
  /** What is asked, but for the conditions. */
  private asked: Fields = new Fields();
  /** The conditions on fields, each as JSON. */
  private conditions: string[] = [];

  /** The items of `kind`: `post`, `page`, or a type that the site declares. */
  static of(kind: string): Items {
    const items = new Items();
    items.asked.set("items", kind);
    return items;
  }

  /**
   * The items of every kind that the site's search page finds. It needs `words`, and cannot ask for
   * fields.
   */
  static all(): Items {
    return new Items();
  }

  /**
   * Those with all of these `words`, or forms of them, as the search page finds them: the best matches first,
   * unless they are asked for as `newest`. Only the first 200 characters and 10 words count.
   */
  words(words: string): Items {
    this.asked.set("words", words);
    return this;
  }

  /** The newest first, and not the best matches; only with `words`. */
  newest(): Items {
    this.asked.set("order", "date");
    return this;
  }

  /** Those that hold `term` of `taxonomy`, such as `guides/rust` of `categories`, or one below it. */
  term(taxonomy: string, term: string): Items {
    this.asked.set("term", taxonomy + ":" + term);
    return this;
  }

  /** Those of `author`. */
  author(author: string): Items {
    this.asked.set("author", author);
    return this;
  }

  /** Those of `period`: a year, a month, or a day, such as `2026-12`. */
  date(period: string): Items {
    this.asked.set("date", period);
    return this;
  }

  /**
   * Those directly below the item at `address`, such as `/about/`, or at the top for `/`. Only for pages,
   * and for a type whose items can be below others; the host refuses it for others, and ends the call. It
   * cannot be asked for with `words`.
   */
  below(address: string): Items {
    this.asked.set("below", address);
    return this;
  }

  /**
   * Those whose field `name` is as `test`, one of `=`, `>=`, `<=`, and `contains`, says with `value`:
   * text, a number, or a boolean. Every condition must be met. The site must declare the field
   * `queryable`.
   */
  field<T>(name: string, test: string, value: T): Items {
    this.conditions.push("[" + quoted(name) + "," + quoted(test) + "," + encoded<T>(value) + "]");
    return this;
  }

  /** The least value of the field `name` first. */
  ascending(name: string): Items {
    return this.order(name, "ascending");
  }

  /** The greatest value of the field `name` first. */
  descending(name: string): Items {
    return this.order(name, "descending");
  }

  /** The order of the field `name`. */
  private order(name: string, direction: string): Items {
    this.asked.set("order", new Order(name, direction));
    return this;
  }

  /** Page `page` of them, from 1. */
  page(page: i32): Items {
    this.asked.set("page", page);
    return this;
  }

  /**
   * `count` on a page: at most 100, or 20 with bodies. Without it there are as many as on the site's own
   * listings.
   */
  perPage(count: i32): Items {
    this.asked.set("per_page", count);
    return this;
  }

  /** With their bodies. */
  withBodies(): Items {
    this.asked.set("bodies", true);
    return this;
  }

  /** The question as the host takes it. */
  json(): string {
    const asked = this.asked.json();
    if (this.conditions.length == 0) return asked;
    return asked.substring(0, asked.length - 1) + ",\"fields\":[" + this.conditions.join(",") + "]}";
  }
}

/** An order of items. */
class Order {
  constructor(public name: string, public direction: string) {}

  /** The order as JSON. */
  json(): string {
    return "[" + quoted(this.name) + "," + quoted(this.direction) + "]";
  }
}

/** The name of the asset that is asked for, in UTF-8. */
let wanted: ArrayBuffer = new ArrayBuffer(0);

/** What `lookup` gives, an object or a list, or `null` when there is none, or `site.lastError` says why. */
function lookUp(lookup: string): Json | null {
  const question = utf8(lookup);
  const length = contentFind(changetype<usize>(question), question.byteLength);
  site.lastError = null;
  if (length == -2) site.lastError = "the site does not grant `read-content`";
  else if (length == -3) site.lastError = "the handler looked up as much as it may";
  else if (length == -4) site.lastError = "the site has no search";
  else if (length == -5) site.lastError = "too many searches run at the same time";
  else if (length < 0) site.lastError = "content can be looked up only while a route is answered";
  if (length < 0) return null;
  const data = bytes(length, (address, capacity) => contentRead(address, capacity));
  const value = data != null ? parse(data, MAX_GIVEN) : null;
  if (value == null) log.error("the host's data is malformed: what a lookup gave is not JSON");
  return value != null && (value.kind == Kind.Object || value.kind == Kind.Array) ? value : null;
}

/** What a handler can ask the host for. */
export namespace site {
  /** Why the last lookup gave `null`; `null` when it was answered. */
  export let lastError: string | null = null;

  /** What was found at the address. It is read when it is asked for. */
  export function found(): Found {
    const object = given(0, (address, capacity) => themeFound(address, capacity));
    if (object == null) {
      log.error("the host's data is malformed: what was found is not a JSON object");
      return new Found();
    }
    return readFound(object);
  }

  /**
   * The published item at `address`, such as `/about/`, with its body; `null` when visitors find none
   * there, or `lastError` says why.
   */
  export function item(address: string): Item | null {
    const object = lookUp(new Fields().set("item", address).set("body", true).json());
    return object == null ? null : readItem(object);
  }

  /**
   * A page of published items; one without items when visitors know no such type or term, and `null` when
   * `lastError` says why.
   */
  export function items(items: Items): Listing | null {
    const object = lookUp(items.json());
    if (object != null) return readListing(object);
    return lastError == null ? new Listing() : null;
  }

  /**
   * The items just before and after the one at `address`, in the order of the listing of its type, where
   * `sticky` makes no difference; `null` when visitors find no post, or item of a type with dates, there, or
   * `lastError` says why.
   */
  export function around(address: string): Around | null {
    const object = lookUp(new Fields().set("around", address).json());
    return object == null ? null : readAround(object);
  }

  /**
   * The listings that visitors see: that of the posts, then those of the types that the site declares; `null`
   * when `lastError` says why.
   */
  export function listings(): ListingLink[] | null {
    const listings = lookUp(new Fields().set("listings", true).json());
    return listings == null ? null : readListings(listings.items);
  }

  /**
   * The entries that the location `name` shows on this page; `null` when the theme does not declare it, or when
   * `lastError` says why. Templates have them as `menus` without being asked, and without a capability.
   */
  export function menu(name: string): MenuEntry[] | null {
    const entries = lookUp(new Fields().set("menu", name).json());
    return entries == null ? null : menuEntries(entries.items);
  }

  /**
   * The address of the theme's file `path` below `assets/`, such as `site.css`, with its version; `null`
   * when the theme has none.
   */
  export function asset(path: string): string | null {
    wanted = utf8(path);
    const address = bytes(0, (address, capacity) =>
      themeAsset(changetype<usize>(wanted), wanted.byteLength, address, capacity));
    return address == null
      ? null
      : String.UTF8.decodeUnsafe(address.dataStart, address.byteLength);
  }
}
