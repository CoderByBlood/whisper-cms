# `[#12615a]` Close HTML5 `--!>` Comment Scanner Bypass in `adapter-markup` & Version Stored HTML in `IndexBuild`

| Field | Value |
| --- | --- |
| **ID** | `[#12615a]` |
| **Slug** | `markup-comment-scanner-and-sanitizer-index-versioning` |
| **Priority** | **P1 High** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Security & DoS — Content Sanitization & Stored HTML (`adapter-markup`, `application`) |
| **Affected Crates / Files** | `adapter-markup`, `domain`, `application` (`crates/adapter-markup/src/tags.rs`, `crates/domain/src/index`, `crates/application/src/serving/start.rs`, `crates/application/src/index/update.rs`) |
| **Vendor Consensus** | **2-Vendor Convergence** (Gemini Neon XHigh Security caught `--!>` `MAX_ATTRIBUTES` DoS bypass; Claude Opus xhigh caught missing renderer/sanitizer version in `IndexBuild`) |
| **Evidence Class** | `READ` (all cited code verified directly), `INFERRED` ($O(N^2)$ `html5ever` CPU spike & stale pre-upgrade HTML persistence) |
| **Effort** | **S (1 day)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 `tags::scan()` misses HTML5 `--!>`, `<!-->`, and `<!--->` comment closers, blinding the `MAX_ATTRIBUTES` $O(N^2)$ DoS gate
`adapter-markup` runs `tags::scan()` as its linear-time preflight guard before passing HTML to `html5ever`, whose tokenizer performs $O(N^2)$ attribute-name deduplication (`READ`: [crates/adapter-markup/src/tags.rs](../../crates/adapter-markup/src/tags.rs), `L147-L185`, `L272-L289`):

```rust
// crates/adapter-markup/src/tags.rs:149-184
pub(crate) fn scan(html: &str) -> Scan {
    let mut found = Scan::default();
    let mut at = 0;
    while let Some(start) = after(html, at, "<") {
        let rest = html.get(start..).unwrap_or_default();
        let mut next = rest.chars().skip(1);
        let kind = next.next();
        let skipped = match kind {
            Some('!') if rest.starts_with("<!--") => {
                after(html, start + 2, "-->").map(|end| end + 3)
            }
...
        let Some(end) = skipped else {
            let in_tag = kind.is_some_and(|c| c == '/' || c.is_ascii_alphabetic());
            found.unfinished = (in_tag && found.unclosed.is_none()).then_some(start);
            break;
        };
        at = end;
    }
    found
}
```

```rust
// crates/adapter-markup/src/tags.rs:278-286
    while let Some(close) = after(html, at, "</") {
        let named = html
            .get(close + 2..close + 2 + name.len())
            .is_some_and(|written| written.eq_ignore_ascii_case(&name));
        if named {
            return Some(close);
        }
        at = close + 2;
    }
```

Note the irony: `adapter-templates/src/html.rs:323-330` already handles WHATWG HTML5 `--!>`, `<!-->`, and `<!--->`, whereas `adapter-markup/src/tags.rs:157` searches **only** for `-->` (`READ`). On any Markdown/snippet input starting with `<!-- --!><div a1 a2 ... a50000>`, `after(html, start + 2, "-->")` returns `None`, causing `scan()` to `break` at byte 0 with `most_attributes = 0`, `unfinished = None`, and `unclosed = None` (`READ`). The 50,000-attribute tag bypasses `MAX_ATTRIBUTES` and enters `html5ever` directly, triggering quadratic CPU exhaustion (and in `Insertions::snippet()`, suppressing `unfinished`/`unclosed` validation on everything after `--!>`) (`INFERRED`). Additionally, `content_end()` (`L278-L286`) matches `</name` by prefix without checking for a tag-name delimiter (`whitespace`, `/`, `>`), mis-synchronizing on strings like `</scriptx>` (`READ`).

