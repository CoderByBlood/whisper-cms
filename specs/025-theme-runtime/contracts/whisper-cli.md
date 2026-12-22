# Contract: Commands

| Command | Change |
|---------|--------|
| `whisper validate` | checks `site.theme`, `route-taken`, and `assets-taken`; notice `theme-not-chosen` |
| `whisper serve` | human: a line `theme       acme/plain 1.0.0; routes 9; assets 12`, `theme       none; the built-in pages are shown`, or `theme       acme/plain, not loaded; the built-in pages are shown`. JSON: `theme` with `id`, `version`, `state` (`active`, `none`, `not-loaded`), and `routes`. Other themes are in `extensions.installed` (`id`, `version`, `package`), and as `acme/gallery 1.2.0 (theme, not used)`. Warnings: the named theme is not loaded, and routes with one fixed address that content or a redirect has. Routes with named segments are compared by `whisper validate` only |
| `whisper extension validate`, `install` | list the routes, each with its method; JSON `extension.routes`, empty for a plugin; the new problems of data-model.md |
| `whisper extension new --kind theme` | makes a theme project with a handler and a template for every page kind, and light and dark modes as FR-027 says; `plugin` is the default. JSON `kind` |
| `whisper extension build` | builds either kind; a theme's `templates/` and `assets/` are copied into the package folder, which then holds exactly those of the project. JSON `presentation_files` and `manifest.routes`. A route that is refused, or two that overlap, stop the build with the reason `refused` |
| `whisper extension test` | runs either kind; for a theme each step also reports `route`, `status`, `headers`, `template`, and `redirect`; JSON steps have `send: "get"`, `get`, and `answer`. A test's site with problems is refused with the reason `invalid-site`, exit 65, and the problems in `files` |
| `whisper init` | the starter `site.toml` has `# theme = "publisher/name"` with a comment |

Exit statuses do not change. `docs/schemas/{serve,extension-*,validate}.schema.json` gain the fields.
