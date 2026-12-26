# Quickstart: Validating Navigation Menus

1. **Rules**: `cargo nextest run -p domain -E 'test(menu)'`. Every row of the [data model](data-model.md), and properties.
2. **Site, checks, plugins**: `cargo nextest run -p application -p adapter-config -p adapter-cache -p adapter-templates -p testkit -E 'test(menu) + test(template_engine) + test(rendered_items)'`. Every row of [configuration](contracts/configuration.md) and [host-interface](contracts/host-interface.md).
3. **Whole server and commands**: `cargo nextest run -p whisper -E 'test(menu)'`. Hidden targets byte for byte on every page kind, a scheduled target at its moment, changed addresses, built-in pages, plugins in every combination, both SDKs, `whisper menu show`.
4. **The guide's example**: `cargo nextest run -p whisper -E 'test(menus_docs)'`.
5. **Accessibility**: `cargo xtask check --only accessibility`. Every page kind with menus of three levels, light and dark, 320 and 1,280 pixels, and by keyboard.
6. **10,000 random menus** (SC-004) **and speed** (SC-007): `cargo nextest run --profile timing --release --workspace --test it --locked --no-capture -E 'test(random_menus_timing) + test(menus_timing)'`.
7. **By hand** (SC-001): somebody who has never seen a menu of WhisperCMS makes one of five entries, two of them below another, by the guide alone. Take the time; under 10 minutes.
8. **Signature**: the project's owner signs the default theme again, with the command that `cargo xtask default-theme build` prints.

Steps 7 and 8 need people. What was not done is said when the feature is finished.
