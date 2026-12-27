// Answers every kind of route, asks every lookup, and shows each value it receives as `name=value`: an
// absent value is `null`. The Rust fixture of the same name shows the same lines
// (specs/025-theme-runtime SC-009).

import {
  Answer,
  Around,
  Feed,
  Feeds,
  FieldValue,
  Fields,
  Found,
  Html,
  Item,
  Items,
  Link,
  Listing,
  ListingLink,
  Media,
  Medium,
  MenuEntry,
  MenuState,
  Named,
  Period,
  PostsPage,
  Request,
  SiteFacts,
  Term,
  Values,
  Variant,
  log,
  site,
} from "@whispercms/sdk";

// The values, as lines.
class Said {
  lines: Values = new Values();

  say(name: string, value: string): void {
    this.lines.add(name + "=" + value);
  }

  optional(name: string, value: string | null): void {
    this.say(name, value == null ? "null" : value);
  }

  link(name: string, link: Link | null): void {
    this.optional(name + ".title", link != null ? link.title : null);
    this.optional(name + ".address", link != null ? link.address : null);
  }

  term(name: string, term: Term): void {
    this.optional(name + ".taxonomy", term.taxonomy);
    this.say(name + ".name", term.name);
    this.say(name + ".slug", term.slug);
    this.say(name + ".path", term.path);
    this.optional(name + ".description", term.description);
    this.say(name + ".address", term.address);
    for (let index = 0; index < term.parents.length; index++) {
      this.term(name + ".parent", term.parents[index]);
    }
  }

  field(name: string, value: FieldValue): void {
    const link = value.link();
    const items = value.items();
    const number = value.number();
    if (link != null) {
      this.link(name, link);
    } else if (items.length > 0) {
      for (let index = 0; index < items.length; index++) this.field(name, items[index]);
    } else if (!isNaN(number) && number != Math.floor(number)) {
      this.say(name, number.toString());
    } else if (value.boolean()) {
      this.say(name, "true");
    } else {
      this.say(name, value.text());
    }
  }

  medium(name: string, medium: Medium): void {
    this.optional(name + ".address", medium.address);
    this.optional(name + ".alt", medium.alt);
    this.say(name + ".decorative", medium.decorative.toString());
    this.optional(name + ".caption", medium.caption);
    this.say(name + ".name", medium.name);
    this.optional(name + ".type", medium.type);
    this.say(name + ".size", medium.size < 0 ? "null" : medium.size.toString());
    this.say(name + ".width", medium.width.toString());
    this.say(name + ".height", medium.height.toString());
    for (let index = 0; index < medium.variants.length; index++) {
      const variant: Variant = medium.variants[index];
      this.say(name + ".variants." + variant.width.toString(), variant.address);
    }
  }

  item(name: string, item: Item): void {
    this.say(name + ".kind", item.kind);
    this.say(name + ".type", item.type);
    this.say(name + ".title", item.title);
    this.optional(name + ".address", item.address);
    this.say(name + ".slug", item.slug);
    this.optional(name + ".date", item.date);
    this.optional(name + ".updated", item.updated);
    this.say(name + ".author", item.author);
    if (item.authorAddress != null) this.optional(name + ".author_address", item.authorAddress);
    this.optional(name + ".excerpt", item.excerpt);
    this.say(name + ".sticky", item.sticky.toString());
    this.optional(name + ".image", item.image);
    const picture = item.picture;
    if (picture != null) this.medium(name + ".picture", picture);
    for (let index = 0; index < item.gallery.length; index++) {
      this.medium(name + ".gallery", item.gallery[index]);
    }
    for (let index = 0; index < item.attachments.length; index++) {
      this.medium(name + ".attachments", item.attachments[index]);
    }
    const media: Named<Media> = item.media;
    for (let index = 0; index < media.names.length; index++) {
      const all = media.values[index].all;
      for (let at = 0; at < all.length; at++) this.medium(name + ".media." + media.names[index], all[at]);
    }
    this.link(name + ".parent", item.parent);
    for (let index = 0; index < item.parents.length; index++) {
      this.link(name + ".parents", item.parents[index]);
    }
    const terms: Named<Term[]> = item.terms;
    for (let index = 0; index < terms.names.length; index++) {
      const held = terms.values[index];
      for (let at = 0; at < held.length; at++) {
        this.term(name + ".terms." + terms.names[index], held[at]);
      }
    }
    const fields: Named<FieldValue> = item.fields;
    for (let index = 0; index < fields.names.length; index++) {
      this.field(name + ".fields." + fields.names[index], fields.values[index]);
    }
    const body: Html | null = item.body;
    this.say(name + ".body", (body != null).toString());
    if (item.identity != null) {
      this.optional(name + ".identity", item.identity);
      this.say(name + ".summary", (item.summary != null).toString());
    }
  }

