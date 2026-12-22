# Quickstart: Validating Plugin Events

Needs the tools of the repository, and for AssemblyScript Node.js, as in `docs/guide/extensions.md`.

1. **Rules**: `cargo nextest run -p domain -p application -E 'test(plugin_event) + test(matching) + test(emitting)'`. Every type, refusal, mismatch, part, and order.
2. **Ports**: `cargo nextest run -p testkit -p adapter-sandbox -p adapter-toolchain`. The extended suites on fakes and adapters.
3. **Whole server**: `cargo nextest run -p whisper -E 'test(plugin_events_)'`. Order, one level, budgets, grants, mismatches, proposals of subscribers, and all four pairs of SDK languages.
4. **Speed and the million emissions of SC-005**: `cargo nextest run -p whisper -p application --release --profile timing --test it -E 'test(plugin_events_timing) + test(random_emissions)'`.
5. **By hand**, following the documentation (SC-008): make two plugins with `whisper extension new`, let one emit in `content.resolved` and the other log and propose a notice; build, test, seal, and install both; grant `emit-events`, `observe-requests`, and `propose-responses`; commit; run `whisper serve --development`. `curl -si` of a post shows the notice, and in `X-Whisper-Handlers` the subscriber with the event's full name. Remove a value from the emitter, build and install it again: `whisper validate` names both plugins and the value.
