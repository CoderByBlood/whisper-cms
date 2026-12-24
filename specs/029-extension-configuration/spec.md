# Feature Specification: Extension Configuration

**Feature Branch**: `029-extension-configuration`

**Created**: 2026-12-24

**Status**: Approved

**Input**: User description: "Feature 29. Extension configuration — Let each extension declare a configuration schema in its manifest. Values live in versioned site configuration and are validated at startup. Extensions read only their own configuration through a granted capability. This is the equivalent of the WordPress Settings API and plugin options."

**Terms**: *Extension*, *manifest*, *capability*, and *grant* are those of features 20 and 21; *handler* and *invocation* are those of feature 21; *environment* is that of feature 04. A *setting* is one thing about an extension that a site can choose, such as the currency of a shop. A *declaration* is what the extension's manifest says about a setting. A *value* is what the site chose. A *group* is a setting whose value is a list of entries that each have the same named fields, such as shipping rates with a country and a price. The *settings files* of an extension hold the site's values for it, in the site's repository: the *shared file* those for every environment, and an *environment file* those that differ in one environment. They are not the settings file of an instance (04).

## Clarifications

### Session 2026-12-24

- Q: May a site give an extension different values in staging and in production? → A: Yes, in a separate file for each environment. A shared file has the values for every environment, and an optional file for an environment has only those that differ there.
- Q: May a setting be a group of values that repeats, such as shipping rates with a country and a price each? → A: Yes, one level deep: a group holds single values and lists, and no other group.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The administrator sets up an extension (Priority: P1)

An administrator installs a shop plugin. It needs to know the currency, and how many days a customer has to pay. The administrator writes both into the site's repository, commits, and starts the server. The plugin works with these values.

**Why this priority**: This is the feature. Without it, every site that uses an extension gets the same behavior, or the publisher makes a package for each site.

**Independent Test**: Install a plugin that answers with its settings. Give one setting a value and leave another to its default. The plugin answers with the value and the default.

**Acceptance Scenarios**:

1. **Given** an extension that declares settings, **When** it is validated or installed, **Then** the report lists each setting with its description, its type, its rules, and its default, and shows the lines that set those that need a value.
2. **Given** a value in the shared file, **When** the server has started, **Then** every handler of that extension reads this value.
3. **Given** a setting without a value, **When** the extension reads it, **Then** it gets the default, or is told that there is none.
4. **Given** a running server, **When** a settings file changes in the repository, **Then** the server goes on with the values that it started with, and the next start has the new ones.

---

### User Story 2 - Mistakes are found before visitors see them (Priority: P1)

An administrator writes `curency = "EUR"`, and `days = "fourteen"`. They want to learn both before they commit, and in words that say what to do.

**Why this priority**: In WordPress, a wrong option shows up as a broken page. Checked values are what makes settings safe to change.

**Independent Test**: Give each rule a value that breaks it. `whisper validate` reports every one at its place with the rule, and a server that starts with them serves the site without this extension.

**Acceptance Scenarios**:

1. **Given** a settings file with several mistakes, **When** the site is validated, **Then** all are reported at once, each with file, line, column, setting, and rule.
2. **Given** the name of a setting that the extension does not declare, **When** the site is validated, **Then** this is a problem, and the report names the nearest setting that exists.
3. **Given** a setting that needs a value and has none, **When** the site is validated, **Then** this is a problem, and the report shows the line that would set it.
4. **Given** a server that starts with invalid settings, **When** it loads its extensions, **Then** the extension concerned is not loaded, the log says why, and everything else is served.
5. **Given** a group with a mistake in one entry, **When** the site is validated, **Then** the report names the entry and the field.
6. **Given** a new version of an extension with other settings, **When** it is installed over the old one, **Then** the report says which of the site's values no longer fit, before anything is committed.

---

### User Story 3 - Settings belong to one extension (Priority: P1)

A site has a shop plugin and a statistics plugin from different publishers. Neither may learn how the other is set up, and neither may change anything.

**Why this priority**: Settings tell of a business. In WordPress, every plugin can read and overwrite the options of all others.

**Independent Test**: Install two extensions with settings, one of them hostile. The hostile one never gets a value of the other, and has no way to change one.

**Acceptance Scenarios**:

1. **Given** two extensions with settings, **When** either reads settings, **Then** it gets its own, and cannot name another's.
2. **Given** an extension without the grant, **When** it reads its settings, **Then** this is denied, counted, and logged, as with every capability.
3. **Given** any extension, **When** it runs, **Then** nothing that it can call changes a setting.