### 1.2 Upgrading WhisperCMS after a markup/sanitizer fix leaves stale stored HTML live in Tantivy
WhisperCMS pre-renders sanitized HTML into the Tantivy content index at ingestion time (`AD-118`). On startup, `open_index` reuses the existing on-disk index whenever `same_site(index.build(), commit, rules).is_ok()` (`READ`: [crates/application/src/serving/start.rs](../../crates/application/src/serving/start.rs), `L828-L834`):

```rust
// crates/application/src/serving/start.rs:828-834
    let opened = ports.store.open().ok();
    let is_current = |index: &I::Index| same_site(index.build(), commit, rules).is_ok();
    let opened = match opened {
        Some(index) if is_current(&index) => return Ok((index, IndexUse::Reused)),
        opened => opened,
    };
```

`IndexBuild` records the served Git commit and `SiteRules` fingerprint, **not** a markup/sanitizer engine version or binary digest (`READ`). When an operator upgrades `whisper` to pick up an `ammonia`, `comrak`, `html5ever`, or `adapter-markup` security patch, the upgraded binary reuses the pre-upgrade `index/` directory verbatim and continues serving HTML sanitized by the vulnerable older version until a content/config change forces re-rendering (`INFERRED`).

---

## 2. Real-World Impact

- **Quadratic Sanitizer DoS**: Untrusted plugin response-proposal snippets (`Insertions::snippet`) or contributor Markdown commits can stall indexing/rendering threads with a single `<!-- --!>` prefix (`INFERRED`).
- **Silent Persistence of Vulnerable Stored HTML Across Upgrades**: Security upgrades fail to remediate already-indexed pages without manual `whisper rebuild-index` intervention (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Make `tags::scan()` and `content_end()` HTML5-comment and tag-delimiter compliant** (`crates/adapter-markup/src/tags.rs`):
   - Match all WHATWG HTML5 comment terminations in `scan()`: abrupt `<!-->` (`start + 5`) and `<!--->` (`start + 6`), and the earliest occurrence of `-->` (`+ 3`) or `--!>` (`+ 4`) starting from `start + 4`.
   - When an HTML comment has no valid closer before EOF, ensure `Insertions::snippet` treats the unclosed comment as `unfinished` rather than silently succeeding.
   - In `content_end()`, require the byte immediately after `</<name>` to be ASCII whitespace, `/`, or `>` (matching WHATWG rawtext end-tag tokenization).
2. **Include a markup/renderer version stamp in `IndexBuild`** (`crates/domain/src/index`, `crates/application/src/index`, `crates/adapter-markup`):
   - Add a `RENDERER_VERSION: u32` (or compile-time version tuple combining `adapter-markup` pipeline version + pinned `comrak`/`ammonia` versions) to `IndexBuild` and `same_site()`.
   - Whenever `RENDERER_VERSION` changes across a `whisper` binary upgrade, `same_site()` returns a mismatch and `open_index` automatically rebuilds the derived Tantivy index cleanly on startup.

---

## 4. Verification & Contract Tests

1. **`--!>` and `<!-->` DoS-gate tests** in `crates/adapter-markup/tests/`:
   - Feed `<!-- --!><p a0 a1 ... a300>` and `<!--><p a0 a1 ... a300>` into `markdown::to_html` and `Insertions::snippet`; assert `MAX_ATTRIBUTES` triggers in linear time without invoking `html5ever` quadratic deduplication.
   - Feed `<script>var a = "</scriptx>";</script><p a0 ... a300>` and assert `content_end()` does not terminate `<script>` prematurely on `</scriptx>`.
2. **Renderer version upgrade rebuild test** in `crates/application/tests/it/`:
   - Build an index under `renderer_version = N`, open it under `renderer_version = N + 1` on the same Git commit and `SiteRules`, and assert `IndexUse::Built` (automatic clean rebuild) rather than `IndexUse::Reused`.
