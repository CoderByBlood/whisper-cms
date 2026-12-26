# Data Model: Content Components

## Declared, in `domain::component`

| Type | Fields | Rules |
| ---- | ------ | ----- |
| `ComponentName` | text | 1–32 lowercase letters, digits, and `-`, a letter first |
| `ComponentTag` | text | `publisher-plugin-component`, `_` and `.` as `-`; begins with a letter; not reserved by HTML |
| `Component` | `name`, `description`, `values`, `inside`, `inline`, `form` | At most 32 values, each name once. `inside` and `inline` are `false` if left out |
| `ComponentValue` | `name`, `description`, `type`, `required`, `default`, limits | Rules of settings; not both `required` and `default` |
| `Form` | tree of `Element`, `Text`, `Value`, `Inside`, `Choice` | [Rules](contracts/configuration.md#the-plain-form); at most 4 KiB as written |
| `OfferedComponents` | the components of one plugin | At most 32, each name once |
| `Components` | by tag: extension and component; the tags that two plugins claim; the plugins that are there | What a site has. `digest()` for the index |

## Used

| Type | Where | Fields |
| ---- | ----- | ------ |
| `PatternName` | domain | A slug; its file is `content/patterns/<name>.md` |
| `FoundUse` | application | Tag, attributes, line, column, and whether it has an inside |
| `UseProblem` | application | One of the cases in [configuration](contracts/configuration.md#problems-of-uses), its line and column, what is allowed, and the nearest name |
| `KeptUse` | domain | Tag, values as shown, byte range of the whole, byte range of the inside if any. Ranges are within the HTML, on its character boundaries, and either apart or one inside the inside of another |
| `RenderedContent` | domain | As before, and `uses: Vec<KeptUse>` in the order of their beginnings |

## Changed

| Type | Change |
| ---- | ------ |
| `Manifest` | `components: OfferedComponents`; only for plugins |
| `SiteRules` | The components in force |
| `CheckedContent` | `patterns`, and `uses`: mistakes and missing components, apart from `invalid` |
| `StoredContent` | Its content has uses |
| `IndexBuild` | `components: Fingerprint`; `not_shown`: how many uses are mistakes and how many are missing, for the warning at a start that takes the index as it is; schema 14 |
| `TypeSlug::RESERVED` | `patterns` |

## From a use to what visitors see

1. The tag has a component of the site. Else it is unknown or missing.
2. It has a beginning and an end in the same element, or is a single tag; it may stand where it stands; it is within the bounds.
3. Each attribute is a declared value, given once, of its type and within its limits. What is required is there. Defaults are filled in.
4. Addresses are answered for the moment.
5. The form is shown with the values and the finished inside.

If 1, 2, or 3 fails, the inside alone is shown. A pattern has the steps 1 and 2; if one fails, nothing is shown.
