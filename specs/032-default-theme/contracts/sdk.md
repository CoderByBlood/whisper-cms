# Contract: SDKs

| Rust | AssemblyScript | Does |
| ---- | -------------- | ---- |
| `Answer::hierarchy()` | `Answer.hierarchy()` | An answer whose template the hierarchy gives; then `with`, `status`, `header` as for `page` |
| `site.around(address)` | `site.around(address)` | `Around`: the older and the newer item, each perhaps missing |
| `Items::pages().below(address)` | `Items.pages().below(address)` | The pages below one |
| `site.listings()` | `site.listings()` | A `ListingLink` for each listing of the site: its type, name, and address |
| `found.front`, `found.first`, `found.last`, `found.posts_page`, `item.author_address`, `item.parents` | the same | The new facts |

`whisper extension build` writes `host_interface = "^0.3.9"` for a theme with `[templates]`. It cannot see which lookups a module asks, as with those by words since feature 30: a theme that asks the new ones and has no `[templates]` works only with hosts of 0.3.9, and an older one ends its call.

## The default theme

Routes: `fallback` only. The built-in feeds stay, as the theme has no route for feeds.

Capabilities, both optional: `read-content`, and `log`, which it uses only when it fails. Without `read-content` the neighbours, the pages below, and the footer's links are left out, and the page is whole.

| Template | Shows |
| -------- | ----- |
| `layout`, `parts/*` | Frame, words, item in a list, page links |
| `index` | Any page for which there is no other |
| `home`, `archive`, `search`, `404` | Lists, search, and what is not there, or gone (410) |
| `single`, `page` | An item with details; a page with what is above and below it |
| `landing` | Offered for pages: the text, without a visible heading, author, or date; also the gallery and attachments (since feature 37), and links to the pages above and below |

`assets/site.css` and `assets/mode.js` as in the starter of today. Together with the front page of the test site under 50 KB.
