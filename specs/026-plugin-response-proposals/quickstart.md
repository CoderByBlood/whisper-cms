# Quickstart: Validating Response Proposals

Needs the tools of the repository, and for AssemblyScript Node.js, as in `docs/guide/extensions.md`.

1. **Rules and applying**: `cargo nextest run -p domain -p application -E 'test(proposal)'`. Every refusal, conflict, and place.
2. **Ports**: `cargo nextest run -p testkit -p adapter-markup -p adapter-cache -p adapter-sandbox`. Each conformance suite on its fake and its adapter.
3. **Whole server**: `cargo nextest run -p whisper -E 'test(proposals_)'`. Pages with proposals, a hostile plugin, a refusing theme, order, detours, hidden items, development mode, dry run, and both SDKs with the same pages.
4. **Speed**: `cargo nextest run -p whisper --release --profile timing --test it -E 'test(proposals_timing)'`. SC-001 and SC-002. The million random proposals of SC-003: the same with `-p adapter-markup`.
5. **By hand**, following the documentation (SC-007): make a plugin with `whisper extension new`, let it propose a notice, build, test, seal, and install it, grant `propose-responses`, commit, and run `whisper serve --development`. `curl -si http://127.0.0.1:8080/` shows the notice before `</body>` and the plugin in `X-Whisper-Proposals`.
   With `--dry-run` as well, the headers are the same and the notice is gone. With `body_end = false` in the theme's `[accepts]`, the decision is `discarded`.
