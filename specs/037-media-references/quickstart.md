# Quickstart: Validating Media References and Media Providers

1. **Rules**: `cargo nextest run -p domain -E 'test(media) + test(library)'`. Every row of [the contracts](contracts/configuration.md).
2. **Bodies and files**: `cargo nextest run -p adapter-markup -p adapter-config -p adapter-git -p testkit -E 'test(picture) + test(beginning) + test(conform) + test(suite)'`.
3. **Checks and index**: `cargo nextest run -p application -p adapter-index -E 'test(media) + test(stored)'`. Every code at its place (SC-002).
4. **Whole server and commands**: `cargo nextest run -p whisper -E 'test(media) + test(library) + test(gallery)'`. A provider taken away from 200 items (SC-005); texts on every page, listing, and feed (SC-001); both SDKs.
5. **Accessibility**: `cargo xtask check --only accessibility`. The default theme with a gallery and attachments; and which file a telephone loads (SC-006).
6. **Guide**: `cargo nextest run -p whisper -E 'test(media_docs)'`.
7. **Speed and random input** (SC-003, SC-004, SC-007): `cargo nextest run --profile timing --release --workspace --test it --locked --no-capture -E 'test(media_timing) + test(random_media_timing)'`.
8. **By hand** (SC-009): a developer who knows the SDK writes a provider for a service that addresses pictures by name and width, by the guide alone. Take the time; under an hour.
9. **By hand**: look at a page with photos from a telephone, one of them taken upright, on a telephone and on a large screen.

Steps 8 and 9 need people. What was not done is said when the feature is finished.
