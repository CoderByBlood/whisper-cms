# Contract: Content, Configuration, and Manifest

## Front matter, for every type

| Field | Type | Meaning |
| ----- | ---- | ------- |
| `featured_image` | medium | The picture of the item |
| `gallery` | array of media | Up to 200 pictures, in order |
| `attachments` | array of media | Up to 50 files, in order |

A *medium* is a string, the reference alone, or a table:

| Key | Type | Meaning |
| --- | ---- | ------- |
| `file` | string, required | `2026/soup.jpg` in `media/`, `library:photos/2026/soup.jpg`, or `https://…` |
| `alt` | string | What the picture shows |
| `decorative` | boolean | `true`: it tells a reader nothing. Not together with `alt` |
| `caption` | string | Shown with the picture; galleries and the featured image |
| `name` | string | Shown for an attachment, instead of the name of the file |
| `width`, `height` | integers | Of a picture that is not local, both or neither |

A value of a field of the type `media` is a medium too.

## Problems, which make content invalid

| Code | When | Help |
| ---- | ---- | ---- |
| `missing-alt` | A picture has neither a text nor `decorative` | Shows both ways to write it at this place |
| `unknown-media` | A local medium is not there, or has other capitals | The nearest name; or the other form, if a source or folder has that name |
| `wrong-media` | A medium of a sort that its place does not take | What is allowed |
| `unknown-library` | A source that `site.toml` does not name | The nearest name; or the path in `media/`, if that is there |

Those of a body have line and column; those of front matter the place of the value.

## Notices

| Code | When |
| ---- | ---- |
| `alt-is-file-name` | A text is the name of the file |
| `link-without-name` | A decorative picture is all there is in a link |
| `library-not-usable` | The plugin of a source is missing or refused, is no provider, or is not granted; with the reason, the number of items, and the first places |
| `library-not-used` | No content uses a source |
| `media-not-shown` | Items have a gallery or attachments, and no template of the theme names them; not for themes that answer with code |

## `site.toml`

| Setting | Type | Meaning |
| ------- | ---- | ------- |
| `library.<name>.plugin` | string, required | The provider, `publisher/name` |
| `library.<name>.values` | table of strings | What the provider asks for |
| `media.variants` | string | The source that makes the variants of local pictures |

A value that the provider does not declare, or a missing one, makes the source unusable, and `validate` says which.

## Policy

`serve-media` allows: *let visitors load media from the hosts in the grant; each host sees the network addresses of your visitors*. It needs `media`, a list of up to 20 host names, and the other way round, as `add-scripts` needs `scripts`.

## A provider

`[media]` in the manifest of a plugin, or `media` in its project. It needs `^0.3.14` and `serve-media`.

| Key | Required | Meaning |
| --- | -------- | ------- |
| `description` | yes | For owners, at most 500 characters |
| `address` | yes | Has `{name}` once |
| `variants.widths` | with `variants` | 1–10 whole numbers from 16 to 8,192, rising |
| `variants.address` | with `variants` | Has `{name}` and `{width}` |
| `local.address` | no | Has `{address}`, the whole address of a local picture, and `{width}`; needs `variants.widths` |
| `values.<name>.description` | yes | Up to 10 values; a name follows the rule of settings |

An address begins with `https://`, has at most 2,048 characters, no user, no port, and no part after `#`. In its host there may only be values. A value has 1–128 ASCII letters, digits, `.`, `_`, and `-`, and may not make `.` or `..` a part of the path. `{name}` is percent-encoded part by part, `{address}` as a whole. A name of a place that is not declared is a problem, with the nearest.

Problem of a manifest: `media-address`, with the reason and the place in the text.
