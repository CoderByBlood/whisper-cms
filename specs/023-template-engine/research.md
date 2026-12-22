# Research: Template Engine

**Feature**: 023-template-engine | **Date**: 2026-12-20 | **Spec**: [spec.md](spec.md)

## R1. minijinja, behind a guard of our own

**Decision**: `jinja` templates are compiled and rendered by `minijinja` 3.1, configured as follows:

- **Features:** default features off; only `multi_template`, `fuel`, and `std_collections` on. Without `builtins`, there are no
  filters, tests, or globals but ours. Without `macros`, there is no `macro`, `call`, or `import`. Without `loop_controls`, there is
  no `break` or `continue`.
- **Its own escaping:** off (`AutoEscape::None`). Undefined values are chainable. A fuel budget is set.

In front of it sits a **guard** of our own in the new runtime adapter `adapter-templates`. Before minijinja sees a template, the
guard does the following:

1. **Lexes** the delimiters, the block structure (`if`, `for`, `with`, `block`, `extends`, `include`, `raw`), and the tokens of
   expressions.
2. **Refuses** what the language must not do (R2).
3. **Gives each output an escaper** by walking the template's HTML (R3), and rewrites `{{ e }}` as `{{ (e)|__escaper }}`. Every
   escaper is one of our filters.
4. **Resolves** the names of partials and layouts, which must be literal, and finds missing ones, circles, and nesting too deep
   (R6).

**Rationale**:

- **Principle III.** `minijinja` is the established Jinja engine in Rust. It has a work budget for untrusted templates, a nesting
  limit, and no dependencies in this configuration. It keeps years of edge cases in parsing and rendering that we would otherwise
  rediscover. Its licence is Apache-2.0.
- **The part that matters most for safety is ours in any case.** No Jinja engine escapes by place, so the guard is needed whatever
  engine renders. Kept to delimiters, structure, and tokens, the guard needs neither minijinja's unstable syntax tree nor a renderer
  of our own.
- **Long-term cost.** We maintain the guard, our filters, and the mapping of errors, about a third of a whole engine. Upstream
  maintains parsing and rendering.

**Alternatives considered** (discussed with the user on 2026-12-20):

- **An engine of our own, with `jinja` and `liquid` front ends.** It would give both languages and the same bytes by construction.
  Rejected for now: it is the largest undertaking, and the language would become ours to maintain for ever.
- **minijinja and liquid-rust, each behind a guard.** Rejected: `liquid` has no work budget, and two engines differ in bytes and
  problems. Liquid is left for later; adding it would mean contributing a budget upstream or writing a Liquid front end.
- **minijinja's `unstable_machinery` syntax tree for the analysis.** Rejected: it has no compatibility promise across releases.
- **Go-style crates with escaping by place (`gotmpl`, `gotemplate`).** Rejected: they use Go's syntax, not Jinja's, and their
  maturity is unknown. They are a reference for R3.
- **Escaping the output after rendering.** Rejected: rendered HTML can no longer tell a template's markup from a value's.

**Maintenance**: `minijinja` has one principal maintainer, Armin Ronacher, with many contributors and frequent releases. Principle
III.3 asks for more than one maintainer or the backing of an organisation, so it is an approved exception, recorded as TD-50, as
`redb`'s is (TD-23).

The version is pinned to one minor release in the workspace. A release can change how a template renders, so the conformance suite
and the checked-in bytes of the documentation's examples must pass before an update merges (XI). That rule goes in
`docs/contributing/engineering-standards.md`.

## R2. The language, and what the guard refuses

**Decision**: the accepted language is that of [contracts/template-languages.md](contracts/template-languages.md). The guard refuses
the following, each with a problem at its line and column:

- **Tags:**
  - `set` blocks (`{% set x %}…{% endset %}`), whose captured output would escape twice or not at all;
  - `filter` blocks, `autoescape`, `do`;
  - `include` and `extends` with a name that is not a literal string, and `include … ignore missing`;
  - anything else that is not listed.
- **Expressions:** calls other than `range(…)`, `super()`, and `loop.cycle(…)`. Method calls such as `x.items()` are refused (use
  the `items` filter).
