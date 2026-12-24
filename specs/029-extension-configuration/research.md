# Research: Extension Configuration

Read on 2026-12-24: the repository at `6bcbd1a`. Nothing here needs a source outside it.

## R1. Names

**Decision**: Manifest: `[settings.<name>]`. Capability: `read-settings`, for plugins and themes. Files: below `settings/`. Host module: `whispercms:settings`. The type of a colour is `color`, as in CSS; the other types have the names of custom fields. `configuration`, which manifests refused as *not supported yet*, becomes an unknown setting like any other, with `settings` as the help.

**Rationale**: The spec's word is *setting*. One word in the manifest, the policy, the folder, and the SDK is easier to find than two.

## R2. Where values are

**Decision**: `settings/<publisher>/<name>/settings.toml` is the shared file, and `settings/<publisher>/<name>/settings.<environment>.toml` that of an environment. Each has `schema = 1` and a table `settings`.

**Rationale**:

- *No collisions* (FR-006): names of extensions may have `.`, so each extension has a folder. Names of environments have only small letters, digits, and `-`, so `settings.<environment>.toml` never is `settings.toml`. A file `<environment>.toml` would collide for an environment called `settings` or `shared`, and could not exist on Windows for one called `con`.
- *Policy* (FR-008): `*` in the paths of signers also matches `/`. `settings/acme/shop/*` is one extension; `settings/*/settings.staging.toml` is one environment. Nothing else in the layout ends so.
- *Not in `extensions/`* (FR-009): an install replaces the folder there, and signed packages have no foreign files.
- *A table inside*: a setting may then be called `schema`.

**Alternatives**: A table in `site.toml`: a mistake for one extension would make the whole site invalid, and policy works on paths. A folder for each environment, `settings/staging/acme/shop.toml`: a publisher may be called `staging`.

**Decision**: Anything else below `settings/` is a problem (`unexpected-file`) in `whisper validate`, so that `setings.toml` is noticed. At a start it is a warning, as are files for environments that the site does not have.

## R3. One set of rules

**Decision**: `domain::setting` has the declarations and values. For the types shared with custom fields it uses their `FieldRules`, `FieldText`, `Decimal`, and checks; it adds `color`, addresses that are a path, and groups, and is stricter with dates (R3a). Reading TOML uses `Walk`, `Leaf`, and `field_value`, as `site.toml` does.

**Rationale**: FR-002 demands the same values and rules. A test runs each case of custom fields against both.

**Alternatives**: Two more types for custom fields: content would get types that nobody specified.

**Decision**: `queryable` and `kinds` are no rules of settings. A setting also has `description`.

**Decision**: The order is that of the manifest, which the reader keeps by position. Settings pages (53) will want the author's order.

## R3a. Dates are UTC

**Decision** (the user, 2026-12-24): Every date is stored as UTC: `2026-12-24T08:00:00Z`. That holds for settings files, for defaults, `min`, and `max` in manifests and projects, and for test files. A local time, a day alone, and any other offset than zero are refused, and the problem says to write UTC. The time zone of the site, `site.time_zone`, is only for showing: it has the rules that turn a stored moment into local time.

**Rationale**: An offset is not a time zone. `+02:00` says what held at one moment, and nothing about other dates. A time without either changes its meaning when the site's time zone changes. A moment in UTC means the same in every file, on every server, and in a package that knows no site.

**Found**: The rest is so already. `site.time_zone` is the name of an IANA time zone, handlers and templates get dates as UTC, themes get the name of the zone, and the filter `date` converts with its rules. Dates of content (feature 09) and defaults, `min`, and `max` of custom fields were the exception; they were changed to UTC by the same decision (AD-114), in the first commit of this branch.

**Consequence**: Whoever writes a date into a settings file by hand converts it. Settings pages (53) will do that for them.

## R4. Colours

**Decision**: `#rgb`, `#rgba`, `#rrggbb`, or `#rrggbbaa`. Extensions get it in small letters with 6 or 8 digits.

**Rationale**: Every place that takes a colour takes this form, and it has no character that means anything in HTML or CSS. Names and `rgb()` add ways to write the same, and nothing that a site could not have.

## R5. A colour in a page

**Found**: the template guard refuses every value in `<style>` and in `style="…"` (TD-48). A theme could therefore show its colour only in SVG and old attributes. User story 4 would not work.

**Decision**: A new filter, `css`, for these two places: `<style>:root { --accent: {{ settings.accent|css }} }</style>`. It writes a colour of R4 or a number, nothing for a missing value, and stops the rendering (`wrong-kind`) for anything else. The guard permits an output there only when `css` is its last filter. Values are checked when the page is rendered, so it is safe for every value, not only for settings.

