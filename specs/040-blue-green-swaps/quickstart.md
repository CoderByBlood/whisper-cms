# Quickstart: Checking Blue-Green Swaps

Needs the toolchain of `docs/contributing/engineering-standards.md`. Contracts: [library API](contracts/library-api.md), [operations](contracts/operations.md).

1. **Rules**: `cargo nextest run -p application -E 'test(live) or test(samples) or test(start)'`
2. **Index folders**: `cargo nextest run -p adapter-index`
3. **Exchange of instances**: `cargo nextest run -p adapter-http -E 'test(instance)'`
4. **Whole server**: `cargo nextest run -p whisper -E 'test(swap)'`: each part of the configuration, failures, signers, HTTPS, plugins, reports, stops
5. **Long tests**: `cargo nextest run --profile timing --release -p whisper --test it --locked -E 'test(swap_timing) or test(random_swaps)'`: SC-001 to SC-004, SC-007, SC-008
6. **Cost of a page**: the benchmarks of serving keep their limits (SC-009)
7. **By hand**, with a site of `whisper init` that is served:
   1. Ask for the front page in a loop: `while curl -sf -o /dev/null http://127.0.0.1:8080/; do :; done; echo failed`
   2. Change the title in `site.toml`, commit it signed, and wait a minute. The page has the new title, the loop goes on, and the log has `the new instance serves the site`.
   3. Write `titel` instead of `title`, and commit. The page stays, and the log names file, line, and fix.
   4. Stop the server and start it again. It serves the page as before, and says which commit is not in force.
   5. Correct it, and commit. The page changes.
8. **SC-010**: somebody who does not know the feature gets the log of 7.3 and the guide, and says in two minutes what is wrong and what to do.
