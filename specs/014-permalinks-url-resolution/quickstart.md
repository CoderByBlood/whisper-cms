# Quickstart: Permalinks and URL Resolution

Validation scenarios that show the feature working end to end. The contracts are in
[contracts/](contracts/); the types in [data-model.md](data-model.md).

## Prerequisites

A built `whisper` (`cargo build -p whisper`), and a site made with `whisper init`, with an admin
`ana` in its policy, committed and pulled as in specs/010-content-index/quickstart.md.

## 1. Item addresses (US1)

1. Commit `content/posts/hello-world.md` dated 2026-12-17 in the site's zone, pages `about` and
   `about/team` (parent `about`), and a dated type `recipes` with an item `soup`. Rebuild.
2. `whisper content list`: `/2026/12/17/hello-world/`, `/about/`, `/about/team/`,
   `/recipes/soup/`, each under the base address.
3. Set `permalinks.posts = "/{category}/{slug}/"`, file the post under `guides/rust`, commit,
   rebuild: `/guides/rust/hello-world/`.
4. Set `permalinks.posts = "/{year}/{title}/"`: `whisper validate` reports `bad-structure`.
5. Set `base_address = "https://example.com/blog/"`: every address is under `/blog/`.

## 2. Resolution (US2)

1. `whisper address resolve /2026/12/17/hello-world/ --at 2026-12-18`: `found`, the post.
2. The same `--at 2026-12-16`, or for a draft or a page below a draft: `not found`.
3. `/2026/12/17/Hello-World`, `/2026/12/17/hello-world` (no `/`), and a decomposed `é` in a slug:
   `redirect` to the canonical address.
4. `/../etc/`, `//x/`, `/a%2Fb/`, and a 3,000-byte path: `not found`.
5. `?x=1#y` after an address: the same answer as without.

## 3. Collisions (US3)

1. A page `about` and a type `about-us` with base `about`: `address-collision` at both files.
2. A page `author`, a page `page/2`, or with `posts = "/{year}/{slug}/"` a post with slug `12`:
   `reserved-address`.
3. Pages `Café` and `café` in other folders: `address-collision`.

## 4. Archives and listings (US4)

1. `/category/guides/rust/`, `/tag/release/`, `/for/beginners/` (taxonomy `audience`, base `for`):
   `found`, the term; an unknown term: `not found`.
2. `/2026/`, `/2026/12/`, `/2026/12/17/`: `found` while a post of that period is visible;
   `/2025/`: `not found`.
3. `/author/ana/`: `found`; an admin with no visible post: `not found`.
4. 25 visible posts: `/page/2/` and `/page/3/` `found`, `/page/4/` `not found`, `/page/1/`
   `redirect` to `/`.
5. `/recipes/` and `/recipes/2026/`: the recipes listing and its year archive.

## 5. Command line (US5)

1. `whisper address resolve … --format json` validates against
   `docs/schemas/address-resolution.schema.json`.
2. Change `permalinks.posts` and commit without rebuilding: `content list` and `address resolve`
   refuse with `other_configuration` (65).

## Gates

`cargo llvm-cov clean --workspace && cargo xtask check` on macOS, the Linux container gate,
Windows-target clippy, `cargo make check-diagrams`, and the release timing tests
(`cargo test --release -p whisper --test it index_timing`).
