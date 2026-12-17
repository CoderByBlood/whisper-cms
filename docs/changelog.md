# WhisperCMS Change Log

## Unreleased

- `whisper init <DIR>` creates a site: an empty Git repository on branch `main` holding a
  commented `site.toml`, and a local instance settings file.
- `whisper validate` checks the local instance settings and the site configuration, reports every
  problem with its file, line, and column (human-readable or JSON), and prints the configuration
  fingerprint. Invalid configuration exits with status 78; `init` exits with 73 when it cannot
  create the site.
- The configuration files are documented in `docs/configuration.md`.

## v0.0.1

- Initial Version
