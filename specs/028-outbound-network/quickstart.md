# Quickstart: Validating the Outbound Network Capability

Needs the tools of the repository, and for AssemblyScript Node.js, as in `docs/guide/extensions.md`.

1. **Rules**: `cargo nextest run -p domain -p application -E 'test(service) + test(outbound)'`. Every limit, header, range of addresses, kind of failure, pause, repeat, and share, without waiting.
2. **Ports**: `cargo nextest run -p testkit -p adapter-outbound -p adapter-acme -p adapter-sandbox -p adapter-http -p adapter-toolchain`. The suites `service_caller` and `handler_place`, and services that are slow, endless, cut off, with a wrong certificate, or with internal addresses; and proxies that tunnel, ask for a password, refuse, are silent, or are not there, also for automatic certificates.
3. **Whole server**: `cargo nextest run -p whisper -E 'test(services_)'`. Grants, keys, waiting, quarantine, stopping, reports, and both SDKs.
4. **Speed, and the million of SC-004**: `cargo nextest run -p whisper -p domain --release --profile timing --test it -E 'test(services_timing) + test(random_calls)'`.
5. **By hand** (SC-008): follow `docs/guide/extensions.md`, *Calling services*, with the network switched off: new plugin, declare the service, build, test. Then grant it with `internal = true, encrypted = false` for a listener on this machine (`nc -l 8025`), start `whisper serve`, and ask the endpoint: the listener shows the call with its key. Leave out the grant and start again: nothing arrives, and the log names the host.
