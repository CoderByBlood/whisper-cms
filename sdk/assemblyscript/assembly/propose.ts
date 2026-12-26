/**
 * What a plugin may propose for the answer to a visitor: the commands `whispercms:response.propose` and
 * `whispercms:script.propose` (docs/guide/extensions.md, *Proposals*). The theme accepts a proposal or
 * not, which the plugin is not told.
 */

import { Fields, Values } from "./answer";
import { Element } from "./element";
import { responsePropose, scriptPropose } from "./host";
import { quoted, utf8 } from "./text";

/**
 * What the host says to a proposal. One that is not taken is no failure, and the plugin may go on. A
 * later version of the host may have reasons with other numbers.
 */
export enum Proposed {
  /** The site does not grant the capability that it needs. */
  Denied = -2,
  /** Nothing can be proposed where it was, as in `start`. */
  OutOfPhase = -1,
  /** It was taken. */
  Taken = 0,
  /** It is not written as a proposal is. */
  Malformed = 1,
  /** The handler made as many as it may, or the plugin added as many entries to the menus of the page. */
  TooMany = 2,
  /** It, or all insertions and widgets of the handler together, are too large. */
  TooLarge = 3,
  /** A status, a redirect, an entry of a menu, or a widget, and the page is made. */
  TooLate = 4,
  /** A status that a plugin may not propose. */
  Status = 5,
  /** A redirect that leads elsewhere, or nowhere else, or an address that a feed or a menu may not have. */
  Address = 6,
  /** A header that a plugin may not add. */
  Header = 7,
  /** A value that is not valid, or that would weaken the page. */
  Value = 8,
  /** An entry that does not belong at its place. */
  Place = 9,
  /** A name of a `meta` entry, a relation of a link, or an element of a feed, that is not permitted. */
  Entry = 10,
  /** HTML that the site does not permit in content, or a widget with an `id`. */
  Markup = 11,
  /** A script from an address that the site does not grant. */
  Source = 12,
}

/** Where in a page something is inserted. */
export enum Place {
  /** At the start of the head: `meta`, links, and scripts. */
  HeadStart,
  /** At the end of the head: `meta`, links, and scripts. */
  HeadEnd,
  /** At the start of the body: HTML and scripts. */
  BodyStart,
  /** At the end of the body: HTML and scripts. */
  BodyEnd,
}

/** Where in the text of an entry of a feed HTML is inserted. */
export enum TextPlace {
  /** Before the text. */
  Start,
  /** After the text. */
  End,
}

/** When a script runs. */
export enum Load {
  /** When the page is read. */
  Defer,
  /** As soon as it is loaded. */
  Async,
  /** As a module. */
  Module,
}

/** Which pages or feeds something is for: those that everything said here holds for. */
export class When {
  /** The kinds. */
  private kinds: Values | null = null;
  /** The path. */
  private path: string | null = null;
  /** The format of feeds. */
  private format: string | null = null;

  /**
   * Only on pages of `kind`, such as `post`; called again, also on those of that kind. In a feed, the page is that
   * of the entry, or for an element of the feed the one with the same items.
   */
  onKind(kind: string): When {
    let kinds = this.kinds;
    if (kinds == null) {
      kinds = new Values();
      this.kinds = kinds;
    }
    kinds.add<string>(kind);
    return this;
  }

  /** Only on pages at `path`, such as `/blog/`, and below it. */
  below(path: string): When {
    this.path = path;
    return this;
  }

  /** Only in feeds of `format`: `rss` or `atom`. The host refuses it for what is inserted into pages. */
  only(format: string): When {
    this.format = format;
    return this;
  }

  /** The condition as JSON. */
  json(): string {
    const fields = new Fields();
    const kinds = this.kinds;
    if (kinds != null) fields.set<Values>("kinds", kinds);
    const path = this.path;
    if (path != null) fields.set<string>("path", path);
    const format = this.format;
    if (format != null) fields.set<string>("format", format);
    return fields.json();
  }
}

/** What more a `link` entry says of its address. */
export class LinkDetails {
  /** Each detail by its name. */
  details: Fields = new Fields();

  /** That it is in the language `tag`, such as `de`. */
  hreflang(tag: string): LinkDetails {
    this.details.set<string>("hreflang", tag);
    return this;
  }

  /** Its title. */
  titled(title: string): LinkDetails {
    this.details.set<string>("title", title);
    return this;
  }

