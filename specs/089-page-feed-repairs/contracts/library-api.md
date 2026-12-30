# Contract: Library API

## `domain::html`

```rust
/// What an attribute of HTMX holds that a value must not decide freely.
pub enum HtmxUse { Code, Address }

/// What the attribute `name` holds for HTMX, with or without `data-` before it, in small letters;
/// `None` for any other.
pub fn htmx_use(name: &str) -> Option<HtmxUse>;
```

- `Code`: `hx-on` and all that begin with `hx-on:` or `hx-on-`, `hx-vals`, `hx-vars`, `hx-headers`, `hx-request`, `hx-trigger`; also `hx-sse` and `hx-ws`, whose text is a list of instructions.
- `Address`: `hx-get`, `hx-post`, `hx-put`, `hx-patch`, `hx-delete`, `hx-push-url`, `hx-replace-url`, `sse-connect`, `ws-connect`.
- `AttributeName::parse` refuses a name with `Code`: `can never be permitted: it runs script`.

## `application::index`

- `IndexBuild::program: String`.
- `PROGRAM: &str`, the version of this program.

## `application::visibility`

- `ListError::OtherProgram { index, program }`: `the content index was built by WhisperCMS {index}, and this is {program}; run whisper rebuild-index`. Checked before all other differences.
- `Visitors::entries`: the same result. The full text of an item is read only if it is in the result.

## `application::serving`

- `IndexUse::Renewed`.

## Ports

- `TemplateEngine`: the conformance suite gets the table of R1. No signature changes.
- `InsertionMarkup::snippet`: also `None` for HTML with a comment that never ends.
- `ContentIndex`: no change. The fake counts the full texts that it gives.

## `testkit`

- `tree`: the tree that a browser makes of a page, moved from the tests of `adapter-markup`.
- `random_templates::rough(seed)`: a random template of dangerous pieces, with a marker for each value.
