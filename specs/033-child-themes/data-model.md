# Data Model: Child Themes

## Domain

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `extension::VersionRange` | a range of semantic versions, at most 128 bytes | Shared by `HostRequirement` and `Parent` |
| `extension::Parent` | `id: ExtensionId`, `versions: VersionRange` | In `Manifest::parent: Option<Parent>`. Themes only. `id` is not the theme's own |
| `extension::Manifest` | and `parent` | With a parent: no `routes`, `events`, `emits`, `listens`, `endpoints`, `services`, `scripts`, `templates.hierarchy`, and no capability but `read-settings` |
| `theme::inheritance::Origin` | `Child` or `Parent` | Whose part it is |
| `theme::inheritance::Merged<K, V>` | each key with its value and `Origin` | The child's value for a key that both have. Pure, total |
| `theme::Assets` | path → version and `Origin` | A theme alone has only its own |
| `theme::Offers` | and `over(parent)` | At most 50 in the result |
| `proposal::AcceptanceRules` | what is said for each rule, `true` or `false`, for pages and for feeds; and `over(parent)` | What nobody says is accepted, as before |
| `setting::Source` | and `Child` | Between `Shared` and `Default` |
| `template::RenderFailure` | and `original: bool` | Whether it is the parent's own, reached by `parent:` |

## Application

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `extensions::CheckedPackage` | as before | `module` absent exactly for a child |
| `themes::Parts` | manifest, sources of templates, assets, the nodes of `[defaults]` | What resolving needs of one package. Kept only for the themes concerned, until they are resolved |
| `themes::ResolvedTheme<T>` | `child: (ExtensionId, ExtensionVersion)`, `code: (ExtensionId, ExtensionVersion)`, compiled templates `T`, assets, routes, offers, acceptance rules, origin of each template, `overrides` and `adds` (paths of the child) | Made once. A theme alone has none |
| `themes::ActiveTheme` | the code's manifest, module, and access; the resolved theme, if it is a child; the values of `settings` for templates | State and quarantine under the name of `code` |
| `themes::NotShown` | as before | A child without a usable parent is `Refused` |
| `themes::Unfit` | child, parent, problems | Why a pair does not fit |

Limits that hold for the result: 2,000 files, 64 MiB, 1,000 templates (with the originals that are used), 50 offers, and the present limit of declared settings.

## Rules of resolving, in order

1. Is the parent there, checked, a theme, not the child itself, without a parent, and of a version in the range?
2. Is the template language the same, and do no two paths differ only in capitals?
3. Merge templates, assets, offers, and acceptance.
4. Read `[defaults]` by the parent's declarations; compare the names of the settings.
5. Check the limits.
6. Compile. Give the notices for the child's files.

Step 1 stops at its first problem. Steps 2 to 6 report every problem.

## States of a child in a site

```text
installed alone ──parent installed, fits──▶ usable ──site.theme──▶ shows the site
      ▲                                       │
      └────── parent deleted or changed ──────┘   server: warning and built-in pages
```
