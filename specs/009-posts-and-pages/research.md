# Research: Posts and Pages

Decisions for [plan.md](plan.md). Versions and behavior were checked on 2026-12-17 against
crates.io, the RustSec database, and a prototype.

## R1. Reading YAML front matter

**Decision**: `saphyr-parser` 0.4 in `adapter-config`, used as an event parser. Our own code builds
the same format-neutral `Node` tree with positions that TOML already gives, and refuses what this
feature does not allow (R2).

**Rationale**: It is pure Rust with no `unsafe` of its own, licensed `MIT OR Apache-2.0`, released in
November 2026, has two maintainers, and has no advisories. It gives the line and column of every
key and value, and shows aliases and tags as events, so they can be refused before anything is
expanded. In the prototype, 10,000 typical front matters parsed in 27 ms, and 64 KiB of hostile
nesting ended in milliseconds, either with an error or with a bounded number of events. It adds two
crates: itself and `arraydeque`.

**`arraydeque` needed approval** (constitution III.4; given by the user on 2026-12-17): a small ring-buffer crate, `MIT/Apache-2.0`, no
advisories, with `unsafe` inside, last released in February 2023, about 60 million downloads in the
last 90 days. It is a dependency of the parser, not of our code, and cannot be turned off.

**Alternatives considered**:
- `yaml-rust2` 0.13: also two maintainers, but it loads whole documents without the position of each
  value, unless its lower-level events are used, which gives nothing more than `saphyr-parser`.
- `serde-saphyr`, `granit-parser`: active, but with one maintainer each (III.3).
- `serde_yaml` is archived; `serde_norway` has one maintainer and no release since December 2024, and
  both use a C library translated to `unsafe` Rust.
- Writing a YAML parser: against III.1.

## R2. The YAML that is accepted

**Decision**: A strict part of YAML 1.2, chosen so every file means the same as a TOML file:

| YAML | Meaning |
| ---- | ------- |
| Unquoted `true`, `false` | boolean |
| Unquoted whole number (decimal) | integer |
| Unquoted decimal or exponent number | float |
| Unquoted text in one of TOML's date and time forms | date-time |
| Unquoted empty, `~`, `null` | nothing: a new `Value::Nothing`, always a wrong type |
| Any quoted or block text, and every other unquoted text (`no`, `yes`, `on`) | string |
| Lists and maps | array, table |

Refused, each as a syntax problem at its place: anchors and aliases, tags, the merge key `<<`, keys
that are not plain text, duplicate keys, `%` directives, more than one document, and nesting deeper
than 16 levels. The tree is built with an explicit stack, not recursion.

**Rationale**: YAML's surprises come from guessing types and from expansion. The value types match
TOML's, so one validator serves both formats and the errors are the same (FR-002). A title such as
`2026` is refused with "put it in quotes", instead of silently becoming a number.

## R3. Where each step happens

**Decision**:

1. `application::content` splits a file into format, front matter, and body. This is pure text
   handling, needed by every source of content.
2. The `FrontMatter` port turns front matter text into a `Node`, and an item back into text. It is
   implemented by `adapter-config`, which already does this for TOML.
3. `application::content` checks the `Node` against a schema and builds the domain item.
4. The `ContentFiles` port lists and reads the files under `content/`. It is implemented by
   `adapter-config` for a directory; feature 10 implements it for a Git commit.

**Rationale**: Reading files and parsing text change for different reasons, and feature 10 needs the
second without the first. `adapter-config` is the adapter for human-readable documents; a new
adapter could not use its TOML code (I.2), and would copy it.

**Alternatives considered**: a new `adapter-content` crate (duplicates TOML parsing); methods on
`ConfigurationFiles` (that port would gain content it does not need).

## R4. Splitting front matter

**Decision**: The first line must be exactly `+++` or `---`; trailing spaces and tabs are allowed.
Front matter ends at the next line that is the same delimiter. The body is every byte after that
line's end. Lines end with LF or CRLF. Front matter over 64 KiB and files over 16 MiB (the existing
`READ_LIMIT`) are refused before parsing. Positions are reported in lines of the file.

**Rationale**: This is how Hugo, Zola, and Jekyll read the same delimiters, so existing files work.

## R5. Dates

