# `[#1b998b]` Introduce Durable `ContentId`, SHA-256-Ready `ObjectId`, Content-Backed Author Profiles, Code-Less Themes & `ServerPorts` Bundle Trait

| Field | Value |
| --- | --- |
| **ID** | `[#1b998b]` |
| **Slug** | `durable-content-id-sha256-git-ids-and-port-bundles` |
| **Priority** | **P1 High Strategic** |
| **Timing** | Before Feature 45 / Phase 3 Foundations (Wave 0) |
| **Category** | Domain & Core Architecture Foundations (`domain`, `application`, `adapter-git`) |
| **Affected Crates / Files** | `domain`, `application`, `adapter-git` (`crates/domain/src/content/id.rs`, `crates/domain/src/repository/id.rs`, `crates/adapter-git/src/{branches,changes,verify,tree}.rs`, `crates/application/src/serving/{start,answer}.rs`, `crates/application/src/themes/facts.rs`) |
| **Vendor Consensus** | **4-Vendor Convergence** (Codex caught path-coupled `ContentId`; All 4 vendors flagged hardcoded 20-byte SHA-1 `ObjectId` ahead of Git 3.0 Spring 2027; Claude caught login-handle author bylines & `TD-65` code-less packages; Neon-Sec caught 11-parameter `StartPorts` generic explosion) |
| **Evidence Class** | `READ` (all cited domain & application structs verified directly) |
| **Effort** | **M (3–4 days)** |

Back to [Master Index](../README.md) · [Unfinished Roadmap Recommendations](../02-unfinished-roadmap-recommendations.md)

---

## 1. Problem & Verbatim Evidence

Five foundational data-model shortcuts in `domain` and `application` are cheap to fix right now — **before** Phase 3/4 writes repositories, imports WordPress archives, or persists operational SQLite tables — and very expensive to migrate afterward:

### 1.1 `ContentId` is purely `(ContentKind, ContentPath)` with no durable identity across move+edit or path reuse
`ContentId` identifies an article solely by its file path (`READ`: [crates/domain/src/content/id.rs](../../crates/domain/src/content/id.rs), `L94-L98`):

```rust
// crates/domain/src/content/id.rs:94-98
pub struct ContentId {
    kind: ContentKind,
    path: ContentPath,
}
```

And `specs/015-redirects/spec.md:168` (`READ`) explicitly states: *"A file deleted and later added again at the same path is the same item."* Once Features 46, 50, 62, and 70 attach revision history, Atom/RSS `<id>` URIs, comments, proposals, and imported WordPress post IDs to items, renaming + editing a file in one commit orphans its history/comments, while creating a new post at an old deleted path hijacks the deleted post's comments and feed GUID (`INFERRED`).

### 1.2 `ObjectId` and `CommitId` hardcode 20-byte SHA-1 (`[u8; 20]`) ahead of Git 3.0's Spring 2027 SHA-256 transition
`ObjectId` rejects anything except 40 hex chars / 20 bytes (`READ`: [crates/domain/src/repository/id.rs](../../crates/domain/src/repository/id.rs), `L9-L12`, `L27-L31`):

```rust
// crates/domain/src/repository/id.rs:9-12, 27-28
pub struct ObjectId {
    bytes: [u8; 20],
    hex: String,
}
...
        let well_formed = value.len() == 40
```

