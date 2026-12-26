# Contract: Command Line

## `whisper component list [NAME] [--format human|json]`

Also takes the options that name the site, as `validate` does. Reads the site's files; works without network and changes nothing.

```text
acme-shop-facts  Time and difficulty of a recipe (acme/shop)
  time        whole number, from 1 to 100, required: Minutes
  difficulty  easy, medium, or hard; "medium" if left out

  <acme-shop-facts time="1" />

used 212 times in 200 files
```

One that cannot be shown, as its plugin is missing or two plugins have the tag, has the head ``tag  cannot be shown; `whisper validate` says why``. Without any there is `the site has no components`. A file is an item or a pattern. Nothing uses it: `used nowhere`.

With `NAME`, only that component, and each place of use: `content/posts/2026/soup.md:14:1`. `NAME` can also be one that is missing; then only the places are shown.

| Case | Status |
| ---- | ------ |
| Listed, also when there is none | 0 |
| A name that neither a plugin has nor content uses | `unknown-component`, with the nearest, 1 |
| Configuration that is not valid | 78 |

The JSON follows `docs/schemas/component-list.schema.json`: `outcome` is `listed`, with `components`, each with `tag`, `plugin`, `component`, `used`, `files`, and `places`, which is `null` unless a name was given; or `refused`, with `reason` and `message`.

## Changed

| Command | What is new |
| ------- | ----------- |
| `validate` | The errors and notices of [configuration](configuration.md); `checked 3 patterns`, in JSON `patterns`, also when there are none |
| `extension build`, `validate`, `install`, start report | Components of a plugin with descriptions and values, below `components for content`; in JSON `components` |
| `extension test` | `component` tests ([sdk](sdk.md)) |
| `extension new` | One component and its test |
| `content render` | Components as visitors get them, in the plain form |
| `theme render` | Shows a form as any template: `components/<tag>` with `values`, `inside`, and `html` in the file of `--context`. A tag in the HTML of that file is no component, as a theme's folder has no plugins |
| `rebuild-index` | Uses the site's components; says how many cannot be shown; in JSON `components_not_shown` with `mistakes` and `missing` |

## Server

One warning when a commit is indexed or taken from the index at start, `components cannot be shown`, with the numbers of mistakes and of missing ones, and `whisper validate` as the way to find them. The span `whisper.content.render` gets `components`, the number that is shown.
