# Quickstart: Validating Feeds

1. **Rules**: `cargo nextest run -p domain -E 'test(feed)'`. Endings of addresses, identities, elements, whole addresses.
2. **Which entries**: `cargo nextest run -p application -E 'test(feed)'`. Order, items without a date, hidden items, sizes, conditions.
3. **Port and templates**: `cargo nextest run -p testkit -p adapter-markup -p adapter-templates -E 'test(feed) + test(xml)'`.
4. **Whole server**: `cargo nextest run -p whisper -E 'test(feeds_)'`. Addresses of WordPress, settings, themes and plugins in both languages, failures, the podcast example of the guide.
5. **Random sites, answers, and proposals** (SC-004, SC-009) **and speed** (SC-001 to SC-003): `cargo nextest run -p whisper -p adapter-templates -p adapter-markup --release --profile timing --test it -E 'test(feeds_timing) + test(random_feeds_timing)'`.
6. **By hand** (SC-005, SC-006): serve a site and give the address of its front page to three readers, such as NetNewsWire, Thunderbird, and Miniflux. Each finds the feed and shows links and images. Change a title, a slug, a date, a term, and `permalinks.posts`, start again, and refresh: no entry appears twice.
7. **By hand** (SC-011): give the feed of the podcast example, at an address that the internet can reach, to a podcast directory's checker, such as Podbase or Cast Feed Validator.
8. **By hand** (SC-008): somebody who did not write the guide adds a link to the feed of a category to a theme, with the guide alone. Take the time.

Steps 6 to 8 need people and programs outside the tests. What was not done is said when the feature is finished.
