# Contract: Host Interface 0.3.14 and Templates

Modules for `^0.3` work as before. No new call and no new event. `[media]` in a manifest and the capability `serve-media` need `^0.3.14`, else `incompatible-host`. `serve-media` has no module to import, as `observe-requests`.

## In `found.item` and the items of listings

| Value | Meaning |
| ----- | ------- |
| `picture` | The featured image, a medium |
| `gallery` | List of media, on the item's own page |
| `attachments` | List of media, on the item's own page |
| `media` | The fields of the type `media` by name, each a medium or a list; not there if the item has none |

`image` and `fields` stay as they are.

## A medium

| Value | Meaning | Missing when |
| ----- | ------- | ------------ |
| `address` | Where visitors get it | Its source cannot be used |
| `alt` | Its text; empty if decorative | It is no picture |
| `decorative` | `true` or `false` | It is no picture |
| `caption`, `name` | As written; `name` is otherwise the last part of the reference | |
| `type` | Such as `image/jpeg` | The name has no known ending |
| `size` | In bytes | It is not local |
| `width`, `height` | In pixels, as shown | Not known |
| `variants` | List of `address` and `width`, rising | There are none |

## The filter `picture`

`{{ medium|picture }}`, `{{ medium|picture(sizes="50vw", class="wide", loading="lazy") }}`

- Gives `<img>` with `src`, `alt`, and, if they are known, `srcset`, `sizes`, `width`, and `height`. Every value is escaped.
- `sizes` is left out without variants.
- Without an address: the text, escaped. A missing value gives nothing. A medium that is no picture gives its name.
- `loading` is `lazy` or `eager`.
- A value that is no medium, or another argument, stops the rendering, as with `css`.

## The filter `file_size`

`{{ medium.size|file_size }}` gives a number of bytes as people say it, in units of a thousand: `59 B`, `12 KB`, `2.5 MB`, `7.3 GB`. A missing value gives nothing, and anything that is no whole number stops the rendering. Templates cannot calculate, so that they could not say the size of an attachment otherwise.

## Bodies

`{{ item.body }}` has `srcset`, `width`, and `height` at pictures whose author gave none of them. A theme needs `img { max-width: 100%; height: auto }`.