- **Filters:** unknown filters and tests, among them `safe` (`template-unsafe-output`). Every `__` name is reserved for the guard,
  so a template cannot call an escaper itself.

minijinja's own syntax errors are reported as problems too, mapped back to the file's line and column (R10).

## R3. Context-aware escaping

**Decision**: the guard walks each template's text with an HTML state machine, as browsers tokenise HTML, and gives every output
the escaper of its place:

| Where the output is | Escaper filter |
| --- | --- |
| Text | minijinja's formatter (see *Deviations*): `&`, `<`, `>`, `"`, `'` become entities. Cleaned HTML (R4) is output unchanged. |
| RCDATA (`<title>`, `<textarea>`), and text inside `<svg>` and `<math>` | `__rcdata`: the same five, cleaned HTML included |
| A quoted attribute value | `__attr`: the same five |
| The start of a quoted URL attribute value (`href`, `src`, `action`, `formaction`, `cite`, `poster`, `data`, `background`, `ping`, `xlink:href`) | `__url_start`: the scheme must be `http`, `https`, `mailto`, `tel`, or none (a relative address). Any other scheme makes the whole value `about:invalid#whisper`. Then as `__attr`. |
| Later in a URL attribute (`href="/tags/{{ tag }}"`) | `__url_part`: percent-encodes what a URL path cannot hold, then as `__attr` |
| In `srcset` | `__srcset`: each address is checked as at the start |

These places are refused (`template-unsafe-place`), with help that says what to do instead:

- inside `<script>`, `<style>`, an HTML comment, or `<!DOCTYPE>`;
- in an event attribute (`on*`) or in `style`;
- in a tag or attribute name;
- in an unquoted attribute value.

**Branches and loops**:

- Every branch of an `if`, every loop body, every `with`, and every `block` must end in the state that it began in
  (`template-branches`, naming the line where the states part).
- Partials and layouts are analysed from text, and may be included only from text.
- A layout's block is analysed from the state where the layout places it. A template's block is accepted only if it begins and ends
  in that state.

Cleaned HTML that is shown anywhere but in text is escaped as its text.

**Rationale**: this is the approach of Go's `html/template`, simplified by refusing the rare places (scripts, styles, unquoted values)
where escaping is hard to get right. Each refused place has a safe alternative in the template itself.

**Alternatives considered**: escaping JavaScript and CSS values, as Go does. Rejected for now. JSON-LD
(`<script type="application/ld+json">`), which themes use for search engines, is recorded as TD-48.

## R4. The context

**Decision**: `domain::template::Value` is one of:

- `Text`, `Integer` (i64), `Decimal` (a finite f64), `Bool`;
- `List(Vec<Value>)` and `Fields(BTreeMap<String, Value>)`;
- `Html(CleanedHtml)`.

A missing value is the absence of a field.

- **`CleanedHtml`** is made only from the `RenderedContent` of the `ContentMarkup` port.
- **Reading a context file** happens outside the core, which parses neither JSON nor TOML: `whisper` reads JSON with `serde_json`,
  and `adapter-config` reads TOML, its file format. Neither reader ever yields `Html`. `whisper theme render` cleans values written
  as `{"$html": "…"}` through the markup port first.
- **Dates** are `Text` in RFC 3339.

**In minijinja**, the adapter presents a `Value` through minijinja's `Object` trait, so a context is not copied for each rendering.
Cleaned HTML is an object of the adapter, which only the formatter of text outputs unchanged. Templates cannot make one, or a safe
string: there is no `safe` filter, and our filters never return one.

## R5. Undefined and wrong-kind values

**Decision**:

- **Missing values** render as nothing, are false in conditions, and are empty in loops; their fields are missing too (minijinja's
  `Chainable`). `is defined` tests for them.
- **Wrong kinds fail the rendering** (`wrong-kind`), with template, line, and column: a loop over a number, a field of a number, or
  a filter given the wrong kind of value.

## R6. Limits and the work budget

