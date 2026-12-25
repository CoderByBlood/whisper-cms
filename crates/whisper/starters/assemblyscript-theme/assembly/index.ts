// {{name}}: a handler for every kind of page.
//
// A handler says which template shows the page, and which values it gets. The theme never holds the HTML
// of a body: `value` names what the host puts in its place.

import { Answer, Period, Request, site } from "@whispercms/sdk";

/** The latest posts. */
export function home(request: Request): Answer {
  return Answer.page("home")
    .with("heading", request.site.title)
    .with("about", request.site.description)
    .value("list", "found");
}

/** A post, or an item of a type of content. */
export function post(request: Request): Answer {
  return Answer.page("post").value("item", "found.item");
}

/** A page. */
export function page(request: Request): Answer {
  return Answer.page("page").value("item", "found.item");
}

/** The posts of a category or a tag, which `package.json` names for both. */
export function term(request: Request): Answer {
  const list = site.found().listing;
  const term = list != null ? list.term : null;
  if (term == null) return archive("");
  return archive(term.name).with("about", term.description);
}

/** The posts of an author. */
export function authorArchive(request: Request): Answer {
  const list = site.found().listing;
  const author = list != null ? list.author : null;
  return archive("By " + (author != null ? author : ""));
}

/** The posts of a year, a month, or a day. */
export function dateArchive(request: Request): Answer {
  const list = site.found().listing;
  const date = list != null ? list.date : null;
  return archive(date != null ? written(date) : "");
}

/** `period` as `2026`, `2026-12`, or `2026-12-21`. */
function written(period: Period): string {
  let text = period.year.toString();
  if (period.month > 0) text += "-" + period.month.toString().padStart(2, "0");
  if (period.day > 0) text += "-" + period.day.toString().padStart(2, "0");
  return text;
}

/** The page of a search. The host found the results, and `list.search` is what was typed. */
export function search(request: Request): Answer {
  return Answer.page("search").with("heading", "Search").value("list", "found");
}

/** What is not found. Its status is 404 unless the answer sets another. */
export function notFound(request: Request): Answer {
  return Answer.page("not-found").with("heading", "Not found");
}

/** Everything else: the items and the listings of the site's types of content, and its own taxonomies. */
export function fallback(request: Request): Answer {
  const list = site.found().listing;
  if (list == null) return post(request);
  if (list.term != null) return term(request);
  const type = list.type;
  return archive(type != null ? type : "");
}

/** The page of what was found, a list, under `heading`. */
function archive(heading: string): Answer {
  return Answer.page("archive").with("heading", heading).value("list", "found");
}
