# Research: Content Components

Facts about the code were read on 2026-12-26 at `6bc12d87`. What was tried or measured is marked; what must still be measured is said at the end.

## R1. The names of tags

**Decision**: a component is written `<publisher-plugin-component>`: the component `notice` of `acme/shop` is `<acme-shop-notice>`. In the names of publisher and plugin, `_` and `.` become `-`. The name of a component follows the rule of widget names. The tag for patterns is `<use-pattern name="letters" />`.

**Rationale**: names of tags in CommonMark have only ASCII letters, digits, and `-`. **Tried**: `<acme.shop-x>` is taken as text. The tag of a component always has two hyphens or more, so it never meets `use-pattern` or an element that a body may have.

**Two plugins, one tag**: `a-b/c` and `a/b-c` both give `a-b-c-…`. Then neither provides the component, `whisper validate` reports the error `component-taken`, and visitors see the inside. Taking the first of the two would let a plugin that is installed later take over the content of another. *(Spec change 1)*

**Refused in a manifest**: components of a publisher whose name begins with a digit, as no tag can; and names that HTML reserves, such as `font-face-name`.

**Alternatives**: `<acme--shop--notice>` (still not unique, as names may have `--`, and hard to read); names that the site gives (content would then depend on `site.toml`).

## R2. How Markdown reads such tags

**Tried** with the present parser:

| Written | Read as |
| ------- | ------- |
| A tag alone on its line, with empty lines around the inside | Blocks of their own; the inside is formatted |
| The same without empty lines around the inside | One block of HTML; the inside is plain text |
| `<x-y-z>Text **b**</x-y-z>` on one line | A paragraph with the tags in it |
| In a sentence, a heading, or a table cell | Inline, in its place |
| One tag over several lines | A paragraph with only the tag in it |
| One with an empty line inside the tag | Text |
| In a code span or block | Text |

**Decision**: follow CommonMark, and correct one thing. A paragraph that holds only components for blocks is taken away around them, and if one such component encloses its whole text, the paragraph goes into the inside. So the third and fifth row do what the author means. A component for blocks in the middle of a sentence is a mistake.

If an inside is not formatted for want of an empty line, `whisper validate` gives the notice `inside-not-formatted`.

**Other tools, tried**: GitHub shows every word of the inside, formatted, and drops the tags. Pandoc keeps the tags, which browsers ignore, and formats the inside.

**Alternatives**: an own syntax beside CommonMark, such as `:::notice` (the user chose tags; other tools would show the colons).

## R3. Reading and showing in one way

**Decision**: `ContentMarkup::inspect` and `render` use the same step. While Markdown is converted, each tag of a component becomes a marker with a number; a table beside it has its name, attributes, line, and column. On the tokens, beginnings and ends are paired: both must be in the same element. Then in this order:

1. The addresses of each document are answered, for the body and for each pattern from its own place.
2. Components and patterns are replaced by their forms, from the inside out.
3. Anchors are given on the whole result, so that none is there twice (FR-026).
4. The present limits and the sanitizer follow. The sanitizer has the last word, as today.

A body in which no such tag was found takes the present path. So FR-006, SC-007, and SC-008 hold by construction, and are tested.

**What is wrong costs only the component** (FR-011): the tags go, the inside stays. The mistake is returned beside the result.

## R4. The plain form

**Decision**: a text in the manifest, in a small part of the language of templates:

```toml
[components.notice]
description = "A remark that readers should not miss"
inside = true
form = '''
<div>
  <p><strong>{% if kind == "warning" %}Warning{% else %}Note{% endif %}</strong></p>
  {{ inside }}
</div>
'''

[components.notice.values.kind]
type = "choice"
values = ["note", "warning"]
default = "note"
```

It has HTML, `{{ value }}`, `{{ inside }}`, `{{ value|date("%-d %B %Y") }}`, and `if`, `elif`, `else`, `endif` with a value alone or compared with a text by `==` or `!=`. `domain::component` reads it into a tree of elements, texts, and conditions. Conditions stand between whole elements, never within a tag.

**Values cannot be markup**: showing the tree gives tokens, not text that is read again. A value can only become the text of one token or the value of one attribute (FR-009, SC-005).

**Checked once, when the plugin is checked**:

| Rule | Why |
| ---- | --- |
| Only elements and attributes that a body may have on every site; no `id` | A plugin is checked without a site, and a site can only add to them. `id` would be there twice. *(Spec change 2)* |
| Everything is closed in order | The rest of the page stays whole |
| With `inside = true`, every way through shows `{{ inside }}` exactly once | What the author wrote is never lost. *(Spec change 2)* |
| The inside of a component for blocks is not in `p`, a heading, or another element for text | **Tried**: a parser of HTML otherwise closes the `p`, and the form breaks |
| A component for sentences has only elements for text | The same |
| `href` takes a value of the type `address`, `src` one of the type `media`; both as the whole value | Only these are checked and answered as links |
| Attributes whose values are limited, such as `style` and `class`, have no `{{ }}` | A value could break the limit |

An attribute whose only value is missing or `false` is left out, and has no value for `true`: `<details open="{{ open }}">`.

**Alternatives**: the present template engine (it cannot promise any of these rules before it runs, and `domain` would need a port); a tree in TOML (hard to write and read); a form for each site (content would lose it).

## R5. Values

**Decision**: the types are `text`, `integer`, `decimal`, `boolean`, `choice`, `date`, `address`, and `media`. Their rules are those of custom fields and settings: `required`, `default`, `min`, `max`, `min_length`, `max_length`, `values`. The names follow the rule of settings. An attribute is always text, so it is read by the type:

