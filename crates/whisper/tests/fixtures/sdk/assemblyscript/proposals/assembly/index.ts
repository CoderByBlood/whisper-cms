// Proposes everything that a plugin can, and logs what the host says to each proposal as `name=number`:
// 0 when it was taken. The Rust fixture of the same name does the same
// (specs/026-plugin-response-proposals SC-008).

import {
  ContentResolved,
  LinkDetails,
  Load,
  Menu,
  MenuItem,
  Place,
  Proposed,
  RequestReceived,
  ResponseAnswering,
  Script,
  When,
  log,
  propose,
} from "@whispercms/sdk";

const SCRIPT: string = "https://stats.example/js/s.js";

// Logs what came of the proposal `name`.
function tell(name: string, result: Proposed): void {
  log.info(name + "=" + (<i32>result).toString());
}

export function start(): void {
  tell("start", propose.status(410));
}

// Another answer for the addresses that say so.
export function requestReceived(request: RequestReceived): void {
  if (request.path == "/gone/") tell("gone", propose.status(410));
  if (request.path == "/moved/") tell("moved", propose.redirect("/about/"));
  if (request.path == "/moved-for-good/") tell("moved for good", propose.redirect("/about/", true));
  if (request.path == "/menu/") menu();
  if (request.path == "/refused/") refused();
}

function cart(): MenuItem {
  return new MenuItem("Cart", "/shop/cart/");
}

// Entries for a menu, and those that are refused.
function menu(): void {
  const boats = new MenuItem("Boats", "/shop/boats/");
  const more = MenuItem.heading("More").below(new MenuItem("Mail", "mailto:shop@example.com"));
  const shop = new MenuItem("Shop & \"more\"", "/shop/").below(boats).below(more);
  let deep = cart();
  for (let count = 0; count < 5; count++) deep = MenuItem.heading("a").below(deep);
  const many = cart();
  for (let count = 0; count < 16; count++) many.below(cart());
  const there = new When().onKind("home").onKind("not-found").below("/menu/");
  tell("shop", propose.menu(Menu.start("primary", shop)));
  tell("cart", propose.menu(Menu.end("primary", cart()), there));
  tell("bad address", propose.menu(Menu.end("primary", new MenuItem("a", "javascript:a()"))));
  tell("bad label", propose.menu(Menu.end("primary", new MenuItem("", "/"))));
  tell("bad heading", propose.menu(Menu.end("primary", MenuItem.heading("a"))));
  tell("too deep", propose.menu(Menu.end("primary", deep)));
  tell("too many entries", propose.menu(Menu.end("primary", many)));
}

// Everything that is refused at once.
function refused(): void {
  tell("status", propose.status(200));
  tell("address", propose.redirect("https://other.example/"));
  tell("header", propose.header("set-cookie", "a=b"));
  tell("value", propose.header("x-robots-tag", "a\nb"));
  tell("entry", propose.meta(Place.HeadEnd, "viewport", "width=1"));
  tell("markup", propose.html(Place.BodyEnd, "<iframe></iframe>"));
  tell("source", propose.script(Place.BodyEnd, new Script("https://other.example/s.js")));
  tell("too large", propose.html(Place.BodyEnd, "0123456789abcdef".repeat(1024) + "a"));
  let last = Proposed.Taken;
  for (let count = 0; count < 17; count++) last = propose.header("x-robots-tag", "noindex");
  tell("too many", last);
}

// Everything about one item.
export function contentResolved(content: ContentResolved): void {
  const address = "https://example.com" + content.address;
  const german = new LinkDetails().hreflang("de");
  const feed = new LinkDetails().titled("News").mediaType("application/rss+xml");
  tell("robots", propose.header("x-robots-tag", "noindex"));
  tell("description", propose.meta(Place.HeadStart, "description", "Boats & \"rivers\""));
  tell("title", propose.property(Place.HeadEnd, "og:title", "Boats"));
  tell("canonical", propose.link(Place.HeadEnd, "canonical", address));
  tell("german", propose.link(Place.HeadEnd, "alternate", "https://example.com/de/", null, german));
  tell("feed", propose.link(Place.HeadEnd, "alternate", "/feed/", null, feed));
  tell("top", propose.html(Place.BodyStart, "<p>Top</p>"));
}

// What is for some pages, and scripts of each way of loading.
export function responseAnswering(_: ResponseAnswering): void {
  const posts = new When().onKind("post").onKind("home");
  const below = new When().below("/about/");
  const plain = new Script(SCRIPT).data("domain", "example.com");
  const whole = new Script(SCRIPT)
    .loaded(Load.Async)
    .integrity("sha384-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
  const module = new Script(SCRIPT).loaded(Load.Module);
  tell("late", propose.status(410));
  tell("late entry", propose.menu(Menu.end("primary", new MenuItem("a", "/"))));
  tell("posts", propose.html(Place.BodyEnd, "<p>A post</p>", posts));
  tell("below", propose.html(Place.BodyEnd, "<p>Below</p>", below));
  tell("deferred", propose.script(Place.BodyEnd, plain));
  tell("async", propose.script(Place.HeadEnd, whole));
  tell("module", propose.script(Place.HeadEnd, module, new When().onKind("page")));
}
