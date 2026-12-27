# Quickstart: Validating Sitemaps, robots.txt, and Discovery Metadata

1. **Rules**: `cargo nextest run -p domain -E 'test(discovery) + test(crawler) + test(public_environment) + test(plain_text)'`.
2. **Index, markup, sandbox**: `cargo nextest run -p adapter-index -p adapter-markup -p adapter-sandbox -p testkit -E 'test(sitemap) + test(canonical) + test(lookup) + test(conform) + test(suite)'`.
3. **Use cases**: `cargo nextest run -p application -E 'test(discovery) + test(sitemap) + test(reading) + test(icon)'`. SC-001 and SC-013 with a few random sites.
4. **Whole server**: `cargo nextest run -p whisper -E 'test(sitemap) + test(plugin_content) + test(robots) + test(kept_out) + test(canonical) + test(icon)'`. It counts how often files are written and filters asked (SC-010): a thousand requests, a restart, each sort of change.
5. **Accessibility** (SC-009): `cargo xtask check --only accessibility`.
6. **Guide** (SC-014): `cargo nextest run -p whisper -E 'test(discovery_docs)'`, with the SEO plugin in both languages.
7. **Speed and random input** (SC-001 to SC-003, SC-006, SC-011 to SC-013): `cargo nextest run --profile timing --release --workspace --test it --locked --no-capture -E 'test(sitemap_timing) + test(plugin_content_timing) + test(random_sitemap_timing)'`.
8. **By hand** (SC-004): give robots.txt, with the defaults and as in the guide, to a widely used checker, and the sitemap to one for sitemaps.
9. **By hand** (SC-008): somebody who has never done it gives a site an icon, with the guide alone. Take the time; under three minutes. Look at the tab of a browser and at the home screen of a telephone.

Steps 8 and 9 need people. What was not done is said when the feature is finished.
