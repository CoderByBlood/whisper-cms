# Quickstart: Validating Live Content Updates

1. **Rules**: `cargo nextest run -p domain -E 'test(notice) + test(proof) + test(content_change)'`.
2. **Index, Git, note**: `cargo nextest run -p adapter-index -p adapter-git -p adapter-ops -p adapter-cache -p testkit -E 'test(update) + test(tidy) + test(remote_heads) + test(time_limit) + test(told) + test(conform) + test(suite)'`.
3. **Use cases**: `cargo nextest run -p application -E 'test(update) + test(live) + test(follow) + test(changes)'`. SC-001 and SC-010 with a few random histories.
4. **Whole server**: `cargo nextest run -p whisper -E 'test(live) + test(notice) + test(content_changed)'`. A server with a shorter minute; commits by hand, `git pull`, and notices as each host signs them; refused, invalid, and configuration; ended at 100 points (SC-005, SC-006, SC-011).
5. **Guide**: `cargo nextest run -p whisper -E 'test(live_docs)'`, with the example plugin in both languages.
6. **Speed and random input** (SC-001 to SC-004, SC-007, SC-008, SC-010): `cargo nextest run --profile timing --release --workspace --test it --locked --no-capture -E 'test(live_timing) + test(random_updates_timing) + test(random_told_timing)'`.
7. **Page cost** (SC-009): `cargo xtask check --only benchmarks`, on Linux.
8. **By hand**: set up a webhook at GitHub, GitLab, and Forgejo with a test repository, press the host's test button, and push a post. It is there within seconds.
9. **By hand** (SC-012): somebody who knows only the guide gets the log for each reason of FR-030 and says what to do, in under two minutes each.

Steps 8 and 9 need people and accounts. What was not done is said when the feature is finished.