  /** That it is a file of `mediaType`, such as `application/rss+xml`. */
  mediaType(mediaType: string): LinkDetails {
    this.details.set<string>("type", mediaType);
    return this;
  }
}

/** A script from an address that the site grants. */
export class Script {
  /** When it runs. */
  private load: Load = Load.Defer;
  /** The digest that it must have. */
  private digest: string | null = null;
  /** Its `data-` attributes, without the prefix, if it has any. */
  private attributes: Fields | null = null;

  /** The script at `address`, such as `https://stats.example/js/s.js`. */
  constructor(private address: string) {}

  /** The same script, which runs at `load`. */
  loaded(load: Load): Script {
    this.load = load;
    return this;
  }

  /** The same script, which browsers run only if it has the digest `integrity`, such as `sha384-…`. */
  integrity(integrity: string): Script {
    this.digest = integrity;
    return this;
  }

  /** The same script, with the attribute `data-` and `name`. */
  data(name: string, value: string): Script {
    let attributes = this.attributes;
    if (attributes == null) {
      attributes = new Fields();
      this.attributes = attributes;
    }
    attributes.set<string>(name, value);
    return this;
  }

  /** Adds what this says to `fields`. */
  describe(fields: Fields): void {
    fields.set<string>("script", this.address);
    const load = this.load;
    fields.set<string>("load", load == Load.Defer ? "defer" : load == Load.Async ? "async" : "module");
    const digest = this.digest;
    if (digest != null) fields.set<string>("integrity", digest);
    const attributes = this.attributes;
    if (attributes != null) fields.set<Fields>("data", attributes);
  }
}

/**
 * An entry of a menu, with those below it. It has a label, and it leads somewhere or has entries below it, or both.
 * The entries that a plugin adds to one page are 20 at most, those below others included, on five levels at most.
 */
export class MenuItem {
  /** The entries below it, if there are any. */
  private items: Values | null = null;

  /**
   * The entry `label` that leads to `address`: a path on the site, such as `/shop/`, or an `https:`, `http:`,
   * `mailto:`, or `tel:` address.
   */
  constructor(private label: string, private address: string | null) {}

  /** The entry `label` that leads nowhere. It needs entries below it. */
  static heading(label: string): MenuItem {
    return new MenuItem(label, null);
  }

  /** The same entry, with `item` as the last of those below it. */
  below(item: MenuItem): MenuItem {
    let items = this.items;
    if (items == null) {
      items = new Values();
      this.items = items;
    }
    items.add<MenuItem>(item);
    return this;
  }

  /** The entry as JSON. */
  json(): string {
    const fields = new Fields().set<string>("label", this.label);
    const address = this.address;
    if (address != null) fields.set<string>("address", address);
    const items = this.items;
    if (items != null) fields.set<Values>("below", items);
    return fields.json();
  }
}

/** Where in a menu of the theme a plugin adds an entry. */
export class Menu {
  private constructor(private location: string, private end: string, private item: MenuItem) {}

  /** Before the entries of the owner, at the location of the theme that is called `location`. */
  static start(location: string, item: MenuItem): Menu {
    return new Menu(location, "start", item);
  }

  /** After the entries of the owner, at the location of the theme that is called `location`. */
  static end(location: string, item: MenuItem): Menu {
    return new Menu(location, "end", item);
  }

  /** What is proposed for the pages of `when`. */
  describe(when: When | null): Fields {
    const fields = new Fields().set<string>("menu", this.location).set<string>("at", this.end);
    if (when != null) fields.set<When>("when", when);
    return fields.set<MenuItem>("entry", this.item);
  }
}

/**
 * What a widget of the plugin shows on a page. The project's settings declare its name, and the owner of the site
 * chooses where it is.
 */
export class Widget {
  /** Its title, if it has one. */
  private heading: string | null = null;

  /**
   * The widget that the project declares as `name`, with `html` of what the site permits in content, but without
   * `id`. With nothing in it, the widget is left out.
   */
  constructor(private name: string, private html: string) {}

  /** Its title, unless the owner gave it another one. */
  title(title: string): Widget {
    this.heading = title;
    return this;
  }

  /** What is proposed for the pages of `when`. */
  describe(when: When | null): Fields {
    const fields = new Fields().set<string>("widget", this.name);
    const heading = this.heading;
    if (heading != null) fields.set<string>("title", heading);
    if (when != null) fields.set<When>("when", when);
    return fields.set<string>("html", this.html);
  }
}