| Limit | Value | Checked |
| --- | --- | --- |
| A template | 1 MiB | compile (`template-too-large`) |
| Templates of a theme | 1,000 | compile (`template-too-many`) |
| Tags nested in one template | 64 | compile (`template-syntax`) |
| Partials and layouts nested | 32 | compile: names are literal, so the guard measures the longest chain (`template-too-deep`) |
| Output of one rendering | 8 MiB | render (`too-large`), by a writer that stops at the limit |
| Work of one rendering | minijinja fuel, 2,000,000 | render (`too-much-work`) |
| Items in `range(…)` | 10,000 | render (`too-much-work`) |

**Rationale**:

- **Counted, not timed.** Fuel counts minijinja's instructions, so every machine decides alike. The timing tests calibrate the
  number: the SC-002 page must use under 1 % of it, and a template that exhausts it must stop within 100 ms (SC-004). Our filters
  add fuel for long text and lists through the state they are given.
- **Depth is known in advance.** Because names are literal, depth is known before rendering. minijinja's own nesting limit (500)
  remains a second guard.

## R7. Where the code lives

- **`domain::template`** (new): `TemplateLanguage`, `TemplateName`, `Value`, `CleanedHtml`, `TemplateLimits`, `RenderFailure`, and
  the filter table.
- **`application::templates`** (new): the port `TemplateEngine`, `TemplateSource`, `TemplateProblem`, `render` with its telemetry,
  and the new `ProblemCode`s.
- **`adapter-templates`** (new): the guard (`lex`, `html`, `rewrite`, `graph`), the minijinja environment, the filters and escapers,
  `Value` as an object, and the mapping of errors.
- **`testkit`**: `fakes::templates`, `conformance::template_engine`, and `random_templates`.
- **`whisper`**: wiring, and `theme render`.
- **`crates/xtask/banned-core-crates.toml`**: a new category, `template-engine`, holding `minijinja`, which only
  `adapter-templates` may use.

## R8. When templates are compiled

**Decision**:

- **Check.** `check_package` compiles a theme's templates after its files have matched their list and its manifest has been read.
  Template problems join the package's other problems. `Contents` keeps the bytes of templates for themes, within the 64 MiB package
  limit.
- **Load.** `load_installed` keeps the compiled templates in `LoadedExtension::templates`.

**Rationale**: one check decides in validate, install, and serve alike (FR-011, FR-014).

## R9. The port

```rust
pub trait TemplateEngine {
    type Templates: Send + Sync + 'static;
    fn compile(&self, language: TemplateLanguage, sources: &[TemplateSource<'_>]) -> Result<Self::Templates, Vec<TemplateProblem>>;
    fn render(&self, templates: &Self::Templates, name: &TemplateName, context: &Value, time_zone: &TimeZone, out: &mut String) -> Result<(), RenderFailure>;
    fn names<'t>(&self, templates: &'t Self::Templates) -> impl Iterator<Item = &'t TemplateName>;
}
```

The port does not mention minijinja, so another language can be added behind it later, and the engine stays replaceable.

## R10. Problems and failures

**Problem codes**:

- `template-syntax`, `template-unknown-tag`, `template-unsafe-place`, `template-unsafe-output`, `template-branches`;
- `template-missing`, `template-circle`, `template-block-twice`, `template-too-deep`;
- `template-too-large`, `template-too-many`, `template-encoding`, `template-not-html`;
- for the manifest, `template-language`.

**All at once.** Every problem that the guard finds, in every template, is reported at once. minijinja stops at the first syntax
error within a template, so a template's expression syntax errors after its first are found on the next check. This is the spec
change proposed in plan.md.

**Positions.** The rewrite inserts text only inside `{{ }}`. For each template the guard keeps the offsets of its insertions, so a
minijinja position maps back to the file's line and column.

**Rendering failures**: `too-large`, `too-much-work`, `wrong-kind`, and `no-template`. Depth is refused at compile time, so the
`too-deep` reason from the spec cannot occur at render; it remains as a reason for later languages. Telemetry is as in the spec
(FR-022): the span `whisper.template.render`, the counter `whisper.template.renderings`, and the histogram
`whisper.template.render.duration`, with no context value.

## R11. Filters and tests

