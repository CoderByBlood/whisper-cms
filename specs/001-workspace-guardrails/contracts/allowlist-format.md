# Contract: `allowlist.toml`

Reviewed exceptions to Principles II (`dyn`) and XIV (`unsafe`). Lives in the repository root and
starts with no entries. This refines the example in `docs/contributing/engineering-standards.md`, which is
updated to match.

```toml
[[dyn]]
path = "crates/adapter-http/src/router.rs"  # file, relative to the repository root, `/` separators
trait_object = "dyn Handler + Send"          # the trait-object type, as written, whitespace-normalized
reason = "Handlers are chosen per route at runtime"
plan = "specs/018-server-runtime/plan.md"    # the plan that approved it; must exist

[[unsafe]]
crate = "adapter-example"                    # folder of the crate in `crates/`
module = "ffi"                               # module path inside the crate; `ffi::sys` allowed
reason = "Platform API reachable only through FFI"
plan = "specs/0NN-short-name/plan.md"
no_miri = "It only calls a C library"        # optional: why Miri cannot check the module
```

## Matching

- A `[[dyn]]` entry covers every trait-object type in `path` whose text, with whitespace collapsed,
  equals `trait_object`. One entry may cover several identical uses in the same file.
- An `[[unsafe]]` entry covers every `unsafe` block, function, implementation, trait, and extern
  block in the files of `crate::module`: `src/<module>.rs` or `src/<module>/**`.
- `crate` is the name of the crate's folder, which for the SDK is not the package name: `sdk`, not
  `whispercms` (since 2026-12-21, feature 24).
- Only crates with an `[[unsafe]]` entry may lower the `unsafe_code` lint from `forbid` to `deny`.

- An `[[unsafe]]` entry may say in `no_miri` why Miri cannot check its module. The `miri` guardrail leaves out a crate
  only if each of its entries does, and names what it left out (since 2026-12-28, feature 39).

## Failures reported by the `allowlist` guardrail

| Finding | Location reported |
| ------- | ----------------- |
| trait-object type with no matching `[[dyn]]` entry | `path:line` and the type |
| `unsafe` construct with no matching `[[unsafe]]` entry | `path:line` |
| entry that matches nothing (stale) | the entry, by its fields |
| entry with a missing or empty field, or a `plan` file that does not exist | the entry |
| file that does not parse as TOML in this format | the file and parse error |