| Type | Written | Shown |
| ---- | ------- | ----- |
| `boolean` | `open`, `open="true"`, `open="false"` | For conditions |
| `integer`, `decimal` | `servings="4"`, `weight="1.5"` | As written, without needless zeros |
| `date` | In UTC, as in front matter: `2026-12-26T18:00:00Z` | In the time zone of the site, by `date(…)`; without it, in UTC as RFC 3339, as `datetime` needs |
| `address` | As a link in a body | The present address |
| `media` | As an image in a body | The present address |

FR-008 names links and images, so there is a type for each. An address that leads nowhere for visitors at the moment is as if left out, even if it is required, and its default is not used: the form can leave the part out, and nothing tells of a hidden item (FR-027).

Names of attributes in capitals are the same as in small letters, as in HTML. A value given twice is a mistake; HTML would silently take the first.

## R6. Mistakes and what is missing

**Decision**: `CheckedContent` keeps mistakes apart from `invalid`. Today anything in `invalid` refuses the whole commit, which FR-011 forbids for components.

| Case | `whisper validate` | Server |
| ---- | ------------------ | ------ |
| A use that does not fit its declaration | Error with line and column | Inside shown; one warning for each commit with their number |
| The plugin is on the site, but has no such component | Error with the nearest name | The same |
| No trusted, sound plugin of the site has it | Notice for each component, with the number of items and the first places | The same |
| A pattern that is missing or shows itself | Error at the place of use | Left out |
| Something wrong *in* a pattern, as in any body | Error | The commit is refused, as for a body |

The host cannot tell a misspelt plugin from one that is gone. Both are the notice, which suggests the nearest name (FR-012). *(Spec change 3)*

**Which plugins count**: those that pass the check of packages, the one for `extensions/`, so a server and all commands agree. Commands check packages only if a manifest there has components; a site without them pays nothing.

## R7. Patterns

**Decision**: files `content/patterns/<name>.md`, in one folder, without front matter. A file that begins with one is refused, so that nobody expects a title or a date to work. The name follows the rule of slugs. `patterns` becomes a reserved name of types, as `taxonomies` is.

A pattern is for blocks: it stands on its own, without an inside. Its links are read from its own file. Its footnotes are numbered apart. Its body is kept in the index, as a page that is rendered at a moment needs it too.

**A changed pattern** reaches all items with the commit, because a commit is indexed as a whole today (SC-009).

## R8. What is kept, and forms of themes

**Decision**: the index stores the HTML with plain forms, as it stores each item's HTML today, and beside it the *uses*: for each, the component, its values as shown, and where it and its inside are in the HTML. Feeds, built-in pages, excerpts, and the search take the HTML as it is. FR-024 and FR-025 then need nothing more.

The places are found by two elements that only the host can write. They go through the sanitizer and are then removed. **Tried**: they survive it wherever the HTML is well formed, and the rules of R4 make it so. If one is lost, the item has no uses, and so its plain forms.

**A theme's form** is `templates/components/<tag>.html`, such as `components/acme-shop-notice.html`. It gets `values`, `inside`, and `html`, the plain form. When a theme's page is made, each use with such a template is replaced, from the inside out. Child themes add and override it as any template. If it fails, that component has its plain form, and the present warning names the template.

**Measured** on 2026-12-26 in a release build on this machine: such a template with four values and an inside of 400 bytes takes 0.5 µs with the present engine. Five on a page are far below the limit of SC-006, so nothing more is kept.

**The words** for search and excerpts are those of the plain form. A theme may add words of its own, as its other templates do; they are not searched. *(Spec change 4)*

**Alternatives**: rendering components by theme into the index (a change of theme would need a new index, and feeds a second copy); cleaning the theme's form (a theme's templates are trusted today).

## R9. When the index is out of date

**Decision**: the build record gets a digest of the declarations of all components. A server that starts with another plugin or version makes the index anew, as it does for changed permalinks. The index schema becomes 14. `SiteRules` gets the components, so that the check, the index, and rendering use the same.

## R10. Bounds

**Decision**: 16 components deep, 4 patterns deep, and 1,000 uses in an item with those that patterns bring (FR-029). And what forms and patterns add to one item is at most 1 MiB: 1,000 uses of one long pattern would otherwise make a page of gigabytes. A use beyond a bound is a mistake and is treated as one.

If the result as a whole then breaks a present limit of bodies, such as 100 levels, the item is shown with the insides alone, and this is reported. *(Spec change 5)*

A form has at most 4 KiB; 32 of them fit into the 256 KiB of a manifest.

## R11. For owners and authors of plugins

- **`whisper component list [NAME]`**: every component of the site with its values and an example of use, made from the declaration. With a name, also every place where it is used. It reads files, not the index.
- **Reports** of `extension validate` and `install` show components, as they show widgets.
- **SDK**: components are in the project's settings (`package.metadata.whispercms.components`, `whispercms.components`), written into the manifest by `extension build`. No code is needed.
- **Tests**: a test file gets `component`, a piece of Markdown, and `expect.html`. The host shows it as a site would. So one way serves both languages, and nothing is rendered twice in two implementations.
- **Starters** of plugins get one component and one such test.

A plugin still has a module, even if it only declares components; no code of it runs, as it has no handler (User Story 5). **Tried** on 2026-12-26 (T002): `plugin! {}` builds to a module of 375 bytes, and `extension install` and `serve` take it without a grant. Packages without a module are left for later (TD-65).

## Still to measure

Whole pages of SC-006, the time to index 10,000 posts with five components each, and a million random bodies (SC-005). They are among the first tasks.
