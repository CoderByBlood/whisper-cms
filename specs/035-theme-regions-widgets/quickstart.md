# Quickstart: Validating Theme Regions and Widgets

1. **Rules**: `cargo nextest run -p domain -E 'test(widget) + test(region)'`. Every row of the [data model](data-model.md), and properties.
2. **Site, checks, plugins**: `cargo nextest run -p application -p adapter-config -p adapter-cache -p testkit -E 'test(widget) + test(region) + test(rendered) + test(conform)'`. Every row of [configuration](contracts/configuration.md) and [host-interface](contracts/host-interface.md).
3. **Whole server and commands**: `cargo nextest run -p whisper -E 'test(widget) + test(region)'`. Hidden items byte for byte on every page kind, a scheduled post at its moment, every link followed, built-in pages, a changed theme and back, plugins in every combination, both SDKs, `whisper region show`.
4. **The guide's example**: `cargo nextest run -p whisper -E 'test(widgets_docs)'`.
5. **Accessibility**: `cargo xtask check --only accessibility`. Every page kind with one widget of each kind, light and dark, 320 and 1,280 pixels, and by keyboard.
6. **10,000 random sites** (SC-003) **and speed** (SC-006): `cargo nextest run --profile timing --release --workspace --test it --locked --no-capture -E 'test(random_regions_timing) + test(regions_timing)'`.
7. **By hand** (SC-001): somebody who has never placed a widget of WhisperCMS places three in the sidebar, by the guide alone. Take the time; under 10 minutes.
8. **Signature**: the project's owner signs the default theme again, with the command that `cargo xtask default-theme build` prints.

Steps 7 and 8 need people. What was not done is said when the feature is finished.