  listing(name: string, listing: Listing): void {
    for (let index = 0; index < listing.items.length; index++) {
      this.item(name + ".items", listing.items[index]);
    }
    this.say(name + ".page", listing.page.toString());
    this.say(name + ".pages", listing.pages.toString());
    this.say(name + ".total", listing.total.toString());
    this.optional(name + ".first", listing.first);
    this.optional(name + ".previous", listing.previous);
    this.optional(name + ".next", listing.next);
    this.optional(name + ".last", listing.last);
    this.optional(name + ".type", listing.type);
    const term = listing.term;
    if (term != null) this.term(name + ".term", term);
    this.optional(name + ".author", listing.author);
    const date: Period | null = listing.date;
    if (date != null) {
      this.say(name + ".date.year", date.year.toString());
      this.say(name + ".date.month", date.month.toString());
      this.say(name + ".date.day", date.day.toString());
    }
    const posts: PostsPage | null = listing.postsPage;
    if (posts != null) {
      this.say(name + ".posts_page.title", posts.title);
      this.say(name + ".posts_page.address", posts.address);
      this.say(name + ".posts_page.body", (posts.body != null).toString());
    }
  }

  beside(name: string, item: Item | null): void {
    if (item == null) this.say(name, "null");
    else this.item(name, item);
  }

  menu(name: string, entries: MenuEntry[]): void {
    for (let index = 0; index < entries.length; index++) {
      const entry = entries[index];
      this.say(name + ".label", entry.label);
      this.optional(name + ".address", entry.address);
      this.say(name + ".current", entry.current.toString());
      this.say(name + ".above_current", entry.aboveCurrent.toString());
      this.menu(name + ".below", entry.below);
    }
  }

  listings(listings: ListingLink[]): void {
    for (let index = 0; index < listings.length; index++) {
      this.say("listings.type", listings[index].type);
      this.say("listings.name", listings[index].name);
      this.say("listings.address", listings[index].address);
    }
  }

  feeds(name: string, feeds: Feeds | null): void {
    this.optional(name + ".rss", feeds != null ? feeds.rss : null);
    this.optional(name + ".atom", feeds != null ? feeds.atom : null);
  }

  feed(feed: Feed): void {
    this.say("feed.format", feed.format);
    this.say("feed.of", feed.of);
    this.optional("feed.title", feed.title);
    this.say("feed.description", (feed.description != null).toString());
    this.optional("feed.address", feed.address);
    this.say("feed.self", feed.ownAddress);
    this.say("feed.identity", feed.identity);
    this.optional("feed.updated", feed.updated);
    this.optional("feed.type", feed.type);
    const term = feed.term;
    if (term != null) this.term("feed.term", term);
    this.optional("feed.author", feed.author);
    for (let index = 0; index < feed.items.length; index++) {
      this.item("feed.items", feed.items[index]);
    }
  }

