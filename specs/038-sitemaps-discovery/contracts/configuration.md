# Contract: Configuration, Policy, and Manifest

## `site.toml`

| Setting | Type | Default | Meaning |
| ------- | ---- | ------- | ------- |
| `site.icon` | medium | none | The site's icon: a PNG in `media/`, square, at least 512 pixels wide; or a reference to a library or an `https://` address, which are not checked |
| `discovery.search_engines` | boolean | `true` | `false` asks search engines not to list anything of the site |
| `discovery.public_environment` | string | `production`, or the only one | The environment that search engines may list |
| `sitemap.enabled` | boolean | `true` | Whether there is a sitemap |
| `sitemap.without_types` | array of strings | none | Types whose items and listing are left out, by their folder: `pages` |
| `sitemap.without_taxonomies` | array of strings | none | Taxonomies whose archives are left out |
| `sitemap.authors` | boolean | `true` | Whether archives of authors are in it |
| `robots.disallow`, `robots.allow` | arrays of strings | none | What all crawlers may not, or may, read |
| `robots.crawlers.<name>.disallow`, `.allow` | arrays of strings | none | The same for one crawler, together with the rules for all |

```toml
[robots.crawlers.GPTBot]
disallow = ["/"]
```

## Problems

| Code | When | Help |
| ---- | ---- | ---- |
| `no-public-environment` | Several environments, none is `production`, and no setting | The names, and the line to write |
| `unknown-environment` | `discovery.public_environment` names one that is not there | The names that there are |
| `theme-events` | As today, but for `sitemap.entries` and `sitemap.additions` | The two that a theme may have |
| `invalid-value` | A crawler, a path, or a name that is not valid; or too many | What is allowed |
| `reserved-address` | A redirect from the address of one of these files | Another address, or how to turn the file off |
| `route-taken` | A route of the theme is at the address of one of these files | As today |
| `unknown-media`, `wrong-media` | The icon is missing; or is no PNG, not square, or too small, with the size that it has | What is needed |

## Notices

| Code | When |
| ---- | ---- |
| `robots-elsewhere` | The base address has a path. It gives the `Sitemap:` line for the host's own robots.txt |
| `later-value` | A template asks for a value that only a later host interface has than the theme says it needs, such as `discovery` |
| `discovery-not-used` | A rule of an extension is left out; with the reason |

## Policy

`guide-crawlers` allows: *add addresses to the sitemap, leave addresses out of it, and tell crawlers what not to read, which decides what search engines find*. `read-content` can be granted to plugins as well: *read all published content of the site*.

## The manifest, and the project it is made from

| Key of `[discovery]` | Type | Meaning |
| -------------------- | ---- | ------- |
| `disallow` | array of strings | What no crawler may read, below the home address |
| `crawlers.<name>.disallow` | array of strings | What one may not read; `/` for everything |

Rust: `[package.metadata.whispercms.discovery]`. AssemblyScript: `whispercms.discovery` in `package.json`. The table needs `guide-crawlers`. The filter is not declared: it is in the list of events, which the build writes, as for every event. Both came with host interface 0.3.15.
