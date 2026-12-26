// {{name}}: one handler for every kind of page.
//
// The handler gives the values, and leaves the choice of the template to WhisperCMS: the most specific one
// that fits the page, by the name of its file. `templates/category-news.html` shows the category `news`,
// without a change here. The theme never holds the HTML of a body: `value` names what the host puts in its
// place. So `lookup.1` is what the first question to the site gave.

import { Answer, Item, Items, Listing, ListingLink, MenuState, Period, Request, site } from "@whispercms/sdk";

/** The language of the theme's own words, which are all in `templates/parts/words.html`. */
const LANGUAGE = "en";

/** The most pages that the end of every page links, and those below a page that this one links. */
const MOST_AT_THE_TOP = 20;
const MOST_BELOW = 100;

/** Any page of the site. */
export function fallback(request: Request): Answer {
  const found = site.found();
  const answer = Answer.hierarchy().with("marked", marked(request.site.language));
  // For the end of the page. A site that does not grant `read-content` has pages without these links.
  const listings = site.listings();
  const top = Items.of("page").below("/").perPage(MOST_AT_THE_TOP);
  // A menu there takes their place, so that the pages need not be looked up.
  const menu = request.menus.get("footer", new MenuState()).assigned;
  if (!menu && listings != null && site.items(top) != null) {
    answer.value("listings", "lookup.1").value("top", "lookup.2");
  }
  const list = found.listing;
  if (list != null) {
    // The latest posts are on the front page, or on the page that the owner chose for them.
    const latest = found.kind == "home" && list.postsPage == null;
    const term = list.term;
    let about = term != null ? term.description : null;
    if (about == null && latest) about = request.site.description;
    return answer
      .with("heading", latest ? request.site.title : heading(list, listings, found.search, request.path))
      .with("about", about)
      .value("list", "found");
  }
  const item = found.item;
  if (item != null) {
    beside(answer, item, ownAddress(item, found.front, request.site.home), menu ? 1 : 2);
    return answer.with("heading", item.title).value("item", "found.item");
  }
  // Its status is 404, or what a plugin says, such as 410 for what is gone.
  const status = request.status > 0 ? request.status : 404;
  return answer.with("heading", status.toString()).with("gone", status == 410);
}

/**
 * Gives `answer` what is around `item`, which has a date, or else what is below it. It is at `address`, and the
 * site was `asked` so many questions before.
 */
function beside(answer: Answer, item: Item, address: string, asked: i32): void {
  if (site.around(address) != null) {
    answer.value("around", "lookup." + (asked + 1).toString());
  } else if (site.lastError == null) {
    const below = Items.of(item.type).below(address).perPage(MOST_BELOW);
    if (site.items(below) != null) answer.value("below", "lookup." + (asked + 2).toString());
  }
}

/**
 * The address of `item`. That of the front page is the site's own, and `below` it are all pages at the top:
 * for those below the front page, this is the address that it has besides, which leads to the front page.
 */
function ownAddress(item: Item, front: bool, home: string): string {
  const address = item.address;
  if (!front) return address != null ? address : "";
  const parents = item.parents;
  const above = parents.length > 0 ? parents[parents.length - 1].address : null;
  return (above != null ? above : home) + item.slug + "/";
}

/** What `list`, one of `listings`, is a list of, or `path` if nothing says it. */
function heading(
  list: Listing,
  listings: ListingLink[] | null,
  search: string | null,
  path: string,
): string {
  const term = list.term;
  if (term != null) return term.name;
  const posts = list.postsPage;
  if (posts != null) return posts.title;
  const author = list.author;
  if (author != null) return author;
  const date = list.date;
  if (date != null) return written(date);
  const type = list.type;
  if (type != null) {
    for (let index = 0; listings != null && index < listings.length; index++) {
      if (listings[index].type == type) return listings[index].name;
    }
    return type;
  }
  return search != null ? search : path;
}

/** `period` as `2026`, `2026-12`, or `2026-12-21`. */
function written(period: Period): string {
  let text = period.year.toString();
  if (period.month > 0) text += "-" + period.month.toString().padStart(2, "0");
  if (period.day > 0) text += "-" + period.day.toString().padStart(2, "0");
  return text;
}

/** The language that the theme's own words are marked with, on a site in another one. */
function marked(language: string | null): string | null {
  if (language == null) return null;
  return language.split("-")[0].toLowerCase() == LANGUAGE ? null : LANGUAGE;
}