**Rationale**: What it writes has only `#`, digits, `a` to `f`, `-`, and `.`. That can end neither a string, a comment, a rule, `<style>`, nor an attribute.

**Alternatives**: WhisperCMS writes a style with all settings by itself: names and places would be ours, not the theme's. An escaper for any text in CSS: far more to get right, and nobody asks for it.

## R6. When values are read and checked

**Decision**: When extensions are loaded, after a package passed its check and before its code runs. From the commit, all files of installed extensions are read; the result is one set of values for each environment, and problems that say to which environments they apply. A server uses the set of its own environment. `whisper validate` and `whisper extension install` do the same with the working copy, for all environments.

**Decision**: An extension whose settings are invalid in the server's environment is refused as one with an invalid package is (`RefusedPackage`), with the same report. A theme that is refused so gives way to the default theme, as today.

**Rationale**: One function for start, validate, and install, so they cannot differ (FR-014).

**Decision**: Checking does not depend on the grant: a mistake is one even while the capability is not granted.

**Decision**: Messages of problems name the setting, what is expected, and what kind of thing was found, and never the value itself, because a start writes them to the log (FR-021).

## R7. How code reads

**Decision**: `whispercms:settings` `read(name, name length, address, capacity)` gives one setting as JSON, by its name. The values are made into texts once at the start.

**Rationale**: Every handler runs in a new instance, so nothing that was read can be kept. With one text for all settings, a handler that needs one of a hundred would have interpreted WebAssembly parse up to 64 KiB each time; with 20 extensions on every page this is the largest cost of the feature (SC-006). By name, it costs what is used.

**Alternatives**: Handing them over with each event: costs also those handlers that need none. One function for each type: ten functions, and lists and groups need a text anyway.

**Decision**: The values travel in `Access`, which every run of an extension already gets: the capability and what it gives stay together, and no port changes. Without the grant, `Access` has none.

**Decision**: It is permitted wherever a handler may write to the log: every phase in which code of an extension runs, and handlers of plugin events. Values are fixed, so reading them can neither wait nor differ.

## R8. What code gets

**Decision**: JSON: text for `text`, `long_text`, `choice`, `color`, `date` (RFC 3339 in UTC, ending in `Z`, as themes get dates), `address`, and `media`; numbers; booleans; arrays for lists; arrays of objects for groups, where a field without a value is left out. Paths on the site and media have the site's base path in front, so that they can be used as they are, and handlers and templates get the same.

**Decision**: 64 KiB counts these texts together with the names, as one object of JSON.

## R9. Templates

**Decision**: `settings` is in the context of every template of a theme with the grant, beside `site`, made once at the start. As with `site`, a value of that name from the handler comes first, so themes that already use the name keep working (FR-025). Without the grant the name is missing.

## R10. SDK

**Decision** (Rust): `setting!` declares one setting as a type, as `event!`, `endpoint!`, and `service!` do; `plugin!` and `theme!` list them. `host.setting(&Currency)` gives its type: `T` when it needs a value or has a default, and `Option<T>` otherwise. A group is a struct.

**Decision**: The macro writes the options into the custom section as JSON, which the compiler makes from the literals. The build reads them with the function that reads a manifest. There is no second set of rules in the SDK, and a rule added later needs no change to it. What JSON cannot say, such as `1_000`, is refused by the build with the way to write it.

**Decision** (AssemblyScript): `whispercms.settings` in `package.json` has the manifest's own names. The build writes the classes to `assembly/settings.ts`, as it writes those of events. `Settings.read()` gives `null` when the capability is not granted.

**Decision**: A mistake in a declaration is refused by the build, not by the compiler (FR-022 asks for the build). A type that does not exist, a group in a group, and `required` together with `default` do not compile in Rust.

## R11. Tests of extensions

**Decision**: `settings` in a test file for all tests, and in a test for that one, which comes first setting by setting, as the files of a site do. `refused_settings` lists the settings that must be refused; such a test has no steps.

## R12. Speed

**Decision**: Without settings, nothing is linked to a module, kept, or put into a context. Timing tests `settings_timing` for SC-005 and SC-006, and a benchmark `extensions/setting`. The files of up to 20 extensions and 4 environments are small; reading them is part of the start that SC-006 measures.

## R13. The index

**Found**: the index belongs to one commit. Every new commit makes the next start build it again, whatever the commit changed. FR-011 says that a changed value must not; taken by the word, that would need an index that survives commits, which is a feature of its own.

**Decision**: Settings are no part of what the index is compared with, so they never add a reason of their own (Spec Changes 1).
