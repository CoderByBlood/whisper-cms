# Quickstart: Extension Sandbox Host

Needs a site made by `whisper init`, `ssh-keygen`, and a tool that translates WebAssembly's text form, such as `wasm-tools parse`.

1. **Make it**: translate the example of [host-interface.md](contracts/host-interface.md) to `hello/module.wasm`. Write `hello/extension.toml` for `acme/hello` with `host_interface = "^0.2"` and `[capabilities.log]` `need = "required"`. Seal and sign it as `docs/guide/extensions.md` says.
2. **See what it requests**: `whisper extension install hello` shows `log`, not granted, and the lines that grant it. The policy is unchanged.
3. **Without the grant**: commit, and start the server: a warning `capability-not-granted`; the site is served; the extension is not loaded.
4. **With it**: add the lines, commit, start: `acme/hello 0.1.0 (plugin) log` in the report, and `Hello from an extension` in the log, with the extension's name.
5. **Optional**: set `need = "optional"`, remove the grant, sign again, start: it is loaded, and the log says that `log` was denied once.
6. **An endless loop**: replace the body of the function with `(loop br 0)`, sign again, start: a warning `failed-start`, out of work; the site is served.

Automatic: `cargo nextest run -p domain -p application -p adapter-wasm -p adapter-sandbox -p whisper`; the timing tests with `cargo nextest run --release --profile timing -p whisper sandbox`.
