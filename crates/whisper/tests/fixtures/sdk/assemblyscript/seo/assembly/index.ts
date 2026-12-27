// Describes pages for search engines and previews, and keeps out of the sitemap what nobody should find.

import { ContentResolved, Item, Place, propose, site } from "@whispercms/sdk";
import { Entry } from "@whispercms/sdk/sitemap";
import { Settings } from "./settings";

// Whether the author marked the item as one that search engines leave out.
function unlisted(item: Item): bool {
  const fields = item.fields;
  const index = fields.names.indexOf("unlisted");
  return index >= 0 && fields.values[index].boolean();
}

// The excerpt, or else the first 150 characters of the text.
function description(item: Item): string | null {
  const excerpt = item.excerpt;
  const text = excerpt == null ? item.text : excerpt;
  if (text == null) return null;
  const points = text.codePointAt(149) > 0xffff ? 151 : 150;
  return text.substring(0, points);
}

// Proposes `property` with the whole address of `path`, if the site and the item have both.
function whole(origin: string | null, property: string, path: string | null): void {
  if (origin == null || path == null) return;
  propose.property(Place.HeadEnd, property, origin + path);
}

export function contentResolved(_: ContentResolved): void {
  const item = site.shownText();
  if (item == null) return;
  propose.property(Place.HeadEnd, "og:title", item.title);
  const about = description(item);
  if (about != null) {
    propose.meta(Place.HeadEnd, "description", about);
    propose.property(Place.HeadEnd, "og:description", about);
  }
  const settings = Settings.read();
  if (settings != null) {
    whole(settings.origin, "og:url", item.address);
    whole(settings.origin, "og:image", item.image);
  }
  if (unlisted(item)) propose.meta(Place.HeadEnd, "robots", "noindex");
}

export function sitemap(entry: Entry): bool {
  // An archive of a single post says nothing that the post does not.
  if (entry.kind == "term" && entry.type == "tags") return entry.items != 1;
  if (entry.kind != "item") return true;
  // Only posts are left out when they are empty, so that nothing else is read with its text.
  const post = entry.type == "post";
  const item = post ? site.entryText(entry) : site.entryItem(entry);
  if (item == null) return true;
  const text = item.text;
  const empty = post && (text == null || text.length == 0);
  return !unlisted(item) && !empty;
}