| Filter | Result |
| --- | --- |
| `default(v)` | `v` if the value is missing or empty |
| `length` | items, fields, or characters |
| `lower`, `upper` | case, by Unicode's simple mappings |
| `trim` | without leading and trailing whitespace |
| `truncate(n)` | at most `n` characters, at a character boundary, ending in `…` |
| `join(s)` | items joined |
| `first`, `last` | the first or last item |
| `items` | a list of `{key, value}` fields in key order, for loops over fields |
| `date(f)` | an RFC 3339 text formatted with `strftime` codes in the time zone given to `render` |
| `number(d)` | a number with `d` decimals, with `.` as the decimal point |
| `urlencode` | percent-encoded for a URL query |
| `escape`, `e` | accepted and do nothing, since every output is escaped; documented |

Tests: `defined`, `undefined`, `none`, `empty`, `even`, `odd`, `in`. Globals: `range` (at most 10,000 items).

Month and day names are English (TD-49). Each filter is in `domain::template::FILTERS`, so a later language can map its names onto the
same table.

## R12. `whisper theme render`

`whisper theme render <FOLDER> <TEMPLATE> [--context FILE] [--time-zone ZONE] [--format human|json]`:

- **Checking.** It reads the folder as a package is read, without needing a signature.
- **Context.** JSON, or TOML when the file ends in `.toml`. `$html` values are cleaned through `ContentMarkup`. The time zone
  defaults to UTC.
- **Output.** HTML or problems, with exit status 0 or 1, and a schema `docs/schemas/theme-render.schema.json` for `json`.
- **Side effects.** Nothing is written, and no module runs.

## R13. Tests for escaping and determinism

- **SC-001.** `random_templates` (testkit) generates templates with an output in every allowed place and fills them with the existing
  attacker strings and random Unicode. `html5ever` parses each page, and the test checks that its elements, attributes, and URL
  schemes are those of the same template rendered with harmless values. 10,000 cases run in the suite, and a million in the timing
  profile.
- **SC-005.** The documentation's examples render with checked-in expected bytes, on all three platforms in CI. That also catches a
  minijinja release that changes output (R1).
- **The guard.** Random bytes and mutated templates never panic; each ends in problems or compiled templates.

## R14. Zero cost when unused (FR-020, SC-007)

The engine is a zero-sized value. A theme's minijinja environment exists only for loaded themes with templates, and a test checks
that a site without a theme compiles nothing.

The benchmark `templates/render` compares the SC-002 page with a hand-written Rust function that builds the same string with the
same escapers (`templates/by-hand`), as the evidence for VIII.4. SC-008 bounds it at 4× the instructions (changed by the user on
2026-12-21, from a target of 3× checked by time): `templates/render` states that bound, and the gate `benchmarks (linux)` fails
when Valgrind counts more. It is measured at 3.0× (125 thousand instructions against 41 thousand); in time, 2.85× on an Apple
M-series machine and 3.7× to 4.5× on CI's Linux runners.

The bound is on instructions, not time, because the ratio of times depends on the machine: on Linux runners it moved from 3.7× to
4.5× between runs of the same commit, as the page written by hand took from 2.0 µs to 4.0 µs. A count of instructions is the
same on every run (AD-063).

Reaching it took five changes, found by profiling:

- **The context is read where it is.** `domain::template::Value` shares its text, lists, fields, and HTML through `Arc`, so the
  adapter shows it to minijinja as lazy objects; only the root's own fields are converted, once for each rendering (R4).
- **Text is escaped by minijinja's formatter**, straight into the page, so outputs in text need no filter. The other places keep
  their `__` filters. Where the formatter would write the same text, a filter returns the value itself (cleaned HTML as its
  text), so nothing is allocated for it; only a part of an address that needs percent-encoding gets a small marker that the
  formatter writes.
- **The page is kept as bytes** and checked as UTF-8 once, when it ends; it grows by at least 8 KiB within its limit.
- **Addresses' schemes are checked without allocating.**
- **The page takes each piece of text whole**, without `io::Write`'s loop for partial writes.

