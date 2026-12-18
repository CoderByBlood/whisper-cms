# Quickstart: Custom Content Types and Fields

Validation scenarios that show the feature working end to end. The contracts are in
[contracts/](contracts/); the types in [data-model.md](data-model.md).

## Prerequisites

A built `whisper` (`cargo build -p whisper`), and a site made with `whisper init`, with an admin
`ana` in its policy, committed and pulled as in specs/010-content-index/quickstart.md.

## 1. A custom type (US1)

1. Declare `[types.recipes]` (dated) and `[types.docs]` (hierarchical) in `site.toml`; add
   `content/recipes/2026/soup.md` and `content/docs/install.md`, `content/docs/install/linux.md`
   with `parent = "install"`. Commit.
2. `whisper validate`: no problem. `whisper rebuild-index`: reports 1 recipe and 2 docs.
3. Add `content/events/a.md`: `unexpected-file`, help naming `[types.events]`.
4. Declare `[types.taxonomies]`: `reserved-name`.

## 2. Fields (US2)

1. Declare `servings` (integer 1–50, required) and `cuisine` (choice) for recipes; give the soup
   `[fields]` with `servings = 4` and `cuisine = "thai"`. Valid.
2. `servings = 0`: `invalid-value`; `servings = "four"`: `wrong-type`; top-level `servings = 4`:
   `unknown-setting` with "move it under `fields`"; leave out `cuisine`: `missing-setting`.
3. The same in YAML front matter gives the same problems.

## 3. The index (US3)

1. Add recipes in every status; rebuild. `whisper content list --type recipes --at 2026-12-31`
   shows which are visible.
2. `cargo test -p testkit --test it index_conformance` and `cargo test -p adapter-index` check
   listings, lookups, fields, and queries against the reference.

## 4. Queries (US4)

`cargo test -p application --test it visibility` covers `Visitors::query` and its refusals over
the fake; the conformance suite checks queries on `RedbIndex`.
`cargo test -p whisper --release --test it index_timing` times listings, lookups, filters, and
sorts on 10,000 items (SC-002) and the rebuild with fields (SC-003).

## 5. Types listing (US5)

`whisper type list --format json` prints every kind and field; the CLI test checks it against
`docs/schemas/content-types.schema.json`. With a broken `site.toml` it exits 78 with the problems.

## Gates

`cargo llvm-cov clean --workspace && cargo xtask check`, the Linux container gate, and clippy for the
Windows target, as in feature 12.
