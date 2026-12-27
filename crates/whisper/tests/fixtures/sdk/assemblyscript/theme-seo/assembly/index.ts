// A theme that adds its own pages to the sitemap, and leaves authors out.

import { Answer, Request } from "@whispercms/sdk";
import { Addition, Entry } from "@whispercms/sdk/sitemap";

export function fallback(request: Request): Answer {
  return Answer.page("page").with("title", request.path);
}

export function shop(request: Request): Answer {
  return fallback(request);
}

export function guide(request: Request): Answer {
  return fallback(request);
}

export function sitemap(entry: Entry): bool {
  return entry.kind != "author" && entry.address != "/guides/old/";
}

export function sitemapAdditions(): Addition[] {
  const shop = new Addition("/shop/", "2026-12-01T00:00:00Z");
  return [shop, new Addition("/guides/new/"), new Addition("/guides/old/")];
}
