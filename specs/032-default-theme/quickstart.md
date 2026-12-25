# Quickstart: Validating the Default Theme

1. **Names**: `cargo nextest run -p domain -E 'test(hierarchy)'`. The table, other scripts, paths, names that never fit.
2. **Front page**: `cargo nextest run -p application -p testkit -p adapter-index -E 'test(front_page) + test(around)'`. The table of [http](contracts/http.md), hidden pages, former addresses, neighbours.
3. **Whole server and commands**: `cargo nextest run -p whisper -E 'test(default_theme) + test(theme_add) + test(front_page) + test(init)'`. Every page kind, both languages with the same bytes, the package against its source and its signature, every link followed.
4. **Accessibility** (SC-003): `cargo xtask check --only accessibility`, on macOS or Linux. The first run fetches Chromium, later ones do not.
5. **10,000 random sites** (SC-006, SC-008) **and speed** (SC-002): `cargo nextest run -p whisper -p application --release --profile timing --test it -E 'test(default_theme_timing) + test(random_hierarchy_timing)'`.
6. **By hand** (SC-001): somebody who never used WhisperCMS makes a site with `whisper init` and the guide alone. Take the time; under 5 minutes.
7. **By hand** (SC-005): somebody who knows WordPress copies `archive.html` to `category-guides.html` in the starter and changes it. Under 5 minutes, no code.
8. **By hand** (SC-003): the list of the guide with a keyboard, VoiceOver or NVDA, zoom of 400 %, and more contrast. Write down who, when, and with what.
9. **Signature**: the project's owner runs the command that `cargo xtask default-theme build` prints, with their own key. Then step 3 again.

Steps 6 to 9 need people. What was not done is said when the feature is finished.