---

### User Story 4 - A theme is adapted to a site (Priority: P2)

An administrator likes a theme, and wants their own colour and logo and fewer columns. They set these three values, and need no copy of the theme.

**Why this priority**: The look is what most sites change first. The customizer (54) will edit these same settings.

**Independent Test**: Give a theme that declares a colour, a picture, and a number other values. The pages show them, without a change to the package.

**Acceptance Scenarios**:

1. **Given** a theme with settings and the grant, **When** a page is rendered, **Then** its handlers and its templates have the values.
2. **Given** a value for a colour or an address, **When** a template puts it into a page, **Then** it cannot be anything but a colour or an address.
3. **Given** a theme that is installed and does not show the site, **When** the server starts, **Then** mistakes in its settings are reported, and do not affect the site.

---

### User Story 5 - Write and test settings with the SDK (Priority: P2)

A developer writes an extension with settings in Rust or AssemblyScript, reads them with their types, and tests what it does with different values.

**Why this priority**: Settings multiply the ways in which an extension can run, so authors must be able to test them.

**Independent Test**: Follow the documentation to write an extension with settings in each language, and test it with given values, with defaults, and with a value that is refused.

**Acceptance Scenarios**:

1. **Given** the SDK in either language, **When** a developer declares settings, **Then** the build writes the declarations and the capability into the manifest, and reading a setting gives a value of its type.
2. **Given** a test file that gives values, **When** it runs, **Then** the extension gets them after the same check as on a server.
3. **Given** a declaration whose default breaks its own rule, **When** the project is built, **Then** the build is refused and names the setting.

---

### User Story 6 - Staging and production differ (Priority: P3)

A shop is tried out in the environment `staging`, where payments go to the provider's test shop. When the site's changes are promoted to production, the test shop's number must not go with them.

**Why this priority**: Environments are branches. What is merged from one to another takes its settings along.

**Independent Test**: Merge the branch of `staging` into that of `production`. A server for each has the values that are meant for its environment.

**Acceptance Scenarios**:

1. **Given** a shared file and a file for `staging` that sets one setting, **When** a server for `staging` starts, **Then** its extension has that value, and all others from the shared file.
2. **Given** the same files, **When** a server for `production` starts, **Then** nothing of the file for `staging` has an effect on it.
3. **Given** a setting that differs between environments, **When** one environment's branch is merged into another's, **Then** each keeps the value that is meant for it.
4. **Given** a file for `staging` with a mistake, **When** the site is validated anywhere, **Then** the mistake is reported with the environment, and a server for `production` loads the extension.
5. **Given** a person whom policy permits to change only the file for `staging`, **When** they sign a commit that changes the shared file or that for `production`, **Then** the commit is refused.

---

### Edge Cases

- **A file for an environment that the site does not have**: a problem, as nothing would read it.
- **An environment file without a shared file**: permitted; the defaults apply to everything else.
- **A list or a group in an environment file**: takes the place of the whole list or group of the shared file. Entries are never mixed.
- **A setting that has a value in the shared file and should have none in one environment**: not possible; the shared file then leaves it out, and the other environments set it.
- **A setting that needs a value, and has it only in some environments**: a problem for the others.
- **A group with no entries**: no value, as an empty list is.
- **A settings file for an extension that is not installed**: a notice, not a problem, so that an extension can be removed and put back.
- **A settings file for an extension that declares no settings**: a problem as soon as it has a value, as nothing would read it.
- **An extension that declares settings that all have defaults, and no settings file**: it is loaded with the defaults.
- **Settings without the grant**: when the extension requires the capability, it is not loaded, as with every other. When it is optional, it runs and is denied its settings; it is never given defaults that hide this.
- **An empty text**: refused; a setting without a value is left out.
- **A whole number for a setting with fractions**: accepted. A text for a number is not.
- **A value for a list that is not a list**: a problem; one value is not taken as a list of one.
- **A date without an offset, or with another than UTC**: refused, as in content; the report says to write UTC.
- **A picture that is not in `media/`**: treated as in the custom fields of content.
- **A secret in a setting**: WhisperCMS cannot recognize it. The documentation and the reports say that everybody who can read the repository can read settings, and point to the secrets store.
- **Several servers, or two instances during a change**: each has the values of the commit that it serves.
- **A commit signed by somebody who may not change settings**: refused as every other (X.7).

## Requirements *(mandatory)*

