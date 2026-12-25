# Contract: The Search Page

| Request | Answer |
| ------- | ------ |
| `GET /search/?q=boats` | 200: the first page of results |
| `GET /search/page/2/?q=boats` | 200, or 404 if there is no such page |
| `GET /search/`, or `q` without a word | 200: the box, no results |
| `GET /search?q=boats` | The redirect to the usual form that listings have, with the query |
| `GET /?s=boats` | 302 to `/search/?q=boats`; other parameters are dropped. Not when `s` is empty or search is off |
| `HEAD` | The headers of `GET` |
| Other methods | Refused as on every page |
| No place within a second | 503 with `Retry-After: 1` |

- Of several `q`, the first counts. The query is decoded as that of a form.
- Every answer has `X-Robots-Tag: noindex`, also when a theme sets that header; what else it says there is kept.
- A page has as many results as the site's listings.
- The words are never in a log, a trace, or a metric.

**Telemetry**: span `whisper.search` with `words` (a number), `results`, `outcome` (`found`, `nothing`, `busy`, `failed`); counter `whisper.search.searches` by outcome; histogram `whisper.search.duration`.

**Built-in pages**: the search page has the box with what was typed, the number of results, results as in a listing, and links to the pages before and after. The front page has the box. Both work without scripts, and the box has a label.
