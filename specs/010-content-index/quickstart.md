# Quickstart: Content Ingestion and Index

Validation scenarios that prove the feature end to end. Commands assume a built `whisper` and a
site created and pulled as in `docs/guide/usage.md`.

## 1. Build the index (US1)

1. Add three posts and two pages under `content/`, commit them signed, and run `whisper pull`.
2. Run `whisper rebuild-index`.
   **Expect**: `indexed 3 posts and 2 pages from <commit> (schema 1) …`, exit 0, and a folder
   `<site directory>/index` beside `repository/`.
3. Run it again with `--format json`.
   **Expect**: one JSON object with `"outcome": "built"`, the commit, and the counts.

## 2. Refusals leave the index unchanged (FR-016, FR-017)

1. Edit a post without committing; run `whisper rebuild-index`.
   **Expect**: exit 65, "changed: content/posts/…", and the fix.
2. Add an untracked file under `content/`. **Expect**: exit 65, "added: …".
3. Commit a post with an unknown field and pull it. **Expect**: exit 78 with the report of
   `whisper validate`; the previous index still answers queries (scenario 4 shows it).
4. Run a rebuild while another is running. **Expect**: exit 75, "being rebuilt".

## 3. Queries (US2)

Run `cargo test -p application --test it index_queries::` and
`cargo test -p adapter-index --test it conformance::`: every FR-007 query is checked against the fake
and against the index.

## 4. Equivalence and interruption (US3, merge gate)

Run `cargo test -p whisper --test it index_equivalence::`.
**Expect**: every starting state (none, older commit, other schema, damaged file, deleted folder,
other insertion orders) gives a snapshot equal to the fresh build. The interruption test kills a
rebuild at several points; each time the index equals the old or the new build.

## 5. Performance (SC-001, SC-002)

Run `cargo test --release -p whisper --test it index_timing::`.
**Expect**: 10,000 posts of 10 KB rebuilt in under 60 s; lookups under 10 ms each.

## 6. Whole gate

`cargo llvm-cov clean --workspace && cargo xtask check`: 12 passed, Miri N/A.