  request(request: Request): void {
    this.say("route", request.route);
    this.say("method", request.method);
    this.say("path", request.path);
    this.say("status", request.status.toString());
    this.say("moment", request.moment);
    this.say("found", request.found);
    this.say("cut", request.cut.join(","));
    for (let index = 0; index < request.queries.names.length; index++) {
      this.say("query." + request.queries.names[index], request.queries.values[index].join(","));
    }
    this.optional("query q", request.query("q"));
    for (let index = 0; index < request.segments.names.length; index++) {
      this.say("segments." + request.segments.names[index], request.segments.values[index]);
    }
    this.optional("segment what", request.segment("what"));
    const headers = request.headers;
    this.optional("headers.accept", headers.accept);
    this.optional("headers.accept-language", headers.acceptLanguage);
    this.optional("headers.content-length", headers.contentLength);
    this.optional("headers.content-type", headers.contentType);
    this.optional("headers.if-modified-since", headers.ifModifiedSince);
    this.optional("headers.if-none-match", headers.ifNoneMatch);
    this.optional("headers.origin", headers.origin);
    this.optional("headers.referer", headers.referer);
    this.optional("headers.user-agent", headers.userAgent);
    const facts: SiteFacts = request.site;
    this.say("site.title", facts.title);
    this.optional("site.description", facts.description);
    this.say("site.address", facts.address);
    this.say("site.home", facts.home);
    this.say("site.time_zone", facts.timeZone);
    this.optional("site.language", facts.language);
    this.optional("site.search", facts.search);
    this.feeds("site.feeds", facts.feeds);
  }

  // What `items` gives.
  items(name: string, items: Items): bool {
    const listing = site.items(items);
    if (listing == null) {
      this.say(name, site.lastError == "the site has no search" ? "no search" : "refused");
    } else {
      this.listing(name, listing);
    }
    return listing != null;
  }
}

export function start(): void {
  log.info("the parity theme is ready");
}

// Shows the request and what was found.
function show(request: Request): Answer {
  const said = new Said();
  said.request(request);
  const found: Found = site.found();
  said.say("found.kind", found.kind);
  said.say("found.front", found.front.toString());
  said.optional("found.search", found.search);
  said.feeds("found.feeds", found.feeds);
  const answer = Answer.hierarchy().value("found", "found");
  const item = found.item;
  if (item != null) {
    said.item("item", item);
    answer.with("item", item);
  }
  const listing = found.listing;
  if (listing != null) {
    said.listing("listing", listing);
    answer.with("list", listing);
  }
  return answer.with("said", said.lines);
}

