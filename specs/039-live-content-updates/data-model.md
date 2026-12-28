# Data Model: Live Content Updates

## In `domain`

| Type | Fields or values | Rules |
| ---- | ---------------- | ----- |
| `NoticeSender` | `Github`, `Gitlab`, `Forgejo` | Written in lowercase in the settings |
| `ServerSettings` | gets `notices: Option<NoticeSender>` | Off when not given. With a repository that has no source, a mistake in the settings |
| `NoticeSecret` | a `SecretValue` | At least 32 visible ASCII characters, at least 10 different; a value with `whsec_` must be a signing token. Printed as `[redacted]` |
| `proof::Form` | gets `Forgejo` | `X-Forgejo-Signature`, HMAC-SHA256 as hexadecimal digits |
| `ServersOwn` | gets `Notice` | Exactly `/_whisper/repository/notice` |
| `ContentChange` | `Published { kind, address }`, `Changed { kind, address, former: Option }`, `Removed { kind, address }` | `former` only if it differs from `address`. Only what visitors can or could see |
| `EventName` | gets `ContentChanged`, number 10 | Needs `follow-content`; phase `system` |
| `Capability` | gets `FollowContent` | "hear which published content appears, changes, or is taken away" |

## The index, in `application::index` (schema 17)

| Record | Changed | Rules |
| ------ | ------- | ----- |
| State of a record | new, a record of its own | Key, digest of what it was made from, digest of what is stored; one for each record but the build record |
| Content of an item | gets `asked: BTreeSet<Asked>` and `mistakes: u64` | `Asked` is an item, a pattern, or a medium, found or not; findable by each |
| Former addresses | new, one for each target | Each address that it left, with the commit and its place in the line |
| Build record | gets the length of the line | `digest` is made from the states (research R3) |
| Sitemap | moves out | To `index/sitemap/` (research R6) |

`Updated { build, changed: BTreeSet<ContentId>, written: u64, rebuilt: bool }`: what an update did. `changed` are the items that visitors could find different, those that are gone included.

## A running server, in `application::live`

| Type | Fields or values | Rules |
| ---- | ---------------- | ----- |
| `Live<L>` | the present `Arc<ServedSite>` | Taken once for each request; exchanged as a whole |
| `ServedSite` | gets `commit`, `fingerprint`, `since` | Never changes |
| `Looks` | the heads and the fetch of the last look, `waiting`, `problems` | One for the life of a server |
| `Report` | `Waiting(commit, why)`, `Held(branch)`, `WorkingCopy(reason)`, `Failed(reason)` | The same one is told once a day |
| `Waiting` | `commit`, `since`, `why` | |
| `Why` | `Configuration(names)`, `Invalid(problems)`, `Refused(refusals)`, `Behind`, `Rewritten`, `Missing` | `Behind`: the last verified commit is before the served one. `Rewritten`: the two have different histories. `Missing`: the branch is gone |
| `Following` | `minute`, `failures`, `ended`, `next` | Pure; below |
| `Told` | `schema`, `environment`, `commit`, `moment` | The whole of `ops/told.toml`; no text or address of the site. One of another environment, or an unreadable one, begins anew |

### The fetcher

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Fetching: notice, 5 s after the last
    Fetching --> Idle: done
    Fetching --> Fetching: done, and a notice came meanwhile (after 5 s)
    Fetching --> Pausing: failed or over 10 min
    Pausing --> Fetching: pause over, or notice and 1 min over
    Pausing --> Idle: sixth try after the first failed
```

### A look

```mermaid
stateDiagram-v2
    [*] --> Heads
    Heads --> [*]: no branch moved, and nothing to try again
    Heads --> Verify
    Verify --> Waiting: refused, or behind the served commit
    Verify --> Configuration: a newer verified commit
    Configuration --> Waiting: differs from the start
    Configuration --> Check: the same
    Check --> Waiting: invalid
    Check --> Write
    Write --> [*]: failed, tried again at the next look
    Write --> Swap: committed
    Swap --> [*]: served
```

A refused commit with verified ones before it leads to both: those are taken up, and the refusal is reported.

## Files on the machine

| Path in the site directory | What | Class |
| -------------------------- | ---- | ----- |
| `index/` | The content index, schema 17 | Derived |
| `index/sitemap/` | The sitemap | Derived |
| `index/told/` | The state told last, while a start compares | Derived; deleted afterwards and at each start |
| `ops/told.toml` | Up to where plugins were told | Authoritative |
