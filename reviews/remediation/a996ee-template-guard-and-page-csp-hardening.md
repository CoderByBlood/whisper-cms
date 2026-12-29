# `[#a996ee]` Harden `adapter-templates` Context Escaping & Default Page CSP

| Field | Value |
| --- | --- |
| **ID** | `[#a996ee]` |
| **Slug** | `template-guard-and-page-csp-hardening` |
| **Priority** | **P0 Critical** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Security — XSS & Content-Security-Policy |
| **Affected Crates / Files** | `adapter-templates`, `domain` (`crates/adapter-templates/src/{parse,analyse,html,escape}.rs`, `crates/domain/src/theme/header.rs`) |
| **Vendor Consensus** | **2-Vendor Convergence** (Gemini Neon XHigh Security caught 3 tokenizer/inheritance XSS bypasses; Grok 4.7 xhigh caught split-URL `javascript:` bypass & unrestricted page CSP) |
| **Evidence Class** | `READ` (source verified directly), `INFERRED` (browser execution mechanics; no live browser exploit run) |
| **Effort** | **M (2–4 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

WhisperCMS compiles untrusted theme and content-component templates through a static HTML5 context analyzer (`adapter-templates`) that refuses unsafe interpolation sites (`<script>`, `on*`, `srcdoc`) and injects context-specific escapers (`__url_start`, `__url_part`, `__attr`, `__css`) (`READ`: [crates/adapter-templates/src/html.rs](../../crates/adapter-templates/src/html.rs), `L144-L190`). In addition, `R-38` in [docs/arc42/11_risks_and_technical_debt.md](../../docs/arc42/11_risks_and_technical_debt.md) relies on the host's `Content-Security-Policy` header as a defense-in-depth backstop if stored HTML in `index/` is ever tampered with (`READ`).

Direct source inspection (`READ`) confirmed **four distinct context-aware escaping bypasses** in `adapter-templates` compounded by **a default page CSP that places zero restrictions on script execution**:

### 1.1 Attribute-name wiping across template comments and `{% set %}` (`State::normalize()`)
`parse.rs` strips `{# ... #}` comments and `{% set ... %}` tags without coalescing adjacent `Node::Text` chunks, and `analyse.rs` calls `state.normalize()` before every AST node (`READ`: [crates/adapter-templates/src/analyse.rs](../../crates/adapter-templates/src/analyse.rs), `L113-L118`; [crates/adapter-templates/src/html.rs](../../crates/adapter-templates/src/html.rs), `L105-L109`):

```rust
// crates/adapter-templates/src/analyse.rs:113-118
        state.normalize();
        match node {
            Node::Text { text, .. } => {
                state.feed(text);
                state
            }
```

```rust
// crates/adapter-templates/src/html.rs:105-109
    pub(crate) fn normalize(&mut self) {
        if matches!(self.mode, Mode::Name | Mode::AfterName | Mode::AfterValue) {
            self.mode = Mode::BeforeName;
            self.attribute.clear();
        }
```

When a template splits a sensitive attribute name across a comment or `{% set %}` — e.g., `<div on{# #}click="{{ x }}">`, `<a hr{# #}ef="{{ u }}">`, `<iframe src{# #}doc="{{ h }}">`, or `<div sty{# #}le="{{ c }}">` — `normalize()` resets `Mode::Name` to `Mode::BeforeName` and clears `self.attribute` (`READ`). The suffix (`click`, `ef`, `doc`, `le`) is analyzed as `Holds::Plain` (`__attr`), whereas MiniJinja strips the comment/tag at render time and emits live `onclick`, `href`, `srcdoc`, or `style` attributes (`INFERRED`).

### 1.2 Nested block override with `{{ super() }}` bypasses layout block context
When a child template overrides a block nested inside another overridden block (`!self.within.is_empty()`), `analyse.rs` skips checking `self.layout.get(name)` (`READ`: [crates/adapter-templates/src/analyse.rs](../../crates/adapter-templates/src/analyse.rs), `L195-L205`, `L318-L335`):

```rust
// crates/adapter-templates/src/analyse.rs:318-334
        let begin = if let Some(layout) = self.layout.filter(|_| self.within.is_empty()) {
            if let Some(begin) = layout.get(name) {
                begin.clone()
            } else {
                ...
                return;
            }
        } else {
            state.clone()
        };
        self.analysis.blocks.insert(name.to_owned(), begin.clone());
        self.within.push(begin.clone());
```

If a layout defines `{% block outer %}<div>{% block inner %}{{ post.body }}{% endblock %}</div>{% endblock %}` (`Mode::Text`), a child overriding `outer` with `<script>{% block inner %}{{ super() }}{% endblock %}</script>` sets `begin` to `Mode::RawText` (`script`), satisfies `Some(begun) if begun != state` at `L200`, and causes MiniJinja's `super()` to splice raw `Mode::Text` / `Value::Html` output directly inside `<script>`, `href`, or `<style>` (`INFERRED`).

### 1.3 HTML5 `<script>` double-escaped and `<svg>`/`<math>` foreign-content differentials
`State::raw` and `State::emit` diverge from WHATWG HTML5 tokenization (`READ`: [crates/adapter-templates/src/html.rs](../../crates/adapter-templates/src/html.rs), `L333-L378`, `L394-L407`):

```rust
// crates/adapter-templates/src/html.rs:333-341
    fn raw(&mut self, character: char, space: bool) {
        let target = format!("</{}", self.tag);
        if self.held == target && (space || character == '/' || character == '>') {
            self.held.clear();
            self.mode = Mode::TagName;
            self.end = true;
            self.step(character);
            return;
        }
```

```rust
// crates/adapter-templates/src/html.rs:358-371
        let embedded = tag == "svg" || tag == "math";
        if self.end {
            if embedded && self.foreign > 0 {
                self.foreign -= 1;
            }
            return;
        }
        if closed && (self.foreign > 0 || embedded) {
            return;
        }
```

1. **Script double-escaped state**: Inside `<script>`, `<!--<script></script>` puts browsers into WHATWG *script data double escaped* state (keeping `<script>` open), while `html.rs::raw()` exits to `Mode::Text` on the first `</script>`, allowing `{{ expr }}` inside a live `<script>` element (`INFERRED`).
2. **Foreign breakout & integration points**: `html.rs` tracks `<svg>`/`<math>` only via `foreign: u32`. In browsers, HTML breakout tags (`<div>`, `<p>`, `<span>`, `<img>`, `<br>`, `<table>`, etc.) exit foreign mode back to HTML, and `<svg><foreignObject>`, `<svg><title>`, `<svg><desc>`, `<math><mtext>` are HTML integration points where `<script/>` is **not** self-closing — opening an executable `<script>` while `html.rs` treats `<script/>` as self-closing (`L365`) and stays in `Mode::Text` (`INFERRED`).
3. **`<meta http-equiv="refresh">`**: `holds()` (`L394-L407`) classifies `content` on `<meta http-equiv="refresh" content="{{ x }}">` as `Holds::Plain`, allowing arbitrary `0;url=...` redirects/payloads (`INFERRED`).

### 1.4 Split URL interpolation permits `javascript:` and `data:` schemes
`escape::allowed()` returns `true` whenever an interpolated string contains no `:` (`READ`: [crates/adapter-templates/src/escape.rs](../../crates/adapter-templates/src/escape.rs), `L238-L262`):

```rust
// crates/adapter-templates/src/escape.rs:238-262
pub(crate) fn allowed(address: &str) -> bool {
    let mut scheme = [0_u8; 6];
    let mut length = 0;
    ...
    for character in read {
        match character {
            ':' => {
                let named = scheme.get(..length).unwrap_or_default();
                return SCHEMES.iter().any(|allowed| allowed.as_bytes() == named);
            }
            '/' | '?' | '#' => return true,
            _ => { ... }
        }
    }
    true
}
```

In `<a href="{{ item.fields.scheme }}://{{ item.fields.host }}/{{ item.fields.path }}">` or `<a href="{{ x }}&colon;...">`, `allowed("javascript")` sees no colon and returns `true`, combining with literal `://` or `&colon;` in the template to emit `href="javascript://example.com/%0Aalert%281%29"` (`INFERRED`).

### 1.5 Default `PAGE_HEADERS` CSP omits `default-src`, `script-src`, and `script-src-attr`
Every theme page is served with `PAGE_HEADERS` (`READ`: [crates/domain/src/theme/header.rs](../../crates/domain/src/theme/header.rs), `L40-L47`):

```rust
// crates/domain/src/theme/header.rs:40-47
pub const PAGE_HEADERS: [(&str, &str); 3] = [
    ("content-type", "text/html; charset=utf-8"),
    ("cache-control", "no-cache"),
    (
        "content-security-policy",
        "base-uri 'none'; object-src 'none'; frame-ancestors 'self'",
    ),
];
```

Because neither `default-src` nor `script-src` is present, browsers place **zero CSP restriction** on inline scripts, `javascript:` URLs, `eval`, or external `<script src>` (`INFERRED`). Any XSS bypass in `adapter-templates` or tampered stored HTML in `index/` (`R-38`, particularly on Windows where `private_folder` sets no directory ACL) executes immediately (`INFERRED`).

---

## 2. Real-World Impact

- **Untrusted Theme Containment Breach (Principle IX.1 & VII.1)**: WhisperCMS treats all theme and plugin packages as untrusted (`READ`: `.specify/memory/constitution.md:214`). A malicious or sloppy third-party theme — or an editor supplying custom fields into a split-URL template — achieves arbitrary visitor JavaScript execution on the site origin (`INFERRED`).
- **Defense-in-Depth Collapse**: Without `script-src 'self'` and `script-src-attr 'none'`, the browser enforces no script containment backstop (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Coalesce text nodes and lock `Mode::Name` across template tags** (`crates/adapter-templates/src/parse.rs`, `analyse.rs`, `html.rs`):
   - Merge consecutive `Node::Text` nodes during AST construction in `parse.rs` so stripped `{# ... #}` comments and non-emitting `{% set %}` tags never introduce synthetic AST boundaries inside HTML tokens.
   - Change `State::normalize()` so it **only** collapses `Mode::AfterValue` → `Mode::BeforeName` (or requires explicit whitespace before leaving `Mode::Name`/`Mode::AfterName`). Refuse any control-flow/block/output tag (`if`, `for`, `with`, `block`, `{{ }}`) while `self.mode == Mode::Name`.
2. **Enforce layout block state invariance for nested `{{ super() }}`** (`crates/adapter-templates/src/analyse.rs`):
   - Remove `.filter(|_| self.within.is_empty())` when looking up `layout.get(name)` for `{{ super() }}` validation. Track `(block_name, child_begin_state, layout_begin_state: Option<State>)` on `self.within`.
   - Refuse `{{ super() }}` unless `layout_begin_state == Some(current_state)` **and** `child_begin_state == current_state`.
3. **Close HTML5 `<script>`, `<svg>`/`<math>`, and `<meta>` differentials** (`crates/adapter-templates/src/html.rs`):
   - Track `<!--` and `<script` transitions inside `Mode::RawText` (`self.tag == "script"`) per WHATWG §13.2.5.17–28 (or conservatively refuse `<!--` inside `<script>` templates at compile time).
   - Replace `foreign: u32` with an explicit small stack of open foreign contexts (`Svg`, `Math`, `HtmlIntegration`), popping back to HTML on WHATWG §13.2.6.5 breakout start tags (`b`, `big`, `blockquote`, `body`, `br`, `center`, `code`, `dd`, `div`, `dl`, `dt`, `em`, `embed`, `h1`–`h6`, `head`, `hr`, `i`, `img`, `li`, `listing`, `menu`, `meta`, `nobr`, `ol`, `p`, `pre`, `ruby`, `s`, `small`, `span`, `strong`, `strike`, `sub`, `sup`, `table`, `tt`, `u`, `ul`, `var`, `font` with `color`/`face`/`size`) and marking `<foreignObject>`, `<desc>`, `<title>` (in SVG) and `<mtext>`, `<mi>`, `<mo>`, `<mn>`, `<ms>` (in MathML) as HTML integration points where `<script/>` is never treated as self-closing.
   - In `State::step` / `holds()`, refuse template outputs in `<meta>` attributes whenever `http-equiv` is present on the tag (or refuse `<meta http-equiv=...>` outputs unconditionally).
4. **Harden split URLs in `__url_start`** (`crates/adapter-templates/src/escape.rs`, `html.rs`):
   - When `__url_start` evaluates a value without an explicit allowed scheme (`http:`, `https:`, `mailto:`, `tel:`), require either:
     - the value starts with `/`, `?`, `#`, `./`, or `../` (unambiguously relative), **or**
     - inspect the static template text immediately following `{{ ... }}` in `Mode::Value` during `analyse.rs` and refuse any unschemed `__url_start` followed by `:` or `&` (HTML entity colon) before `/`, `?`, `#`, or the closing quote. Requiring relative URLs without a scheme to begin with `/`, `?`, `#`, or `.` (or rejecting following `:` / `&` in `analyse.rs`) cleanly blocks `{{ scheme }}://...` and `{{ scheme }}&colon;...` without breaking normal `href="/posts/{{ slug }}"` or `href="{{ full_url }}"`.
5. **Enforce a real script-restricting baseline CSP** (`crates/domain/src/theme/header.rs`, `crates/application/src/themes/answer.rs`):
   - Build the host `Content-Security-Policy` header from `base-uri 'none'; object-src 'none'; frame-ancestors 'self'; script-src 'self' <granted-script-origins>; script-src-attr 'none'`.
   - Keep `crates/whisper/default-theme/templates/layout.html` working unchanged (it already loads external same-origin `<script src="{{ asset("mode.js") }}"></script>` with zero inline script!).
   - Update `docs/arc42/11_risks_and_technical_debt.md` (`R-38`) and HTTP header contract docs in the same PR.

---

## 4. Verification & Contract Tests

Add integration/contract tests in `crates/adapter-templates/tests/` and `crates/domain/tests/` covering:
1. `<div on{# c #}click="{{ x }}">`, `<a hr{% set a = 1 %}ef="{{ x }}">`, `<iframe src{# #}doc="{{ x }}">`, and `<div sty{# #}le="{{ x }}">` — all refused or classified identically to unsplit `onclick`/`href`/`srcdoc`/`style`.
2. Nested layout block override placing `{{ super() }}` inside `<script>`, `<style>`, `onclick="..."`, and `<a href="...">` when the layout block began in `Mode::Text` — refused with `ProblemCode::TemplateUnsafePlace`.
3. `<script>var s = "<!--<script></script>"; {{ x }}</script>`, `<svg><foreignObject><script/>{{ x }}</foreignObject></svg>`, `<svg><div><script/>{{ x }}</div></svg>`, and `<meta http-equiv="refresh" content="{{ x }}">` — all refused with `ProblemCode::TemplateUnsafePlace`.
4. `<a href="{{ scheme }}://{{ host }}">` with `scheme = "javascript"` and `<a href="{{ scheme }}&colon;alert(1)">` — rendered as `about:invalid#whisper` (or refused at compile time), while `<a href="{{ full_https_url }}">` and `<a href="/{{ slug }}">` continue to render unchanged.
5. HTTP response header contract test asserting `script-src 'self'` (plus any granted external script hosts) and `script-src-attr 'none'` on rendered theme pages, and verifying `default-theme` passes headless Chromium / accessibility checks with zero CSP violations.
