# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

| Item | Crate | Contract |
|------|-------|----------|
| `plugin_event::*` | domain | [data-model.md](../data-model.md). Pure. `Emission::parse(&[u8], &Declarations) -> Result<Emission, EmitRefusal>`; `Emission::for_subscriber(&self, &ExtensionId, &EventShape) -> PluginEvent`; `EventShape::fits` |
| `Surroundings::emit(&mut self, &[u8]) -> Result<(), EmitRefusal>` | application, changed port | By default refuses with `NotDeclared`. Conformance suite `surroundings` extended |
| `Sandbox::run` | application, changed port | links `emit`; asks `Call::allows` instead of `Phase::allows`; gives a plugin event by number 7. Conformance suite `sandbox` extended |
| `Invocation::not_emitted: BTreeMap<EmitRefusal, u64>` | application, changed | how often each reason was given |
| `Call::plugin_event(PluginEvent, during: EventName, work, time)` | application, new | its phase is that of `during` |
| `matching::settle(loaded, policy) -> Settled` | application, new | the greatest set of plugins whose required subscriptions fit; the same for any order of `loaded` |
| `RequestPhases`, `Answers` | application | unchanged: the bus sends plugin events within `propose`, `answer`, and `finalize` |
| `Toolchain::build` | application, changed port | `Built` has `emits` and `listens`. Conformance suite `toolchain` extended |

No port is new. Each changed port's fake in `testkit` changes with it, and passes the extended suite.
