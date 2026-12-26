# Quickstart: Validating Content Components

1. **Rules**: `cargo nextest run -p domain -E 'test(component)'`. Every row of [the plain form](contracts/configuration.md#the-plain-form), reading of values, tags of two plugins.
2. **Reading and showing**: `cargo nextest run -p adapter-markup -p testkit -E 'test(component) + test(conform) + test(suite)'`. Every edge case of the spec, and the CommonMark and GitHub suites unchanged (SC-008).
3. **Site, index, plugins**: `cargo nextest run -p application -p adapter-index -E 'test(component) + test(pattern) + test(stored)'`. Every code of [configuration](contracts/configuration.md) with its line and column (SC-004).
4. **Whole server and commands**: `cargo nextest run -p whisper -E 'test(component) + test(pattern)'`. A plugin taken away from 200 items and brought back (SC-003), a pattern in 1,000 items (SC-009), hidden items, forms of themes and children, feeds, search, both SDKs.
5. **The guide's examples**: `cargo nextest run -p whisper -E 'test(components_docs)'`.
6. **A million random bodies** (SC-005) **and speed** (SC-006): `cargo nextest run --profile timing --release --workspace --test it --locked --no-capture -E 'test(random_components_timing) + test(components_timing)'`.
7. **Other tools** (SC-002): show the example site's post in GitHub, Pandoc, and an editor with a preview of Markdown. Every word inside components is there.
8. **By hand** (SC-001): somebody who has never used a component puts one with three values into a post, by the guide alone. Take the time; under 5 minutes.

Steps 7 and 8 need people. What was not done is said when the feature is finished.
