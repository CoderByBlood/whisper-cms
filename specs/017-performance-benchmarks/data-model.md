# Data Model: Performance Benchmark Suite

## In the benchmark program (`crates/whisper/tests/benchmarks/`)

**Benchmark**

| Field | Type | Rule |
| ----- | ---- | ---- |
| `name` | text | `group/name`: lowercase letters, digits, and `-`; unique |
| `rounds` | integer | 1 or more; enough for 40 million instructions |
| `tolerance` | optional percent and reason | absent means 5; at most 10; the reason is not empty |
| `at_most` | optional number of times and benchmark | a number over 0, and another benchmark; added by feature 23 |
| `site` | optional | the site it reads, which a test runner's run prepares for it |
| `work` | function | sets up from the prepared folder, then does the work `rounds` times and checks each result |

With 0 rounds `work` does the same set-up and nothing else.

| Group | Benchmarks | Site |
| ----- | ---------- | ---- |
| `ingestion` | `check-content`, `rebuild-index`, `rebuild-index-full` | plain, plain, full |
| `resolution` | `item`, `archive`, `redirect`, `not-found` | full |
| `rendering` | `ordinary-post`, `many-links`, `much-html` | plain |
| `policy` | `allowed`, `denied` | none |

## In `xtask`

**BenchmarkDescription**: `name`, `rounds`, `tolerance` (percent, default 5), parsed from the program's
description. Refused: a name twice, a name of another form, rounds of 0, a tolerance over 10, and one other
than 5 without a reason. `at_most` (`times`, `of`), when there is one: refused unless `times` is a number over 0
and `of` names another described benchmark.

**Measurement**

| Field | Rule |
| ----- | ---- |
| `name` | a described benchmark |
| `cost` | instructions per round; refused when all rounds together are under 40 million, at either commit |
| `time` | per round, for information only |

**Explanation**: an entry of `benchmark-explanations.toml`.

| Field | Rule |
| ----- | ---- |
| `benchmark` | required |
| `allow` | percent, over 0; exactly one of `allow` and `removed` |
| `removed` | `true` |
| `reason` | required, not blank |

Unknown keys are refused. *New* entries are those without an equal in the base's file; every entry is
new when the base has no such file or one that cannot be parsed. Among them, each
benchmark is named once; `allow` names a benchmark of the change, `removed` one that only the base has.

**Verdict** of a benchmark, in this order:

| Verdict | When | Gate |
| ------- | ---- | ---- |
| `new` | not at the base | passes |
| `removed` | not in the change | passes with a new `removed` explanation, else fails |
| `slower` | rise over the tolerance, not explained or over `allow` | fails |
| `explained` | rise over the tolerance, at most `allow` | passes, with the reason |
| `faster` | fall of 1 % or more | passes |
| `unchanged` | anything else | passes; the difference is shown |

The tolerance is the change's. `rise = (cost now / cost at base − 1) × 100`, not rounded before it is compared.
A new `allow` entry whose benchmark is not over its tolerance passes, with a note that it is not needed.

**Comparison**: the base commit, and each benchmark with both measurements and its verdict, sorted by name.
It fails when any verdict fails, and when a bound does not hold: a benchmark with `at_most` that costs now more than
`times` times what `of` costs now, both measured in the run. A bound whose benchmarks were not both measured is not
checked.
