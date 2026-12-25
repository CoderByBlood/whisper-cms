// Makes the feeds of the site, one of its own at `/podcast/`, and, as the query `do` says, every mistake.

import { Answer, Items, Request, site } from "@whispercms/sdk";

export function fallback(request: Request): Answer {
  return Answer.page("page").with("title", request.path);
}

export function feed(request: Request): Answer {
  return Answer.feed("atom.xml")
    .value("feed", "found")
    .value("items", "found.items")
    .with("title", request.site.title)
    .with("now", request.moment);
}

export function rss(request: Request): Answer {
  const good = Answer.feed("mine.xml")
    .value("feed", "found")
    .value("items", "found.items")
    .with("title", request.site.title);
  const wanted = request.query("do");
  if (wanted == null) return good;
  if (wanted == "trap") throw new Error("told to");
  if (wanted == "slow") while (true) {}
  if (wanted == "nothing") return Answer.feed("none.xml");
  if (wanted == "page") return Answer.redirect("nonsense");
  return good.with("lie", "urn:uuid:1");
}

export function podcast(request: Request): Answer {
  const found = site.items(Items.of("post").perPage(10).withBodies());
  if (found == null || request.query("do") != null) return Answer.feed("none.xml");
  return Answer.feed("mine.xml")
    .value("feed", "found")
    .value("items", "lookup.1.items")
    .with("title", "podcast");
}
