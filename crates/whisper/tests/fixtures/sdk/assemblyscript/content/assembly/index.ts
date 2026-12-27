// Looks up published content in every phase that can, and says what it got. The Rust fixture of the same name does
// the same (specs/038-sitemaps-discovery contracts/sdk.md).

import {
  Around,
  ContentResolved,
  Item,
  Items,
  Listing,
  ListingLink,
  Place,
  RequestReceived,
  ResponseAnswering,
  propose,
  site,
} from "@whispercms/sdk";
import { Answer, EndpointRequest } from "@whispercms/sdk/endpoint";

// Says in the page what it shows.
function describe(name: string): void {
  const item = site.shownText();
  const error = site.lastError;
  let told = "nothing";
  if (error != null) told = error;
  if (item != null) {
    const text = item.text;
    told = item.title + ": " + (text == null ? "" : text);
  }
  propose.meta(Place.HeadEnd, name, told);
}

export function requestReceived(_: RequestReceived): void {
  describe("received");
}

export function contentResolved(_: ContentResolved): void {
  describe("resolved");
}

export function responseAnswering(_: ResponseAnswering): void {
  describe("answering");
}

// `json`, or why there is none.
function told(json: string | null): Answer {
  const error = site.lastError;
  if (error != null) return Answer.json("\"" + error + "\"");
  return Answer.json(json == null ? "null" : json);
}

function ofItem(item: Item | null): Answer {
  return told(item == null ? null : item.json());
}

function ofItems(items: Listing | null): Answer {
  return told(items == null ? null : items.json());
}

function ofAround(around: Around | null): Answer {
  return told(around == null ? null : around.json());
}

function ofListings(listings: ListingLink[] | null): Answer {
  if (listings == null) return told(null);
  const all: string[] = [];
  for (let index = 0; index < listings.length; index++) all.push(listings[index].json());
  return told("[" + all.join(",") + "]");
}

export function ask(request: EndpointRequest): Answer {
  const segment = request.segment("what");
  const what = segment == null ? "" : segment;
  if (what == "item") return ofItem(site.item("/recipes/soup/"));
  if (what == "text") return ofItem(site.itemText("/recipes/soup/"));
  if (what == "missing") return ofItem(site.item("/no/"));
  if (what == "hidden") return ofItem(site.item("/2026/12/later/"));
  if (what == "posts") return ofItems(site.items(Items.of("post").perPage(2).page(2).withText()));
  if (what == "recipes") {
    return ofItems(site.items(Items.of("recipes").field<i32>("servings", ">=", 4).descending("price")));
  }
  if (what == "words") return ofItems(site.items(Items.all().words("hot").newest()));
  if (what == "pages") return ofItems(site.items(Items.of("page").below("/")));
  if (what == "around") return ofAround(site.around("/2026/12/second/"));
  if (what == "listings") return ofListings(site.listings());
  if (what == "shown") return ofItem(site.shown());
  if (what == "often") {
    let last = site.listings();
    for (let index = 0; index < 20; index++) last = site.listings();
    return ofListings(last);
  }
  if (what == "body") return ofItems(site.items(Items.of("post").withBodies()));
  return Answer.status(404);
}
