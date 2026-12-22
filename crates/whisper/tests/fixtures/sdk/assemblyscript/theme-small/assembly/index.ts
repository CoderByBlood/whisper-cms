// Answers the front page, posts, categories, and an address of its own.

import { Answer, Request, site } from "@whispercms/sdk";

function page(title: string): Answer {
  return Answer.page("page").with("title", title);
}

export function home(request: Request): Answer {
  return page(request.site.title);
}

export function post(request: Request): Answer {
  return Answer.page("page")
    .value("title", "found.item.title")
    .value("body", "found.item.body");
}

export function category(request: Request): Answer {
  const listing = site.found().listing;
  const term = listing != null ? listing.term : null;
  return page(term == null ? "" : term.name);
}

export function hello(request: Request): Answer {
  const name = request.segment("name");
  return page(name == null ? "" : name);
}

export function fallback(request: Request): Answer {
  return page(request.path);
}
