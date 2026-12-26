# Quickstart: Validating Child Themes

1. **Rules**: `cargo nextest run -p domain -E 'test(inheritance)'`. Every row of the [data model](data-model.md).
2. **Pair**: `cargo nextest run -p application -p adapter-templates -p testkit -E 'test(child_theme) + test(template_engine)'`. Every row of [configuration](contracts/configuration.md), `parent:`, settings in each layer, installing in each order.
3. **Whole server and commands**: `cargo nextest run -p whisper -E 'test(child_theme)'`. An empty child against its parent, byte for byte, for every page kind; every way a parent can be unusable; quarantine; the commands of [whisper-cli](contracts/whisper-cli.md), with a `PATH` that has no compiler.
4. **The guide's example**: `cargo nextest run -p whisper -E 'test(child_theme_docs)'`. Footer, colours, and one category, as the guide says.
5. **10,000 random pairs** (SC-004) **and speed** (SC-005): `cargo nextest run --profile timing --release --workspace --test it --locked -E 'test(random_inheritance_timing) + test(child_theme_timing)'`.
6. **By hand** (SC-001): somebody who knows HTML and no programming language changes the footer of a site with the default theme, by the guide alone. Take the time; under 10 minutes.
7. **Signature**: the project's owner signs the default theme again, with the command that `cargo xtask default-theme build` prints.

Steps 6 and 7 need people. What was not done is said when the feature is finished.
