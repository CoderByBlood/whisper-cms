# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

| Item | Crate | Contract |
|------|-------|----------|
| `proposal::*` | domain | [data-model.md](../data-model.md). `Proposal::parse(&[u8], &ProposalRules, clean) -> Result<Proposal, ProposalRefusal>`, where `clean` is `FnOnce(&str) -> Option<String>`; `Proposal::parse_script(&[u8], &ScriptSources)`; `Proposal::of_a_test(&Json, &ProposalRules, clean)`, for which every script address is granted. Pure |
| `Surroundings::propose(&mut self, HostCall, &[u8]) -> Result<(), ProposalRefusal>` | application, changed port | By default refuses with `TooLate`. Conformance suite `surroundings` extended |
| `Invocation::refused: BTreeMap<ProposalRefusal, u64>` | application, changed | How often each reason was given |
| `InsertionMarkup` | application, **new port** | `snippet(&self, html, &PermittedHtml) -> Option<String>`: nothing when something is not permitted; otherwise whole by itself, only what is permitted, and unchanged when given its own result. `places(&self, page) -> PagePlaces`: as a browser reads the page. Both pure |
| `KeptSnippets` | application, **new port** | `get_or_make(&self, html, make)`: what `make` gave for the same text, within a limit of memory; a refusal is not kept. A server has one, and its HTML rules are fixed at the start, so the text alone is the key |
| `RequestPhases::propose` | application, changed port | gives also `Option<Detour>`. An answer made of one is `Answer::Detour`, with the `route` that made its page |
| `RequestPhases::apply` | application, changed port | takes `Made<'_>`, and gives the trace headers, of which there are none outside development mode |
| `Answers::answer` | application, changed port | takes `Option<&Detour>`; ignores it where no page would be |
| `SitePage` | application, changed | `route` and `kind` of the page, which a built-in page does not have, and `added: Vec<AddedHeader>` |
| `EventBus::new` | application, changed | takes `Proposing`, which has the two ports, and the `PluginOrder`. `LoadedExtensions::order` gives the order for reports |
| `proposals::judge`, and `Judgement::apply` | application | pure: the same input gives the same decisions, and the same page. The harness of test files calls the same functions, through `TrialPorts::proposing` |

`InsertionMarkup` is implemented by `adapter-markup`, and `KeptSnippets` by `adapter-cache`. Both have a fake and a conformance suite in `testkit`, which the adapters pass.

**Telemetry**: metrics `whisper.proposals` by kind and decision, and `whisper.proposals.refused` by reason; the span `whisper.proposals.apply` with the number applied. A refusal is one warning a minute for each plugin, as calls out of phase are. No values.