/** The name of `place` in proposals. */
function named(place: Place): string {
  if (place == Place.HeadStart) return "head-start";
  if (place == Place.HeadEnd) return "head-end";
  if (place == Place.BodyStart) return "body-start";
  return "body-end";
}

/** The beginning of an insertion at `place` on the pages of `when`. */
function insertion(place: Place, when: When | null): Fields {
  return insertionAt(named(place), when);
}

/** The beginning of an insertion at the place with this name, on the pages or in the feeds of `when`. */
function insertionAt(place: string, when: When | null): Fields {
  const fields = new Fields().set<string>("insert", place);
  if (when != null) fields.set<When>("when", when);
  return fields;
}

/** Proposes `json`. */
function send(json: string): Proposed {
  const bytes = utf8(json);
  return <Proposed>responsePropose(changetype<usize>(bytes), bytes.byteLength);
}

/** Proposing what visitors get. Each function gives what the host says to it. */
export namespace propose {
  /**
   * Another status for the answer, 403, 404, 410, 451, or 503, with the theme's page for what was not
   * found. It is possible while handling `request.received` and `content.resolved`.
   */
  export function status(status: i32): Proposed {
    return send(new Fields().set<i32>("status", status).json());
  }

  /**
   * Another address of the site to send the visitor to, for now or for good. It is possible while
   * handling `request.received` and `content.resolved`.
   */
  export function redirect(address: string, permanent: bool = false): Proposed {
    const fields = new Fields().set<string>("redirect", address);
    return send(fields.set<bool>("permanent", permanent).json());
  }

  /** The header `name` with `value`, one of those that a plugin may add. */
  export function header(name: string, value: string): Proposed {
    return send("{\"header\":[" + quoted(name) + "," + quoted(value) + "]}");
  }

  /** The `meta` entry with this `name`, such as `description`. */
  export function meta(place: Place, name: string, content: string, when: When | null = null): Proposed {
    const meta = new Fields().set<string>("name", name).set<string>("content", content);
    return send(insertion(place, when).set<Fields>("meta", meta).json());
  }

  /** The `meta` entry with this `property`, such as `og:title`. */
  export function property(
    place: Place,
    property: string,
    content: string,
    when: When | null = null,
  ): Proposed {
    const meta = new Fields().set<string>("property", property).set<string>("content", content);
    return send(insertion(place, when).set<Fields>("meta", meta).json());
  }

  /** The `link` entry with the relation `rel` to `href`, which loads nothing, such as `canonical`. */
  export function link(
    place: Place,
    rel: string,
    href: string,
    when: When | null = null,
    details: LinkDetails = new LinkDetails(),
  ): Proposed {
    const link = details.details.set<string>("rel", rel).set<string>("href", href);
    return send(insertion(place, when).set<Fields>("link", link).json());
  }

  /** HTML that is whole by itself, of what the site permits in content. */
  export function html(place: Place, html: string, when: When | null = null): Proposed {
    return send(insertion(place, when).set<string>("html", html).json());
  }

  /**
   * An entry for a menu of the theme. It is possible while handling `request.received` and `content.resolved`.
   */
  export function menu(menu: Menu, when: When | null = null): Proposed {
    return send(menu.describe(when).json());
  }

  /** What a widget of the plugin shows. It is possible while handling `request.received` and `content.resolved`. */
  export function widget(widget: Widget, when: When | null = null): Proposed {
    return send(widget.describe(when).json());
  }

  /** An element among what a feed says about itself. */
  export function feed(element: Element, when: When | null = null): Proposed {
    return send(element.describe(insertionAt("feed", when)).json());
  }

  /** An element for each entry of a feed. */
  export function entry(element: Element, when: When | null = null): Proposed {
    return send(element.describe(insertionAt("entry", when)).json());
  }

  /** HTML before or after the text of each entry of a feed. */
  export function entryText(place: TextPlace, html: string, when: When | null = null): Proposed {
    const name = place == TextPlace.Start ? "entry-text-start" : "entry-text-end";
    return send(insertionAt(name, when).set<string>("html", html).json());
  }

  /** A script, which needs the capability `add-scripts` and an address that the site grants. */
  export function script(place: Place, script: Script, when: When | null = null): Proposed {
    const fields = insertion(place, when);
    script.describe(fields);
    const bytes = utf8(fields.json());
    return <Proposed>scriptPropose(changetype<usize>(bytes), bytes.byteLength);
  }
}
