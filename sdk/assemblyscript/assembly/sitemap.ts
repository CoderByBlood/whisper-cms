/**
 * What plugins and themes decide about the site's sitemap: what the functions `sitemap` and `sitemapAdditions`
 * of `assembly/index.ts` take and give (docs/guide/extensions.md, *Deciding about the sitemap*).
 */

/** An address of the sitemap, which the function `sitemap` keeps with `true` or leaves out with `false`. */
export class Entry {
  constructor(
    /**
     * What it leads to: `front` for the front page, which always stays, `item`, `listing`, `term`, `author`, or
     * `added` for what a plugin added.
     */
    public kind: string,
    /** The type of the item or of what is listed, such as `post`, or the taxonomy of the term; else empty. */
    public type: string,
    /** The address, such as `/2026/12/boats/`. */
    public address: string,
    /** Its number among those that the host asks about. */
    public number: i32,
  ) {}

  /** When it changed last, such as `2026-12-26T10:00:00Z`; `null` if the sitemap does not say that. */
  changed: string | null = null;
  /** How many items it lists; 0 if it lists none. */
  items: u64 = 0;
}

/**
 * An address that the sitemap would not have by itself, such as one of an endpoint or of a route of a theme. It
 * counts only if visitors find something there. The log says how many do not count, and why.
 */
export class Addition {
  constructor(
    /** The address on this site, such as `/shop/`. */
    public address: string,
    /** When it changed last, such as `2026-12-01T00:00:00Z`, if that is known. */
    public changed: string | null = null,
  ) {}
}
