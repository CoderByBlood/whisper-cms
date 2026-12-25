# Quickstart: Taxonomies

Validation scenarios that show the feature working end to end. The contracts are in
[contracts/](contracts/); the types in [data-model.md](data-model.md).

## Prerequisites

A built `whisper` (`cargo build -p whisper`), and a site made with `whisper init`, with an admin
`ana` in its policy, committed and pulled as in specs/010-content-index/quickstart.md.

## 1. Categories and tags (US1)

1. Add `content/taxonomies/categories.toml` defining `guides` and `guides/rust`, and a post with
   `categories = ["rust"]` and `tags = ["release"]`. Commit.
2. `whisper validate` reports no problem. `whisper rebuild-index` reports the terms.
3. Change the post to `categories = ["guide"]`: `validate` reports `unknown-term` at the field, with
   `did you mean \`guides\`?`.
4. Remove the definition of `guides`: `validate` reports `missing-parent` at the `path` of
   `guides/rust`.

## 2. Archives (US2)

1. Add a draft, a private post, and a post scheduled for 2027-01-01 in `guides/rust`; commit,
   pull, rebuild.
2. `whisper taxonomy list --at 2026-12-31`: `guides` counts every post, visible ones exclude the
   three; `--at 2027-01-01`: the scheduled post is visible, in `guides` too.
3. `cargo test -p testkit --test it index_conformance` checks archives and paging on the fake and
   `cargo test -p adapter-index` on the real index.

## 3. Custom taxonomies (US3)

1. In `site.toml`, declare `[taxonomies.audience]` for posts and pages; give a page
   `audience = ["beginners"]`. Validate: valid; rebuild; `taxonomy list` shows the page.
2. Declare `[taxonomies.tags]`: `reserved-name`. Declare `audience` for posts only: the page's field
   is `wrong-kind`.

## 4. Filters (US4)

`cargo test -p application --test it visibility` covers filters over the fake; the conformance
suite checks them on `SiteIndex`. `cargo test -p whisper --release --test it index_timing`
times archives and filters on 10,000 posts with 500 terms (SC-002, SC-003).

## 5. Listing (US5)

`whisper taxonomy list --format json` prints every taxonomy and term. After changing
`site.default_category` without rebuilding, it refuses with `other_taxonomies` (65).

## Gates

`cargo llvm-cov clean --workspace && cargo xtask check`, the Linux container gate, and clippy for the
Windows target, as in feature 11.
