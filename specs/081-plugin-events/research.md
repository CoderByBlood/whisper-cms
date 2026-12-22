# Research: Plugin Events

Measurements are of prototypes outside the repository, on the developer's Mac (2026-12-22).

## R1. How a plugin emits

**Decision**: One host function, `whispercms:plugin-events.emit(address, length)`, that takes the JSON `{"event":"product.viewed","data":{…}}` and returns a number: taken, or why not. The name is the short one of the manifest; WhisperCMS adds the plugin's own full name.

**Rationale**: The build requests a capability for each imported module (feature 24, R10), so the module is its own and brings `emit-events`. As the emitter's name never comes from the module, nobody can pretend to be another. An answer at once is what FR-010 needs.

**Alternatives**: The number of the event instead of its name: saves some bytes, but a wrong number would send a wrong event, and reports could not name it.

## R2. How a subscriber gets one

**Decision**: `whispercms_event` is called with the event number 7, *an event of a plugin*, and `read` gives `{"event":"acme/shop:product.viewed","data":{…}}`, with only the values that the subscriber named, in the order of their names.

**Rationale**: One number, as a number for each subscription would depend on the order in a manifest. Modules made before never subscribe to it, so none sees a number it does not know. Naming only what is used gives least privilege, and lets an emitter add values without any effect (FR-005, FR-016).

## R3. Names and declarations

**Decision**: An event's full name is `publisher/plugin:name`. In the manifest, `[emits."name"]` declares and `[listens."publisher/plugin:name"]` subscribes, each with `values`, a table of names and types. The types are `text`, `integer`, `number`, `boolean`, and each with `[]` for a list; a `?` at the end says that the value may be missing.

**Rationale**: `/` and `:` cannot be in a host event's name, so the two never meet. Types as short texts keep a declaration on one line and readable in reports. An integer has 64 bits and a sign; a number is finite.

**Alternatives**: JSON Schema: far more than flat values need, and matching two schemas is hard to do and to explain. Adding names to `events`: a subscription needs its values too.

## R4. When subscriber and emitter match

**Decision**: By the values that the subscriber names. Each must be declared with the same type. One that may be missing at the emitter must be so at the subscriber; the reverse is fine. Which plugins are loaded is found by repetition: begin with all that started, leave out each whose required subscription has no match among the rest, until nothing changes.

**Rationale**: No version numbers to keep in step (approved with the spec). Repetition gives the same result whatever the order, and two plugins that need each other both stay.

## R5. When events are sent

**Decision**: The surroundings of a call collect what it emits, as they collect proposals. After the last handler of a host event, the bus sends what those handlers emitted that came to their end: in the order of the handlers, then of emission. Then comes the next host event. A call that handles a plugin event may not call `emit`, which `Call::allows` decides, from the phase and the kind of event.

**Rationale**: FR-014 without a queue that outlives the dispatch. The bus calls the sending from one place and sending never calls itself, so a second level cannot be written by accident.

## R6. Who pays

**Decision**: What a handler left of its share, in work and time, is divided equally among all calls that its events cause. The least part is 100,000 units and 0.1 ms; below it, none of these calls is made. A call that uses up its part counts neither as a failure nor as a success for quarantine, as one that found no free place.

**Rationale**: The sum stays within the share, so every bound of feature 22 holds with no change to other handlers (FR-018). The number of calls is known before the first, so the parts do not depend on what earlier ones used. 100,000 units is about 50 µs of work. An emitter with 20 subscribers that left everything gives each 1,000,000 units and 2.5 ms.

**Consequence**: 200 calls at most, such as 10 events to 20 subscribers. A plugin that emits more to so many gets a line in the log. An author who emits needs to leave work for it, which the documentation says.

**Alternatives**: A budget of its own: requests could take longer than today. Counting subscribers in the division of the request's budget: every handler would get less, even when nothing is emitted. Giving what one call leaves to the next: a later plugin's limit would depend on an earlier one.

## R7. Who may receive

**Decision**: The bus knows the host event during which something was emitted. During an event of a request it leaves out subscribers without `observe-requests`; during a system event it leaves out nobody. The two lists are made once, at the start.

**Rationale**: The approved answer 1A. An emitter cannot keep what it saw of a request for a later system event, because no memory survives an invocation (feature 21).

## R8. Proposals of subscribers

**Decision**: A subscriber's call gets the same surroundings as any handler of the host event during which it runs: same path, and the page made or not. Its proposals are collected under its own place in the order.

**Rationale**: Answer 2A, without a rule of its own. A status or redirect is decided after everything of *propose* was sent, so subscribers take part in it.

## R9. Numbers arrive as they were sent

**Measured**: Read back from their shortest text, decimals with random bits are wrong in the last digit in 30 % of cases with `serde_json` as the project uses it, and in none of a million with its feature `float_roundtrip`, at 7.4 instead of 6.9 ns each. AssemblyScript's `parseFloat` is wrong in 1.5 %, and in none of 200,000 prices or everyday numbers. Its way of writing numbers was always right.

**Decision**: Switch `float_roundtrip` on for the workspace. In the AssemblyScript SDK, a small function reads decimals: at most 15 digits with a power of ten up to 22 by one exact step, everything else by comparing whole numbers of any size. Themes' numbers use it too.

**Rationale**: SC-009. Without it a price could differ between two plugins, rarely and without any trace.

## R10. The SDK in Rust

**Decision**: A macro `event!` makes a struct for an event, with the types of its fields as the types of its values, and `plugin!` gets `emits: [Type]` and `events: [Type => handler]`. The declarations go into the section `whispercms-sdk`, from which the build writes the manifest. `host.emit(&value)` takes only types made by `event!` with a short name.

**Rationale**: One place for each event, checked by the compiler. A type that is not in `emits` is refused when emitted, and `Recorder` refuses it too, so a native test finds it.

**Alternatives**: A derive macro: needs a crate of procedural macros and their dependencies.

## R11. The SDK in AssemblyScript

**Decision**: Declarations are in `package.json` under `whispercms.emits` and `whispercms.listens`. The build writes a class for each into `assembly/events.ts` of the project before it compiles. The project exports a handler with the name of the class in lowerCamelCase, such as `productViewed(event: ProductViewed)`; `as` gives another name when two would be the same. An existing file without the build's first line is never overwritten.

**Rationale**: AssemblyScript has no macros and cannot list the fields of a class. Themes already bind in `package.json` what the code cannot say. The generator is Rust, so it is tested and covered.

**Alternatives**: A compiler transform with decorators: a program in JavaScript that depends on internals of the compiler. One method that names each value for reading and writing: the build cannot learn from it what is declared without running the module.

## R12. Optional subscriptions in a project

**Decision**: The project's setting `optional`, which names capabilities that the plugin can do without, may also name events of other plugins by their full names. All others are required.

## R13. The host interface's version

**Decision**: 0.3.3. Everything is an addition. The build asks for `^0.3.3` only for a plugin that emits or listens; all others are built as before (FR-028).
