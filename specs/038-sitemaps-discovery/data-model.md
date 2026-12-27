# Data Model: Sitemaps, robots.txt, and Discovery Metadata

## Configuration, in `domain::configuration`

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `Discovery` | `search_engines: bool`, `public: Option<EnvironmentName>` | `public` is one of the site's environments |
| `SitemapSettings` | `enabled`, `without_types`, `without_taxonomies`, `authors` | Each name is one that the site has |
| `CrawlerRules` | `all: Rules`, `named: BTreeMap<CrawlerName, Rules>` | At most 100 named; at most 200 KiB when written |
| `Rules` | `allow`, `disallow`: sorted sets of `CrawlerPath` | At most 100 together |
| `CrawlerName` | text | 1–64 of `A–Z a–z _ -`; two that differ only in capitals are one |
| `CrawlerPath` | text | Begins with `/`; 1–500 visible ASCII characters without `#`; `*` anywhere, `$` only at the end |
| `SiteConfiguration` | gets `discovery`, `sitemap`, `crawlers`, `icon: Option<MediaReference>` | |

`Environments::public(&self, named) -> Result<&EnvironmentName, NoPublic>`: the named one, else `production`, else the only one.

`Manifest::crawlers: CrawlerRules`: what an extension declares; only `disallow`; needs `guide-crawlers`.

## The sitemap, in `domain::discovery`

| Type | Values | Rules |
| ---- | ------ | ----- |
| `DiscoveryFile` | `Sitemap(SitemapFile)`, `Robots`, `Icon`, `FormerSitemap` | |
| `SitemapFile` | `Whole`, `Part { section, number }` | `number` from 1 |
| `Section` | `Site`, `Items(ContentKind)`, `Terms(TaxonomySlug)`, `Authors` | In this order |
| `Entry` | `kind: EntryKind`, `address`, `changed: Option<Timestamp>`, `items: Option<u64>` | `address` below 2,048 characters |
| `EntryKind` | `Front`, `Item(ContentKind)`, `Listing(ContentKind)`, `Term(TaxonomySlug)`, `Author`, `Added` | `items` only for listings, terms, and authors |
| `NotAdded` | `no-address`, `too-long`, `nothing`, `own`, `unfit`, `twice`, `too-many` | Why an address of an extension is not in the sitemap |
| `SiteIcon` | `original`, `media_type`, `sizes: Vec<IconSize>` | A square PNG at least 512 pixels wide |
| `IconSize` | `address`, `width: Option<u16>` | |
| `DiscoveryFiles` | `sitemap`, `top_of_host`, `icon` | Which of the files a site has |
| `Answered` | `LeaveOut(Vec<u8>)`, `Add { addresses, more }` | Numbers of the entries that were asked about; at most 1,000 addresses at a time, 10,000 for an extension |

## Stored in the index (schema 16)

| Record | Key | Fields |
| ------ | --- | ------ |
| `Sitemap` | the name of the file | `tag`, the length; at most 2,000 addresses or 1 MiB |
| `Sitemap` | the name of the file, a NUL, and the number of the piece | at most 16 KiB of the text |
| `Made` | one | `key: Fingerprint`, `at`, `until: Option<Timestamp>`, `entries`, `without: Vec<(ExtensionId, reason)>` |

They are not part of the digest of the content, and `rebuild-index` leaves them away.

**States** of the sitemap of a running server: *none* → *writing* → *stored* → at `until` *stored, writing* → *stored*. *None* answers 503. A failure to store leaves the state and tries again.

## While a server runs, in `application`

| Type | Fields | Life |
| ---- | ------ | ---- |
| `ServedDiscovery` | `robots`, `kept_out`, `icon` | Made at start |
| `SiteReading` | `served`, `shown: Option<ContentId>`, `moment` | One request |
| `Asked` | how many lookups and bytes of texts a call had, and why the site could not be read | One call of an extension |
| `PageMetadata` | `canonical`, `icon`, `robots` | One page |
| `Decided` | `left_out`, `added`, `not_added`: each address with a `NotAdded` | One writing, for each extension |

## What a lookup gives of an item

As for themes: `kind`, `type`, `title`, `address`, `slug`, `date`, `updated`, `author`, `excerpt`, `sticky`, `picture`, `image`, `media`, `parent`, `terms`, `fields`. New: `text` and `text_cut`, when asked for. `body` only for themes.
