# `[#f3a7b6]` Pull WordPress WXR Import, Legacy `/?p=` Redirect Strategy, Portable Export & Static HTML Snapshot Into v0.1

| Field | Value |
| --- | --- |
| **ID** | `[#f3a7b6]` |
| **Slug** | `wordpress-wxr-import-migration-report-and-static-export` |
| **Priority** | **P1 High Strategic** |
| **Timing** | Wave 1 — v0.1 Launch Slice (Pulled Forward From Phase 6 Features 70, 72, 73) |
| **Category** | Adoption & Migration Wedge (`domain`, `application`, `adapter-http`, `whisper`) |
| **Affected Crates / Files** | `domain`, `application`, `adapter-http`, `whisper` (Features 70, 72, 73; `crates/domain/src/redirect/declared.rs`) |
| **Vendor Consensus** | **4-Vendor Unanimous** (All 4 model families recommended pulling WordPress WXR content import F70 and static HTML snapshot F73 into v0.1 ahead of Phases 4–5; Codex caught the `/?p=123` query-redirect rejection in `declared.rs:43-44`) |
| **Evidence Class** | `READ` (`docs/features.md` F70–73, `crates/domain/src/redirect/declared.rs:43-44`, `docs/guide/configuration.md:811`), `INFERRED` (adoption & SEO migration impact) |
| **Effort** | **M–L (2–3 weeks)** |

Back to [Master Index](../README.md) · [Unfinished Roadmap Recommendations](../02-unfinished-roadmap-recommendations.md) · [Market Analysis](../03-market-analysis.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 Migration and zero-lock-in escape hatches are buried at Features 70–73 behind 30 features of mobile apps, comments, replication, and agents
In [docs/features.md](../../docs/features.md) (`L746-L775`, `READ`), **Feature 70 (WordPress import: content)**, **Feature 72 (Content export)**, and **Feature 73 (Static snapshot)** sit at the very end of the roadmap in Phase 6 — *after* 6-platform native apps (F41–56), Git-committed comments (F62), multi-instance replication (F65), and embedded AI agent runtimes (F67–69). Without an importer, zero existing WordPress or Ghost/Markdown sites can migrate onto WhisperCMS (`INFERRED`); without static export (`whisper snapshot`), skeptical early adopters lack a zero-risk CDN/disaster escape hatch (`INFERRED`).

### 1.2 Declared redirects reject query strings (`?`), breaking legacy WordPress `/?p=123` and `/?page_id=45` permalinks
Feature 70 promises *"redirects from old permalinks"* (`docs/features.md:750`, `READ`), yet WhisperCMS's redirect parser explicitly forbids `?` and `#` (`READ`: [crates/domain/src/redirect/declared.rs](../../crates/domain/src/redirect/declared.rs), `L40-L49`; [docs/guide/configuration.md](../../docs/guide/configuration.md), `L811`):

```rust
// crates/domain/src/redirect/declared.rs:40-48
pub(crate) fn path_on_site(text: &str, base: &BaseAddress) -> Result<RequestPath, String> {
    RequestPath::parse(text, base)
        .map_err(|error| error.to_string())
        .and_then(|path| {
            if text.contains(['?', '#']) {
                Err("must not have a query (`?`) or fragment (`#`)".to_owned())
            } else {
                Ok(path)
            }
        })
}
```

Every WordPress installation mints canonical default/shortlink URLs of the form `/?p=123`, `/?page_id=45`, `/?cat=7`, and `/?tag=rust` (often embedded in historical backlinks, RSS readers, and `<link rel="shortlink">`). Silently dropping or serving the home page (`200 OK` on `/` ignoring `?p=123`) breaks historical inbound links and SEO equity on migrated WordPress sites (`INFERRED`).

---

## 2. Real-World Impact

- **Turns WordPress Fatigue Into Actual Migrations**: Agencies and technical teams leaving WordPress's 11k–12k+/year plugin CVE treadmill (`READ` market research) evaluate migration fidelity first. An honest `whisper import wordpress --dry-run` readiness report + lossless URL redirect preservation + `whisper snapshot` static HTML output removes the top adoption objections on day one (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Implement `whisper import wordpress` (`Feature 70`, plus menu import from `Feature 71`) in Wave 1**:
   - Parse WordPress WXR XML strictly via a memory-bounded streaming XML reader (`roxmltree` / streaming chunk reader with entity-expansion & size limits — untrusted input!).
   - Convert posts, pages, custom post types, categories, tags, custom taxonomies, navigation menus, and non-admin content author profiles ([`[#1b998b]`](1b998b-durable-content-id-sha256-git-ids-and-port-bundles.md)) into schema-valid Markdown + front matter (assigning immutable `id` UUIDs and recording `legacy_wp_id`).
   - Convert Gutenberg block HTML and clean CommonMark cleanly while quarantining/reporting unmapped shortcodes (`[contact-form-7 ...]`, `[woocommerce_...]`) instead of silently stripping or corrupting content.
   - Download referenced media (bounded by timeouts, SSRF public-IP checks from `adapter-outbound`, and `max_local_file_bytes`, routing oversized media to external provider stubs/warnings).
   - **Emit a structured Migration Readiness Report** (JSON + human summary): total items migrated, every legacy URL → new URL mapping, unresolved shortcodes/plugins, oversized/missing media assets, and broken internal links. (Defer WXR comment import from F71 until `adapter-ops` SQLite lands in Wave 2 so visitor commenter PII never touches Git!)
2. **Support Legacy WordPress Query-ID Redirects (`/?p=123`, `/?page_id=45`) Safely** (`crates/domain/src/redirect`, `crates/application/src/serving`, `crates/adapter-http`):
   - Keep general path redirects free of arbitrary query DSL complexity, and add an explicit, typed legacy query-ID redirect table (e.g., `[redirects.legacy_ids]` or indexed `legacy_wp_id` lookup on `GET /?p=<uint>` and `GET /?page_id=<uint>`) returning `301 Moved Permanently` to the item's resolved canonical URL — plus an option to export Cloudflare `_redirects` / Nginx / Caddy map snippets for edge termination.
3. **Ship `whisper export` (`Feature 72`) and `whisper snapshot` (`Feature 73`) in Wave 1**:
   - `whisper snapshot --out <dir>` drives the exact `ServedSite` route/sitemap/feed/asset/media pipeline offline to emit a self-contained static HTML + versioned-asset directory deployable to Cloudflare Pages, S3, GitHub Pages, or archival storage. This gives prospective adopters a **100% lock-in-free guarantee**: even if they ever stop running `whisper serve`, their site exports cleanly to pure static HTML or portable Markdown.

---

## 4. Verification & Contract Tests

1. **Real-world WXR corpus & adversarial XML tests** (`crates/whisper/tests/it/`):
   - Import a multi-author WordPress WXR fixture containing posts, hierarchical pages, drafts, scheduled posts, categories, tags, custom post types, menus, featured images, `/?p=123` shortlinks, and unknown shortcodes.
   - Assert `whisper validate` passes `0` errors on the generated repository, every old path permalink and `/?p=123` / `/?page_id=45` URL responds `301` to the new canonical URL, and the migration report lists every unmapped shortcode explicitly.
   - Assert malformed/billion-laughs/oversized WXR inputs fail fast within strict memory and CPU bounds.
2. **Static snapshot equivalence test**: render a site via `whisper snapshot` and verify every sitemap URL, pagination page, feed, redirect page, and hashed theme/media asset matches `whisper serve` byte-for-byte.
