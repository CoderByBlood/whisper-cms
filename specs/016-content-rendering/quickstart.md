# Quickstart: Content Rendering Pipeline

Proves the feature end to end. Contracts: [library-api.md](contracts/library-api.md),
[whisper-cli.md](contracts/whisper-cli.md).

**Prerequisites**: a release build of `whisper`, and a site made by `whisper init` with signed
commits, pulled and indexed, as in specs/015-redirects/quickstart.md.

## 1. Markdown (US1, US4)

Commit a post with each construct of User Story 1, two headings `Example`, and
`## Überblick & Ziele`. `whisper content render posts/<name>` prints each as its element, with the
anchors `example`, `example-1`, and `überblick-ziele`. An empty body prints nothing.

## 2. Safety (US2)

1. Commit a post with `<script>`, `onclick`, a `javascript:` link, and `Vec<String>` in plain text:
   `whisper validate` reports each at its line and column.
2. Use `<details>` and `<kbd>`: no problem, and both are printed.
3. Permit `iframe = ["src"]` in `site.toml`: a frame from `https://` has no problem; one with
   `srcdoc` still has. Permit `script`: `site.toml` is refused.

## 3. Links (US3)

1. Link a post to `../pages/about.md#team` and an image to `../../media/2026/soup.jpg`: both lead to
   their addresses, also with a base address of `https://example.com/blog/`.
2. Change the slug of `about` and rebuild: the link follows.
3. Make `about` a draft: the link's text remains, without a link.
4. Link to a file that does not exist, to `photo.jpg`, and to `../../site.toml`: each is reported.

## 4. The command (US5)

The JSON of `whisper content render` validates against `docs/schemas/content-render.schema.json`. An
item that does not exist exits with 65.

## Gates

`cargo llvm-cov clean --workspace && cargo xtask check`, which includes the timing tests of research
R11, and `cargo make check-diagrams`.