And `adapter-git` (`branches.rs:20-21`, `changes.rs:90`, `verify.rs:89`, `tree.rs:81`, `READ`) copies `gix::ObjectId::as_bytes()` into `[0; 20]` via `copy_from_slice` (which would panic on 32-byte SHA-256 digests if `gix`'s `sha256` feature were enabled). With Git 3.0 scheduled for Spring 2027 defaulting new repositories to SHA-256 (`READ` external research), baking fixed 20-byte/40-char commit columns into `adapter-ops` SQLite migrations and admin write workflows would lock in costly debt (`INFERRED`).

### 1.3 Author bylines expose raw policy login handles and force guest/imported WordPress authors to become policy identities
`application/src/themes/facts.rs:458` (`("author", text(details.author.as_str()))`, `READ`) exposes the policy `IdentityName` handle directly as the public byline, and content validation requires `author` to exist as an admin/policy identity (`READ`). Importing a 10-year WordPress blog with 40 historical/guest contributors (`Feature 70`) should **not** require creating 40 administrative security principals in `policy/identities.toml` (`INFERRED`).

### 1.4 Code-less themes & declarative component plugins still require a dummy Wasm binary (`TD-65`)
Standalone themes and simple component/shortcode plugins that need zero custom procedural code must currently compile and ship a `.wasm` binary (and pull in Rust/Node.js toolchains), even though child themes (`Feature 33`, `AD-136`) already work without `module.wasm` (`READ`).

### 1.5 `StartPorts` (11 generics) and `ServedSite` (10 generics) face combinatorial explosion in Phases 3–6
`StartPorts` already takes 11 type parameters (`READ`: [crates/application/src/serving/start.rs](../../crates/application/src/serving/start.rs), `L51`):

```rust
// crates/application/src/serving/start.rs:51
pub struct StartPorts<'a, R, S, F, E, P, K, W, X, I, M, Y> {
```

Adding `OperationalStore`, `ExtensionDataStore`, `ProposalQueue`, `ModelGateway`, and `GitWriter` in Phases 3–5 will push core signatures to 15–18 type parameters (`INFERRED`).

---

## 2. Real-World Impact

- **Prevents Costly Post-v0.1 Schema & Content Breaking Changes**: Fixing identity, Git object hash representation, author separation, optional `module.wasm`, and port bundling *before* Phase 3/4 keeps future migrations clean and backward-compatible (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Add an optional/auto-assigned immutable `id` (UUIDv7 or ULID) in front matter alongside `ContentPath`** (`crates/domain/src/content`, `crates/application/src/content`, `crates/adapter-index`):
   - Support an explicit immutable `id: <uuid>` front-matter field (auto-generated by `whisper admin` and `whisper import`, optional for hand-written Markdown where `(kind, path)` remains the fallback when omitted, and enforced unique across the site).
   - Key automatic slug/move redirects (`Feature 15`), revisions (`Feature 50`), operational comment threads (`Feature 62`), and legacy WordPress post-ID mappings (`Feature 70`) on this durable `ItemUuid` whenever present, while preserving existing Atom/RSS `<id>` stability on upgrade.
2. **Make `ObjectId` and `CommitId` hash-algorithm-aware (`Sha1([u8; 20])` | `Sha256([u8; 32])`)** (`crates/domain/src/repository/id.rs`, `crates/adapter-git`):
   - Represent `ObjectId` as an enum supporting both 20-byte SHA-1 (40 lowercase hex chars) and 32-byte SHA-256 (64 lowercase hex chars) without heap-allocating `hex: String` on every ID (format on demand or stack buffer — actually *saving* 24 bytes of heap allocation per `ObjectId`!).
   - Replace unchecked 20-byte `copy_from_slice` in `adapter-git` with length-checked conversion from `gix::oid`, and emit an explicit, actionable `GitError::UnsupportedObjectFormat` on SHA-256 repositories until `gix` SHA-256 support is enabled end-to-end.
3. **Decouple public Author Profiles from `policy/identities.toml`** (`crates/domain/src/content`, `crates/application/src/themes/facts.rs`):
   - Allow sites to define author profiles (slug, display name, bio, avatar/media reference, optional linked `AdminIdentity`) in versioned site data/content (`authors/` or `site.toml`), exposing rich author display names/profiles to themes and feeds while keeping `own = true` Cedar commit checks tied strictly to the linked `AdminIdentity`.
4. **Allow code-less standalone themes & declarative component plugins (`TD-65`)** (`crates/domain/src/extension`, `crates/application/src/extensions`):
   - Make `module.wasm` optional in standalone theme packages (defaulting to the standard template hierarchy already implemented for child themes) and in component-only plugin packages.
5. **Bundle application ports via an associated-type `ServerPorts` trait** (`crates/application/src/serving/{start,answer}.rs`):
   - Introduce `pub trait RuntimePorts { type Repositories: SiteRepositories; type Verifier: SignatureVerifier; ... }` so `StartPorts<'a, P: RuntimePorts>` and `ServedSite<P: RuntimePorts>` take **1** type parameter instead of 11 — preserving **100% static dispatch and zero `dyn`** under Constitution Principle II.1!

---

## 4. Verification & Contract Tests

1. **Move + edit durable `ItemUuid` test**: rename `content/posts/old-name.md` → `content/posts/new-name.md` while rewriting 90% of its body in the same commit; assert automatic redirect and item identity follow the front-matter `id`, and creating a brand-new post at `old-name.md` with a new `id` does not alias the moved post.
2. **SHA-1 & SHA-256 `ObjectId` round-trip property tests** (`crates/domain/tests/`): verify 40-hex SHA-1 and 64-hex SHA-256 IDs parse, format, compare, and serialize losslessly without panicking.
3. **Guest/imported author byline test & code-less theme package test**: render a post attributed to a non-admin imported author profile (displaying `"Jane Doe"` rather than `"jane"`) using a standalone signed theme package containing templates and assets with no `module.wasm`.
