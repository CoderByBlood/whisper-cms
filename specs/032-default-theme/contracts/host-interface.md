# Contract: Host Interface 0.3.9

Older packages work unchanged.

## An answer

`{"hierarchy": true, "context": {…}, "status": 200, "headers": […]}`: `hierarchy` stands where `template` stands. Both, `false`, or a theme without `hierarchy = true` in its manifest is a refused answer. Only for pages, not for feeds, and not at an address of the theme's own, which has no step.

## Names

The table of the spec, from left to right, with these details:

- The item's `template` comes first, or after `front-page` on the front page, if the theme offers it for the item's kind.
- Letters outside `a` to `z`, digits, and `-`: the slug is `xn--` with its Punycode.
- A term below others: `category-guides/boats`, then `category-boats`. So for tags and other taxonomies.
- A name that cannot be a template's is not tried: over 200 bytes with its folder and ending, or over seven parts.
- With a status that a plugin proposed, the names are those of *not found*.

No name fits: the theme failed, with the reason `no-template`, and the built-in page is shown.

## What was found

| Field | Where | What |
| ----- | ----- | ---- |
| `found.front` | front page only | `true` |
| `found.posts_page` | posts page | `title`, `address`, and on its first page `body`. Not `found.page`, which is the number of a listing's page since feature 25 |
| `item.author_address` | the item of its own page | the address of the listing of its author, if visitors can see one |
| `item.parents` | the item of its own page | `title` and `address` of each item above it, the highest first, as `term.parents` |
| `found.first`, `found.last` | where `previous` or `next` is | addresses of the first and last page |

`found.kind` is `page` for a static front page, and `home` for the listing of posts at any address.

## Lookups

| Question | Answer |
| -------- | ------ |
| `{"around":"/2026/12/17/first/"}` | `{"older":{…},"newer":{…}}`, items as in a listing, each missing if there is none. `null` where no visible item of a dated kind is |
| `{"items":"page","below":"/about/"}` | As other lookups for items. `"below":"/"`, or the home address of the site, for the top, also where a page is at the home address. Refused with `term`, `author`, `date`, `fields`, or `words`, and for dated kinds. `null` where no visible item of the kind is |
| `{"listings":true}` | `[{"type":"post","name":"…","address":"/news/"},…]`, posts first, then types by slug, those that visitors see. The listing of the posts has the title of the posts page, where there is one |

They count towards the limits that exist. A hidden item is in none of them, and none tells that one exists.
