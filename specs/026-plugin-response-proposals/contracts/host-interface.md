# Contract: Host Interface 0.3.2

Adds to 0.3.1. Nothing of 0.3.1 changes. Plugins only.

| Module | Function | Type | Capability |
|--------|----------|------|------------|
| `whispercms:response` | `propose` | `(i32, i32) -> (i32)` | `propose-responses` |
| `whispercms:script` | `propose` | `(i32, i32) -> (i32)` | `add-scripts` and `propose-responses` |

`propose(address, length)` makes the proposal whose JSON is there. It may be called while handling `request.received`, `content.resolved`, and `response.answering`. If the handler then fails, none of its proposals counts.

## Proposals

```json
{"status":410}
{"redirect":"/new/","permanent":false}
{"header":["x-robots-tag","noindex"]}
{"header":["cache-control","public, max-age=600"]}
{"header":["content-security-policy","script-src 'self'"]}
{"header":["link","</assets/a.woff2>; rel=preload; as=font; crossorigin"]}
{"insert":"head-end","meta":{"name":"description","content":"Boats and rivers"}}
{"insert":"head-end","meta":{"property":"og:title","content":"Boats"}}
{"insert":"head-end","link":{"rel":"canonical","href":"https://example.com/boats/"}}
{"insert":"body-end","html":"<p>Closed on Monday.</p>","when":{"kinds":["post"],"path":"/blog/"}}
```

And for `whispercms:script.propose`:

```json
{"insert":"body-end","script":"https://stats.example/js/s.js","load":"defer","integrity":"sha384-…","data":{"domain":"example.com"}}
```

- `insert` is `head-start`, `head-end`, `body-start`, or `body-end`; since feature 31 also `feed`, `entry`, `entry-text-start`, or `entry-text-end`, in feeds. Since features 34 and 35 there are also proposals of entries of menus and of widgets: [the guide](../../../docs/guide/extensions.md#what-can-be-proposed) has every form. `when` is optional, as is each of its parts; all that are given must hold.
- `load` is `defer` (the default), `async`, or `module`. A script with `integrity` is loaded with `crossorigin="anonymous"`.
- `permanent` is `false` unless given.
- The headers, and what each may hold, are in [research R9](../research.md). A `link` has one address and these parameters, each at most once: `rel`, which it must have, `as`, `crossorigin`, `type`, `media`, `hreflang`, `title`, `integrity`, and `fetchpriority`.

## Results

| Number | Name | Meaning |
|--------|------|---------|
| 0 | — | taken |
| -1 | — | not in this phase |
| -2 | — | the capability is not granted |
| 1 | `malformed` | not the JSON of a proposal |
| 2 | `too-many` | the handler made 16 already, or the plugin added 20 entries to the menus of the page (feature 34) |
| 3 | `too-large` | an insertion or a widget of more than 16 KB, or more than 128 KB with the handler's others |
| 4 | `too-late` | a status, a redirect, an entry of a menu (feature 34), or a widget (feature 35) when the page is made |
| 5 | `status` | a status that is not on the list |
| 6 | `address` | a redirect that is not on the site, or leads to the address asked for; an address that a feed (feature 31) or a menu (feature 34) may not have |
| 7 | `header` | a header that is not on the list |
| 8 | `value` | a value that is not valid, or that weakens the page |
| 9 | `place` | the entry does not belong at this place |
| 10 | `entry` | a `meta` name, or a relation of an entry or a `link` header, or an element of a feed (feature 31), that is not permitted |
| 11 | `markup` | HTML that the site does not permit in content, or a widget with an `id` (feature 35) |
| 12 | `source` | a script from an address that is not granted |

A result other than 0 is no failure. Bytes outside the memory and text that is not UTF-8 are a fault, as everywhere.

**Work**: 100 units, 1 for each 32 bytes read, and for `html` 10,000 and 100 for each byte.

## The request of a theme

`request` has `"status": 410` when a plugin's status was accepted. The route is then that of *not found*, and the page has this status whatever the answer says.
