# Contract: Host Interface 0.3.15

## The value `discovery` in templates of pages

| Value | Type | When it is there |
| ----- | ---- | ---------------- |
| `discovery.head` | HTML | Always; empty if there is nothing to say |
| `discovery.canonical` | text | On items, listings, archives, and their further pages: the whole address |
| `discovery.robots` | text | `max-image-preview:large`; `noindex` for a search; `noindex, nofollow` when kept out. Not on error pages of a public site |
| `discovery.icon` | object | If the site has an icon: `address`; `type`, `width` if known; `sizes`, a list of `{address, width}`, the original among them; `touch`, the address for home screens |

`{{ discovery.head }}` writes, in this order and only what is there: `<link rel="canonical">`, `<meta name="robots">`, `<link rel="icon">` for each size, `<link rel="apple-touch-icon">`.

Feeds do not have it. A value of this name from the theme's own code wins. A theme whose templates read `discovery` and that says that it works with hosts before 0.3.15 gets the notice that later values get today.

## Proposals of plugins

A `link` with the relation `canonical` takes the place of every such link in the head of the page, and so does a header `Link` with it. The first that is accepted wins; the others are `conflict`.

## Capabilities

| Capability | Who | What for |
| ---------- | --- | -------- |
| `guide-crawlers` | themes and plugins | The two events and the call below, and the table `[discovery]` |
| `read-content` | now plugins too | `whispercms:content.find` and `read` |

## Lookups

In these phases: propose, answer, endpoint, and sitemap. Elsewhere they are out of phase: at start, after the answer was sent, in outcomes of services, and in events of the system.

| Lookup | Gives |
| ------ | ----- |
| `{"shown": {}}` | The item that the page shows, or `null`. In `request.received` nothing is found yet: `null` |
| `{"shown": {"entry": 3}}` | In a filter: the item of this entry, or `null` for a term, listing, or author |
| `"text": true` in `shown`, `item`, and `items` | Also `text` and `text_cut`. With `items`, at most 20 at a time, as with bodies |
| all others | As for themes. For a plugin `"body": true` is refused as `bad`, and `menu` gives `null` |

At most 20 for each call, 100 in a filter; then `enough`. What visitors do not see gives the same as what does not exist, byte for byte.

## Events

Both need `guide-crawlers`. A theme may list these two in `events`, and no other: any other is still the problem `theme-events`. Of themes, only the one that the site names is asked, or the parent of a child, after all plugins.

`sitemap.entries`:

```json
{"entries":[
  {"kind":"item","type":"post","address":"/2026/12/26/boats/","changed":"2026-12-26T10:00:00Z"},
  {"kind":"term","type":"tags","address":"/tag/sails/","items":1}
]}
```

`kind` is `front`, `item`, `listing`, `term`, `author`, or `added`. At most 20 entries, and as many as fit into 16 KiB. When these are too much for one call, the same ones come again, 5 at a time and then one at a time.

`sitemap.additions`: `{"number": 0}`, then 1, and so on while the extension has more.

## `whispercms:sitemap.answer(address, length) -> i32`

| Event | JSON |
| ----- | ---- |
| `sitemap.entries` | `{"leave_out":[1]}`: numbers from 0. Without a call, everything stays |
| `sitemap.additions` | `{"add":[{"address":"/shop/","changed":"2026-12-01T00:00:00Z"}],"more":false}` |

Once for each call; 0 if it is taken, else the codes that other calls have. An answer that is not valid is a failure of the handler. In the phase *sitemap* these calls are allowed: `log.write`, `settings.read`, `events.read`, `content.find`, `content.read`, and `sitemap.answer`.