### Functional Requirements

**Declaring settings**

- **FR-001**: The manifest of a plugin or a theme MAY declare settings. Each MUST have a name that is unique in the extension and a type, and MAY have a label, a description, whether it needs a value, a default, and rules. The order in which reports show them MUST be fixed.
- **FR-002**: The types MUST be: text on one line, longer text, whole number, number with fractions, yes or no, date, choice from a fixed list, colour, address, and media. Those that custom fields of content have too (14) MUST have the same values and rules here. A colour MUST be of a form that is safe wherever a page can have a colour. An address MUST be an `https` address or a path on the site. A date MUST be a date and time in UTC, in settings files, declarations, and test files, and extensions MUST get it as UTC. Anything else MUST be refused. The site's time zone MUST be used only to show dates.
- **FR-003**: Every type MUST also be possible as a list, with the fewest and the most values. A setting MAY also be a group: a list of entries in a fixed order, whose fields are declared as settings are, with their own types, rules, and defaults. A field MAY be a list, and MUST NOT be a group.
- **FR-004**: A setting MUST NOT both need a value and have a default. An invalid declaration MUST be a problem of the package at its place; so MUST a default that breaks its own rules.
- **FR-005**: An extension MUST declare at most 100 settings, the fields of its groups included, and its values MUST take at most 64 KiB in the form in which it gets them. More MUST be a problem, never cut.

**Values**

- **FR-006**: The values of each extension MUST be in files of its own in the site's repository, in the format of the site's other configuration: one shared file, and at most one for each environment. Every file MUST be optional. Its place MUST follow from the extension's full name and the environment's name alone, so that no two can have the same.
- **FR-007**: A server MUST use, for each setting, the value of its own environment's file, else that of the shared file, else the default. A value MUST take the place of another as a whole, lists and groups included.
- **FR-008**: Policy MUST be able to permit a person to change the settings of one extension, or those for one environment, and no other configuration.
- **FR-009**: Installing, replacing, or removing an extension MUST NOT change its settings files.
- **FR-010**: Values MUST be read and checked once, when the server starts, from the commit that it serves. A running server MUST NOT take on changed ones (XI.2).
- **FR-011**: The same commit and environment MUST give the same values. Every change to a value MUST change the fingerprint by which the server identifies its configuration, and MUST NOT be a reason of its own to build the index again: a commit that changes settings costs what every other commit does.

**Checking**

- **FR-012**: Every value MUST be checked against its declaration: its name, its type, and its rules, in the shared file and in that of each environment. Every mistake MUST be reported in the same run with its place, the setting, the entry and field of a group, and what is expected. A report MUST NOT repeat the value, only what kind of thing was found, because a start writes reports to the log.
- **FR-013**: An extension MUST NOT be loaded when its shared file or the file for the server's environment has a mistake, also where one of them has the value that applies, or when a setting that needs a value has none in that environment. The server MUST then say why and serve the site without the extension, as with every other problem of an extension. It MUST NOT use a default in the place of an invalid value. Mistakes in the file of another environment MUST NOT keep an extension from being loaded.
- **FR-014**: `whisper validate` MUST find every mistake that a start would find, for every environment of the site. `whisper extension install` MUST check the site's values against the package that it installs, and MUST say which do not fit, are missing, or are no longer read; it MUST install nevertheless, as the values can only be corrected together with it.

**Reading**

- **FR-015**: Reading settings MUST need a new capability, under the rules of feature 21, for plugins and themes alike.
- **FR-016**: An extension MUST be able to read its own settings in every phase in which a handler runs, its start included, and MUST have no way to name or read those of another.
- **FR-017**: It MUST get every declared setting with its type: the value that applies, else that there is none. It MUST NOT be told whether that is the site's or the default.
- **FR-018**: The templates of a theme that has the grant MUST have its settings without a handler passing them on. Without the grant they MUST NOT have them. Templates MUST be able to put a colour or a number into a style, and nothing else.
- **FR-019**: No extension MUST be able to change a setting. Changes by extensions will be change proposals (58).
- **FR-020**: A setting MUST NOT widen what an extension may do. Hosts, scripts' addresses, endpoints, and events stay in the manifest and the grants.

**Reports, SDK, and documentation**

