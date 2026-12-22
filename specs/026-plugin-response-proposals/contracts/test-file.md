# Contract: Test Files

Adds to those of features 24 and 25; `format` stays 1.

**A plugin**: `expect.proposals` lists all that were taken, in order, as in [the host interface](host-interface.md#proposals); `expect.refused` counts refusals by name. A test's `scripts` are the granted addresses, by default those that the manifest wants.

```toml
[[test.step]]
send = "content.resolved"
address = "/blog/boats/"
[test.step.expect]
proposals = [{ insert = "body-end", html = "<p>Closed.</p>" }, { header = ["x-robots-tag", "noindex"] }]
refused = { source = 1 }
```

**A theme**: `proposals` of a step are those of plugins, in order, each with `from`, the plugin's name. `expect.decisions` has the decision on each. `expect.page`, `status`, and `headers` then see the page as it is sent.

```toml
[[test.step]]
get = "/blog/boats/"
proposals = [{ from = "acme/notice", insert = "body-end", html = "<p>Closed.</p>" }]
expect = { decisions = ["applied"], page = ["<p>Closed.</p>"] }
```

A proposal of a theme's test that the host would refuse is a mistake of the file, reported at its place; every script address counts as granted there. The expectations are also in `whispercms-test`, where a proposal that is none is `Error::NoProposal`.