**Decision** (the user, 2026-12-24): A date is an instant, stored in UTC as `2026-12-17T08:30:00Z`. The
site's time zone, an IANA name, holds the rules for showing it as local time, with `jiff`. A day, a
local time, and another offset are refused. "Updated not before date" compares instants.

**Rationale**: An offset is not a time zone: `+02:00` is right for one moment and says nothing about
other dates. A local time means an instant only together with another file, and changes with it. In
UTC, the file alone says what the date is.

**Replaced**: Until 2026-12-24 a date kept what the author wrote, in any of TOML's forms, with the
instant it meant in the site's time zone. The content schema becomes version 2. Version 1 was in no
release, so nothing reads or converts it (the user, 2026-12-24). `WrittenDate` and `ContentDate::new`
still read every form, for moments that somebody asks about: `--at`, and the queries of themes.

## R6. Names, slugs, and Unicode

**Decision**: An item's path within its kind's folder is kept in Unicode composed form (NFC), with
`unicode-normalization`, already in the tree through `gix`. A slug must already be in NFC, be
unchanged by lowercasing, and hold only letters and digits, marks that follow them, and single
hyphens between them. A slug taken from a file name is normalized first. Two files whose paths differ
only in case or in composed form are a `duplicate-path` problem.

**Rationale**: macOS may store `é` in a file name as two characters while Git stores one, so without
this the same site would give different results on macOS and Linux (SC-004). Marks are needed for
scripts such as Devanagari. Files that differ only in case cannot both exist on macOS or Windows.

## R7. Rules about the whole site

**Decision**: `domain::content::ContentSet` holds them as pure code: it receives the valid items, the
identities of files that are invalid, and the policy's admins, and returns the items that fit
together and every conflict. Loops are found first, in one pass over the parent links; levels are
then counted once per page. Both take time proportional to the number of pages.

A conflict that an invalid file could have caused is not reported: a parent whose file exists but is
invalid is not "unknown". Authors are not checked when the policy is invalid (FR-019).

**Rationale**: One mistake gives one problem, and 10,000 pages in one chain cannot make the check
slow.

## R8. `whisper validate`

**Decision**: After the configuration and the policy, `whisper validate` checks content, unless the
configuration is invalid. Policy and content problems are reported together. The text report gains
one line, `checked 12 posts and 3 pages`, and the JSON report a `content` object; valid content files
are not listed one by one. Exit status 78 covers content too. `whisper policy validate` does not
change.

**Rationale**: FR-018 and FR-019. A list of 10,000 valid files would hide the result.

## R9. Names that start with a dot

**Decision**: Files and folders under `content/` whose name starts with `.` are ignored.

**Rationale**: macOS writes `.DS_Store` into folders people open, and editors keep their own hidden
files. Reporting them would fail `whisper validate` on one machine and not another.

**Spec amendment**: FR-001 gains this rule (plan.md, "Spec amendments").

## R10. Messages

**Decision**: Content uses the existing `Problem` type, codes, limit of 50 per file, and reports. The
schema walk in `configuration/validate.rs` moves to its own module and takes the word to use
("setting" or "field"). New codes: `missing-front-matter`, `field-of-other-kind`, `duplicate-slug`,
`duplicate-path`, `unknown-author`, `unknown-parent`, `page-cycle`, `page-too-deep`. Text quoted from
front matter is cut to 60 characters, with control characters escaped (FR-016).

`Invalid::new` groups problems by searching its list of files, which is slow for thousands of
invalid files; it changes to a map, with the same result.

## R11. Writing items

**Decision**: `FrontMatter::render` writes the fields that are set, in schema order, leaving out
defaults (`application::content::fields`). Text is written in double quotes with JSON's escapes in
both formats: `\"`, `\\`, `\n`, `\t`, and `\uXXXX` for other control characters and the
characters YAML would refuse or change. Both formats read that form the same way, so no text can be
read back as another type, and a multi-line excerpt cannot contain a line that closes the front
matter. Dates are written unquoted, in UTC.

**Rationale**: Reading back gives an equal item (FR-017), shown by property tests in both formats.
Emitting one flat map is a few lines; the crate that has a YAML emitter, `saphyr`, adds a second data
model for it.

## R12. Telemetry

**Decision**: Span `whisper.content.check` with its outcome, and counter `whisper.content.items` with
labels `kind` (`post`, `page`) and `outcome` (`valid`, `invalid`). Paths, titles, and authors are
never labels.