// Does what the address says.
export function ask(request: Request): Answer {
  const said = new Said();
  const answer = Answer.page("page");
  const what = request.segment("what");
  if (what == "item") {
    const item = site.item("/2026/12/second/");
    if (item != null) said.item("item", item);
    answer.with("item", item);
    said.say("missing", (site.item("/nothing/") == null && site.lastError == null).toString());
    said.optional("asset", site.asset("site.css"));
    said.optional("no asset", site.asset("nothing.css"));
  } else if (what == "items") {
    const fields = Items.of("recipes")
      .field("servings", ">=", 2)
      .field("price", "<=", 9.75)
      .field("vegetarian", "=", true)
      .field("servings", "=", 4);
    said.items("fields", fields);
    said.items("contains", Items.of("recipes").field("labels", "contains", "hot"));
    said.items("least", Items.of("recipes").ascending("servings"));
    said.items("most", Items.of("recipes").descending("servings").perPage(1).page(2));
    said.items("author", Items.of("post").author("ana"));
    said.items("date", Items.of("post").date("2026-12"));
    const bodies = Items.of("post").term("categories", "guides").withBodies();
    if (said.items("bodies", bodies)) answer.value("bodies", "lookup.7.items");
    said.items("unknown", Items.of("nothing"));
  } else if (what == "words") {
    said.items("best", Items.of("post").words("one"));
    said.items("newest", Items.of("post").words("one").newest());
    said.items("all", Items.all().words("one \"the\" -third").perPage(1).page(2));
    said.items("in term", Items.of("post").words("one").term("categories", "guides"));
    said.items("by author", Items.of("post").words("one").author("ana"));
    said.items("in time", Items.all().words("one").date("2026-12"));
    const fields = Items.of("recipes").words("soup").field("servings", ">=", 2);
    if (said.items("with fields", fields.withBodies())) answer.value("bodies", "lookup.7.items");
    said.items("nothing", Items.all().words("nowhere"));
  } else if (what == "links") {
    const around: Around | null = site.around("/2026/12/second/");
    if (around != null) {
      said.beside("around.older", around.older);
      said.beside("around.newer", around.newer);
      answer.with("item", around.older);
    }
    said.say("no item", (site.around("/nothing/") == null && site.lastError == null).toString());
    said.say("no date", (site.around("/about/") == null && site.lastError == null).toString());
    const listings = site.listings();
    const named = new Values();
    if (listings != null) {
      said.listings(listings);
      for (let index = 0; index < listings.length; index++) named.add(listings[index]);
    }
    answer.with("listings", named);
    said.items("top", Items.of("page").below("/"));
    said.items("below", Items.of("page").below("/about/").perPage(1));
    said.items("below nothing", Items.of("page").below("/nothing/"));
  } else if (what == "menus") {
    for (let index = 0; index < request.menus.names.length; index++) {
      const name = request.menus.names[index];
      const state: MenuState = request.menus.values[index];
      said.say("menus." + name + ".assigned", state.assigned.toString());
      said.say("menus." + name + ".entries", state.entries.toString());
    }
    const primary = site.menu("primary");
    const entries = new Values();
    if (primary != null) {
      said.menu("primary", primary);
      for (let index = 0; index < primary.length; index++) entries.add(primary[index]);
    }
    answer.with("primary", entries);
    const footer = site.menu("footer");
    said.optional("footer", footer == null ? null : footer.length.toString());
    said.say("no location", (site.menu("nowhere") == null && site.lastError == null).toString());
  } else if (what == "many") {
    for (let count = 0; count < 20; count++) site.items(Items.of("page"));
    site.items(Items.of("page"));
    said.optional("refused", site.lastError);
  } else if (what == "values") {
    const list = new Values()
      .add("a \"quoted\" \\ text")
      .add("two\nlines\x01")
      .add("\u{1f600} é")
      .add(everywhere());
    const nothing: string | null = null;
    const values = new Fields()
      .set("text", "<b>")
      .set("nothing", nothing)
      .set("yes", true)
      .set("whole", <i64>-9007199254740991)
      .set("part", 0.25)
      .set("site", request.site)
      .set("list", list);
    answer.with("values", values);
  } else if (what == "status") {
    answer.status(410).header("content-language", "pt").header("x-robots-tag", "none");
  } else if (what == "redirect") {
    return Answer.redirect("/about/");
  } else if (what == "permanent") {
    return Answer.redirect("/about/").permanent();
  } else {
    said.say("what", "unknown");
  }
  return answer.with("said", said.lines);
}

// Shows the request and the feed that was found, in a feed.
export function atom(request: Request): Answer {
  const said = new Said();
  said.request(request);
  const found: Found = site.found();
  said.say("found.kind", found.kind);
  said.feeds("found.feeds", found.feeds);
  const feed: Feed | null = found.feed;
  if (feed != null) said.feed(feed);
  return Answer.feed("atom.xml").with("feed", feed).with("said", said.lines);
}

// Characters that the SDK writes in another way, and those next to them, each after none to three others:
// the SDK handles four at a time.
function everywhere(): string {
  const special = ["\"", "\\", "\x1f", " ", "!", "#", "[", "]", "~", "\x80", "é", "\u{1f600}"];
  let text = "";
  for (let index = 0; index < special.length; index++) {
    for (let before = 0; before < 4; before++) {
      while (text.length % 4 != before) text += "a";
      text += special[index];
    }
  }
  return text;
}

export function fallback(request: Request): Answer {
  return show(request);
}

export function home(request: Request): Answer {
  return show(request);
}

export function post(request: Request): Answer {
  return show(request);
}

export function page(request: Request): Answer {
  return show(request);
}

export function authorArchive(request: Request): Answer {
  return show(request);
}

export function dateArchive(request: Request): Answer {
  return show(request);
}

export function search(request: Request): Answer {
  return show(request);
}

export function notFound(request: Request): Answer {
  return show(request);
}

export function recipe(request: Request): Answer {
  return show(request);
}

export function recipes(request: Request): Answer {
  return show(request);
}

export function category(request: Request): Answer {
  return show(request);
}
