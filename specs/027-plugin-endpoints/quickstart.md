# Quickstart: Validating Plugin Endpoints

Needs the tools of the repository, and for AssemblyScript Node.js, as in `docs/guide/extensions.md`.

1. **Rules**: `cargo nextest run -p domain -p application -E 'test(endpoint) + test(proof)'`. Every list, limit, overlap, form, and reason.
2. **Ports**: `cargo nextest run -p testkit -p adapter-sandbox -p adapter-toolchain -p adapter-http`. The extended suites, messages in pieces, slow, too large, and without room, over HTTP/1.1 and HTTP/2.
3. **Whole server**: `cargo nextest run -p whisper -E 'test(endpoints_)'`. Order of events, grants, secrets, proofs, quarantine, reports, and both SDKs.
4. **Speed, and the millions of SC-004 and SC-010**: `cargo nextest run -p whisper -p domain --release --profile timing --test it -E 'test(endpoints_timing) + test(random_answers) + test(random_proofs)'`.
5. **By hand**, following the documentation (SC-008): make a plugin with `whisper extension new`, declare the endpoint of `docs/guide/extensions.md`, build, test, seal, and install it, grant `serve-endpoints`, commit, and store its secret with the command that `whisper serve` shows. Send the documentation's signed message with `curl`: 200. Change one byte: 401. Leave out the grant and start again: 404.
