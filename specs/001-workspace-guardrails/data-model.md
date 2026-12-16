# Data Model: Workspace Skeleton and Local Guardrails

This feature has no product data. Its entities are the configuration files and results the
guardrails read and produce, all owned by the `xtask` crate.

## Workspace layout

The crates and the dependency edges allowed between them (engineering standards, layout table).

| Crate | Circle | May depend on (normal or build) | Who may depend on it |
| ----- | ------ | ------------------------------- | -------------------- |
| `domain` | Domain | no workspace crate | anyone |
| `application` | Application | `domain` | adapters, binaries, `testkit` |
| `adapter-*` | Adapter | `domain`, `application` | binaries |
| `whisper` | Binary | `domain`, `application`, `adapter-*` | nobody |
| `testkit` | Test kit | `domain`, `application` | anyone, as a dev-dependency only |
| `xtask` | Tooling (outside the circles) | no workspace crate | nobody |

Validation: every edge in the resolved graph must appear in this table; the kind of each edge
(normal, build, dev) is checked against the "who may depend on it" column.

## Banned core crate list

`crates/xtask/banned-core-crates.toml`

| Field | Type | Rules |
| ----- | ---- | ----- |
| `[[crate]].name` | string | crates.io package name; unique |
| `[[crate]].category` | `"async-runtime"` \| `"io"` \| `"framework"` \| `"storage-engine"` \| `"git"` \| `"wasm-runtime"` | required |

Validation: the file parses; names are unique. A finding names the banned crate, the core crate
that reaches it, and the dependency path.

## Allowlist

`allowlist.toml` in the repository root; starts with no entries. Full format in
[contracts/allowlist-format.md](contracts/allowlist-format.md).

| Entry | Fields | Matches |
| ----- | ------ | ------- |
| `[[dyn]]` | `path`, `trait_object`, `reason`, `plan` | every trait-object type in `path` whose normalized text equals `trait_object` |
| `[[unsafe]]` | `crate`, `module`, `reason`, `plan` | every `unsafe` item or block in the files of that crate module |

Validation: all fields required and non-empty; `path` uses forward slashes and is relative to the
repository root; `plan` names an existing file. An entry that matches nothing is stale.

## Finding

One rule violation.

| Field | Meaning |
| ----- | ------- |
| rule | the guardrail and rule broken, e.g. `dependency-graph: banned core crate` |
| location | `path:line`, a dependency path, or an allowlist entry |
| message | what is wrong and how to fix it |

## Guardrail result

| Field | Values |
| ----- | ------ |
| name | `toolchain`, `fmt`, `clippy`, `tests`, `doctests`, `coverage`, `dependency-graph`, `allowlist`, `source-rules`, `deny`, `audit`, `miri` |
| status | `passed` \| `failed` \| `not applicable` |
| findings | zero or more findings (only when failed) |
| duration | wall-clock time |

State: every guardrail starts pending and ends in exactly one status. A run's status is `failed`
if any guardrail failed, otherwise `passed`.
