# WhisperCMS Change Log

## Unreleased

- `whisper init <DIR>` creates a site: an empty Git repository on branch `main` holding a
  commented `site.toml`, and a local instance settings file.
- `whisper validate` checks the local instance settings and the site configuration, reports every
  problem with its file, line, and column (human-readable or JSON), and prints the configuration
  fingerprint. Invalid configuration exits with status 78; `init` exits with 73 when it cannot
  create the site.
- The configuration files are documented in `docs/configuration.md`.
- Identities, roles, and policy: every privileged action is taken by an admin, system, or
  extension identity and allowed only by the site's policy, kept in `policy/` in the site
  repository. Roles are written in TOML, and Cedar policies may be added for what roles cannot
  express; Cedar decides every question. The default roles match WordPress's Administrator,
  Editor, Author, and Contributor.
- `whisper init` requires `--admin <NAME>`, the site's first administrator, and writes the
  default policy.
- `whisper policy validate` checks the policy and prints its fingerprint; `whisper validate`
  checks it too, after the configuration.
- The policy files are documented in `docs/policy.md`.
- Secrets store: each instance keeps credentials, per environment, in one encrypted file in
  `secrets/` in its site directory, never in Git. Its protection key comes from the platform's
  credential store (Keychain, Credential Manager, or the Linux Secret Service), a key file, or the
  `WHISPER_SECRETS_KEY` variable, as the new `[secrets]` instance settings choose. Only trusted
  core components read values, and extensions can never reach them.
- `whisper secret set`, `list`, `remove`, `rekey`, and `new-key` manage the store. No command
  takes a value as an argument or prints one. A wrong protection key exits with the new status 77.
- The secrets store is documented in `docs/secrets.md`.

## v0.0.1

- Initial Version
