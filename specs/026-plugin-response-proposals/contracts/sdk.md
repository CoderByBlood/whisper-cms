# Contract: The SDKs

## Rust (`whispercms`)

```rust
fn on_content(_: &ContentResolved, host: &impl Host) {
    let _ = host.propose(Header::new("x-robots-tag", "noindex"));
    let _ = host.propose(Insert::head_end(Meta::name("description", "Boats")));
    let _ = host.propose(Insert::body_end(Html::new("<p>Closed.</p>")).on_kind("post").below("/blog/"));
}

fn on_request(request: &RequestReceived, host: &impl Host) {
    if request.path == "/old/" {
        let _ = host.propose(Redirect::to("/new/"));    // or Status::GONE
    }
    let _ = host.add_script(Insert::body_end(Script::new("https://stats.example/js/s.js").data("domain", "example.com")));
}
```

- `propose` and `add_script` give `Result<(), ProposeError>`: `Refused(Refusal)`, `Denied`, or `OutOfPhase`. `Refusal` has a variant for each number of [the results](host-interface.md#results), and one for numbers that a later version adds.
- An entry that does not belong at a place does not compile: `Insert::body_end(Meta::…)` is a type error, shown by a `compile_fail` doctest.
- `Recorder` keeps proposals as they were made, and can be told to refuse (`Recorder::refusing_proposals`).
- `Host` gets two functions with a default that refuses, so implementations of it made before still compile.
- For themes: the field `Request::status`, an `Option<u16>`.

## AssemblyScript (`@whispercms/sdk`)

`propose.status(410)`, `propose.redirect("/new/")`, `propose.header(name, value)`, `propose.meta(place, name, content)`, `propose.property(…)`, `propose.link(place, rel, href)`, `propose.html(place, html, when)`, and `propose.script(place, script, when)`. Each gives a `Proposed`, an enum with the same names. `Place` and `Load` are enums; `When`, `LinkDetails`, and `Script` are classes for what is optional. For themes: `request.status`, 0 without one. Every value of an exported enum is documented, which `cargo xtask check --only source-rules` checks.

## Build

From what the module imports: `propose-responses`, and for scripts also `add-scripts`, with `from` of the project's `scripts`. A module that imports either has `host_interface = "^0.3.2"`, and so has a theme whose `accepts` refuses something. `scripts` in a project that adds none is refused, as `optional` is.
