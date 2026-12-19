# Quickstart: Redirects

Validation scenarios that show the feature working end to end. The contracts are in
[contracts/](contracts/); the types in [data-model.md](data-model.md).

## Prerequisites

A built `whisper`, and a site as in specs/014-permalinks-url-resolution/quickstart.md, with a
published post `hello` dated 2026-12-17, pages `about` and `about/team`, and a category `rust`.
After each commit: `whisper pull`, then `whisper rebuild-index`.

## 1. Changed addresses (US1)

1. Give the post the slug `hello-world`: `/2026/12/17/hello/` is an automatic redirect to
   `/2026/12/17/hello-world/`. Change it again: both old addresses lead straight to the newest.
2. Change the slug of `about` to `company`: `/about/` and `/about/team/` redirect.
3. Set `permalinks.posts = "/{slug}/"` and `category_base = "topics"`: the post's three old
   addresses and `/category/rust/` redirect.
4. `git mv` a post without changing its body: it redirects. Change the body too: it does not.
5. Rename a draft that was never published: its old address is `not found`.
6. Make the post a draft: its old addresses are `not found`.
7. Delete the index and rebuild: `whisper redirect list --format json` gives the same redirects.

## 2. Declared redirects (US2)

Declare the redirects of contracts/whisper-cli.md. Exact, temporary, `below`, and `https://` ones
resolve as it shows, whatever the capitals of the request.

## 3. Mistakes (US3)

`whisper validate` reports each row of the table in contracts/whisper-cli.md, and nothing for the
site of section 2.

## 4. Listing (US4)

`whisper redirect list` shows both kinds; its JSON validates against
`docs/schemas/redirect-list.schema.json`. Set `permalinks.automatic_redirects = false`: only the
declared ones remain.

## Gates

`cargo llvm-cov clean --workspace && cargo xtask check`, which includes the timing tests of
research R10, and `cargo make check-diagrams`.
