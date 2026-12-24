# Quickstart: Validating Extension Configuration

Needs the tools of the repository, and for AssemblyScript Node.js, as in `docs/guide/extensions.md`.

1. **Rules**: `cargo nextest run -p domain -p application -E 'test(setting)'`. Every type, rule, limit, place, and which value applies; the cases of custom fields against both.
2. **Ports**: `cargo nextest run -p testkit -p adapter-sandbox -p adapter-templates -p adapter-toolchain -p adapter-config`. Reading in every phase, the filter `css` in every place, both kinds of projects, and test files.
3. **Whole server**: `cargo nextest run -p whisper -E 'test(settings_)'`. Files, environments, merging branches, signers, grants, reports, themes, a hostile extension, and both SDKs.
4. **Speed, and the million of SC-003**: `cargo nextest run -p whisper -p adapter-config --release --profile timing --test it -E 'test(settings_timing) + test(random_settings)'`.
5. **By hand** (SC-001, SC-008): follow `docs/guide/extensions.md`, *Settings*: add a setting to a new plugin, build, test, and install it. Copy the lines that the install shows into `settings/<publisher>/<name>/settings.toml`, grant `read-settings`, and run `whisper validate`. Write `days = "fourteen"`: it names the line and what is expected. Commit it anyway and start: the site is served without the plugin, and the log names the setting but not `fourteen`. Use a `WHISPER_SETTINGS` of your own.