The rest is minijinja's interpreter: the same page in plain minijinja, with a prepared context and no escaping, takes about 2.3×.

## R15. Documentation

- **`docs/guide/templates.md`** (new) covers the `jinja` language, the filter table, escaping and refused places, the limits, the problem
  codes, and a small theme rendered by tests.
- **`docs/guide/extensions.md`** gains `template_language`, and its line saying that templates aren't used yet is updated.
- **`docs/guide/usage.md`** gains `theme render`, and **`docs/changelog.md`** gains a line.
- **`docs/contributing/engineering-standards.md`** gets the dependency rule of R1.

## R16. The manifest's `template_language`

**Decision**: `template_language` is an optional string in `extension.toml`. Rules:

- **Required** for a theme with at least one file in `templates/`.
- **Refused** in a plugin (`template-language`).
- **Unknown values** are refused, and the problem lists `TemplateLanguage::ALL`, which is `jinja` for now.
- **No templates:** a theme without templates may name a language.

The file extension stays `.html`, and the manifest schema stays `schema = 1`, because the key is new and optional.

**Alternatives considered**: telling the language by file extension. Rejected: one theme could then mix languages, which FR-002a
forbids.

## Deviations found while implementing

Each was found while building or testing, is covered by tests, and keeps every requirement of the spec.

- **minijinja's `debug` feature** is on: without it, errors have no span, and a failed rendering could not name its column.
- **Escaping in text is minijinja's formatter**, not a `__text` filter (R3, R14): it writes cleaned HTML and what the other escapers
  made unchanged, and escapes everything else, so it is also the backstop for any output that reaches it unescaped. The other
  escapers return the value itself where the formatter's escaping is theirs, and a small marker otherwise, instead of a new
  string.
- **The context is read where it is** (R4): `domain::template::Value` shares its parts through `Arc`, and the adapter shows it to
  minijinja as lazy objects. Cleaned HTML is an object of the adapter, not a safe string.
- **A field of a number is missing**, not `wrong-kind` (R5): minijinja's `Chainable` undefined treats every lookup alike. A loop over
  a number and a filter given the wrong kind still fail with `wrong-kind`.
- **`{{ super() }}`** is the one output without an escaper: it must stand alone, directly inside its block, in the state where the
  block begins, since what it shows was escaped by the layout.
- **More refused places** than R3 lists: the text of `<noscript>`, `<iframe>`, `<xmp>`, `<noembed>`, `<noframes>`, and `<plaintext>`;
  CDATA; `srcdoc`; and the values of SVG animations (`values`, `to`, `from`, `by`, `attributeName`), which can set an `href`.
- **`__rcdata`** escapes the text of `<title>` and `<textarea>` and text inside `<svg>` and `<math>`, where cleaned HTML is escaped
  as text too.
- **States are joined** where branches meet: an address that has begun joins one that has not as begun. `with` blocks, like `if`,
  `for`, and `block`, must end in the state they begin in.
- **The parser** refuses recursive loops and `{% with %}` names that are not plain words, and a closing tag closes an outer tag past
  those left open inside it, each of which is one problem; a name in `{% with %}` without `=` is one problem, not two.
- **A rendering stopped by work** names its line with column 0 when the engine knows only the line of the instruction.
- **`template-not-html`** is found by `application` from the file list, before the engine sees the templates; template names also
  come from the file list.
- **`LoadedExtension` and `LoadedExtensions`** take the type of compiled templates, `()` by default, and `without_templates()` drops
  them for callers that do not render.
- **`try_templates`** (`application::extensions`) compiles the templates of a folder that is not signed, for `whisper theme render`;
  sealing is unchanged.
- **The page limit** counts only the bytes of the rendering, not what the buffer held before it.
- **`whisper theme render`'s JSON** reports problems as `files`, as other reports do, with `outcome` `refused` or `failed`, and a
  folder or context file that cannot be read exits with 66.
- **The timing tests** are in `adapter-templates` (`templates_timing`), where the engine is; `testkit::blog` holds the theme, the
  context, and the hand-written page that the timing tests and the benchmarks share.
- **Booleans** show as `True` and `False`, as in Jinja.
