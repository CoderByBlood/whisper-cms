# Contract: Host Interface 0.3.6

Adds to 0.3.5. Nothing of 0.3.5 changes. Plugins and themes.

| Module | Function | Type | Capability |
|--------|----------|------|------------|
| `whispercms:settings` | `read` | `(i32, i32, i32, i32) -> (i32)` | `read-settings` |

`read(name, name length, address, capacity)` copies the value of the extension's own setting called *name* to *address*, at most *capacity* bytes, and gives its whole length, as `events.read` does.

| Result | Meaning |
|--------|---------|
| 0 or more | the length of the value as JSON |
| -1 | not in this phase; no phase of this version gives it |
| -2 | the capability is not granted |
| -3 | the setting has no value |
| -4 | the extension declares no setting of this name |

A name longer than 64 bytes, or one that is not UTF-8, gives -4. Bytes outside the memory are a fault. **Work**: 100 units, and 1 for each 32 bytes copied, the name included.

It is allowed in every phase in which code of an extension runs: *start*, *propose*, *answer*, *endpoint*, *outcome*, *finalize*, *system*, and handlers of plugin events in these. The same name gives the same bytes from the start of a server to its end.

| Type | JSON |
|------|------|
| `text`, `long_text`, `choice` | text |
| `integer`, `decimal` | number |
| `boolean` | `true` or `false` |
| `date` | text, RFC 3339 in UTC, ending in `Z` |
| `color` | text, `#` and 6 or 8 small hexadecimal digits |
| `address`, `media` | text; what is on the site begins with `/` and has the site's base path |
| a list | array, never empty |
| `group` | array of objects, never empty; a field without a value is left out |
