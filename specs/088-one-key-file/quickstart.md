# Quickstart: One key file for secrets

With a site made by `whisper init`, and `HOME` (Windows: `LOCALAPPDATA`) set to an empty folder:

1. `printf value | whisper secret set git.remote.token --environment production` names the key file. `ls -l` shows `-rw-------`.
2. Rename the site's folder and run `whisper secret list` with the new `--site-dir`: the secret is there.
3. `whisper secret rekey`, then `whisper secret list`: still there, and one key file.
4. Move the key file away: `whisper secret list` ends with 69 and names the path.
5. Put `key = "platform"` into the settings: 78, with what to do.
6. Start ten `whisper secret set` with ten names at once in a new site: ten secrets, one key file.
7. `cargo xtask check --only deny audit`: both pass, without an exemption.
8. On Linux, without `DBUS_SESSION_BUS_ADDRESS`: `cargo nextest run -p adapter-secrets` passes.
