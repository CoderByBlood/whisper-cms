# Contract: Commands

| Command | Change |
| ------- | ------ |
| `whisper validate` | The problems and notices of [configuration](configuration.md) |
| `whisper address resolve` | Says `sitemap`, `robots`, or `icon` for these addresses, with where it leads if it does; JSON: the `target` has `"type": "file"` and `"file"`; an old address of WordPress has the `reason` `wordpress`. It answers as in the public environment |
| `whisper serve` | One line at start: `search engines  may list this site`, or `search engines  are asked not to list this site: <reason>`; JSON: `"kept_out"` with the reason `setting` or `environment`, or `null` |
| `whisper extension validate`, `install` | Show what an extension declares for crawlers, and in the list of its events whether it filters the sitemap |
| `whisper init` | The new settings as comments |
| `whisper rebuild-index` | The sitemap is removed with the rest. A running server writes it anew within half a minute, and another one at its next start |

No command runs filters: `whisper extension test` does it with a test's site. Exit codes do not change.
