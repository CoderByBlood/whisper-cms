# WhisperCMS documentation

## For people who run, write, or extend a site

Start with [Using WhisperCMS](guide/usage.md).

| Guide | What it covers |
| ----- | -------------- |
| [Usage](guide/usage.md) | The `whisper` commands, from creating a site to serving it. |
| [Configuration](guide/configuration.md) | The site configuration and the settings of each machine. |
| [Content](guide/content.md) | Posts, pages, custom content types, fields, and taxonomies. |
| [Components](guide/components.md) | Components and patterns in the text of posts: using them, offering them in a plugin, and showing them in a theme. |
| [Live content](guide/live-content.md) | What a running server takes up without a restart, what it does with a change that fails, and how the host of your repository tells it of new commits. |
| [HTTPS](guide/https.md) | Certificates, and how the server encrypts. |
| [Secrets](guide/secrets.md) | The encrypted store for tokens and keys. |
| [Policy](guide/policy.md) | Identities, roles, and what each may do. |
| [Extensions](guide/extensions.md) | Installing, writing, and testing plugins. |
| [The default theme](guide/default-theme.md) | A new site, a page at its front, and the theme that comes with WhisperCMS. |
| [Menus](guide/menus.md) | Making menus for a site, and showing them in a theme. |
| [Media](guide/media.md) | Pictures, galleries, and files to download, from the site or a service; showing them in a theme, and connecting a service with a plugin. |
| [Sitemap, crawlers, and icon](guide/discovery.md) | What search engines and browsers ask for: the sitemap, `robots.txt`, keeping a site out of search results, and the icon; filtering the sitemap with a plugin. |
| [Widgets](guide/widgets.md) | Placing widgets beside the content, showing them in a theme, and offering them in a plugin. |
| [Child themes](guide/child-themes.md) | Changing some parts of another theme, without code. |
| [Themes](guide/themes.md) | Writing and testing a theme. |
| [Templates](guide/templates.md) | The language of a theme's templates. |

[`schemas/`](schemas) has the JSON Schemas of what the commands print.

## For people who work on WhisperCMS

| Document | What it covers |
| -------- | -------------- |
| [Features](features.md) | The roadmap, in order, with the status of each feature. |
| [Change log](changelog.md) | What changed, for users. |
| [Engineering standards](contributing/engineering-standards.md) | Tools, lints, dependencies, and CI. |
| [Observability](contributing/observability.md) | How code reports errors, logs, and metrics. |
| [Architecture](arc42/README.md) | The arc42 documentation, with the C4 model in `workspace.dsl`. |

`flows/` has the sources of the runtime flow diagrams. `diagrams/` is generated: never edit it by hand.
