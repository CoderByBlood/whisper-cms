# Data Model: Site Search

## `domain::search`

| Type | What it is | Rules |
| ---- | ---------- | ----- |
| `Language` | The site's language: a standard code | Two or three letters, then parts such as `BR`; kept in its usual spelling. `has_rules()` says whether it is one of the 18 |
| `Rules` | One of the 18 languages with rules | Forms, own letters, common words. Private; no type of `frostem` is public |
| `Word` | A word as it is stored | Not empty, normalized, without accents but for own letters. Made only by `words` |
| `Stem` | What forms of a word share | Made only from a word as written. A word has one or two |
| `Part` | One word of a phrase | A `Word`, or the `Beginning` of one |
| `SearchTerms` | A search, read | At most 200 characters and 10 words; each once |
| `Typed` | The search as typed | Cut after 200 characters. No `Display`; `Debug` shows its length |
| `Sought` | One thing that a result must have | `Word { word, stems }`, or `Phrase`, whose parts are words or, for one character of a script without spaces, the beginning of one |
| `Place` | Where a word is | `Title`, `Summary` (excerpt, term names), `Text` (body, fields) |
| `ItemWords` | The words of an item | For each word: how often in each place, and its positions. Texts are apart, so no phrase crosses them |
| `Score` | How well an item matches | A whole number |

**Reading a search**: words in quotes are a phrase; a quote without an end goes to the end. `-` right before a word or a quote leaves out. Common words are dropped unless they are in quotes or are all there is. A phrase counts with each of its words. Without anything to find, there are no results.

## `domain::address`

- `Permalinks` gets `search: Option<Segment>`: the search address, or `None` when search is off.
- `Target::Search`; `Reserved::SearchBase`.

## `domain::theme`

- `PageKind::Search`, written `search`.
- `LookupItems.kind` becomes `Option<ContentKind>`: `None` only together with `words`.
- `LookupItems.words: Option<Typed>` and `LookupItems.by_date: bool`, which is allowed only with words.
- `LookupProblem` gets a case for a lookup of all kinds without words.

## Configuration

See [contracts/configuration.md](contracts/configuration.md). `SiteConfiguration` gets `language()` and `search_leaves_out()`, the kinds that the search page does not show. Whether there is a search, and where, is only in `Permalinks.search`. `FieldDeclaration` gets `searchable`, for types that hold words or lists of them.

## `application::index`

- `IndexRebuild::put` gets the words of the item, `Option<&ItemWords>`: `None` when search is off.
- `StoredContent { content: RenderedContent, from: Option<Timestamp> }`: the final HTML and outline of an item, and the moment from which they are right; `None`: always (research R17).
- `IndexBuild` gets the language, whether there is search, and the digest of the permitted HTML. `same_site` compares them, so a change of one builds the index again.
- The digest contains the words and the stored HTML, and `IndexSnapshot` the stored HTML, so the tests of equal indexes cover them.

### Fields of the index (schema version 10)

The index is one `tantivy` index in `index/`. Each record is a document with some of these fields:

| Field | Holds | Used for |
| ----- | ----- | -------- |
| `key` | One byte for the sort of record, then its identity | Finding one item, the HTML of an item, term, address, redirect, or the build record; terms and redirects in order |
| `record` | The record, as `application::index` encodes it, then its length in four bytes, so that it is read without a copy | What is found; stored, not searchable |
| `list` | For each list that an item is in: the list, the place in its order, the item | Every list, page by page (below) |
| `tag` | Each term and the terms above it, each value of a queryable field, or that it has none | Sorts by a field, and conditions together: filters by several terms or fields, searches within a selection |
| `order` | The place of the item in the list of its kind, as a number in a column | Several conditions together |
| `since`, `date`, `address`, `length` | Visible from, own date, address then folder and path, number of words, each in a column | Visibility, ties, and scores of a search |
| `title`, `summary`, `text` | The words of each place, with positions | Words and phrases |
| `title_stems`, `summary_stems`, `text_stems` | The stems of those words, one or two for each | Other forms of a word |
| `written` | Each word, then the stem that it has only as it is written, with accents | The forms that a word typed without accents shares (R3) |

| List | Order | Replaces the table of `redb` |
| ---- | ----- | ---------------------------- |
| Items of a kind, all or sticky or not | Dated: latest visible first; hierarchical: by path | `KIND_ORDER`, `STICKY` |
| Items of a kind by their own date, hidden ones too | Newest first, undated last | `BY_DATE` |
| Items of an author, of a term and the terms below it | As their kind | `AUTHOR_ITEMS`, `ARCHIVE` |
| Items of a kind by a queryable field, upwards and downwards; since 2026-12-25 no list, but read from the field `tag` (AD-055) | By value, those without one last, then as their kind | `FIELD_VALUES` |
| Children of a page, slugs of a kind | By slug | `SLUGS` |
| All items that become visible at a moment | Earliest first | `SCHEDULE` |

The seven fields of words, and the four columns for a search, are empty when search is off. Numbers of documents are `tantivy`'s own and never leave the adapter.

## `application::search`

| Type | What it is |
| ---- | ---------- |
| `SearchQuestion` | `SearchTerms`, kinds, one selection of lookups, order by match or date, page |
| `SearchPage` | The items of a page, the number of all, and the page before and after |
| `SearchPlaces` | How many searches run and wait |
| `SearchError` | `Off`, `Busy`, or an error of the index |

**A search, step by step**: take a place → the index finds which items are visible, of the wanted kinds and selection → for each sought thing, the items that have it and how often → `domain::search::rank` scores them → the page. "Rare" and "average" are counted over all visible items of the site, so a kind or a term does not change what a word weighs.