- **FR-021**: `whisper extension validate`, `install`, and `whisper serve` MUST list an extension's settings. The first two and `whisper validate` MUST show which settings have a value of their own in an environment. No log, metric, trace, or problem of WhisperCMS MUST have a value of a setting.
- **FR-022**: The SDK MUST offer declaring settings and reading them with their types, in Rust and AssemblyScript alike. The build MUST write the declarations and the capability into the manifest, and MUST refuse invalid ones.
- **FR-023**: Test files MUST be able to give values for a test. These MUST be checked as on a server, and a test MUST be able to expect that they are refused.
- **FR-024**: The documentation MUST describe declaring, types, rules, limits, where values are, granting, reading, and every problem, with a plugin and a theme as examples that tests run. It MUST say that settings are no place for secrets or for visitors' personal data.
- **FR-025**: Extensions made before this feature MUST go on working without being built again.

### Key Entities

- **Setting declaration**: a name, a type or the fields of a group, rules, whether a value is needed or the default, and a label and description for people. Belongs to one version of an extension.
- **Settings file**: the values that a site gives one extension, for every environment or for one. Versioned in the site's repository.
- **Settings of an extension**: the checked result of declarations and files for one commit and environment, fixed from the start of the server to its end.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An administrator sets up a plugin with three settings in under 5 minutes, by the report of the install alone.
- **SC-002**: For every rule of every type, a value that breaks it is found by `whisper validate`, with its place and what is expected, and no extension ever gets such a value.
- **SC-003**: Of a million random settings files, each is either refused or gives values that keep every rule of their declarations; none stops the server.
- **SC-004**: In every test with a hostile extension, it gets no setting of another, and changes none.
- **SC-005**: A site whose extensions declare no settings answers as fast as before: its 95th percentile is within 2 % of the previous version's.
- **SC-006**: A medium site with 20 extensions of 100 settings each still starts in under 1 second, and 95 % of its pages are answered in under 50 milliseconds when every handler reads its settings.
- **SC-007**: The same commit and environment give the same settings on macOS, Windows, and Linux.
- **SC-008**: A developer adds a tested setting to an existing extension in under 10 minutes, by the documentation alone.
- **SC-009**: Every type, rule, and limit is in both SDKs, checked by the project's tests; the same extension in both languages gets the same values.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety: values are checked before an extension gets them, each extension sees only its own, and none can write (V.2, IX.3). UX follows: mistakes are explained before a commit. DX: settings have types, and can be tested. Performance is unaffected for sites without settings (SC-005).
- **Platforms**: the server on macOS, Windows, and Linux; writing extensions on the same. Admin clients will edit the same files (53, 54).
- **Core or extension**: core. Settings are part of the runtime for extensions; what they mean is each extension's own.
- **Offline behavior**: everything here works without a network.
- **Extensions, agents, and models**: this feature submits no change proposals and gives extensions nothing to write with. No model is involved.
- **Determinism (X, XI)**: values are in Git, are read once at the start, and are fixed until the server ends.
- **Quality targets affected**: determinism, startup, request latency, extension isolation, optional features, error transparency, and extension API.

## WordPress Parity

| WordPress | WhisperCMS |
| --- | --- |
| `register_setting()`, `add_settings_field()` | Declarations in the manifest (here) |
| `sanitize_callback` | Types and rules, checked by the core (here) |
| `get_option()` | Reading one's own settings (here) |
| `get_theme_mod()` | The settings of a theme (here) |
| `update_option()` by an administrator | A commit that changes the settings file (here); a settings page (53) |
| `update_option()` by a plugin | A change proposal (58) or the plugin's own data (60) |
| Reading another plugin's options | Not provided: one extension does not see another's |
| API keys in the options table | The secrets store (06) |

## Assumptions

- Invalid settings keep only the extension concerned from being loaded. This is how every problem of an extension is treated since feature 20. A site that must not run without an extension finds the problem with `whisper validate` before it commits.
- Each extension has files of its own instead of a table in `site.toml`, because policy permits changes by path, and because a mistake in one extension's settings must not make the whole site configuration invalid.
- `site.toml` itself goes on having one set of values for each branch. Whether it should also have files for environments is not decided here.
- Policy already permits changes by path, so files for environments need no new kind of rule.
- References to content items are not a type here: content changes while the server runs, and settings do not. A path on the site serves for links.
- Labels and descriptions are in one language. Translating them comes with settings pages (53).
- Turning old values into new ones when an extension renames a setting is not part of this feature: the install names what no longer fits. Upgrading the site's own configuration is feature 77.
- Editing settings in an admin client (53, 54), placing widgets (35), and menus (34) are features of their own.
- What an extension stores while it runs is not configuration, but its data (60).
