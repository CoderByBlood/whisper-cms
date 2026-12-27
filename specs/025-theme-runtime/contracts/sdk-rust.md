# Contract: The Theme API in Rust

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

In the crate `whispercms`, module `theme`, beside what feature 24 gives.

```rust
use whispercms::theme::{Answer, Request, Site};

fn post(request: &Request, site: &impl Site) -> Answer {
    Answer::page("post").value("post", "found.item")
}

fn category(request: &Request, site: &impl Site) -> Answer {
    let Some(list) = site.found().listing() else { return Answer::page("404") };
    Answer::page("archive").with("heading", &list.term.name).value("posts", "found.items")
}

fn any(_: &Request, _: &impl Site) -> Answer { Answer::page("index").value("found", "found") }

whispercms::theme! {
    fallback: any,
    post: post,
    archive("categories"): category,
    address("/projects/{name}/"): project,
}
```

| Item | What it is |
|------|------------|
| `theme!` | registers handlers: `start`, `fallback` (required), `home`, `post`, `page`, `author_archive`, `date_archive`, `not_found`, `item("…")`, `listing("…")`, `archive("…")`, `address("…")`. Later features added `search` (30), `feed` (31), and `sitemap` and `sitemap_additions` (38). An unknown name (E0560), a name given twice (E0062), and no `fallback` (E0063) are compile errors; the rest is found by `whisper extension build` |
| `Request` | the data of `request`, with `query(name) -> Option<&str>` and `segment(name) -> Option<&str>` |
| `Site: Host` | `found() -> Found`, read once when it is asked for; `item(address)`, `items(Items) -> Result<Listing, LookupError>`; `asset(path) -> Option<String>` |
| `Found`, `Item`, `Listing`, `Term` | the types of data-model.md; HTML is the opaque `Html`, which can only be passed on |
| `Items` | a builder: `of("post").term("categories", "guides").page(2).per_page(5).with_bodies()` |
| `Answer` | `page(template)`, `redirect(address)`, `.permanent()`, `.status(u16)`, `.header(name, value)`, `.with(name, impl Serialize)`, `.value(name, path)` |
| `LookupError` | `Denied`, `TooMany`, `NotHere` |
| `Recorder` | also a `Site`, with content that a test gives, for native tests |

A crate has one of `plugin!` and `theme!`. `HOST_INTERFACE` for a theme is `^0.3.1`.

Also there, found needed in implementation:

- `Items::{author, date, field, ascending, descending}`, with `Test::{Is, AtLeast, AtMost, Contains}` for `field`; `Link`, `FieldValue`, `Period`, `SiteFacts`.
- `Recorder::{with_request, with_found, with_item, with_items, with_asset, denying_content, over_lookups, answers}`.
- `type` of the host's data is `type_name`. Data that the SDK cannot read gives defaults and an error line, `the host's data is malformed: …`.

`whispercms-test` has the steps of [test-file.md](test-file.md): `Test::site(path)`, relative to the current folder, `Test::moment(…)`, `Step::get(address)`, and `Expect::{route, status, template, header, context, page, page_without, redirect}`. `StepResult` has `get` and `answer`, and `Outcome` has `BadAnswer` and `NotCalled`.
