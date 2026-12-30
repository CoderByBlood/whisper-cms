# Extensions

An extension adds to what a site can do. A **plugin** adds behaviour, and a **theme** presents the
site. Each comes as a **package**: a folder with a manifest, a WebAssembly module, and, for a theme,
templates and assets. Its **publisher** signs it, and a site accepts only packages signed by
publishers that its policy trusts.

This version of WhisperCMS checks, installs, and loads packages, and runs their modules in a sandbox:
plugins handle the [events](#events) of the server and of each request, [propose](#proposals) changes to
pages, tell each other [what happens in them](#events-of-plugins), and answer at [addresses of their own](#endpoints), and the theme that the site names shows its pages. [Themes](themes.md) describes how to choose
one, and how to write one.

Extensions are written in Rust or in AssemblyScript with the SDK, which `whisper` builds, tests, and
packages: [Write a plugin](#write-a-plugin), and [Write a theme](themes.md#write-a-theme). The [host interface](#the-host-interface-for-modules)
that the SDK uses is documented in full for other languages.

## Write a plugin

The SDK has the same events and commands in both languages. `whisper extension build` compiles a
project, writes its manifest from what the module does, and checks the package as every site will.
`whisper extension test` runs it as a server would: the same sandbox, capabilities, budgets, and
quarantine, with events that test files describe.

### Start a project

```sh
whisper extension new hello --id acme/hello --language rust
```

This writes the folder `hello` with a plugin that logs the path of each request and gives authors the
[component](components.md) `notice`, a test file for each, a `README.md` with the next commands, and a `.gitignore`; for Rust,
also a test in Rust. With `--media` it is a plugin that [provides media](media.md#write-a-provider) instead. Use
`--language assemblyscript` for AssemblyScript. The publisher's name, `acme`, is yours: it is the one
that sites trust ([Use an extension](#use-an-extension)).

The project depends on the SDK of the same version as `whisper`, from WhisperCMS's repository. With
`--sdk git:<tag-or-commit>` it uses another version, and with `--sdk <folder>` a checkout of WhisperCMS.
A folder that exists and is not empty is refused, and nothing is written. The commands are described in
[usage](usage.md#extensions).

To build it, Rust needs version 1.100 or later, with the target `wasm32-unknown-unknown` (`rustup
target add wasm32-unknown-unknown`). AssemblyScript needs Node.js; run `npm install` once in the project, which
installs the compiler and the SDK.

### Handle events

In Rust, a handler is a function of the event's data and the host, and `plugin!` names the handler of
each event:

<!-- file: crates/whisper/tests/fixtures/sdk/rust/hello/src/lib.rs -->
```rust
//! Logs the path of each request.

use whispercms::{Host, RequestReceived};

fn on_request(request: &RequestReceived, host: &impl Host) {
    let _ = host.info(&request.path);
}

whispercms::plugin! {
    request_received: on_request,
}
```

In AssemblyScript, `assembly/index.ts` exports a function named after each event that it handles, and
nothing else:

<!-- file: crates/whisper/tests/fixtures/sdk/assemblyscript/hello/assembly/index.ts -->
```ts
// Logs the path of each request.

import { RequestReceived, log } from "@whispercms/sdk";

export function requestReceived(request: RequestReceived): void {
  log.info(request.path);
}
```

| Event | Rust: data | Rust: `plugin!` | AssemblyScript: data | AssemblyScript: export |
| ----- | ---------- | --------------- | -------------------- | ---------------------- |
| — | — | `start` | — | `start` |
| `request.received` | `RequestReceived` | `request_received` | `RequestReceived` | `requestReceived` |
| `content.resolved` | `ContentResolved` | `content_resolved` | `ContentResolved` | `contentResolved` |
| `response.answering` | `ResponseAnswering` | `response_answering` | `ResponseAnswering` | `responseAnswering` |
| `response.sent` | `ResponseSent` | `response_sent` | `ResponseSent` | `responseSent` |
| `system.started` | `SystemStarted` | `system_started` | `SystemStarted` | `systemStarted` |
| `system.stopping` | `SystemStopping` | `system_stopping` | `SystemStopping` | `systemStopping` |
| `content.changed` | `ContentChanged` | `content_changed` | `ContentChanged` | `contentChanged` |

`start` runs once when a server starts, before it listens, and gets no event. The data has the values
of [the data of an event](#the-data-of-an-event), with their names in each language's style
(`content_length` and `contentLength`), a header that the request or the answer does not have as
`None` or `null`, and `was_cut(name)` or `wasCut(name)`, which says whether the host cut a value. Values
that the SDK does not know are ignored, so a plugin keeps working when later versions of the host
interface add some.

What a handler can do:

| Command | Rust (`host`) | AssemblyScript |
| ------- | ------------- | -------------- |
| Write a line to the site's log | `debug`, `info`, `warning`, `error(text)`, or `log(level, text)`: `Result<(), LogError>` | `log.debug`, `log.info`, `log.warning`, `log.error(text)`, or `log.write(level, text)`: `Logged` |
| Read the event again | `event::<E>()`: `Result<E, ReadError>` | `events.read<E>()`, or `events.readWith<E>(capacity)`: `E` or `null`, and `events.lastError` |

A line that the host does not take, because the site does not grant `log`
(`LogError::Denied`, `Logged.Denied`) or the invocation wrote as many as it may (`LogError::OverLimit`,
`Logged.OverLimit`), is not an error that a handler has to stop for. Reading an event fails when there
is none, as in `start` (`ReadError::OutOfPhase`, or `"out of phase"`).

A panic in Rust, and a `throw` or a failed `assert` in AssemblyScript, writes its message to the log as
an error, and the invocation ends with a fault, which counts towards [quarantine](#quarantine). So does
data that the SDK cannot read, with the reason. In Rust, handlers are ordinary functions, so the
crate's own unit tests can call them with `whispercms::Recorder`, a host that keeps the lines written.

The SDK keeps what is `unsafe` to itself: the functions that a module exports need it, and `plugin!`
allows it for them alone. A plugin's crate may therefore `deny` the lint `unsafe_code`, as the new
project does, but not `forbid` it, which nothing can lower.

### The settings of a project

`whisper extension build` writes the [manifest](#the-manifest) from the project's settings and from the
module. A Rust project has its settings in `Cargo.toml`, and an AssemblyScript project in
`package.json`:

| Manifest | Rust: `Cargo.toml` | AssemblyScript: `package.json` |
| -------- | ------------------ | ------------------------------ |
| `id` | `package.metadata.whispercms.id` | `whispercms.id` |
| `version` | `package.version` | `version` |
| `name` | `package.metadata.whispercms.name` | `whispercms.name` |
| `description` | `package.description` | `description` |
| `license` | `package.license` | `license` |
| `homepage` | `package.homepage` | `homepage` |
| `capabilities` | `package.metadata.whispercms.optional` | `whispercms.optional` |
| `capabilities` | `package.metadata.whispercms.scripts` | `whispercms.scripts` |
| `templates` | `package.metadata.whispercms.templates` | `whispercms.templates` |
| `widgets` | `package.metadata.whispercms.widgets` | `whispercms.widgets` |
| `components` | `package.metadata.whispercms.components` | `whispercms.components` |
| `media` | `package.metadata.whispercms.media` | `whispercms.media` |
| `discovery` | `package.metadata.whispercms.discovery` | `whispercms.discovery` |
| `accepts` | `package.metadata.whispercms.accepts` | `whispercms.accepts` |

What a site can choose, the extension's own [`settings`](#settings) in the manifest, come from `setting!` and from `plugin!` or `theme!` in Rust, and
from `whispercms.settings` in AssemblyScript. The [events of plugins](#events-of-plugins), `emits` and `listens` in the manifest, come from `event!` and `plugin!` in Rust. In AssemblyScript,
`whispercms.emits` and `whispercms.listens` declare them. The [endpoints](#endpoints) come from `endpoint!` and `plugin!` in Rust, and from
`whispercms.endpoints` in AssemblyScript. The [services](#calling-services) come from `service!` and `plugin!` in Rust, and from
`whispercms.services` in AssemblyScript.

A theme's [routes](themes.md#routes) come from `theme!` in Rust. In AssemblyScript, `whispercms.kind` is `"theme"`, and
`whispercms.routes` binds the routes that the name of a function cannot say.

The manifest subscribes to the events that the module handles, and requests what the module uses: `log`
for the log, `propose-responses` when it makes [proposals](#proposals), `add-scripts` when it adds scripts, `read-content` when it reads [published content](#published-content), `guide-crawlers` when it says something to crawlers or about the sitemap, `follow-content` when it handles [`content.changed`](#hear-what-changed), `observe-requests` when it handles the events of requests, `emit-events` when it emits
[events of its own](#events-of-plugins), `serve-endpoints` when it has [endpoints](#endpoints), `read-settings` when it has [settings](#settings), `serve-media` when it [provides media](#media-with-a-service), and `call-services` and `wait-for-services` when it
[calls services](#calling-services). Each is `required`, unless
`optional` names it, and then the plugin runs without it where it is not granted. A plugin that only listens to other plugins requests
`observe-requests` as optional. `optional` may also name an event of another plugin. `host_interface` is
the SDK's, `^0.3.2` for a plugin that proposes something, `^0.3.3` for one that emits or listens, `^0.3.4` for one with endpoints, `^0.3.5` for one that calls services, `^0.3.6` for one with settings, `^0.3.7` for a theme with the route `search`, `^0.3.8` for a theme with a route for feeds, `^0.3.9` for a theme that says something about its templates, `^0.3.11` for a theme with locations for menus, `^0.3.12` for a theme with regions and a plugin with widgets, `^0.3.13` for a plugin with components, `^0.3.14` for one that provides media, `^0.3.15` for a plugin that reads published content, and for an extension that says something to crawlers or about the sitemap, and `^0.3.16` for a plugin that hears what changed. What a theme says in `accepts` about menus, widgets, or feeds needs the version of these too. `optional` naming something that the module does not use is
refused. `scripts` are the addresses that a plugin that adds scripts wants them from, `templates` is what a theme says about its templates, and `accepts` is what a theme
[accepts of plugins](themes.md#what-plugins-propose).

### Build

```sh
whisper extension build
```

This compiles the project in the current folder, or in the folder named, with `cargo` or with the
AssemblyScript compiler, and writes `package/extension.toml` and `package/module.wasm`, and for a theme its
`templates/` and `assets/`; `--out` names another folder. A module that the host would refuse is refused here, with the same problem. Building the
same project again with the same compiler gives the same bytes. The compiler's messages are shown as it
gave them.

### Test

A test file describes the events to send, what the site grants, and what each must give.
[Themes](themes.md#test-it) have steps of their own. This is one for a plugin:

<!-- file: crates/whisper/starters/rust/tests/hello.toml -->
```toml
# Run with `whisper extension build`, then `whisper extension test`. Each test sends events to the
# plugin as a server would, and says what each must give.
format = 1

[[test]]
name = "logs the path of each request"

[[test.step]]
send = "request.received"
path = "/hello"
expect = { outcome = "completed", lines = [{ level = "info", text = "/hello" }] }
```

```sh
whisper extension test
```

This runs every file `tests/*.toml` of the project, in the order of their names, against the package
in `package/`; it can also be given files, or `-` for standard input. Each test starts as a server does:
it checks and loads the package, grants what the site would, and runs `start`. Then it sends each step's
event as a server would build it, and compares what happened with what the step expects:

```text
tests/hello.toml
  ok    logs the path of each request
tests/notice.toml
  ok    shows a warning
  ok    tells an author what a notice can be
3 tests, 0 failed
```

A failed test names its file, its step, and each difference, and the exit status is 1. The package is
not signed for this: `whisper extension test` runs it only here, never for a site.

| Key | Type | Default | Meaning |
| --- | ---- | ------- | ------- |
| `format` | integer | required | `1`. |
| `[[test]]` `name` | string | required | The test's name, unique in the file. |
| `grants` | array of capabilities | what the manifest requests | What the site grants. |
| `scripts` | array of texts | what the manifest wants | The addresses that the site lets [scripts](#proposals) come from. |
| `settings` | table | none | Values for the [settings](#settings) that the extension declares, as a settings file has them below `[settings]`. Before the first `[[test]]`, a table `[settings]` has values for all tests of the file, and a value of the test takes the place of that. |
| `kept_out` | boolean | `false` | For a theme: that the site asks search engines to stay away, as the [templates](discovery.md#for-authors-of-themes) then say. |
| `component` | text | none | Markdown with the plugin's [components](components.md#offer-components-in-a-plugin), as an author writes it. Such a test has no `start` and no steps, only `expect.html` and `expect.problems`. |
| `library` | table of texts | none | The values that a site gives a plugin which [provides media](media.md#write-a-provider), for a test with `component`: the text can then show `library:test/…`. |
| `refused_settings` | array of texts | none | The places that the check of the settings must refuse, such as `"rates[2].country"`, and no others. Such a test has no `start` and no steps. |
| `moment` | date and time in UTC | none | The moment of every call, without quotes, such as `2026-12-23T10:00:00Z`; required in a test with a `call`. |
| `site` | text | none | Before the first `[[test]]`: the folder of a site, relative to the test file, with `site.toml`, `content/`, and perhaps `media/`. A plugin that reads [published content](#published-content) reads that of this site, as visitors see it at `moment`, which is then required. Without it the plugin finds nothing. |
| `secrets` | table of texts | none | [Secrets](#prove-who-sent-a-message) made up for the test, each by what the plugin calls it. No report shows them. |
| `[test.start]` | expectations | none | What `start` must give, when the plugin has one. |
| `[[test.step]]` `send` | event | required | The event to send, such as `request.received`. |
| `method`, `path`, `query`, `headers` | text, text, text, table of texts | `"GET"`, `"/"`, none, none | The request, for `request.received`. Only the headers that the host passes reach the plugin. |
| `feed` | `rss` or `atom` | none | That the request is for a [feed](themes.md#feeds) of this format, for `request.received`, `response.answering`, and `response.sent`. |
| `kind`, `address` | text, text | `"post"`, `"/"` | The content, for `content.resolved`: `post`, `page`, or a declared type. |
| `status`, `headers` | integer, table of texts | `200`, none | The answer, for `response.answering`. |
| `shows` | path | none | The address of the item of `site` that the page shows, for `content.resolved`, `response.answering`, and an event of another plugin during these. |
| `status`, `bytes`, `complete`, `milliseconds` | integer, integer, boolean, integer | `200`, `0`, `true`, `0` | What was sent, for `response.sent`. |
| `commit` | text | 40 zeroes | The commit, for `system.started` and `system.stopping`. |
| `changes` | array of tables | required | What [changed](#hear-what-changed), for `content.changed`: 1 to 50, each with `change` (`published`, `changed`, or `removed`), `kind`, `address`, and perhaps `former`. |
| `sitemap` | `true` | — | In the place of `send`: ask what the extension [decides about the sitemap](#deciding-about-the-sitemap) of `site`. |
| `robots` | `true` | — | In the place of `send`: look at what the extension [declares for crawlers](#tell-crawlers-what-not-to-read). |
| `values` | table | none | The values, for an [event of another plugin](#events-of-plugins), whose full name `send` has. They must be those that the manifest names. |
| `during` | event | `content.resolved`, or `system.started` without `observe-requests` | The event of WhisperCMS during which the other plugin emitted it. |
| `call` | path | — | In the place of `send`: the [endpoint](#endpoints) to call, by its path below the plugin's address, with a query if need be, such as `/orders/17/paid?from=shop`. |
| `method`, `headers` | text, table of texts | `"GET"`, none | The request, for `call`. |
| `message`, `message_file` | text, path | none | The message, for `call`: a text, or a file, below the folder of the test file. |
| `sign` | text | none | The secret, one of `secrets`, with which the message gets a right proof of the form that the endpoint needs. Headers that `headers` gives take the place of those of the proof. |
| `signed_at` | date and time in UTC | `moment` | When `sign` signs it. |
| `expect.outcome` | text | any | `completed`, `fault`, `bad-answer`, `out-of-work`, `out-of-time`, `overdue`, `over-budget`, `busy`, `used-up`, `not-loaded`, `not-subscribed`, `quarantined`, or for a `call` also `not-called` (404 or 405), `no-secret`, `too-large`, or `unproven`. |
| `expect.status`, `expect.type`, `expect.headers`, `expect.redirect` | integer, text, table of texts, path | any | What the caller of an endpoint gets, for `call`. |
| `expect.content`, `expect.content_file` | text, path | any | The content that the caller gets: a text, or what a file has. |
| `expect.fault` | text | any | Text that the reason of a fault contains. |
| `expect.lines` | array of `{ level, text }` | any | Every line written, in order. |
| `expect.lines-left-out` | integer | any | The lines over the limit. |
| `expect.denied` | table of capabilities to integers | any | The calls denied for each capability; those not named, none. |
| `expect.out-of-phase` | table of calls to integers | any | The calls made where the phase does not allow them, such as `log.write` or `events.read`; those not named, none. |
| `expect.proposals` | array of tables | any | Every [proposal](#proposals) that is taken, in order, with its HTML as the page gets it. |
| `expect.refused` | table of reasons to integers | any | The proposals refused for each [reason](#proposals), such as `source`; those not named, none. |
| `expect.emitted` | array of `{ event, values }` | any | Every [event](#events-of-plugins) that the plugin emits and that is taken, in order. |
| `expect.not_emitted` | table of reasons to integers | any | The events refused for each [reason](#refused-events), such as `values`; those not named, none. |
| `expect.adds`, `expect.leaves_out` | arrays of paths | any | For `sitemap`: every address that is in the sitemap because of the extension, and every one that is not. |
| `expect.not_added` | table of paths to reasons | any | For `sitemap`: every address that it wanted to add and that is not there, with the [reason](#deciding-about-the-sitemap). |
| `expect.robots` | array of texts | any | For `robots`: every line that robots.txt has because of the extension. |

An expectation that is not given is not compared. A key that is not in the table, or does not belong to
the step's event, a value of the wrong type, and two tests with the same name are refused before anything
runs, with the file, the line, and the column. A handler that runs on and on is stopped by its budget,
which is counted in units of work, or by its time, which depends on the computer: expect `over-budget`,
which is either, for the same result everywhere.

A Rust project can write the same tests in Rust with the crate `whispercms-test`, which builds the plugin
and runs `whisper extension test` on it, so `cargo test` runs them:

<!-- file: crates/whisper/starters/rust/tests/hello.rs -->
```rust
//! The same test in Rust, run by `cargo test`: it builds the plugin with `whisper extension build`
//! and runs it with `whisper extension test`. It runs the `whisper` that the environment variable
//! `WHISPER` names, or else the one on the `PATH`.

use whispercms_test::{Expect, Level, Outcome, Plugin, Step};

#[test]
fn logs_the_path_of_each_request() {
    let plugin = Plugin::build(env!("CARGO_MANIFEST_DIR")).unwrap();
    plugin
        .test("logs the path of each request")
        .send(
            Step::request("GET", "/hello")
                .expect(Expect::outcome(Outcome::Completed).line(Level::Info, "/hello")),
        )
        .run()
        .unwrap()
        .assert_passed();
}
```

It runs the `whisper` that the environment variable `WHISPER` names, or else the one on the `PATH`.

### Publish

Seal and sign the package, check it, and install it in a site, as [Publish an
extension](#publish-an-extension) describes:

```sh
whisper extension seal package
ssh-keygen -Y sign -f ~/.ssh/your-key -n whispercms-extension package/files.sha256
whisper extension validate package
whisper extension install package --site path/to/site
```

## What a signature does not say

A signature says who made an extension, and that nobody changed it since. It does **not** say that
the extension is safe, does what its description says, or has no mistakes. Trusting a publisher
means trusting what they make and how they keep their key. WhisperCMS never calls an extension safe.

What an extension can do is limited all the same: it runs in a [sandbox](#the-sandbox), and has only
the [capabilities](#capabilities) that the site grants it.

## Use an extension

1. Get the package from its publisher, as a folder.
2. Install it in the working copy of the site:

   ```sh
   whisper extension install gallery
   ```

   The first time, this is refused with `unknown-publisher`. The message shows the fingerprint of the
   key that signed the package, and the lines to add to the policy.
3. Compare the fingerprint with the one that the publisher gives in a place you trust, such as their
   own website, and not in the package. If they are the same, add the lines to
   `policy/publishers.toml` ([policy](policy.md#publishers-file)), and install again.
4. `whisper extension install` also lists what the extension requests, and the lines that grant it.
   Decide what to allow, and add these lines to `policy/grants.toml`
   ([policy](policy.md#grants-file)).
5. Commit `policy/` and `extensions/` with your signature. Whoever signs the commit must be allowed
   to change these paths.
6. Start the server with that commit. `whisper serve` lists the extensions that it loaded, each with
   what it may use.

To install another version, add `--replace`. To remove an extension, delete its folder
`extensions/<publisher>/<name>/` and commit. The commands are described in
[usage](usage.md#extensions).

Every package is checked again, completely, at every start, as its files are in the commit that is
served. Then it is tried once. One that is refused, or that fails, is not loaded: the server warns and
serves the site without it. `whisper validate` reports every problem that can be found without running
anything before you commit.

## Capabilities

A **capability** is the right to use one part of what WhisperCMS offers to extensions. The manifest
says which ones an extension requests, and the site's policy which ones it is granted. An extension has
a capability only if both say so, and there is no grant for every extension.

| Capability | What it allows |
| ---------- | -------------- |
| `add-scripts` | add scripts to pages; it, and whoever controls the scripts' addresses, can change what visitors see and read what they enter on the page |
| `call-services` | send what it knows to the services named in the grant, and get their answers |
| `emit-events` | send events to other plugins, which can tell them about visitors' requests |
| `follow-content` | hear which published content appears, changes, or is taken away |
| `guide-crawlers` | add addresses to the sitemap, leave addresses out of it, and tell crawlers what not to read, which decides what search engines find |
| `log` | write lines to the site's log |
| `observe-requests` | receive the method, path, query, and some headers of each visitor request, and what other plugins tell about requests |
| `propose-responses` | suggest changes to pages: a status, a redirect, headers, how long pages are kept, and HTML |
| `read-content` | read all published content of the site |
| `read-settings` | read the settings that you give this extension in its folder below `settings/` |
| `serve-endpoints` | answer at addresses of its own, to which anybody on the internet can send messages |
| `serve-media` | let visitors load media from the hosts in the grant; each host sees the network addresses of your visitors |
| `wait-for-services` | let callers of its endpoints wait up to 3 seconds for these services |

```toml
[capabilities.log]
need = "required"
```

`need` is `required` if the extension cannot do without it: it is not loaded until it is granted. It
is `optional` if it can: the extension is loaded, and each use is denied, counted, and told in the log.
The module must not use a capability that the manifest does not request.

`add-scripts` needs `propose-responses` too, and its grant names the addresses that scripts may come from:

```toml
[grants."acme/stats"]
capabilities = ["observe-requests", "propose-responses", "add-scripts"]
scripts = ["https://stats.example/js/"]
```

`observe-requests` is no function to call: it decides whether the extension receives the
[events](#events) of visitors' requests. Without it, an extension that requires it is not loaded, and
one that requests it as optional receives only the events of the system.

`whisper validate` also tells of grants and requests that do not match. These notices are no problems:

| Code | Meaning | What to do |
| ---- | ------- | ---------- |
| `optional-not-granted` | An extension runs without something that it could use. | Grant it if you want to, with the lines that are shown. |
| `needless-grant` | A grant of something that the extension does not request. | Delete it, so that a later version does not have it unnoticed. |
| `theme-not-chosen` | Themes are installed, and `site.toml` names none. | Write `theme = "publisher/name"` under `[site]`, or keep the built-in pages. |
| `never-accepted` | A plugin may propose, and the theme of the site accepts nothing of it. | Take the grant back, or choose another theme. |
| `events-not-matched` | An installed plugin needs an event of another, and the two do not fit, so a server does not load it. Only an install tells of this as a notice. | Install the other plugin, or versions that fit. |
| `events-left-out` | A plugin runs without an event of another that does not fit. | The same, if you want the plugin to have it. |
| `never-emitted` | A plugin listens to one that may not emit events. | Grant the other `emit-events`, if you want to allow it. |
| `parent-needed` | A child theme was installed, and its parent is not there, or does not fit it. | Install a version of the parent that fits, before you commit. |
| `proof-dropped` | Anybody can send messages to an endpoint, where the version before needed a proof of who sent them. | Ask the publisher why, before you commit the new version. |
| `requests-not-observed` | A plugin listens to others and may not observe requests, so it is told only of what they emit while the server starts or stops. | Grant it `observe-requests`, if you want to allow it. |
| `service-not-granted` | A plugin may call some of its services, and this one is not granted. | Add it to `services` in the grant, if you want to allow it. |
| `needless-service` | A grant of a service that the plugin does not declare. | Delete it, or correct the host. |
| `settings-not-installed` | There are settings for an extension that is not installed. | Delete them, or install the extension. |
| `search-without-rules` | The site has a search, and names no [language](configuration.md#search), or one without rules here, so words are found only as they are written. | Write `language` under `[site]`, or leave it. |
| `discovery-not-used` | Rules of an extension [for crawlers](#tell-crawlers-what-not-to-read) are not in robots.txt; the message says why: they could take away what the site allows, they would shut out all crawlers, the policy does not grant `guide-crawlers`, the site is below a path, or the file would become too long. | Nothing, if the site is as you want it; else do as the notice says. |
| `robots-elsewhere` | The site is below a path, and crawlers look for [robots.txt](configuration.md#crawlers) at the top of a host only. | Add the line that the notice gives, with the address of the sitemap, to the robots.txt of the host. |
| `hidden-front-page` | The site names a page for its [front page](configuration.md#the-front-page) that visitors do not see: it, or one above it, is a draft, private, or has a date in the future. | Publish it, or name another page. |
| `template-never-used` | A theme leaves the choice of its templates to WhisperCMS, and the name of this one looks like one that WhisperCMS chooses, but is none, such as `categry-news` or `category-Boats`. | Rename it as the notice says. If your code names the template, nothing is wrong. |
| `template-not-offered` | An item asks for a [template](content.md#fields-of-a-post) that the active theme does not offer, or not for items of its kind. It is shown without it. | Name one that the notice lists, or delete `template`. |
| `hidden-menu-entry` | An entry of a [menu](configuration.md#menus) leads to what visitors do not see now, and is left out: a draft, something private, an item whose date has not come or that is below a hidden one, or a list with nothing in it. | Nothing, or publish it: the entry comes with it. |
| `menu-not-shown` | A menu is assigned to no location that the site shows, and no widget shows it. | Assign it to one that the notice lists, or delete it. |
| `later-value` | A template reads `discovery`, and the theme says that it also works with versions of WhisperCMS that do not have it. The message says where. | Write `host_interface = "^0.3.15"` in the manifest, or leave it: an older version writes nothing there. If your code gives the page a value `discovery` of its own, nothing is wrong. |
| `undeclared-location` | A template reads `menus.<name>`, and the theme declares no location of that name. The message says where. | Declare it, or correct the name. If your code gives the page a value `menus` of its own, nothing is wrong. |
| `hidden-widget` | Visitors do not see a [widget](configuration.md#widgets) now: there is nothing that it could list, the site has no search, its menu is empty, or the plugin that gives it may not propose, or is refused by the theme. | Nothing, if it is to come with the content. Otherwise do what the notice says. |
| `region-not-in-theme` | Widgets are placed in a region that the active theme does not have. The built-in pages have none. | Place them in one that the notice lists. |
| `missing-component` | Content uses a component, and no sound plugin of the site has it. The message says where, and why if the plugin was refused. | Install the plugin, or solve its problems. Until then visitors get what stands inside the tags. |
| `inside-not-formatted` | The text inside a component is shown as it is written. | Leave an empty line after the tag, and one before its end. |
| `unused-pattern` | Nothing shows a pattern. | Use it, or delete its file. |
| `component-form-not-used` | A template of the theme shows a [component](components.md#show-a-component-in-a-theme) that the site does not have. The message says where. | Correct the name, install the plugin that has it, or leave the template for sites that do. |
| `alt-is-file-name` | The text of a picture in content is the name of its file. The message says where. | Write what the picture [shows](content.md#pictures-need-a-text). |
| `link-without-name` | A link in content has nothing in it but a decorative picture, so somebody who hears the page does not learn where it leads. | Write where it leads as the text of the picture, or as words beside it. |
| `library-not-usable` | A [library](configuration.md#libraries) of the site cannot be used: its plugin is missing, refused, provides no media, or is not granted what it needs, or a value is missing. The message says why, and which items use it. | Do what the notice says. Until then pictures are shown as their texts. |
| `library-not-used` | Nothing uses a library. | Reference a medium of it, or delete it from `site.toml`. |
| `media-not-shown` | Items have a gallery or attachments, and no template of the site's theme names them. A theme without templates gets no such notice, as WhisperCMS cannot see what its code reads. | Show `item.gallery` or `item.attachments` in a template, choose another theme, or put the media into the text. |
| `undeclared-region` | A template reads `regions.<name>`, and the theme declares no region of that name. The message says where. | Declare it, or correct the name. If your code gives the page a value `regions` of its own, nothing is wrong. |
| `location-not-in-theme` | A menu is assigned to a location that the active theme does not have. The built-in pages have only `primary`. | Assign it to one that the notice lists. |
| `grant-without-extension` | Grants for an extension that is not installed. | Delete them, or install the extension. |

## Settings

A plugin or a theme can **declare settings**: what a site can choose, such as the currency of a shop or the
colour of a theme. The site gives them values in its repository. They are checked before anything runs, and
the extension reads the checked values, and only its own.

### Set up an extension

`whisper extension validate` and `whisper extension install` list the settings of an extension, each with its
type, its rules, and its default, and show the lines for those that need a value. Write the values into
`settings/<publisher>/<name>/settings.toml` of the site's repository. For the extension `acme/shop` this is
`settings/acme/shop/settings.toml`:

```toml
schema = 1

[settings]
currency = "EUR"

[[settings.rates]]
country = "AT"

[[settings.rates]]
country = "DE"
price = 6.9
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `schema` | integer | yes | — | The version of this format: 1. |
| `settings` | table | no | — | The value of each setting, by its name. |

Every `[[settings.rates]]` is one entry of the group `rates`. A date is a date and time in UTC, without
quotes, such as `2026-12-24T08:00:00Z`; an offset such as `+02:00` is refused, as it says nothing of the
rules of a time zone. Pages show dates in the site's own time zone. A setting without a value has its
default, and one without a default has none. A list or a group without entries counts as no value.

Then grant the extension `read-settings` ([capabilities](#capabilities)), run `whisper validate`, and commit.
A change has an effect once its commit [comes into force](live-content.md#what-comes-into-force-by-itself), for all of the site at once.
WhisperCMS never writes these files: they stay as they are when an extension is installed, replaced, or
removed. When you install another version, the report says which values no longer fit.

**Everybody who can read the site's repository can read settings. Keep passwords and keys in the
[secrets store](secrets.md#secrets-of-plugins), and do not write personal data of visitors into settings.**

### Environments

What differs in one [environment](configuration.md#site-configuration) goes into a file of its own beside the
shared one: `settings/acme/shop/settings.staging.toml` has values for `staging` only.

```toml
schema = 1

[settings]
days = 1
```

| Where the value is | Source in reports |
| ------------------ | ----------------- |
| in the file of the environment | `own` |
| else in `settings.toml` | `shared` |
| else in the manifest | `default` |
| nowhere | `none` |

Each value takes the place of the one below it as a whole: the entries of two lists or groups are never
mixed. As both files are in every branch, merging one environment into another changes nothing about which
value is meant for which. `whisper validate` checks the files of every environment.

### What a mistake does

`whisper validate` reports every mistake at its place, and never with the value.

| Mistake | What a server does at its start |
| ------- | ------------------------------- |
| in the shared file, or that of the server's environment, or a needed value is missing there | does not load the extension, and serves everything else |
| the same for another environment | warns |
| a file for an environment that the site does not have, or a file that is no settings file | warns |
| files for an extension that is not installed | tells of it, as they may be there for later |

When the theme that shows the site is not loaded, the built-in pages are shown.

### Declare a setting

In the manifest, each setting is a table `[settings.<name>]`. A name has lower-case letters, digits, and `_`,
begins with a letter, and is at most 64 long. An extension with settings requests `read-settings`.

```toml
[capabilities.read-settings]
need = "required"

[settings.currency]
type = "choice"
values = ["EUR", "USD"]
label = "Currency"
description = "The currency of all prices."
required = true

[settings.days]
type = "integer"
min = 1
max = 90
default = 14

[settings.rates]
type = "group"
description = "What sending costs."
max_count = 50

[settings.rates.fields.country]
type = "text"
max_length = 2
required = true

[settings.rates.fields.price]
type = "decimal"
min = 0
default = 4.5
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `type` | string | yes | — | The type of its value, or `group`. |
| `label` | string | no | — | Its name for people, at most 200 characters. |
| `description` | string | no | — | What it does, on one line of at most 500 characters. |
| `required` | boolean | no | false | Whether a site must give a value; not with a `default`. |
| `default` | the field's type | no | — | The value when a site gives none; an array of tables for a group. |
| `list` | boolean | no | false | Whether its value is a list of values of its type; not for a group. |
| `min_count` | integer | no | — | The fewest values of a list, or entries of a group. |
| `max_count` | integer | no | — | The most values of a list, or entries of a group; at most 1000. |
| `min` | the field's type | no | — | The least integer, number, or date. |
| `max` | the field's type | no | — | The greatest integer, number, or date. |
| `min_length` | integer | no | — | The fewest characters of a text. |
| `max_length` | integer | no | — | The most characters of a text; at most 10000. |
| `values` | array of strings | no | — | The values of a choice, which needs 1 to 100. |
| `fields` | table | no | — | The fields of each entry of a group, which needs some; declared as settings are, but never a group. |

| Type | Value | What the extension reads |
| ---- | ----- | ------------------------ |
| `text` | a text on one line | the text |
| `long_text` | a text with any lines | the text |
| `integer` | a whole number of 64 bits | the number |
| `decimal` | a number, whole or not | the number |
| `boolean` | `true` or `false` | the same |
| `date` | a date and time in UTC, without quotes | a text such as `"2026-12-24T08:00:00Z"` |
| `choice` | one of `values` | the text |
| `color` | `"#rgb"`, `"#rgba"`, `"#rrggbb"`, or `"#rrggbbaa"` | the text, with 6 or 8 small digits |
| `address` | an `https` address without a user name or password, or a path on the site that begins with one `/` | the text; a path with the base path of the site |
| `media` | a file in `media/`, such as `"2026/logo.svg"`, a medium of a [library](configuration.md#libraries), such as `"library:photos/logo.svg"`, or an `https` address | the address of the medium; an empty text if its library cannot be used |

### Read settings

This plugin tells what sending to a country costs, at `/_whisper/plugins/acme/shop/cost/AT`. The site chooses the currency and the prices. In a
[new project](#start-a-project), put it in the place of the starter's plugin, and delete the starter's tests, `tests/hello.toml` and, in Rust,
`tests/hello.rs`.

In Rust, `setting!` declares each setting in `src/lib.rs`, and `plugin!` names them. What a handler reads has the type of the setting:

<!-- settings: rust src/lib.rs -->
```rust
//! Tells what sending to a country costs.

use whispercms::{Answer, EndpointRequest, Host, setting};

setting! {
    /// The currency of all prices.
    Currency = "currency": choice { values: ["EUR", "USD"], required: true, label: "Currency" }
}

setting! {
    /// What sending costs.
    struct Rate = "rates": group { max_count: 50 } {
        /// Two letters, such as `AT`.
        country: text { max_length: 2, required: true },
        price: decimal { min: 0, default: 4.5 },
    }
}

whispercms::endpoint! {
    /// Tells what sending to a country costs.
    Cost = GET "cost" at "cost/{country}" {}
}

fn cost(request: &EndpointRequest, host: &impl Host) -> Answer {
    let (Ok(currency), Ok(rates)) = (host.setting(&Currency), host.setting(&Rate)) else {
        // The site does not grant `read-settings`.
        return Answer::status(503);
    };
    let country = request.segment("country").unwrap_or_default();
    let rates = rates.unwrap_or_default();
    match rates.iter().find(|rate| rate.country == country) {
        Some(rate) => Answer::text(&format!("{} {currency}", rate.price)),
        None => Answer::status(404),
    }
}

whispercms::plugin! {
    endpoints: [Cost => cost],
    settings: [Currency, Rate],
}
```

In AssemblyScript, `package.json` declares them, beside the other settings in `whispercms`. `as` names the class of a group's entries:

<!-- settings: assemblyscript package.json -->
```json
{
  "whispercms": {
    "endpoints": {
      "cost": {
        "method": "GET",
        "path": "cost/{country}",
        "description": "Tells what sending to a country costs."
      }
    },
    "settings": {
      "currency": {
        "type": "choice",
        "values": ["EUR", "USD"],
        "required": true,
        "label": "Currency",
        "description": "The currency of all prices."
      },
      "rates": {
        "type": "group",
        "as": "Rate",
        "description": "What sending costs.",
        "max_count": 50,
        "fields": {
          "country": {
            "type": "text",
            "max_length": 2,
            "required": true,
            "description": "Two letters, such as `AT`."
          },
          "price": { "type": "decimal", "min": 0, "default": 4.5 }
        }
      }
    }
  }
}
```

The build writes `assembly/settings.ts`, with a class that reads them. `assembly/index.ts`:

<!-- settings: assemblyscript assembly/index.ts -->
```ts
// Tells what sending to a country costs.

import { Answer, EndpointRequest } from "@whispercms/sdk/endpoint";
import { Settings } from "./settings";

export function cost(request: EndpointRequest): Answer {
  const settings = Settings.read();
  // The site does not grant `read-settings`.
  if (settings == null) return Answer.status(503);
  const country = request.segment("country");
  const rates = settings.rates;
  if (country == null || rates == null) return Answer.status(404);
  for (let index = 0; index < rates.length; index++) {
    const rate = rates[index];
    if (rate.country == country) {
      return Answer.text(rate.price.toString() + " " + settings.currency);
    }
  }
  return Answer.status(404);
}
```

| A setting that | Rust: `host.setting(&Days)` | AssemblyScript: `Settings.read()` |
| -------------- | --------------------------- | --------------------------------- |
| always has a value, as it is `required` or has a `default` | `Ok(value)` | `settings.days` |
| may have none | `Ok(Some(value))` or `Ok(None)` | a text, a list, or a group is `null`; a number or a boolean has `settings.hasDays` |
| may not be read, as `read-settings` is not granted | `Err(SettingError::Denied)` | `Settings.read()` gives `null` |

Every handler can read settings, also `start`, and the handlers of a theme, where the first is `site.setting(&Days)`. The values are those of the
start of the server, so they are the same in each call. Nothing can write them, and no name leads to the settings of another extension.

A [test file](#test) gives the settings values, `tests/shop.toml`. They are checked as those of a site:

<!-- settings: both tests/shop.toml -->
```toml
format = 1

[settings]
currency = "EUR"

[[settings.rates]]
country = "AT"

[[settings.rates]]
country = "DE"
price = 6.25

[[test]]
name = "tells the price for a country"
moment = 2026-12-24T10:00:00Z

[[test.step]]
call = "/cost/AT"
expect = { status = 200, content = "4.5 EUR" }

[[test.step]]
call = "/cost/FR"
expect = { status = 404 }

[[test]]
name = "takes the currency of the site"
moment = 2026-12-24T10:00:00Z
settings = { currency = "USD" }

[[test.step]]
call = "/cost/DE"
expect = { status = 200, content = "6.25 USD" }

[[test]]
name = "takes no other currency"
settings = { currency = "CHF" }
refused_settings = ["currency"]
```

A test with settings that are refused fails with their problems, unless `refused_settings` names them. In Rust, `whispercms-test` has
`Test::settings`, which takes the lines of such a table as text, and `Test::refuses_setting`.

A theme's templates have the values without any code ([themes](themes.md#settings)).

### Limits of settings

| What | Limit |
| ---- | ----- |
| Settings of an extension, fields of groups counted | 100 |
| Values of a list, entries of a group | 1,000 |
| Characters of a `text` or `long_text` | 10,000 |
| Size of a settings file | 1 MiB |
| Values of an extension, as JSON | 64 KiB |

## Published content

A plugin can read what visitors can read: the item that a page shows, any other item by its address, lists of items, and the listings of the
site. A plugin that describes pages to search engines, lists related posts, or answers at an [endpoint](#endpoints) with the newest
recipes needs this. Such a plugin requests `read-content`, which the build writes into the manifest, and asks for host interface
`^0.3.15`.

| Rust: `let site = host.site();` | AssemblyScript: `site` | What it gives |
| ------------------------------- | ---------------------- | ------------- |
| `site.shown()` | `site.shown()` | the item that the page of this request shows; nothing for a listing, an archive, or an endpoint |
| `site.shown_text()` | `site.shownText()` | the same, with its text |
| `site.item("/about/")` | `site.item("/about/")` | the item at an address |
| `site.item_text("/about/")` | `site.itemText("/about/")` | the same, with its text |
| `site.items(&Items::of("post"))` | `site.items(Items.of("post"))` | a page of items, chosen and ordered as [themes](themes.md#lookups) do |
| `.with_text()` | `.withText()` | with the text of each |
| `site.around("/2026/12/17/first/")` | the same | the items published before and after one |
| `site.listings()` | the same | the listings of the site |

An item has the title, address, dates, author, terms, fields, and media that themes get. A plugin never gets the HTML of a body. It gets
the **text**: the words of the body, one space apart, as plain text without markup, cut after 64 KiB (`text_cut`, `textCut`). Escape it
wherever you put it into HTML or XML.

- What visitors do not see, such as a draft, is not found, as if it did not exist. A plugin cannot find out that it is there.
- Handlers of `request.received`, `content.resolved`, and `response.answering`, of endpoints, and of `system.started`, `system.stopping`, and `content.changed`
  can look content up while they run. Before `content.resolved` nobody knows what the page shows, and the last three have no page, so `shown` gives nothing. Other handlers get `LookupError::NotHere`, or `null` with the reason in
  `site.lastError`.
- A handler may ask 20 times, and gets at most 8 MiB. The time for a lookup is part of the handler's own time.
- A site that does not grant `read-content` says so: `LookupError::Denied`. Do without it, if your settings name it in `optional`.

A [test file](#test) names the folder of a site, and each step the item that the page shows:

```toml
format = 1
site = "site"

[[test]]
name = "describes a post"
moment = 2026-12-21T09:00:00Z

[[test.step]]
send = "content.resolved"
shows = "/2026/12/first/"
expect.proposals = [{ insert = "head-end", meta = { name = "description", content = "First words" } }]
```

### Hear what changed

A plugin can be told when visitors find other content than before: something was published, changed, or taken away. A plugin that reports new
pages to a search engine, or keeps a list of its own at a service, needs this. It handles `content.changed`, for which it requests `follow-content`, which the build writes
into the manifest, and asks for host interface `^0.3.16`.

This plugin tells a search engine which pages are new or different, so that it reads them again soon. In a [new project](#start-a-project), put it in the place
of the starter's plugin, and delete the starter's tests, `tests/hello.toml` and, in Rust, `tests/hello.rs`.

In Rust, `src/lib.rs`:

<!-- follows: rust src/lib.rs -->
```rust
//! Tells a search engine which pages are new or different.

use whispercms::{Change, ContentChanged, Host, Outcome, ServiceRequest};

whispercms::service! {
    /// Is told which pages are new or different, to read them again soon.
    Engine = "report.search.example" { bearer: "engine" }
}

fn on_changed(event: &ContentChanged, host: &impl Host) {
    let here = event.changes.iter().filter(|one| one.change != Change::Removed);
    // An address has no character that JSON writes in another way.
    let addresses: Vec<String> = here.map(|one| format!("\"{}\"", one.address)).collect();
    if addresses.is_empty() {
        return;
    }
    let report = format!("{{\"addresses\":[{}]}}", addresses.join(","));
    let call = ServiceRequest::post("/v1/changed").json(report).repeat();
    if let Err(refused) = host.call(&Engine, call) {
        let _ = host.warning(&format!("not reported: {refused}"));
    }
}

fn answered(outcome: &Outcome, host: &impl Host) {
    if let Err(failure) = outcome.result() {
        let _ = host.warning(&format!("not reported: {failure}"));
    }
}

whispercms::plugin! {
    content_changed: on_changed,
    services: [Engine] => answered,
}
```

In AssemblyScript, `package.json` declares the service, beside the other settings in `whispercms`:

<!-- follows: assemblyscript package.json -->
```json
{
  "whispercms": {
    "services": {
      "report.search.example": {
        "description": "Is told which pages are new or different, to read them again soon.",
        "key": { "bearer": "engine" }
      }
    }
  }
}
```

And `assembly/index.ts`:

<!-- follows: assemblyscript assembly/index.ts -->
```ts
// Tells a search engine which pages are new or different.
import { ContentChanged, log } from "@whispercms/sdk";
import { CallRefusal, Outcome, ServiceRequest, call, failureName } from "@whispercms/sdk/service";

export function contentChanged(event: ContentChanged): void {
  const addresses: string[] = [];
  for (let index = 0; index < event.changes.length; index++) {
    const one = event.changes[index];
    // An address has no character that JSON writes in another way.
    if (one.change != "removed") addresses.push('"' + one.address + '"');
  }
  if (addresses.length == 0) return;
  const report = '{"addresses":[' + addresses.join(",") + "]}";
  const refused = call("report.search.example", ServiceRequest.post("/v1/changed").json(report).repeat());
  if (refused != CallRefusal.None) log.warning("not reported");
}

export function onOutcome(outcome: Outcome): void {
  if (outcome.answer == null) log.warning("not reported: " + failureName(outcome.failure));
}
```

A [test file](#test), `tests/changes.toml`, says what changed:

<!-- follows: both tests/changes.toml -->
```toml
format = 1

[[test]]
name = "reports what is new or different"
moment = 2026-12-24T10:00:00Z
secrets = { engine = "made up for this test" }

[[test.step]]
send = "content.changed"
changes = [
  { change = "changed", kind = "page", address = "/about/", former = "/about-us/" },
  { change = "published", kind = "post", address = "/2026/12/24/first/" },
  { change = "removed", kind = "post", address = "/2026/12/01/old/" },
]
[[test.step.services]]
host = "report.search.example"
method = "POST"
path = "/v1/changed"
message = '{"addresses":["/about/","/2026/12/24/first/"]}'
status = 202

[[test]]
name = "says nothing of what is taken away"

[[test.step]]
send = "content.changed"
changes = [{ change = "removed", kind = "post", address = "/2026/12/01/old/" }]
expect.lines = []
```

What you can rely on:

- A plugin is told when visitors can already see the change: after a [commit](usage.md) was taken up, at most a minute after the moment of something scheduled has come, and
  after a start for what became different since it last ran, also when that is due to the settings of the site.
- An item is *changed* when anything of it is different: its text, title, dates, author, terms, fields, media, or address. The names of its terms and authors, and what a pattern in it says, count too.
  `former` is the address before, if that is different.
- It never hears of what visitors do not see. A draft is not named, and something that is hidden again is *removed*, whatever the reason.
- Each change is told once. If the server ends just then, it can be told twice, so do nothing that does harm when it is done again. Commits that come quickly one after the other can be told
  as one, and what came and went in between is not told.
- A plugin that fails or is in [quarantine](#quarantine) then is not told again. A new plugin is not told what is there already: [look it up](#published-content) in
  `system.started`.
- Each server of a site tells its own plugins. If you run three, a service hears of each change three times.
- More than 50 changes, or addresses that are too long for one event, come in parts, one after the other: `part` is the number of the part, of `parts`.
- No visitor waits for this, and it can look content up, with `read-content`.

## Proposals

A plugin changes what visitors get by making **proposals**: small suggestions for one answer, such as *this page is gone*, *add this
header*, or *put this before `</body>`*. WhisperCMS checks each one at once, the site's [theme](themes.md#what-plugins-propose) accepts or
refuses kinds of them, and WhisperCMS applies what is accepted. A plugin never sees or changes the page itself. This does what filters and
hooks do in WordPress, without the plugin's code in the page.

### A plugin that proposes

This plugin says that an old page is gone, keeps old posts out of search engines, tells readers of posts when the shop is closed, and
adds a script that counts visits. In a [new project](#start-a-project), put it in the place of the starter's plugin, and delete the
starter's tests, `tests/hello.toml` and, in Rust, `tests/hello.rs`.

In Rust, `src/lib.rs`:

<!-- proposals: rust src/lib.rs -->
```rust
//! Says what is gone, tells when the shop is closed, and counts visits.

use whispercms::{
    ContentResolved, Header, Host, Html, Insert, RequestReceived, ResponseAnswering, Script, Status,
};

/// The spring sale is over for good.
fn on_request(request: &RequestReceived, host: &impl Host) {
    if request.path == "/spring-sale/" {
        let _ = host.propose(Status::GONE);
    }
}

/// Search engines leave out what was written in 2025.
fn on_content(content: &ContentResolved, host: &impl Host) {
    if content.address.starts_with("/2025/") {
        let _ = host.propose(Header::new("x-robots-tag", "noindex"));
    }
}

/// The script goes on every page, and the notice on posts.
fn on_answering(_: &ResponseAnswering, host: &impl Host) {
    let notice = Html::new("<p>The shop is closed on Mondays.</p>");
    let _ = host.propose(Insert::body_end(notice).on_kind("post"));
    let script = Script::new("https://stats.example/js/count.js").data("site", "sea-and-salt");
    if let Err(error) = host.add_script(Insert::body_end(script)) {
        let _ = host.warning(&format!("visits are not counted: {error}"));
    }
}

whispercms::plugin! {
    request_received: on_request,
    content_resolved: on_content,
    response_answering: on_answering,
}
```

In AssemblyScript, `assembly/index.ts`:

<!-- proposals: assemblyscript assembly/index.ts -->
```ts
// Says what is gone, tells when the shop is closed, and counts visits.
import {
  ContentResolved,
  Place,
  Proposed,
  RequestReceived,
  ResponseAnswering,
  Script,
  When,
  log,
  propose,
} from "@whispercms/sdk";

// The spring sale is over for good.
export function requestReceived(request: RequestReceived): void {
  if (request.path == "/spring-sale/") propose.status(410);
}

// Search engines leave out what was written in 2025.
export function contentResolved(content: ContentResolved): void {
  if (content.address.startsWith("/2025/")) propose.header("x-robots-tag", "noindex");
}

// The script goes on every page, and the notice on posts.
export function responseAnswering(_: ResponseAnswering): void {
  const notice = "<p>The shop is closed on Mondays.</p>";
  propose.html(Place.BodyEnd, notice, new When().onKind("post"));
  const script = new Script("https://stats.example/js/count.js").data("site", "sea-and-salt");
  const result = propose.script(Place.BodyEnd, script);
  if (result != Proposed.Taken) log.warning("visits are not counted: the script was refused");
}
```

The settings say where the script comes from, so that a site knows what to grant. The plugin does without the script where it is not
granted. In `Cargo.toml`, the plugin's table gets this instead of `optional = []`:

<!-- proposals: rust Cargo.toml -->
```toml
[package.metadata.whispercms]
optional = ["add-scripts"]
scripts = ["https://stats.example/js/"]
```

In `package.json`, its settings get the same, instead of `"optional": []`:

<!-- proposals: assemblyscript package.json -->
```json
{
  "whispercms": {
    "optional": ["add-scripts"],
    "scripts": ["https://stats.example/js/"]
  }
}
```

Its [test](#test) is the same in both languages, `tests/proposals.toml`:

<!-- proposals: both tests/proposals.toml -->
```toml
format = 1

[[test]]
name = "proposes what belongs on a page"

[[test.step]]
send = "request.received"
path = "/spring-sale/"
expect = { proposals = [{ status = 410 }] }

[[test.step]]
send = "request.received"
path = "/about/"
expect = { proposals = [] }

[[test.step]]
send = "content.resolved"
address = "/2025/12/17/first/"
expect = { proposals = [{ header = ["x-robots-tag", "noindex"] }] }

[[test.step]]
send = "response.answering"
[test.step.expect]
proposals = [
    { insert = "body-end", html = "<p>The shop is closed on Mondays.</p>", when = { kinds = ["post"] } },
    { insert = "body-end", script = "https://stats.example/js/count.js", data = { site = "sea-and-salt" } },
]

[[test]]
name = "does without the script"
grants = ["log", "observe-requests", "propose-responses"]

[[test.step]]
send = "response.answering"
expect = { outcome = "completed", denied = { add-scripts = 1 } }
```

### What can be proposed

| Kind | Rust | AssemblyScript | As JSON | Needs |
| ---- | ---- | -------------- | ------- | ----- |
| `status` | `Status::GONE` | `propose.status(410)` | `{"status":410}` | `propose-responses` |
| `redirect` | `Redirect::to("/new/")`, `.permanent()` | `propose.redirect("/new/", true)` | `{"redirect":"/new/","permanent":true}` | `propose-responses` |
| `header` | `Header::new(name, value)` | `propose.header(name, value)` | `{"header":["x-robots-tag","noindex"]}` | `propose-responses` |
| `meta` | `Meta::name(name, content)`, `Meta::property(…)` | `propose.meta(place, name, content)`, `propose.property(…)` | `{"insert":"head-end","meta":{"name":"description","content":"Boats"}}` | `propose-responses` |
| `link` | `Link::new(rel, href)` | `propose.link(place, rel, href)` | `{"insert":"head-end","link":{"rel":"canonical","href":"https://example.com/a/"}}` | `propose-responses` |
| `html` | `Html::new(html)` | `propose.html(place, html)` | `{"insert":"body-end","html":"<p>Closed.</p>"}` | `propose-responses` |
| `element` | `Element::ttl(60)`, … | `Element.ttl(60)`, … | `{"insert":"feed","element":"ttl","text":"60"}` | `propose-responses` |
| `script` | `Script::new(address)` | `propose.script(place, script)` | `{"insert":"body-end","script":"https://stats.example/js/s.js"}` | `add-scripts` |
| `menu` | `MenuItem::new(label, address).at_end(location)` | `propose.menu(Menu.end(location, item))` | `{"menu":"primary","at":"end","entry":{"label":"Shop","address":"/shop/"}}` | `propose-responses` |
| `widget` | `Widget::new(name, html)` | `propose.widget(new Widget(name, html))` | `{"widget":"offers","html":"<p>Rope</p>"}` | `propose-responses` |

In Rust, `host.propose(…)` makes a proposal, and `host.add_script(…)` one of a script; `Insert::body_end(…)` and its siblings say where an
entry, HTML, or a script goes. They can be made while handling `request.received`, `content.resolved`, and `response.answering`, but for those
that must come [before the page is made](#refused-proposals). If the handler then fails, none of its proposals counts.

A **status** is one of these. The visitor gets the theme's page for what is not found with this status, and the theme is told nothing of
what is there:

| Status | Meaning |
| ------ | ------- |
| 403 | The visitor may not see it. |
| 404 | It is not there. |
| 410 | It is gone for good. |
| 451 | It may not be shown for legal reasons. |
| 503 | It is not available now. |

**A status is no safe way to withdraw content.** Without a theme, and whenever the theme or the plugin fails, visitors get the content, on
WhisperCMS's [built-in pages](themes.md#the-built-in-pages), which ignore proposals. To take content away, unpublish it: make it a draft.

A **redirect** leads to another address of the same site: 302, or 301 when it is permanent.

Both are possible in `request.received` and `content.resolved`, before the page is made. The first that the theme accepts wins, in the
[order of the plugins](#the-order-of-plugins), and the others are in conflict with it. They apply to pages, to what is not found, and to the
theme's own addresses. Media, assets, and the site's own redirects stay as they are.

A **header** is one of these. The checks of a [theme's headers](themes.md#headers) hold too:

| Header | What a plugin may set | When the page has it already |
| ------ | --------------------- | ---------------------------- |
| `cache-control` | any caching, such as `public, max-age=600` | the theme's stays; without one, it takes the place of `no-cache` |
| `content-language` | any | the first stays |
| `content-security-policy` | one policy with the directives below | both are sent, and browsers apply both: it can only be stricter |
| `cross-origin-opener-policy` | any | the first stays |
| `link` | one link with `rel`, one of the relations below | both are sent |
| `permissions-policy` | any | the first stays |
| `referrer-policy` | `no-referrer`, `origin`, `origin-when-cross-origin`, `same-origin`, `strict-origin`, or `strict-origin-when-cross-origin` | the first stays |
| `retry-after` | any | the first stays |
| `vary` | any | both are sent |
| `x-robots-tag` | any | the first stays |

Every other header is refused, `Set-Cookie` too. Visitors and caches keep a page as long as `cache-control` says, and nothing reaches them before
that: neither a correction nor a page that is taken away. So cache pages for minutes rather than days.

- Directives of a policy: `base-uri`, `child-src`, `connect-src`, `default-src`, `font-src`, `form-action`, `frame-ancestors`, `frame-src`, `img-src`,
  `manifest-src`, `media-src`, `object-src`, `require-trusted-types-for`, `sandbox`, `script-src`, `script-src-attr`, `script-src-elem`, `style-src`,
  `style-src-attr`, `style-src-elem`, `trusted-types`, `upgrade-insecure-requests`, and `worker-src`. Those that would report to another
  address are refused.
- Relations of a `link` header: `dns-prefetch`, `preconnect`, `prefetch`, `preload`, and those of a `link` entry.

What is **inserted** goes to one of four places. `meta` and `link` belong in the head, HTML in the body, and a script anywhere:

| Place | Where |
| ----- | ----- |
| `head-start` | after `<head>` |
| `head-end` | before `</head>` |
| `body-start` | after `<body>` |
| `body-end` | before `</body>` |

- A `meta` entry has a `name` or a `property`, and `content`. The names `color-scheme`, `referrer`, `theme-color`, and `viewport` are the theme's.
- A `link` entry has `rel` and `href`, and may have `hreflang`, `title`, and `type`. `rel` is `alternate`, `author`, `canonical`, `help`, `license`, `me`,
  `next`, `prev`, `search`, or `webmention`.
- HTML may have what [content may have](configuration.md#html-in-content) on this site, whole by itself: elements that are left open are closed.
  With anything else, it is refused.
- A script has an `https://` address that the site's [grant](#capabilities) names. It loads with `defer` unless it says `async` or `module`, and may have
  `integrity`, the digest that browsers compare, and at most 10 `data-` attributes. `add-scripts` lets a plugin, and whoever controls the
  script's address, change what visitors see and read what they enter on the page.

An insertion can have **conditions**, and is for every page without them. All that are given must hold:

| Condition | Rust | AssemblyScript | As JSON |
| --------- | ---- | -------------- | ------- |
| the page is of one of these [kinds](themes.md#routes), at most 20 | `.on_kind("post")` | `new When().onKind("post")` | `"when":{"kinds":["post"]}` |
| the visitor's path starts with this | `.below("/blog/")` | `new When().below("/blog/")` | `"when":{"path":"/blog/"}` |

### Entries of menus

A plugin can add entries to the [menus](configuration.md#menus) of a site, before or after those of the owner, at a
[location of the theme](menus.md#show-menus-in-a-theme). In a [new project](#start-a-project), this takes the place of the starter's plugin and tests. In Rust,
`src/lib.rs`:

<!-- menus: rust src/lib.rs -->
```rust
//! Adds the shop to the menu at the top of every page.

use whispercms::{Host, MenuItem, RequestReceived};

fn on_request(_: &RequestReceived, host: &impl Host) {
    let boats = MenuItem::new("Boats", "/shop/boats/");
    let shop = MenuItem::new("Shop", "/shop/").below(boats);
    if let Err(refused) = host.propose(shop.at_end("primary")) {
        let _ = host.warning(&refused.to_string());
    }
}

whispercms::plugin! {
    request_received: on_request,
}
```

In AssemblyScript, `assembly/index.ts`:

<!-- menus: assemblyscript assembly/index.ts -->
```ts
// Adds the shop to the menu at the top of every page.
import { Menu, MenuItem, Proposed, RequestReceived, log, propose } from "@whispercms/sdk";

export function requestReceived(_: RequestReceived): void {
  const shop = new MenuItem("Shop", "/shop/").below(new MenuItem("Boats", "/shop/boats/"));
  if (propose.menu(Menu.end("primary", shop)) != Proposed.Taken) log.warning("the entry was refused");
}
```

Its test, `tests/menus.toml`:

<!-- menus: both tests/menus.toml -->
```toml
format = 1

[[test]]
name = "adds the shop"

[[test.step]]
send = "request.received"
path = "/about/"
[test.step.expect]
proposals = [
    { menu = "primary", at = "end", entry = { label = "Shop", address = "/shop/", below = [
        { label = "Boats", address = "/shop/boats/" },
    ] } },
]
```

- An entry has a `label` of 1 to 200 characters, on one line, and an `address`: a path on the site, or an `https:`, `http:`, `mailto:`, or `tel:` address.
  One made with `MenuItem::heading(label)` or `MenuItem.heading(label)` leads nowhere, and needs entries below it. There are five levels at most.
- `.at_start(location)` and `Menu.start(location, item)` put it before the owner's entries. Those of several plugins come in the
  [order of the plugins](#the-order-of-plugins).
- It can have the same conditions as an insertion: `.on_kind("page")` and `.below_path("/shop/")` in Rust, and a `When` as the second argument of `propose.menu`.
- A plugin can propose it only in `request.received` and `content.resolved`, before the page is made, and at most 20 entries for one page, those below
  others included.
- Entries only add. A plugin can neither change nor remove an entry, and is not told of the menus.
- The entry of the page that the visitor sees is marked as the owner's are. Every theme that shows its menus shows these entries too, without doing anything for
  them, unless it [refuses them](themes.md#what-plugins-propose). `applied` says that WhisperCMS gave the entry to the theme: whether the template shows
  that location on this page is up to the theme.
- WhisperCMS does not check that there is something at the address. On the [built-in pages](themes.md#the-built-in-pages) and in feeds there are no such entries.
- A server older than host interface 0.3.11 refuses these proposals, and the plugin goes on.

### Widgets

A plugin can offer widgets. The owner of a site places them in a [region of the theme](widgets.md), among the others, and the plugin says for each page
what they show. In a [new project](#start-a-project), this takes the place of the starter's plugin and tests. The project declares each widget,
with a line on what it is for owners. In Rust, the plugin's table in `Cargo.toml` gets this beside its other settings:

<!-- widgets: rust Cargo.toml -->
```toml
[package.metadata.whispercms]
widgets.offers.description = "The offers of the week"
```

And `src/lib.rs` is:

<!-- widgets: rust src/lib.rs -->
```rust
//! Gives the offers of the week to the widget `offers`.

use whispercms::{Host, RequestReceived, Widget};

fn on_request(_: &RequestReceived, host: &impl Host) {
    let offers = Widget::new("offers", "<ul><li>Rope, 20 m</li></ul>").title("Offers of the week");
    if let Err(refused) = host.propose(offers) {
        let _ = host.warning(&refused.to_string());
    }
}

whispercms::plugin! {
    request_received: on_request,
}
```

In AssemblyScript, `package.json` declares them, beside the other settings in `whispercms`:

<!-- widgets: assemblyscript package.json -->
```json
{
  "whispercms": {
    "widgets": {
      "offers": { "description": "The offers of the week" }
    }
  }
}
```

And `assembly/index.ts`:

<!-- widgets: assemblyscript assembly/index.ts -->
```ts
// Gives the offers of the week to the widget `offers`.
import { Proposed, RequestReceived, Widget, log, propose } from "@whispercms/sdk";

export function requestReceived(_: RequestReceived): void {
  const offers = new Widget("offers", "<ul><li>Rope, 20 m</li></ul>").title("Offers of the week");
  if (propose.widget(offers) != Proposed.Taken) log.warning("the offers were refused");
}
```

Its test, `tests/widgets.toml`:

<!-- widgets: both tests/widgets.toml -->
```toml
format = 1

[[test]]
name = "gives the offers"

[[test.step]]
send = "request.received"
path = "/about/"
[test.step.expect]
proposals = [
    { widget = "offers", title = "Offers of the week", html = "<ul><li>Rope, 20 m</li></ul>" },
]
```

An owner writes `{ widget = "acme/shop:offers" }`, with the `id` of the plugin and the name of the widget. `whisper extension validate`, `install`, and the
server list the widgets of a plugin.

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `description` | string | yes | — | What owners get when they place it, on one line of at most 500 characters. |

- A name is lowercase letters, digits, and `-`, starting with a letter, at most 32 characters. A plugin offers at most 16.
- The HTML may have what [content may have](configuration.md#html-in-content) on this site, but no `id`, as an owner may place a widget twice.
- A title has 1 to 200 characters, on one line. One that the owner gave goes first.
- Give nothing, or empty HTML, for a page where there is nothing to show: the widget is then left out, with its title.
- It can have the same conditions as an insertion: `.on_kind("home")` and `.below("/shop/")` in Rust, and a `When` as the second argument of `propose.widget`.
- A plugin can give it only in `request.received` and `content.resolved`, before the page is made. What it gives first for a widget is shown, wherever the owner
  has it.
- A plugin is not told where its widgets are, or whether they are placed. Every theme with regions shows them, unless it
  [refuses them](themes.md#what-plugins-propose). On the [built-in pages](themes.md#the-built-in-pages) and in feeds there are none.
- It needs `host_interface = "^0.3.12"`, which `whisper extension build` writes by itself.

### Components

A plugin can give authors [components](components.md): small pieces with values, which they use in the text of posts and pages. Components are data. No code of
the plugin runs for them, and they need no capability.

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `description` | string | yes | — | What it is, for authors, on one line of at most 500 characters. |
| `form` | string | yes | — | Its [plain form](components.md#the-plain-form), of at most 4 KiB. |
| `inside` | boolean | no | false | Whether something stands between its tags. |
| `inline` | boolean | no | false | Whether it stands in a sentence. Any other stands on its own. |
| `values` | table | no | — | The values that authors give it, each a `[components.<component>.values.<value>]` table. |

Each value has:

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `type` | string | yes | — | `text`, `integer`, `decimal`, `boolean`, `choice`, `date`, `address`, or `media`. |
| `description` | string | no | — | What it is, on one line of at most 500 characters. |
| `required` | boolean | no | false | Whether every use must give it; not with a `default`. |
| `default` | the field's type | no | — | The value when a use gives none. That of an `address` is a full `https` one or begins with `/`, that of a `media` is an `https` one. |
| `min` | the field's type | no | — | The least `integer`, `decimal`, or `date`. |
| `max` | the field's type | no | — | The greatest `integer`, `decimal`, or `date`. |
| `min_length` | integer | no | — | The fewest characters of a `text`. |
| `max_length` | integer | no | — | The most characters of a `text`; at most 10000. |
| `values` | array of strings | no | — | The values of a `choice`, which needs 1 to 100. |

- The name of a component is lowercase letters, digits, and `-`, starting with a letter, at most 32 characters. That of a value is as those of
  [settings](#settings), and not `inside`.
- A plugin has at most 32 components with 32 values each, and asks for host interface `^0.3.13`.
- In a project, `form` may also be a list of lines, as JSON has no text of several lines.

### Media with a service

A plugin can make the media that somebody keeps with a service usable in content. It says how their addresses look, and WhisperCMS makes each address
from that: no code runs. [Media](media.md#write-a-provider) shows how a project declares it. In the manifest it is the table `[media]`:

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `description` | string | yes | — | What it provides, for owners, on one line of at most 500 characters. |
| `address` | string | yes | — | The address of a medium, with `{name}` for its name. |
| `variants.widths` | array of integers | no | — | The widths in pixels that it has pictures in: 1 to 10 whole numbers from 16 to 8192, rising. Needed with `variants.address`. |
| `variants.address` | string | no | — | The address of a picture in one of these widths, with `{name}` and `{width}`. Needed with `variants.widths`. |
| `local.address` | string | no | — | The address of a picture of the site in one of these widths, with `{address}` for its whole address, and `{width}`. Needs `variants`. |
| `values` | table | no | — | What a site has to say, such as the name of its account, each a `[media.values.<value>]` table with a `description`; at most 10. Addresses have it as `{<value>}`. |

Such a plugin requests `serve-media`, and asks for host interface `^0.3.14`. The site names it for a
[library](configuration.md#libraries), and its policy grants the hosts.

### Deciding about the sitemap

A theme or a plugin can leave entries out of the site's sitemap, and add addresses to it. [Filter the sitemap](discovery.md#filter-the-sitemap) shows how, with a whole plugin in both
languages. It exports one of these functions, or both:

| Rust | AssemblyScript | What it answers |
| ---- | -------------- | --------------- |
| `sitemap` | `sitemap` | for each entry, whether it stays |
| `sitemap_additions` | `sitemapAdditions` | the addresses to add |

An address that an extension adds is not in the sitemap for one of these reasons, which the log and `whisper extension test` tell:

| Reason | What it means |
| ------ | ------------- |
| `no-address` | It is no path from the `/` after the host, or has a query. |
| `too-long` | It has 2,048 characters or more. |
| `nothing` | Visitors find nothing there, or only what they may not see. |
| `own` | The sitemap has it by itself, or the site or another extension left it out. |
| `unfit` | It leads elsewhere, or is no page that the sitemap can have. |
| `twice` | It was added before. |
| `too-many` | The extension added 10,000 already. |

### Tell crawlers what not to read

An extension can add rules to the site's [robots.txt](configuration.md#crawlers), such as a plugin that knows the crawlers that collect texts for AI.
It declares them, so no code runs when a crawler asks, and they hold also while the plugin is in quarantine. A plugin that keeps one
such crawler out, and all of them away from its search, has this in `Cargo.toml`:

```toml
[package.metadata.whispercms.discovery]
disallow = ["/search/"]

[package.metadata.whispercms.discovery.crawlers.GPTBot]
disallow = ["/"]
```

In `package.json` it is:

```json
"whispercms": {
  "discovery": {
    "disallow": ["/search/"],
    "crawlers": { "GPTBot": { "disallow": ["/"] } }
  }
}
```

In the manifest it is the table `[discovery]`:

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `disallow` | array of strings | no | — | What no crawler may read, each a path such as `/cart/`. Not `/`: only the owner can shut out all crawlers. |
| `crawlers` | table | no | — | What single crawlers may not read beside that, each a `[discovery.crawlers.<name>]` table with `disallow`; `/` for everything. |

- Paths and names are as those in [`site.toml`](configuration.md#crawlers), also with `*` and `$`.
- An extension can only forbid. A rule that could take away what the owner allows is left out, and so is one that does not fit into the file any more:
  `whisper validate` tells of each with the notice `discovery-not-used`.
- Such an extension requests `guide-crawlers`, and asks for host interface `^0.3.15`. The build writes both. Of themes, only the one that shows the site counts, and a
  [child theme](child-themes.md) has the rules of its parent.
- A rule asks crawlers not to read a page. It hides nothing, and search engines may still list the address. To keep a page out of search results, leave
  it readable and propose [`<meta name="robots" content="noindex">`](#what-can-be-proposed) for it.
- In a [test file](#test), the step `robots = true` with `expect.robots` checks the lines that robots.txt has because of the extension.

### Additions to feeds

A plugin can add to the site's [feeds](configuration.md#feeds) as it does to pages, whether a theme makes them or WhisperCMS. What it adds to pages is
never in a feed, and what it adds to feeds is never on a page. There are four places:

| Place | Where | Rust | AssemblyScript |
| ----- | ----- | ---- | -------------- |
| `feed` | elements among what the feed says about itself | `Insert::feed(element)` | `propose.feed(element)` |
| `entry` | elements in each entry | `Insert::entry(element)` | `propose.entry(element)` |
| `entry-text-start` | HTML before the text of each entry | `Insert::entry_text_start(html)` | `propose.entryText(TextPlace.Start, html)` |
| `entry-text-end` | HTML after the text of each entry | `Insert::entry_text_end(html)` | `propose.entryText(TextPlace.End, html)` |

This plugin puts a line below the text of each post in a feed, and says who may copy it. In a [new project](#start-a-project), it takes the place of the
starter's plugin and tests. In Rust, `src/lib.rs`:

<!-- feeds: rust src/lib.rs -->
```rust
//! Says below each post in a feed where it is from, and who may copy it.

use whispercms::{Element, Host, Html, Insert, RequestReceived};

fn on_request(request: &RequestReceived, host: &impl Host) {
    if request.feed.is_none() {
        return;
    }
    let line = Html::new("<p>First published on <a href=\"/\">Sea &amp; Salt</a>.</p>");
    let added = [
        host.propose(Insert::entry_text_end(line).on_kind("post")),
        host.propose(Insert::entry(Element::rights("CC BY 4.0")).on_kind("post")),
    ];
    for refused in added.into_iter().filter_map(Result::err) {
        let _ = host.warning(&refused.to_string());
    }
}

whispercms::plugin! {
    request_received: on_request,
}
```

In AssemblyScript, `assembly/index.ts`:

<!-- feeds: assemblyscript assembly/index.ts -->
```ts
// Says below each post in a feed where it is from, and who may copy it.
import { Element, Proposed, RequestReceived, TextPlace, When, log, propose } from "@whispercms/sdk";

export function requestReceived(request: RequestReceived): void {
  if (request.feed == null) return;
  const line = "<p>First published on <a href=\"/\">Sea &amp; Salt</a>.</p>";
  const posts = new When().onKind("post");
  const below = propose.entryText(TextPlace.End, line, posts);
  const rights = propose.entry(Element.rights("CC BY 4.0"), posts);
  if (below != Proposed.Taken || rights != Proposed.Taken) log.warning("an addition was refused");
}
```

Its test, `tests/feeds.toml`:

<!-- feeds: both tests/feeds.toml -->
```toml
format = 1

[[test]]
name = "adds to feeds, and to nothing else"

[[test.step]]
send = "request.received"
path = "/feed/"
feed = "rss"
[test.step.expect]
proposals = [
    { insert = "entry-text-end", html = "<p>First published on <a href=\"/\">Sea &amp; Salt</a>.</p>", when = { kinds = ["post"] } },
    { insert = "entry", element = "dc:rights", text = "CC BY 4.0", when = { kinds = ["post"] } },
]

[[test.step]]
send = "request.received"
path = "/"
expect = { proposals = [] }
```

- **Conditions** are those of pages, and one more: `.only(Format::Rss)`, `new When().only("rss")`, or `"when":{"format":"rss"}` for feeds of one format. In an entry, a
  condition on the kind or the path is about the entry's own page; for the feed, about the page that the feed belongs to.
- **HTML** is as on pages. Addresses in it, and in elements, begin with `/` or `https://`, and WhisperCMS makes them whole. Scripts and `meta` have no place in a feed.
- A **status**, a **redirect**, and a **header** of a handler that sees every request are for feeds too. `feed` in the event says whether it is one.
- What is there already stays: an element that is there at most once is in `conflict` with the feed's own, or with that of a plugin before it.
- All copies in all entries count towards the 128 KiB of a page. What is over it is left out (`too-large`), and so is everything that would break the feed.
- A server older than host interface 0.3.8 refuses these proposals, and the plugin goes on.

These are the elements. Each has a function in both SDKs, named as it is without `dc:` and `sy:`, such as `Element::itunes_image(…)` and
`Element.itunesImage(…)`, which takes the text and the needed attributes; `hub` makes a `link` to a hub, and `itunes_subcategory` a category in another.
`.attribute(name, value)` sets an optional one.

| Element | Where | How many | Format | Text | Attributes |
| ------- | ----- | -------- | ------ | ---- | ---------- |
| `link` | feed | any | both | none | `rel` (`alternate`, `related`, `license`, `payment`, `via`, `hub`), `href` (address), `type` (optional; media type), `title` (optional; short words), `hreflang` (optional; language, such as `de`) |
| `link` | entry | any | both | none | `rel` (`alternate`, `related`, `license`, `payment`, `via`), `href` (address), `type` (optional; media type), `title` (optional; short words), `hreflang` (optional; language, such as `de`) |
| `category` | feed, entry | any | both | words | none |
| `copyright` | feed | one | both | text | none |
| `image` | feed | one | both | none | `url` (address) |
| `enclosure` | entry | one | both | none | `url` (address), `length` (number), `type` (media type) |
| `ttl` | feed | one | RSS | number from 1 | none |
| `dc:creator` | feed, entry | any | both | text | none |
| `dc:subject` | feed, entry | any | both | text | none |
| `dc:rights` | feed, entry | any | both | text | none |
| `sy:updatePeriod` | feed | one | both | `hourly`, `daily`, `weekly`, `monthly`, `yearly` | none |
| `sy:updateFrequency` | feed | one | both | number from 1 | none |
| `media:content` | entry | any | both | none | `url` (address), `type` (optional; media type), `medium` (optional; `image`, `audio`, `video`, `document`, `executable`), `width` (optional; number from 1), `height` (optional; number from 1), `duration` (optional; number) |
| `media:thumbnail` | entry | any | both | none | `url` (address), `width` (optional; number from 1), `height` (optional; number from 1) |
| `media:description` | entry | one | both | text | none |
| `media:credit` | entry | one | both | text | none |
| `itunes:author` | feed, entry | one | RSS | text | none |
| `itunes:title` | feed, entry | one | RSS | text | none |
| `itunes:subtitle` | feed, entry | one | RSS | text | none |
| `itunes:summary` | feed, entry | one | RSS | text | none |
| `itunes:image` | feed, entry | one | RSS | none | `href` (address) |
| `itunes:category` | feed | any | RSS | none | `text` (short words) |
| `itunes:explicit` | feed, entry | one | RSS | `true`, `false` | none |
| `itunes:type` | feed | one | RSS | `episodic`, `serial` | none |
| `itunes:new-feed-url` | feed | one | RSS | address | none |
| `itunes:block` | feed, entry | one | RSS | `Yes` | none |
| `itunes:complete` | feed | one | RSS | `Yes` | none |
| `itunes:duration` | entry | one | RSS | seconds, or `1:02:03` | none |
| `itunes:episode` | entry | one | RSS | number from 1 | none |
| `itunes:season` | entry | one | RSS | number from 1 | none |
| `itunes:episodeType` | entry | one | RSS | `full`, `trailer`, `bonus` | none |
| `podcast:guid` | feed | one | RSS | UUID | none |
| `podcast:locked` | feed | one | RSS | `yes`, `no` | none |
| `podcast:medium` | feed | one | RSS | `podcast`, `music`, `video`, `film`, `audiobook`, `newsletter`, `blog`, `course` | none |
| `podcast:funding` | feed, entry | any | RSS | short words | `url` (address) |
| `podcast:person` | feed, entry | any | RSS | short words | `role` (optional; short words), `group` (optional; short words), `img` (optional; address), `href` (optional; address) |
| `podcast:location` | feed, entry | any | RSS | short words | `rel` (optional; `subject`, `creator`), `geo` (optional; short words), `osm` (optional; short words), `country` (optional; short words) |
| `podcast:license` | feed, entry | one | RSS | short words | `url` (optional; address) |
| `podcast:txt` | feed, entry | any | RSS | text | `purpose` (optional; short words) |
| `podcast:transcript` | entry | any | RSS | none | `url` (address), `type` (media type), `language` (optional; language, such as `de`), `rel` (optional; `captions`) |
| `podcast:chapters` | entry | one | RSS | none | `url` (address), `type` (media type) |
| `podcast:season` | entry | one | RSS | number | `name` (optional; short words) |
| `podcast:episode` | entry | one | RSS | number, such as `3.5` | `display` (optional; words, at most 32 characters) |

A text has at most 4,000 characters. Words are one line of as many, and short words one of at most 128. In Atom, `copyright` is written as `rights`, `image` as `logo`, and `enclosure` as a link; in
RSS, `link` is written as `atom:link`. `itunes:category` can have one more inside it.

### Limits of proposals

| What | At most |
| ---- | ------- |
| Proposals of a handler | 16 |
| One insertion or widget | 16 KiB |
| All insertions and widgets of a handler | 128 KiB |
| All insertions and widgets of a page | 128 KiB |
| One proposal, as JSON | 128 KiB |
| Entries of a plugin in the menus of one page | 20 |

A proposal costs 100 units of [work](#budgets) and 1 more for each 32 bytes. HTML costs 10,000 more, and 100 for each byte.

### Refused proposals

A proposal that breaks a rule is refused at once, and the handler goes on. The SDKs give the reason, and a module gets the number:

| Number | Reason | Meaning |
| ------ | ------ | ------- |
| 1 | `malformed` | It is not the JSON of a proposal. |
| 2 | `too-many` | The handler made 16 already, or the plugin would have more than 20 entries in the menus of the page. |
| 3 | `too-large` | It is larger than a limit, alone or with the handler's others. |
| 4 | `too-late` | It is a status, a redirect, an entry of a menu, or a widget, and the page is made. |
| 5 | `status` | The status is not on the list. |
| 6 | `address` | A redirect leads away from the site, or to the address that was asked for, or an entry of a menu has an address that it may not have. |
| 7 | `header` | The header is not on the list. |
| 8 | `value` | A value is not valid, or would weaken the page, or the plugin declares no widget of this name. |
| 9 | `place` | The entry does not belong at this place. |
| 10 | `entry` | The name of a `meta` entry, or the relation of a link, is not on the list. |
| 11 | `markup` | The HTML has something that the site does not permit in content, or that of a widget has an `id`. |
| 12 | `source` | The site does not grant scripts from this address. |

The log has the reason at most once a minute for each plugin, and the metric `whisper.proposals.refused` counts every one.

### What becomes of a proposal

A proposal that was taken gets a decision when the page is there:

| Decision | Meaning |
| -------- | ------- |
| `applied` | The visitor gets it. |
| `discarded` | The theme does not accept it. |
| `conflict` | The page, or a proposal before it, has something else in its place, or the visitor is sent elsewhere. |
| `no-place` | The page has no such place: a theme's page without `</body>` has no `body-end`, the theme has no such location for a menu, or the owner has placed the widget in no region of the theme. |
| `not-here` | Its condition does not hold for this page. |
| `too-large` | The page has 128 KiB of insertions and widgets already. |
| `no-theme` | No theme made this answer. |

### The order of plugins

The first plugin wins, and what is inserted at one place comes in the order of the plugins. That is the order of their full names, unless the site names
some first in [`site.plugin_order`](configuration.md#site-configuration):

```toml
[site]
plugin_order = ["acme/redirects", "acme/seo"]
```

### See what plugins do

`whisper serve --development` shows in the headers of each page what the plugins did, and `--dry-run` with it applies nothing:

```sh
whisper serve --development --dry-run
curl -sI http://127.0.0.1:8080/2025/12/17/first/
```

```text
x-whisper-route: post
x-whisper-template: post used
x-whisper-handlers: acme/seo content.resolved completed 0.4ms, acme/shop response.answering completed 0.2ms
x-whisper-proposals: acme/seo header x-robots-tag applied, acme/shop html body-end discarded
```

| Header | What it has |
| ------ | ----------- |
| `X-Whisper-Route` | the route of the theme that answered |
| `X-Whisper-Template` | the names of [templates](themes.md#which-template-shows-a-page) that were tried for the page, each with `-`, and last the one that is `used` |
| `X-Whisper-Template-Theme` | the theme that this template is from, which tells the files of a [child theme](child-themes.md) from those of its parent |
| `X-Whisper-Handlers` | each handler that ran, with its event, how it ended, and how long it took |
| `X-Whisper-Proposals` | each proposal with its kind, its header or place, and its decision; and refused ones, as `refused:` and the reason |

A header without anything to say is left out, and one over 4,096 bytes ends in `+N more`. No values, addresses, or HTML are in them. The mode
is only for the machine that the server runs on: a server that others can reach, or that is behind a proxy, does not start with it.

## Events of plugins

A plugin can tell other plugins what happens in it. It **declares** its own events, with the names and types of their values, and **emits**
them. Others **listen** to them, and WhisperCMS checks that the two fit. No plugin ever calls another: each gets a copy of the values that
it named, and nothing comes back. This does what `do_action` of a plugin such as WooCommerce does in WordPress, without a hook that breaks silently.

### A plugin that emits

This plugin tells others that a visitor looks at a product, on a site that [declares the content type](configuration.md#custom-content-types) `products`. In a [new project](#start-a-project) with `--id acme/shop`, put it in the place of
the starter's plugin, and delete the starter's tests, `tests/hello.toml` and, in Rust, `tests/hello.rs`.

In Rust, the event is a type with the values as its fields, in `src/lib.rs`:

<!-- emits: rust src/lib.rs -->
```rust
//! Tells other plugins which products visitors look at.

use whispercms::{ContentResolved, Host};

whispercms::event! {
    /// A visitor looks at a product.
    pub struct ProductViewed = "product.viewed" {
        pub product: String,
        pub on_sale: bool,
        pub season: Option<String>,
    }
}

fn on_content(content: &ContentResolved, host: &impl Host) {
    if content.kind != "products" {
        return;
    }
    let summer = content.address.contains("/summer/");
    let viewed = ProductViewed {
        product: content.address.clone(),
        on_sale: content.address.contains("/sale/"),
        season: summer.then(|| "summer".to_owned()),
    };
    if let Err(error) = host.emit(&viewed) {
        let _ = host.warning(&format!("nobody is told of a product: {error}"));
    }
}

whispercms::plugin! {
    content_resolved: on_content,
    emits: [ProductViewed],
}
```

In AssemblyScript, the settings in `package.json` say what the event has, beside the others in `whispercms`:

<!-- emits: assemblyscript package.json -->
```json
{
  "whispercms": {
    "emits": {
      "product.viewed": {
        "description": "A visitor looks at a product.",
        "values": { "product": "text", "on_sale": "boolean", "season": "text?" }
      }
    }
  }
}
```

`whisper extension build` writes a class for it into `assembly/events.ts`, for `assembly/index.ts` to use. Commit that file too, and never change
it by hand:

<!-- emits: assemblyscript assembly/index.ts -->
```ts
// Tells other plugins which products visitors look at.
import { ContentResolved, Emitted, log } from "@whispercms/sdk";
import { ProductViewed } from "./events";

export function contentResolved(content: ContentResolved): void {
  if (content.kind != "products") return;
  const viewed = new ProductViewed(content.address, content.address.includes("/sale/"));
  if (content.address.includes("/summer/")) viewed.season = "summer";
  if (viewed.emit() != Emitted.Taken) log.warning("nobody is told of a product");
}
```

Its [test](#test) is the same in both languages, `tests/shop.toml`. What a plugin emits in a test is compared, and sent to nobody:

<!-- emits: both tests/shop.toml -->
```toml
format = 1

[[test]]
name = "tells of products only"

[[test.step]]
send = "content.resolved"
kind = "products"
address = "/products/sale/boat/"
expect = { emitted = [{ event = "product.viewed", values = { product = "/products/sale/boat/", on_sale = true } }] }

[[test.step]]
send = "content.resolved"
kind = "post"
expect = { emitted = [] }
```

### A plugin that listens

This plugin logs each product that visitors look at, and adds a notice to the pages of those on sale. It names the event by its full name,
`acme/shop:product.viewed`, and only the values that it uses. Its project is another one, such as one with `--id beta/notices`.

In Rust, `src/lib.rs`:

<!-- listens: rust src/lib.rs -->
```rust
//! Tells visitors of a product on sale when the sale ends.

use whispercms::{Host, Html, Insert};

whispercms::event! {
    pub struct ProductViewed = "acme/shop:product.viewed" {
        pub product: String,
        pub on_sale: bool,
    }
}

fn on_viewed(viewed: &ProductViewed, host: &impl Host) {
    let _ = host.info(&viewed.product);
    if viewed.on_sale {
        let notice = Html::new("<p>The sale ends on Sunday.</p>");
        let _ = host.propose(Insert::body_end(notice));
    }
}

whispercms::plugin! {
    events: [ProductViewed => on_viewed],
}
```

In AssemblyScript, `package.json` and `assembly/index.ts`. The function has the name of the class, with a small first letter:

<!-- listens: assemblyscript package.json -->
```json
{
  "whispercms": {
    "listens": {
      "acme/shop:product.viewed": { "values": { "product": "text", "on_sale": "boolean" } }
    }
  }
}
```

<!-- listens: assemblyscript assembly/index.ts -->
```ts
// Tells visitors of a product on sale when the sale ends.
import { Place, log, propose } from "@whispercms/sdk";
import { ProductViewed } from "./events";

export function productViewed(viewed: ProductViewed): void {
  log.info(viewed.product);
  if (viewed.on_sale) propose.html(Place.BodyEnd, "<p>The sale ends on Sunday.</p>");
}
```

Its test sends the event without the other plugin, `tests/notices.toml`:

<!-- listens: both tests/notices.toml -->
```toml
format = 1

[[test]]
name = "adds a notice to what is on sale"

[[test.step]]
send = "acme/shop:product.viewed"
values = { product = "/products/sale/boat/", on_sale = true }
[test.step.expect]
lines = [{ level = "info", text = "/products/sale/boat/" }]
proposals = [{ insert = "body-end", html = "<p>The sale ends on Sunday.</p>" }]

[[test.step]]
send = "acme/shop:product.viewed"
values = { product = "/products/boat/", on_sale = false }
expect = { proposals = [] }
```

[Install](#use-an-extension) both on a site, and grant the first `emit-events` and both `observe-requests`:

```toml
[grants."acme/shop"]
capabilities = ["emit-events", "log", "observe-requests"]

[grants."beta/notices"]
capabilities = ["log", "observe-requests", "propose-responses"]
```

### Names, values, and types

The name of an event is lower-case letters, digits, and `-` in parts joined by `.`, such as `product.viewed`, at most 100 characters. Its full name
begins with that of its plugin. The name of a value is lower-case letters, digits, and `_`, such as `on_sale`, at most 50 characters. Every part begins
with a letter. A value has one of these types, `[]` after it makes a list, and `?` at the end says that it
may be missing:

| Type | Rust | AssemblyScript | What it is |
| ---- | ---- | -------------- | ---------- |
| `text` | `String` | `string` | any text |
| `integer` | `i64` | `i64` | a whole number of 64 bits |
| `number` | `f64` | `f64` | any number but infinity and "not a number" |
| `boolean` | `bool` | `bool` | `true` or `false` |

`text[]` is `Vec<String>` in Rust and `string[]` in AssemblyScript, and `text?` is `Option<String>`. In AssemblyScript, a value that may be missing is
a field that the constructor does not take. It is `null` until it is set when it is a text or a list; beside any other, as beside `price`, `hasPrice`
says whether it is there. `"as": "ShopSold"` in the settings of an event gives its class another name, which two events with the same last name need.

Data is not nested further. A plugin that has more to say sends an identifier, or several events.

### Whether two plugins fit

A subscription fits when the other plugin is installed and loaded, declares the event, and has every value that is named, of the same type. A
value that may be missing must be used as one. Other values make no difference.

A plugin **needs** an event that it listens to, and is not loaded where it does not fit, unless `optional` in its [settings](#the-settings-of-a-project)
names the event. Then it is loaded, and is not told of it:

```toml
[package.metadata.whispercms]
optional = ["acme/shop:product.viewed"]
```

`whisper validate` reports what does not fit before a server starts, with both plugins, the event, and the value. `whisper extension install` tells of
it as a [notice](#capabilities), so that plugins can be installed in any order.

**To change an event without breaking others**, add values, and leave those that are there: plugins that were made before go on. A value that is taken
away, gets another type, or may be missing from now on breaks those that use it. Give the changed event a new name instead, such as
`product.viewed-2`, and emit both for a while.

### Who is told, and when

An event is sent when all handlers of the current event of WhisperCMS have ended, and before its next one. The events of the first plugin come
first, in the order in which it emitted them, and those who listen to one are told in the [order of the plugins](#the-order-of-plugins). A handler
never runs inside another.

- A plugin can emit in any handler of an event of WhisperCMS. A handler of an event of a plugin cannot, so events cause no further events, and
  neither can `start`.
- A handler may do what is allowed in the [phase](#phases) in which the event was emitted. So one that is told while content is resolved
  can propose a redirect, and one that is told in `response.answering` cannot.
- If the handler that emitted fails afterwards, none of its events is sent.
- What is emitted while a visitor's request is handled, `response.sent` included, can tell about that visitor. So only plugins that are granted
  `observe-requests` hear of it. What is emitted in `system.started`, `system.stopping`, and `content.changed` needs no grant to hear.
- An emitter does not learn whether anyone listens.

### Leave work for those who listen

The handlers of the events that one handler emitted share what it left of its own work and time, in equal parts, so nobody else has less for them. A
handler that ends soon leaves most. If each would get less than the least part below, none of them is called, and the log tells of it, at most once a
minute.

A handler that uses up its part is stopped, and what it did is ignored. That is no failure, and does not lead to [quarantine](#quarantine). Any other
failure is one of the plugin that listens, and never of the one that emits.

| What | Limit |
| ---- | ----- |
| Events that one handler may emit | 16 |
| Data of one event | 16 KiB |
| One value | 4 KiB |
| Events that a plugin may declare, and that it may listen to | 50 |
| Values of an event | 50 |
| Work of the least part | 100,000 units |
| Time of the least part | 0.1 milliseconds |

### Refused events

An event that breaks a rule is refused at once, never cut, and the handler goes on. Refused ones do not count towards the 16. The SDKs give the
reason, and a module gets the number:

| Number | Reason | Meaning |
| ------ | ------ | ------- |
| 1 | `malformed` | It is not the JSON of an event. |
| 2 | `too-many` | The handler emitted 16 already. |
| 3 | `too-large` | Its data, or one of its values, is over the limit. |
| 4 | `not-declared` | The manifest does not declare this event. |
| 5 | `values` | A value is missing, there twice, not declared, or of another type. |

The log has the reason at most once a minute for each plugin, never a value, and the metric `whisper.events.refused` counts every one. The metric
`whisper.events.emitted` counts those that were taken: `sent`, `unheard` when nobody may be told, and `discarded`.

## Endpoints

A plugin can answer at **addresses of its own**: a payment provider tells it that an order was paid, a chat sends it a message, or a
calendar reads the events of the site. Such an address is an **endpoint**. It answers with data, never with a page: pages are the theme's.

This does what `register_rest_route` and `admin-ajax.php` do in WordPress, with two differences. A plugin has endpoints only where the site
grants it `serve-endpoints`, and WhisperCMS itself checks who sent a message, before the plugin runs.

Three things to know first:

- **Anybody on the internet can call an endpoint.** One that receives something from a service should need a [proof](#prove-who-sent-a-message).
  Check everything else that a caller can choose: the path, the query, and the message.
- **A message can come twice.** Services send again when they get no answer in time, and some send twice by themselves. A handler must do no harm
  then. Many services give each message an identifier, such as `webhook-id`, which can be passed on.
- **Nothing can be stored yet.** A handler remembers nothing after it has answered. It can write to the log, and
  [tell other plugins](#events-of-plugins) what it was told. A later version of WhisperCMS gives plugins a place for data of their own.

### A plugin with endpoints

This plugin takes the message of a payment provider that signs as Stripe does, and offers a calendar. In a [new project](#start-a-project), put it in the
place of the starter's plugin, and delete the starter's tests, `tests/hello.toml` and, in Rust, `tests/hello.rs`.

In Rust, `endpoint!` declares each in `src/lib.rs`, and `plugin!` names its handler. The comment above an endpoint is what administrators read:

<!-- endpoints: rust src/lib.rs -->
```rust
//! Is told of payments, and offers a calendar.

use whispercms::{Answer, EndpointRequest, Host};

whispercms::endpoint! {
    /// The payment provider says that an order was paid.
    pub OrderPaid = POST "order-paid" at "orders/{number}/paid" {
        largest_message: 16_384,
        signature: Stripe("signing"),
    }
}

whispercms::endpoint! {
    /// What happens soon, for calendars.
    pub Calendar = GET "calendar" at "events.ics" {}
}

whispercms::event! {
    /// An order was paid.
    pub struct Paid = "order.paid" { pub order: String }
}

fn order_paid(request: &EndpointRequest, host: &impl Host) -> Answer {
    let number = request.segment("number").unwrap_or_default();
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return Answer::status(400);
    }
    let paid = Paid { order: number.to_owned() };
    if host.emit(&paid).is_err() {
        return Answer::status(503);
    }
    Answer::json(&format!("{{\"order\":\"{number}\"}}"))
}

fn calendar(_: &EndpointRequest, _: &impl Host) -> Answer {
    Answer::calendar("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:shop\r\nEND:VCALENDAR\r\n").cache_for(3_600)
}

whispercms::plugin! {
    endpoints: [OrderPaid => order_paid, Calendar => calendar],
    emits: [Paid],
}
```

In AssemblyScript, `package.json` declares them, beside the other settings in `whispercms`:

<!-- endpoints: assemblyscript package.json -->
```json
{
  "whispercms": {
    "endpoints": {
      "order-paid": {
        "method": "POST",
        "path": "orders/{number}/paid",
        "description": "The payment provider says that an order was paid.",
        "largest_message": 16384,
        "proof": { "signature": "stripe", "secret": "signing" }
      },
      "calendar": {
        "method": "GET",
        "path": "events.ics",
        "description": "What happens soon, for calendars."
      }
    },
    "emits": {
      "order.paid": { "description": "An order was paid.", "values": { "order": "text" } }
    }
  }
}
```

`assembly/index.ts` exports a function for each, with the name of the endpoint: `orderPaid` for `order-paid`. What endpoints use comes from
`@whispercms/sdk/endpoint`, as themes have another `Answer`:

<!-- endpoints: assemblyscript assembly/index.ts -->
```ts
// Is told of payments, and offers a calendar.
import { Emitted } from "@whispercms/sdk";
import { Answer, EndpointRequest } from "@whispercms/sdk/endpoint";
import { OrderPaid } from "./events";

export function orderPaid(request: EndpointRequest): Answer {
  const number = request.segment("number");
  if (number == null || number.length == 0) return Answer.status(400);
  for (let index = 0; index < number.length; index++) {
    const digit = number.charCodeAt(index);
    if (digit < 0x30 || digit > 0x39) return Answer.status(400);
  }
  if (new OrderPaid(number).emit() != Emitted.Taken) return Answer.status(503);
  return Answer.json('{"order":"' + number + '"}');
}

export function calendar(request: EndpointRequest): Answer {
  return Answer.calendar(
    "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:shop\r\nEND:VCALENDAR\r\n",
  ).cacheFor(3600);
}
```

A module in AssemblyScript frees no memory before its handler has ended, so collect a long text in a list and join it, and do not
make it longer one character at a time.

A [test file](#test) calls them as a server would, `tests/shop.toml`:

<!-- endpoints: both tests/shop.toml -->
```toml
format = 1

[[test]]
name = "tells others that an order was paid"
moment = 2026-12-23T10:00:00Z
secrets = { signing = "made up for this test" }

[[test.step]]
call = "/orders/17/paid"
method = "POST"
message = '{"paid":true}'
sign = "signing"
[test.step.expect]
status = 200
type = "application/json"
content = '{"order":"17"}'
emitted = [{ event = "order.paid", values = { order = "17" } }]

[[test.step]]
call = "/orders/all/paid"
method = "POST"
sign = "signing"
expect = { status = 400, emitted = [] }

# Nobody else can say that an order was paid.
[[test.step]]
call = "/orders/17/paid"
method = "POST"
message = '{"paid":true}'
expect = { outcome = "unproven", status = 401 }

[[test]]
name = "offers a calendar"
moment = 2026-12-23T10:00:00Z

[[test.step]]
call = "/events.ics"
expect = { status = 200, type = "text/calendar", headers = { cache-control = "public, max-age=3600" } }
```

On a site, the policy grants what it needs, and the secret is stored where the server runs:

```toml
[grants."acme/shop"]
capabilities = ["emit-events", "serve-endpoints"]
```

```sh
whisper secret set plugin.acme.shop.signing --environment production
```

Once the plugin is [published](#publish) and installed there and the server runs, call it as the service would, with the secret that you stored:

```sh
message='{"paid":true}'
moment=$(date +%s)
read -rs secret     # type or paste it, so that it is not in the shell's history
signature=$(printf '%s.%s' "$moment" "$message" | openssl dgst -sha256 -hmac "$secret" | sed 's/.* //')
curl -i -H "Stripe-Signature: t=$moment,v1=$signature" --data "$message" \
  http://127.0.0.1:8080/_whisper/plugins/acme/shop/orders/17/paid
```

It answers 200 and `{"order":"17"}`. With any other message, or more than 5 minutes later, the same signature gets 401.

### Declare an endpoint

The build writes the declarations into the manifest, and requests `serve-endpoints` as `required`, unless
[`optional`](#the-settings-of-a-project) names it. In the manifest, each endpoint is a table with its name, which is lower-case letters, digits, and `-`,
begins with a letter, and has at most 32 characters:

```toml
[capabilities.serve-endpoints]
need = "required"

[endpoints.order-paid]
method = "POST"
path = "orders/{number}/paid"
description = "The payment provider says that an order was paid."
headers = ["webhook-id"]
largest_message = 16384
proof = { signature = "stripe", secret = "signing" }
```

| Setting | Required | Default | Meaning |
| ------- | -------- | ------- | ------- |
| `method` | yes | — | `GET` to read something, which also answers `HEAD`, or `POST` to receive a message. |
| `path` | yes | — | The path below the plugin's address. A part in braces, such as `{number}`, is any one segment. |
| `description` | no | — | What it is for, on one line of at most 500 characters. Administrators read it before they grant anything. |
| `headers` | no | none | The headers of a request that the handler sees, at most 20. |
| `largest_message` | no | 65536 | The most bytes of a message, up to 1048576; only for `POST`. |
| `proof` | no | none | [What proves who sent a message](#prove-who-sent-a-message). |

A plugin has at most 50 endpoints. No two of the same method may have an address in common: `orders/{number}` and `orders/new` cannot both be there.

These headers can never be asked for, as they say who a visitor is, or prove something: `authorization`, `proxy-authorization`, `cookie`,
`x-api-key`, `x-csrf-token`, `forwarded`, `x-real-ip`, `x-client-ip`, `x-cluster-client-ip`, `true-client-ip`, `cf-connecting-ip`,
`fastly-client-ip`, `via`, `x-hub-signature`, `x-hub-signature-256`, `stripe-signature`, `x-shopify-hmac-sha256`,
`shopify-hmac-sha256`, `x-slack-signature`, `x-slack-request-timestamp`, `webhook-signature`, and `x-gitlab-token`. Nor can any that
begins with `x-forwarded-`, or that has the endpoint's own token.

### Its address

The address is `/_whisper/plugins/<publisher>/<name>/` and the path, at the top of the host, whatever the site's base address: for `acme/shop`,
`https://example.com/_whisper/plugins/acme/shop/orders/17/paid`. A slash at the end makes no difference. No content, theme, redirect, or other
plugin can have an address there, and none of them learns of a request that no endpoint answers. `whisper extension validate`,
`whisper extension install`, and `whisper serve` list every endpoint with its full address, to give to a service.

A [proxy](usage.md#behind-a-proxy) in front of the server must pass on `/_whisper/plugins/`, with the method, the message, and the headers unchanged.

Scripts of other websites may read an endpoint only if a [`[[cors]]` rule](configuration.md#other-websites) with `path = "/"` permits them, which is a rule for the whole
site too. A rule for an address below `/_whisper/` alone is refused, and a site whose base address has a path can permit nobody.

### What a handler is given

| Rust | AssemblyScript | What it is |
| ---- | -------------- | ---------- |
| `method` | `method` | `GET`, for `HEAD` too, or `POST` |
| `path` | `path` | the path as the caller wrote it |
| `moment` | `moment` | when the request arrived, such as `2026-12-23T10:00:00Z` |
| `segment(name)` | `segment(name)` | a part of the path in braces, decoded |
| `query(name)`, `queries(name)` | `query(name)`, `queries(name)` | the first value in the query, and every one |
| `header(name)` | `header(name)` | a header that the endpoint declares |
| `message()` | `message` | the message, byte for byte |
| `text()` | `text()` | the message as text, if it is UTF-8 |

A handler gets the whole message, never a part of one. It is never given the caller's network address, a cookie, a password, or the proof.

It may write to the log and [emit events](#events-of-plugins). What it emits is sent before the answer, and only if the handler succeeds, to plugins that are granted
`observe-requests`. It can [call services](#calling-services), and read [published content](#published-content). It cannot propose changes to pages.

### What it can answer

`Answer::json`, `text`, `calendar`, `svg`, and `content` give content of a type, `status` only a status, and `redirect` leads to another address of the
site. `with_status`, `cache_for`, and `with_header` change an answer; in AssemblyScript they are `withStatus`, `cacheFor`, and `withHeader`.

| What | Permitted |
| ---- | --------- |
| Statuses | `200`, `201`, `202`, `400`, `403`, `404`, `409`, `410`, `422`, `429`, `503` |
| Status without content | `204` |
| Redirects | `301`, `302`, `303`, to a path of the site below its base address |
| Types of text, in UTF-8 | `text/plain`, `text/csv`, `text/calendar`, `application/json`, `application/problem+json`, `application/feed+json`, `application/rss+xml`, `application/atom+xml`, `image/svg+xml` |
| Types of bytes | `image/png`, `image/jpeg`, `image/gif`, `image/webp`, `image/avif` |
| Headers | `cache-control`, `content-language`, `retry-after`, `vary`, `x-robots-tag` |

HTML, scripts, style sheets, and cookies are not permitted. Every answer tells browsers not to guess another type and to run nothing in it. Caches do not
keep an answer unless `cache-control` says so, and never one of an endpoint that needs a proof. WhisperCMS gives an answer to `GET` an `ETag`,
and sends nothing again to a caller that has it already (304).

An answer that breaks a rule is a failure of the plugin. The caller gets 500 with a reference that is in the log too, with the reason.

### Prove who sent a message

A service and the site share a **secret**. With each message the service sends a proof that it has it, and WhisperCMS checks that before the plugin runs. The plugin never
sees the secret or the proof. An endpoint names one form of proof, and what it calls the secret:

| Proof | Services | What the service sends |
| ----- | -------- | ---------------------- |
| `signature = "github"` | GitHub, and others that sign as it does | `X-Hub-Signature-256` |
| `signature = "forgejo"` | Forgejo | `X-Forgejo-Signature` |
| `signature = "stripe"` | Stripe | `Stripe-Signature`, with the time |
| `signature = "shopify"` | Shopify | `X-Shopify-Hmac-Sha256` or `Shopify-Hmac-Sha256` |
| `signature = "slack"` | Slack | `X-Slack-Signature`, and the time in `X-Slack-Request-Timestamp` |
| `signature = "standard-webhooks"` | every service that follows [Standard Webhooks](https://www.standardwebhooks.com) | `webhook-signature`, `webhook-id`, and the time in `webhook-timestamp` |
| `token = "X-Gitlab-Token"` | GitLab, and services that send the secret itself in a header, whichever `token` names | the header; in `Authorization`, the secret comes after `Bearer ` |

In Rust, they are `signature: Github("…")`, `Forgejo`, `Stripe`, `Shopify`, `Slack`, and `StandardWebhooks`, and `token: ("X-Gitlab-Token", "…")`.

Prefer a signature. It proves the message too, and one with a time is refused when it is more than 5 minutes from now, so an old message cannot be sent
again later; within that time it can. A token proves only who sent it. A signature is possible only for `POST`.

A request without the right proof gets 401, always the same, whatever was wrong. The log has the reason at most once a minute for each endpoint, and never the
proof or the message.

**The secret** has the name `plugin.`, the publisher, the plugin's name, and what the endpoint calls it, such as `plugin.acme.shop.signing`. In the
publisher's and the plugin's name, `.` is written `_.` and `_` is written `__`; reports always show the full name. It is stored for each environment on
the machine of the server ([secrets](secrets.md#secrets-of-plugins)). For `standard-webhooks` it is as the service shows it, `whsec_…`. A token is visible characters without spaces.

**To change a secret**, make a new one at the service, store it with the same command, and start the server again. Between the two, messages are refused with
401, and services send them again later. A service that signs with the old and the new secret for a while, as Stripe can, loses none.

An endpoint whose secret is not stored answers 503 to everybody. `whisper serve` warns of it at the start, with the command to run.

### Limits of endpoints

| What | Limit |
| ---- | ----- |
| Endpoints of a plugin | 50 |
| Headers that an endpoint sees | 20 |
| A message, if the endpoint says nothing | 64 KiB |
| A message, at most | 1 MiB |
| Content of an answer | 1 MiB |
| Type, status, and headers of an answer, as JSON | 16 KiB |
| Time for a message to arrive | 30 seconds |
| Messages of one caller at the same moment | 4 MiB |
| Messages of all callers at the same moment | 64 MiB |
| Wait for a free place | 1 second |

A handler may take what [an invocation may](#what-an-invocation-may-take), and runs in places apart from those of pages and events, so callers cannot
keep visitors waiting. The [limits for visitors](configuration.md#limits-for-visitors) count for callers too.

A handler that fails 5 times in a minute puts its plugin in [quarantine](#quarantine). As anybody can call it, a handler must not fail when a caller sends
nonsense: answer 400.

### What a caller is told

What an endpoint does not answer itself, the server answers, with a short page that names neither the plugin nor a reason:

| Status | When | What to do |
| ------ | ---- | ---------- |
| 401 | The message has no right proof. | Compare the secret at the service with the one that is stored, and the clocks. |
| 404 | There is no such endpoint: the path is wrong, the plugin is not loaded, or it is not granted `serve-endpoints`. | See which endpoints `whisper serve` lists. |
| 405 | The endpoint has another method, which `Allow` names. | Use that one. |
| 408 | The message took too long to arrive. | Send it again. |
| 413 | The message is larger than the endpoint takes. | Send less, or raise `largest_message`. |
| 500 | The plugin failed. | Look up the reference in the log. |
| 503 | The secret is not stored, the plugin is in quarantine, or there is no room for now; then `Retry-After` says when to try again. | Read the warnings of the server. |

The metrics `whisper.endpoint.requests` and `whisper.endpoint.unproven` count what became of requests, and why proofs were refused.

## Calling services

A plugin can call **services** of others on the internet: it sends an email through a provider, asks whether an order was paid, has a comment checked
for spam, or asks an AI model. WhisperCMS makes the call for it. The plugin never opens a connection itself, and it never sees the key of the service.

This does what `wp_remote_get`, `wp_remote_post`, and `wp_mail` through a provider do in WordPress, with one difference: nobody waits. A plugin hands a call over,
and is told later what came of it. Only an endpoint can wait for an answer, for 3 seconds at most, and only where the site permits it.

Five things to know first:

- **A plugin reaches only the hosts that it declares, and that the site grants.** Everything else is refused, and nothing leaves the server.
- **A call can be lost.** Calls that wait to be made are kept in memory only. When the server stops, or a change of the configuration brings a new instance, they are gone, and the log says how many. Don't let anything depend on a call that must
  not be missed.
- **A service can get a call more than once.** A call that failed is [repeated](#repeats-and-pauses). Where that would do harm, send the service something by which it knows the call again,
  such as an `Idempotency-Key`, which many services understand.
- **What a service answers is not to be trusted.** Check it as you check what a visitor sends. That holds for the answer of an AI model too, which can be wrong, and can
  say what somebody else told it to say.
- **What you send, you give away.** Send no more about visitors than the service needs.

### A plugin that calls services

This plugin says whether an order was paid, for which it asks the payment provider and waits. When the provider tells it that an order was paid, it sends
an email. In a [new project](#start-a-project), put it in the place of the starter's plugin, and delete the starter's tests, `tests/hello.toml` and, in Rust,
`tests/hello.rs`.

In Rust, `service!` declares each service in `src/lib.rs`, and `plugin!` names those that are called and the function that is told what came of the calls:

<!-- services: rust src/lib.rs -->
```rust
//! Says whether orders are paid, and sends an email when one is.

use whispercms::{Answer, EndpointRequest, Host, Outcome, ServiceRequest};

whispercms::service! {
    /// Sends the confirmation of an order.
    Mail = "api.mail.example" { bearer: "mail" }
}

whispercms::service! {
    /// Knows whether an order was paid.
    Payments = "pay.example" { header: ("X-Api-Key", "payments"), wait: true }
}

whispercms::endpoint! {
    /// Says whether an order was paid.
    State = GET "state" at "orders/{number}" {}
}

whispercms::endpoint! {
    /// The payment provider says that an order was paid.
    Paid = POST "paid" at "orders/{number}/paid" { signature: Stripe("signing") }
}

/// The number of the order, if it is one.
fn number(request: &EndpointRequest) -> Option<&str> {
    let number = request.segment("number")?;
    let digits = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    digits.then_some(number)
}

fn state(request: &EndpointRequest, host: &impl Host) -> Answer {
    let Some(number) = number(request) else {
        return Answer::status(404);
    };
    let question = ServiceRequest::get(format!("/v1/orders/{number}"));
    match host.wait(&Payments, question) {
        Ok(answer) if answer.status() == 200 => {
            let paid = answer.text().is_some_and(|text| text.contains("\"paid\":true"));
            Answer::text(if paid { "paid" } else { "open" })
        }
        Ok(answer) if answer.status() == 404 => Answer::status(404),
        _ => Answer::status(503),
    }
}

fn paid(request: &EndpointRequest, host: &impl Host) -> Answer {
    let Some(number) = number(request) else {
        return Answer::status(404);
    };
    let mail = format!("{{\"to\":\"shop@example.com\",\"subject\":\"Order {number} is paid\"}}");
    let call = ServiceRequest::post("/v1/send")
        .json(mail)
        .header("Idempotency-Key", &format!("order-{number}"))
        .repeat()
        .note(number);
    match host.call(&Mail, call) {
        Ok(()) => Answer::status(204),
        Err(_) => Answer::status(503),
    }
}

fn answered(outcome: &Outcome, host: &impl Host) {
    let number = outcome.note();
    let _ = match outcome.result() {
        Ok(answer) if answer.status() < 300 => Ok(()),
        Ok(answer) => host.warning(&format!("order {number}: no email, {}", answer.status())),
        Err(failure) => host.warning(&format!("order {number}: no email, {failure}")),
    };
}

whispercms::plugin! {
    endpoints: [State => state, Paid => paid],
    services: [Mail, Payments] => answered,
}
```

In AssemblyScript, `package.json` declares them, beside the other settings in `whispercms`:

<!-- services: assemblyscript package.json -->
```json
{
  "whispercms": {
    "endpoints": {
      "state": {
        "method": "GET",
        "path": "orders/{number}",
        "description": "Says whether an order was paid."
      },
      "paid": {
        "method": "POST",
        "path": "orders/{number}/paid",
        "description": "The payment provider says that an order was paid.",
        "proof": { "signature": "stripe", "secret": "signing" }
      }
    },
    "services": {
      "api.mail.example": {
        "description": "Sends the confirmation of an order.",
        "key": { "bearer": "mail" }
      },
      "pay.example": {
        "description": "Knows whether an order was paid.",
        "key": { "header": "X-Api-Key", "secret": "payments" },
        "wait": true
      }
    }
  }
}
```

`assembly/index.ts` exports `onOutcome`, which is told what came of the calls:

<!-- services: assemblyscript assembly/index.ts -->
```ts
// Says whether orders are paid, and sends an email when one is.
import { log } from "@whispercms/sdk";
import { Answer, EndpointRequest } from "@whispercms/sdk/endpoint";
import { CallRefusal, Outcome, ServiceRequest, call, failureName, wait } from "@whispercms/sdk/service";

const MAIL = "api.mail.example";
const PAYMENTS = "pay.example";

// The number of the order, or nothing if it is none.
function number(request: EndpointRequest): string {
  const number = request.segment("number");
  if (number == null) return "";
  for (let index = 0; index < number.length; index++) {
    const digit = number.charCodeAt(index);
    if (digit < 0x30 || digit > 0x39) return "";
  }
  return number;
}

export function state(request: EndpointRequest): Answer {
  const order = number(request);
  if (order.length == 0) return Answer.status(404);
  const answer = wait(PAYMENTS, ServiceRequest.get("/v1/orders/" + order)).answer;
  if (answer == null) return Answer.status(503);
  if (answer.status == 404) return Answer.status(404);
  if (answer.status != 200) return Answer.status(503);
  const text = answer.text();
  return Answer.text(text != null && text.includes('"paid":true') ? "paid" : "open");
}

export function paid(request: EndpointRequest): Answer {
  const order = number(request);
  if (order.length == 0) return Answer.status(404);
  const mail = '{"to":"shop@example.com","subject":"Order ' + order + ' is paid"}';
  const request_ = ServiceRequest.post("/v1/send")
    .json(mail)
    .header("Idempotency-Key", "order-" + order)
    .repeat()
    .note(order);
  return Answer.status(call(MAIL, request_) == CallRefusal.None ? 204 : 503);
}

export function onOutcome(outcome: Outcome): void {
  const answer = outcome.answer;
  if (answer != null && answer.status < 300) return;
  const why = answer == null ? failureName(outcome.failure) : answer.status.toString();
  log.warning("order " + outcome.note + ": no email, " + why);
}
```

A [test file](#test) says what the services answer, `tests/shop.toml`. Nothing uses the network, and no service or key is needed:

<!-- services: both tests/shop.toml -->
```toml
format = 1

[[test]]
name = "asks whether an order was paid"
moment = 2026-12-24T10:00:00Z
secrets = { payments = "made up for this test" }

[[test.step]]
call = "/orders/17"
services = [
  { host = "pay.example", method = "GET", path = "/v1/orders/17", status = 200, content = '{"paid":true}' },
]
expect = { status = 200, content = "paid" }

[[test.step]]
call = "/orders/17"
services = [{ host = "pay.example", fails = "timed-out" }]
expect = { status = 503 }

[[test]]
name = "sends an email when an order was paid"
moment = 2026-12-24T10:00:00Z
secrets = { mail = "made up for this test", signing = "made up for this test" }

[[test.step]]
call = "/orders/17/paid"
method = "POST"
sign = "signing"
[[test.step.services]]
host = "api.mail.example"
method = "POST"
path = "/v1/send"
headers = { idempotency-key = "order-17" }
message = '{"to":"shop@example.com","subject":"Order 17 is paid"}'
status = 202
[test.step.expect]
status = 204
lines = []

[[test.step]]
call = "/orders/18/paid"
method = "POST"
sign = "signing"
services = [{ host = "api.mail.example", fails = "no-connection" }]
expect = { status = 204, lines = [{ level = "warning", text = "order 18: no email, no-connection" }] }
```

Each entry of `services` answers one call, in their order for each host. `method`, `path`, `headers`, `message`, and `note` are compared when they are given. A call without an
entry fails the test, and so does an entry without a call. A made-up key needs at least 8 characters. Nothing is repeated in a test.

On a site, the policy grants what it needs, and names each service that it may call ([policy](policy.md#grants-file)):

```toml
[grants."acme/shop"]
capabilities = ["call-services", "log", "serve-endpoints", "wait-for-services"]
services = ["api.mail.example", { host = "pay.example", wait = true }]
```

```sh
whisper secret set plugin.acme.shop.mail --environment production
whisper secret set plugin.acme.shop.payments --environment production
whisper secret set plugin.acme.shop.signing --environment production
```

### Declare a service

The build writes the declarations into the manifest, and requests `call-services`, and `wait-for-services` when a service has `wait`, as `required`, unless
[`optional`](#the-settings-of-a-project) names them. In the manifest, each service is a table with its host, and the port if that is not 443:

```toml
[capabilities.call-services]
need = "required"

[services."api.mail.example"]
description = "Sends the confirmation of an order."
key = { bearer = "mail" }

[services."pay.example:8443"]
key = { header = "X-Api-Key", secret = "payments" }
wait = true
```

| Setting | Required | Default | Meaning |
| ------- | -------- | ------- | ------- |
| `description` | no | — | What it is for, on one line of at most 500 characters. Administrators read it before they grant anything. |
| `key` | no | none | [How the service is given its key](#the-key-of-a-service). |
| `wait` | no | `false` | Whether an endpoint waits for its answers. |

A host is one name, without `https://`, a path, or `*`. Name every one that you call: `api.mail.example` does not include `eu.api.mail.example`. The report of
`whisper extension validate`, `whisper extension install`, and `whisper serve` lists every service, with its key and whether the site grants it.

### The key of a service

WhisperCMS adds the key to each call to its service, and to no other. What the plugin declares is only the form, and what it calls the secret:

| In the manifest | In Rust | What the service gets |
| --------------- | ------- | --------------------- |
| `{ bearer = "mail" }` | `bearer: "mail"` | `Authorization: Bearer …` |
| `{ header = "X-Api-Key", secret = "mail" }` | `header: ("X-Api-Key", "mail")` | the secret alone, in that header |
| `{ user = "shop", secret = "mail" }` | `user: ("shop", "mail")` | `Authorization: Basic …`, with that user and the secret as the password |

The secret has the name `plugin.`, the publisher, the plugin's name, and what the plugin calls it, as [those of endpoints](#prove-who-sent-a-message) have. Its value has at least
8 visible characters. It is stored where the server runs, for each environment, and read once at the start. Without it, `whisper serve` warns with the command to run, and
calls to the service end as `no-key`.

A service that sends the key back in its answer has given it away: the plugin is told `gave-key` and not the answer. WhisperCMS finds the key as it is, as it was sent, in base64, and in
percent-encoding. A key that a service changed in any other way is **not** found, so don't call a service that shows keys.

### Make a call

`get`, `head`, `post`, `put`, `patch`, and `delete` take the path, with the query. Then:

| Rust | AssemblyScript | What it does |
| ---- | -------------- | ------------ |
| `header(name, value)` | `header(name, value)` | adds a header |
| `json(text)`, `text(text)`, `form(pairs)`, `bytes(bytes)` | `json(text)`, `text(text)`, `form(pairs)`, `bytes(bytes)` | the message, and its `Content-Type` except for `bytes` |
| `note(text)` | `note(text)` | what the plugin is told again with the answer; the service never sees it |
| `repeat()` | `repeat()` | that a `POST` or `PATCH` does no harm when it arrives twice |
| `seconds(number)` | `seconds(number)` | the most time that it takes, 30 seconds if nothing is said |

`call` hands it over, and says at once whether WhisperCMS takes it. It is made after all handlers of the event have run, and only if this one succeeds. Handlers of all events may call
services, but for `response.answering`. The plugin's function for outcomes is then told what came of each call: the answer or the failure, and the note. It has no other memory of the call, so put into the note what
it needs. It may make the next call: at most 5 follow from each other.

`wait` can only be used in the handler of an endpoint, for a service with `wait`, and gives the answer itself. [Waiting](#wait-for-an-answer) has its own rules.

These headers are refused, as WhisperCMS sets them or they say who somebody is: `host`, `connection`, `keep-alive`, `content-length`, `transfer-encoding`, `te`, `trailer`, `upgrade`,
`expect`, `http2-settings`, `accept-encoding`, `user-agent`, `via`, `forwarded`, `x-real-ip`, every one that begins with `x-forwarded-` or `proxy-`, and the one that carries the
service's key. Every call says `User-Agent: WhisperCMS (publisher/name)`.

Whatever a service answers with a status from 200 to 599 is an answer, 404 and 500 too. A redirect is an answer as well: WhisperCMS does not follow it, as it could lead to a host that nobody granted.

### Refused calls

A call that breaks a rule is refused at once, and the log says so, once a minute for each reason:

| Refusal | Why | What to do |
| ------- | --- | ---------- |
| `phase` | This handler may not make this call. | Make it in a handler that may. |
| `capability` | The site does not grant `call-services`, or `wait-for-services`. | Grant it, if you want to allow it. |
| `malformed` | The path, a header, the message, the note, or the time breaks a rule. | Compare the call with the rules and limits here. |
| `service` | The plugin does not declare the service, or the site does not grant it. | Declare it, or add it to `services` in the grant. |
| `room` | The handler, or the plugin, has handed over as many calls as it may, or as much. | Make fewer or smaller calls, or make them later. |
| `minute` | The plugin has made as many calls as it may in a minute. | Make fewer calls. |
| `chain` | It would be the sixth call that follows from another. | End the chain. |
| `time` | No time is left to wait. | Wait for fewer calls. |

### Failures

A call that was taken and got no answer has failed for one of these reasons:

| Failure | When | Repeated |
| ------- | ---- | -------- |
| `not-permitted` | The name leads only to addresses of the server's own network, and the grant does not say `internal`. | no |
| `not-found` | The name leads nowhere. | yes |
| `no-proxy` | The [proxy](usage.md#a-proxy-on-the-way-out) of the server is not reached, or refuses the call. | yes |
| `no-connection` | Nobody answers at the address, within 5 seconds. | yes |
| `bad-certificate` | The service cannot prove its name, or cannot encrypt. | yes |
| `timed-out` | The time of the call is over. | if nothing was sent, or the call can be repeated |
| `broken-off` | The connection ended before the answer did. | if the call can be repeated |
| `too-large` | The answer is larger than permitted. | no |
| `bad-answer` | The answer is no HTTP, or is compressed. | no |
| `gave-key` | The key is in the answer. | no |
| `no-key` | The server does not have the key. | no |
| `paused` | The service failed too often, and is left alone for a while. | no |

### Repeats and pauses

A call that failed is made again after 2 seconds, and once more after 10. The statuses 502, 503, and 504 count as failures here, and the last one is the answer. Once something was sent, only a call that can
be repeated is: one with `GET`, `HEAD`, `PUT`, or `DELETE`, or one that says `repeat`. The plugin is told once, at the end.

When a service fails 5 times in a row, calls to it end as `paused` for 30 seconds, without being made. Then one is tried. While that fails too, the pause doubles, up to 10 minutes. The log says when a pause
begins, and when the service works again. Each plugin has pauses of its own.

### Wait for an answer

A caller of an endpoint waits while the endpoint waits for a service, so this needs `wait = true` twice, in the declaration and in the grant, and `wait-for-services`. All that an endpoint waits for takes
at most 2.5 seconds, and its whole answer 3. After that, the caller gets 503. A call that is waited for is not repeated, and the plugin's function for outcomes is not told of it.

Only 8 callers can wait on the whole server at the same time, and 2 for each plugin. The others get 503 with `Retry-After`. So wait only for services that answer quickly; otherwise, answer
at once and `call` the service. Visitors who read pages never wait for a service.

### Limits of calls

| What | Limit |
| ---- | ----- |
| Services of a plugin | 20 |
| Path with its query | 8192 bytes |
| Headers of a call | 40 |
| Names and values of these headers | 16 KiB |
| Message | 1 MiB |
| Note | 4096 bytes |
| Time for a call | 30 seconds |
| Headers of an answer | 100 |
| Names and values of these headers | 64 KiB |
| Content of an answer | 1 MiB |
| Calls that one handler hands over | 16 |
| Calls of a plugin that wait to be made | 64 |
| Calls of a plugin in a minute | 120 |
| Calls that follow from each other | 5 |

Of all messages that wait, a plugin may have 4 MiB, or less when more than 8 plugins call services. It has 4 calls under way at the same moment, or fewer when more than 4 plugins do.

### Services in your own network

The name of a granted service must lead to an address on the internet. One that leads to the server itself or into its own network is refused, so that nobody can reach your printer, your database, or
the settings of your cloud through a plugin. For a service that is meant to be there, the grant says so:

```toml
services = [{ host = "crm.example.lan", internal = true }, { host = "printer.example.lan:631", internal = true, encrypted = false }]
```

Every call is encrypted, and the service must prove its name with a certificate that the server's operating system trusts. Only for an internal host can the grant permit calls without that, with
`encrypted = false`: then everybody in that network can read them, the key too.

If your server reaches the internet only through a proxy, see [A proxy on the way out](usage.md#a-proxy-on-the-way-out).

### What administrators see

The metrics `whisper.service.calls` and `whisper.service.duration` count what came of calls, and how long they took. The log and the traces name the plugin, the host, the method, and the outcome, and never
a path, a message, an answer, a note, or a key. A plugin that calls services and also learns of visitors, through `observe-requests`, endpoints, or events of others, can send away what it
learns. Reports say so, and it is what you decide on when you grant `call-services`.

## The sandbox

A module runs apart from the server and from every other extension. It has a memory of its own, and
reaches nothing outside it: no files, no network, no clock, no random numbers, and no other extension.
What a plugin asks of [services](#calling-services), WhisperCMS sends in its place. It can only call the functions of the [host interface](#the-host-interface-for-modules).

Each call into a module is an **invocation**. It gets a new instance: memory, global values, and
tables are as the module defines them, whatever happened before. Nothing stays after it.

### What an invocation may take

| What | At most |
| ---- | ------- |
| Work | 20,000,000 units |
| Processor time | 100 milliseconds |
| Time by the clock, with the wait for a free place | 1 second |
| Memory | 16 MiB (256 pages), in one memory |
| Entries of all tables together | 50,000, in 10 tables |
| Calls within calls | 1,000 |
| Values and locals on the stack | 1 MiB |
| Invocations at the same moment, of all extensions | 16, or as many as there are processors |
| A line for the log | 1,000 bytes; a longer one is cut |
| Lines for the log in an invocation | 20 |
| Lines for the log in a minute, of one extension | 100 |

Work is counted, so it is the same on every computer. An instruction is 1 unit. Copying or filling 32
bytes is 1 unit, and so is making 32 bytes of memory at the beginning. `memory.grow` and `table.grow`
are 100 units and what they fill. A call to WhisperCMS is 100 units, and 1 more for each 32 bytes it
reads.

`memory.grow` and `table.grow` give −1 for more than there may be, and the module can go on. An
invocation that reaches the limit of work or processor time, or does what WebAssembly does not allow,
**fails**: it ends at once, and what it did is ignored. The server is not affected. The log says which
extension it was and why.

Processor time is only that in which a processor works on the invocation. When the computer is busy with
something else, the invocation is paused, goes on later, and is not to blame. One that is still not done
after 1 second by the clock is ended all the same, so that no visitor waits longer. It is `overdue`, which
is no failure. The time in which it [waits for a service](#calling-services) counts for neither.

An invocation that uses more than half of its work or processor time is told in the log as slow, and one
that took long by the clock because the computer was busy as delayed, each at most once a minute for each
extension.

### Quarantine

An extension that fails 5 times within a minute is put in **quarantine**: it is not called for 1 minute.
Then one call is let through as a trial. If it succeeds, the extension is in use again. If it fails, the
quarantine begins again and is twice as long, up to 1 hour. Other extensions go on.

The log tells of each quarantine as an error, with the reason and its length. A new start of the server
ends it. A denied call is no failure.

## The package

```text
gallery/
├── extension.toml       the manifest
├── module.wasm          the WebAssembly module
├── files.sha256         the SHA-256 of every other file, written by `whisper extension seal`
├── files.sha256.sig     the publisher's signature over files.sha256
├── templates/           themes only
└── assets/              themes only
```

Nothing else may be in it, and no links. A file's name may have the letters A to Z, digits, `.`,
`-`, and `_`. No part of a path begins or ends with `.`, or is a name that Windows keeps for a
device, such as `con`. Two names must differ in more than capitals.

Installed, a package is in `extensions/<publisher>/<name>/` in the site repository, byte for byte as
it was signed. The **package fingerprint**, the SHA-256 of `files.sha256`, identifies it.

### Limits

| What | At most |
| ---- | ------- |
| The manifest | 256 KiB |
| The module | 16 MiB |
| Any other file | 8 MiB |
| The signature | 16 KiB |
| All files together, without the list and the signature | 64 MiB |
| Files, without the list and the signature | 2000 |
| A path | 200 bytes, 8 parts |
| Types in a module | 10000 |
| Entries in any other section of a module | 50000 |

There is also a limit to the work that checking a module takes. Only modules made to take long, or
with extremely large functions, reach it. It is counted and not timed, so every computer decides
alike.

## The manifest

`extension.toml` says who and what the extension is:

```toml
schema = 1
id = "acme/gallery"
version = "1.2.0"
kind = "plugin"
host_interface = "^0.3"

name = "Gallery"
description = "Shows pictures in a grid."
license = "Apache-2.0"
homepage = "https://acme.example/gallery"
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `schema` | integer | yes | — | The schema version of this file. |
| `id` | string | yes | — | The publisher and the extension's name, as `publisher/name`. |
| `version` | string | yes | — | The extension's version, a semantic version such as `1.2.0`. |
| `kind` | string | yes | — | What the extension is: `plugin` or `theme`. |
| `host_interface` | string | yes | — | The versions of the host interface it works with, such as `^0.3`. |
| `name` | string | no | — | The extension's name for people, at most 200 characters. |
| `description` | string | no | — | What it does, on one line of at most 500 characters. |
| `license` | string | no | — | Its licence, such as `Apache-2.0`, at most 100 characters. |
| `homepage` | string | no | — | Where to read more: an `https` or `http` address without credentials. |
| `parent.id` | string | no | — | The theme that this one builds on, as `publisher/name`; themes only, with `parent.version`. |
| `parent.version` | string | no | — | The versions of the parent that it works with, such as `^0.1`. |
| `defaults` | table | no | — | Values for settings that the parent declares, where the site gives none; themes with a parent only. |
| `capabilities` | table | no | — | The capabilities it requests, each a `[capabilities.<name>]` table. |
| `events` | array of strings | no | — | The events it subscribes to, such as `["request.received"]`; of a theme, only those about the sitemap. |
| `emits` | table | no | — | The events it defines for other plugins, each an `[emits."<name>"]` table; plugins only. |
| `listens` | table | no | — | The events of other plugins it subscribes to, each a `[listens."<publisher>/<plugin>:<name>"]` table; plugins only. |
| `endpoints` | table | no | — | The addresses it answers itself, each an `[endpoints.<name>]` table; plugins only. |
| `services` | table | no | — | The services of others that it calls, each a `[services."<host>"]` table; plugins only. |
| `settings` | table | no | — | What a site can set for it, each a `[settings.<name>]` table. |
| `routes` | array of strings | no | — | The routes it answers, such as `["GET post", "GET fallback"]`; themes only, which need `GET fallback`. |
| `template_language` | string | no | — | The language of its templates, `jinja`; themes with templates only. |
| `templates.hierarchy` | boolean | no | false | Whether the theme leaves the choice of templates to WhisperCMS, by their names; themes only. |
| `templates.offers` | table | no | — | The templates that authors can choose for an item, each a `[templates.offers.<template>]` table; themes only. |
| `templates.locations` | table | no | — | The places where the theme can show a menu, each a `[templates.locations.<location>]` table; themes only. |
| `templates.regions` | table | no | — | The places where the theme can show widgets, each a `[templates.regions.<region>]` table; themes only. |
| `widgets` | table | no | — | The widgets that it offers to owners, each a `[widgets.<widget>]` table; plugins only. |
| `components` | table | no | — | The [components](components.md) that it gives authors, each a `[components.<component>]` table; plugins only. |
| `media` | table | no | — | How it makes the addresses of [media with a service](media.md), with the settings below; plugins only. |
| `discovery` | table | no | — | What [crawlers may not read](#tell-crawlers-what-not-to-read) because of it, with the settings below. |
| `accepts.status` | boolean | no | true | Whether the theme accepts the statuses that plugins suggest. |
| `accepts.redirect` | boolean | no | true | Whether the theme accepts the redirects that plugins suggest. |
| `accepts.headers` | boolean | no | true | Whether the theme accepts the headers that plugins add, but for content policies. |
| `accepts.content_policy` | boolean | no | true | Whether the theme accepts the content policies that plugins add. |
| `accepts.scripts` | boolean | no | true | Whether the theme accepts the scripts that plugins add; each needs its place too. |
| `accepts.head_start` | boolean | no | true | Whether the theme accepts what plugins insert at the start of the head. |
| `accepts.head_end` | boolean | no | true | Whether the theme accepts what plugins insert at the end of the head. |
| `accepts.body_start` | boolean | no | true | Whether the theme accepts what plugins insert at the start of the body. |
| `accepts.body_end` | boolean | no | true | Whether the theme accepts what plugins insert at the end of the body. |
| `accepts.menus` | boolean | no | true | Whether the theme accepts the entries that plugins add to its menus. |
| `accepts.widgets` | boolean | no | true | Whether the theme accepts the widgets of plugins that the owner places. |
| `accepts.feeds.status` | boolean | no | — | Whether the theme accepts the statuses that plugins suggest for feeds; if it does not say so, as for pages. |
| `accepts.feeds.redirect` | boolean | no | — | Whether the theme accepts the redirects that plugins suggest for feeds; if it does not say so, as for pages. |
| `accepts.feeds.headers` | boolean | no | — | Whether the theme accepts the headers that plugins add to feeds, but for content policies; if it does not say so, as for pages. |
| `accepts.feeds.content_policy` | boolean | no | — | Whether the theme accepts the content policies that plugins add to feeds; if it does not say so, as for pages. |
| `accepts.feeds.feed` | boolean | no | true | Whether the theme accepts the elements that plugins add to what a feed says about itself. |
| `accepts.feeds.entry` | boolean | no | true | Whether the theme accepts the elements that plugins add to the entries of feeds. |
| `accepts.feeds.entry_text_start` | boolean | no | true | Whether the theme accepts what plugins insert before the texts of entries of feeds. |
| `accepts.feeds.entry_text_end` | boolean | no | true | Whether the theme accepts what plugins insert after the texts of entries of feeds. |

The name before the `/` in `id` is the publisher's name in the site's policy. It and the
extension's name are also names of folders, so the rules for files' names hold for them too.

A capability is requested as [above](#capabilities), with the setting `need`. `add-scripts` may also have `from`, the addresses that its scripts come
from, which reports suggest to grant.

`events` lists the [events](#events) that the extension handles, each once. A theme can list only the two
of the sitemap, `sitemap.entries` and `sitemap.additions`.
Because TOML puts every setting after a table into that table, write `events` before the first
`[capabilities.<name>]`.

`routes` lists the routes that a theme answers, at most 200, and always `GET fallback`. A plugin has none.
Write it before any table too.

`template_language` names the language that a theme's templates are written in
([Templates](templates.md)). A theme that has templates names one; a plugin has none.

`[emits."<name>"]` declares an [event of the plugin](#events-of-plugins), and `[listens."<publisher>/<plugin>:<name>"]` subscribes to one of another. A
plugin with either has a module that handles or emits them, and one that emits requests `emit-events`:

```toml
[capabilities.emit-events]
need = "required"

[emits."product.viewed"]
description = "A visitor looks at a product."
values = { product = "text", on_sale = "boolean", season = "text?" }

[listens."acme/till:sold"]
need = "optional"
values = { product = "text" }
```

`description` is one line of at most 500 characters. `need` is `required` unless it is given. `values` may be left out when there are none. A plugin
does not listen to itself, and a theme has neither table.

`[templates]` says what a theme does with its templates. With `hierarchy = true`, a handler can leave the choice to WhisperCMS, which takes
the most specific template that fits the page, by its name. Each template that authors can choose for an item has a table:

```toml
[templates]
hierarchy = true

[templates.offers.landing]
name = "Landing page, without heading and details"
kinds = ["page"]

[templates.locations.primary]
description = "In the header of every page"

[templates.regions.sidebar]
description = "Beside the content of every page"
```

`name` is what authors see, at most 200 characters. `kinds` says what it is for: `post`, `page`, `item` for every declared type, or
one type, as `item:recipes`. A theme offers at most 50, and a plugin has no such table.

`[templates.locations.<location>]` declares a place where the theme can show a [menu of the site](configuration.md#menus). Its name is lowercase letters,
digits, and `_`, starting with a letter, and `description` tells people where it is, in at most 500 characters. A theme declares at most 16, and needs
`host_interface = "^0.3.11"`. [Menus](menus.md#show-menus-in-a-theme) says how templates show them.

`[templates.regions.<region>]` declares a place where the theme can show [widgets](configuration.md#widgets), by the same rules. It needs
`host_interface = "^0.3.12"`. [Widgets](widgets.md#show-widgets-in-a-theme) says how templates show them.

`[widgets.<widget>]` declares a [widget](#widgets) that a plugin offers to owners. A plugin with any requests `propose-responses`, and a theme has none.

`[accepts]` says what a theme accepts of what plugins propose. It accepts everything that it does not mention. A plugin has no such table.

`[endpoints.<name>]` declares an [endpoint](#declare-an-endpoint). A plugin with any requests `serve-endpoints`, and a theme has none.

`[services."<host>"]` declares a service of others that a plugin calls. A plugin with any requests `call-services`, and with one that has `wait = true` also
`wait-for-services`. A theme has none.

`[media]` says how a plugin makes the addresses of [media with a service](#media-with-a-service). A plugin with it requests `serve-media`, and a theme has none.

`[settings.<name>]` declares a [setting](#settings) that a site can give a value. A plugin or a theme with any requests `read-settings`.

`[parent]` makes a theme a [child](child-themes.md) of another. It has no `module.wasm`, and of the settings above that say what code does it can have none: no `routes`, no `events`, no
`templates.hierarchy`, and no capability but `read-settings`. What it leaves out of `[accepts]` is as its parent says. `[defaults]` has other values for settings that the parent declares:

```toml
[parent]
id = "whispercms/default"
version = "^0.1"

[defaults]
accent = "#8a1538"
```

Any other setting is refused. `agents` is refused with `not-supported-yet`: a later version of WhisperCMS will
support it.

### The host interface

The **host interface** is what WhisperCMS offers to modules. It has a version of its own, which is
`0.3.16` in this version. `host_interface` is a range as Cargo writes it: `^0.3` accepts every `0.3`
version, and `>=1.2, <1.5` those between. An extension whose range does not include the version of
the running WhisperCMS is refused with `incompatible-host`, which says which of the two to update.

### The module

`module.wasm` is a core module of WebAssembly 2.0 without vector instructions. Components and later
proposals, such as threads and exceptions, are refused. So are a start section, which would run code
before anything asked for it, a memory that begins with more than an invocation may have, and imports
and exports that do not fit the host interface.

## The host interface for modules

This is all of version 0.3.16. The SDK does all of it for a plugin in Rust or AssemblyScript; it is the
reference for a module written in another language.

### What WhisperCMS calls

A module may export these functions. Any other export whose name begins with `whispercms_` is refused.

| Export | Type | When it is called |
| ------ | ---- | ----------------- |
| `whispercms_start` | `() -> ()` | Once when a server starts, before it answers. If it fails, the extension is not loaded. |
| `whispercms_event` | `(i32, i32) -> ()` | For each [event](#events) that the manifest subscribes to. A module has it when, and only when, `events` or `listens` has any. |
| `whispercms_route` | `(i32, i32) -> ()` | For each request that one of a theme's `routes` answers. A theme's module has it, and no plugin's. |
| `whispercms_endpoint` | `(i32, i32) -> ()` | For each request to one of a plugin's `endpoints`. A module has it when, and only when, there are any. |
| `whispercms_outcome` | `(i32, i32) -> ()` | Once for each call to one of a plugin's `services` that it handed over and that has ended. A module has it when, and only when, there are any. |

### What a module can call

Any other import is refused. A module that imports one of these also exports its memory as `memory`.

| Module | Function | Type | Capability |
| ------ | -------- | ---- | ---------- |
| `whispercms:log` | `write` | `(i32, i32, i32) -> (i32)` | `log` |
| `whispercms:settings` | `read` | `(i32, i32, i32, i32) -> (i32)` | `read-settings` |
| `whispercms:events` | `read` | `(i32, i32) -> (i32)` | — |
| `whispercms:theme` | `request` | `(i32, i32) -> (i32)` | — |
| `whispercms:theme` | `found` | `(i32, i32) -> (i32)` | — |
| `whispercms:theme` | `asset` | `(i32, i32, i32, i32) -> (i32)` | — |
| `whispercms:theme` | `answer` | `(i32, i32) -> (i32)` | — |
| `whispercms:content` | `find` | `(i32, i32) -> (i32)` | `read-content` |
| `whispercms:content` | `read` | `(i32, i32) -> (i32)` | `read-content` |
| `whispercms:response` | `propose` | `(i32, i32) -> (i32)` | `propose-responses` |
| `whispercms:script` | `propose` | `(i32, i32) -> (i32)` | `add-scripts` |
| `whispercms:plugin-events` | `emit` | `(i32, i32) -> (i32)` | `emit-events` |
| `whispercms:endpoint` | `request` | `(i32, i32) -> (i32)` | `serve-endpoints` |
| `whispercms:endpoint` | `message` | `(i32, i32) -> (i32)` | `serve-endpoints` |
| `whispercms:endpoint` | `answer` | `(i32, i32, i32, i32) -> (i32)` | `serve-endpoints` |
| `whispercms:services` | `call` | `(i32, i32, i32, i32) -> (i32)` | `call-services` |
| `whispercms:services` | `outcome` | `(i32, i32) -> (i32)` | `call-services` |
| `whispercms:services` | `content` | `(i32, i32) -> (i32)` | `call-services` |
| `whispercms:services-wait` | `wait` | `(i32, i32, i32, i32) -> (i32)` | `wait-for-services` |
| `whispercms:sitemap` | `answer` | `(i32, i32) -> (i32)` | `guide-crawlers` |

`write(level, address, length)` writes a line to the site's log, with the extension's name. `level` is
0 for debug, 1 for information, 2 for a warning, and 3 for an error. `address` and `length` say where
the line is in the module's memory, as UTF-8. It returns:

- `0`: the line was taken. One over the limit of 1,000 bytes was cut at a character.
- `1`: the extension is not granted `log`, and nothing happened.
- `2`: the invocation wrote as many lines as it may, and this one was left out.

Another level, bytes outside the memory, and bytes that are not UTF-8 are a fault, which ends the
invocation. Control characters in a line are shown in the log, and have no effect there.

`read(address, capacity)` of `whispercms:events` copies the data of the event being handled to `address` in the module's
memory, if `capacity` is at least its length, and returns its length either way, so that a module can
ask again with more room. It returns `-1` when there is no event to read, as in `whispercms_start`.
Bytes outside the memory are a fault. Like `write`, it costs 100 units and 1 more for each 32 bytes.

The functions of `whispercms:content` are for themes and plugins, to read [published content](#published-content), in the [phases](#phases) that
allow it. The functions of `whispercms:theme` are for themes only, and are allowed only in
`whispercms_route(route, length)`: `route` is the number of the route in `routes`, from 0, and `length` the
length of the request's data. All texts are UTF-8, and all data is JSON.

- `request(address, capacity)` and `found(address, capacity)` copy the request, and what was found at its
  address, as `read` does, and return the length either way.
- `asset(name, length, address, capacity)` does the same with the address of an asset, whose name is its
  path below `assets/`. It returns `-3` if the theme has none with this name.
- `find(address, length)` looks up published content, and returns the length of what it found, which
  `read(address, capacity)` of `whispercms:content` then copies. It returns `-3` when the call has asked 20
  times already, or for more than 8 MiB of bodies. A lookup by words returns `-4` on a site without a search, and `-5` when
  too many others are searching. Each costs 10,000 units more. A lookup that is not
  written as one is a fault.
- `answer(address, length)` gives the answer, and returns `0`. The last one counts, and it is checked when
  the handler has ended.

`find` and `read` return `-2` when the extension is not granted `read-content`.

`propose(address, length)` of `whispercms:response` and of `whispercms:script` makes the [proposal](#proposals) whose JSON is there. The second is
only for scripts, and needs `propose-responses` too. They return `0` when the proposal was taken, `-2` when the extension is not
granted the capability, and otherwise the number of [the reason](#refused-proposals). JSON that is not UTF-8 is a fault, as bytes outside
the memory are.

The functions of `whispercms:endpoint` are for plugins only, and are allowed only in `whispercms_endpoint(endpoint, length)`: `endpoint` is the
number of the [endpoint](#endpoints), from 0 in the order of their names, and `length` the length of the request's data. All three return `-2` when the
extension is not granted `serve-endpoints`.

- `request(address, capacity)` copies the request, as `read` does, and returns its length either way. It is JSON, as below. `message` is the number
  of bytes of the message, `query` has every value of each name, and nothing is ever cut.
- `message(address, capacity)` does the same with the bytes of the message.
- `answer(head, head length, content, content length)` gives the answer, and returns `0`. The last one counts, and it is checked when the handler has
  ended. The head is JSON: `status`, `type` if there is content, `headers` as a list of names and values, and `redirect` for a redirect.

```json
{"endpoint":"order-paid","headers":{"webhook-id":"m_1"},"message":13,"method":"POST","moment":"2026-12-23T10:00:00Z","path":"/_whisper/plugins/acme/shop/orders/17/paid","query":{"from":["shop"]},"segments":{"number":"17"}}
```

```json
{"status":200,"type":"application/json","headers":[["cache-control","public, max-age=60"]]}
```

`emit(address, length)` of `whispercms:plugin-events` emits the [event](#events-of-plugins) whose JSON is there, such as
`{"event":"product.viewed","data":{"product":"/boat/","on_sale":true}}`. It returns `0` when the event was taken, `-2` when the extension is
not granted `emit-events`, and otherwise the number of [the reason](#refused-events). A whole number is written without a fraction or an exponent.
Text that is not UTF-8 is a fault.

`answer(address, length)` of `whispercms:sitemap` says what a theme or a plugin decides about the sitemap. It returns `0` when the answer was
taken, and `-2` when the extension is not granted `guide-crawlers`. A handler answers once; a second answer is a fault, and so is one that is not
as below, or larger than 3 MiB. For `sitemap.entries` it has the numbers of the entries to leave out, from 0; without an answer all of them stay.
For `sitemap.additions` it has at most 1,000 addresses, each with the moment of its last change if that is known, and says whether there are more:

```json
{"leave_out":[1]}
```

```json
{"add":[{"address":"/shop/","changed":"2026-12-01T00:00:00Z"}],"more":false}
```

The functions of `whispercms:services` and `whispercms:services-wait` are for plugins only. `whispercms_outcome(service, length)` gets the number of
the service, from 0 in the order of the names in the manifest, and the length of the outcome.

- `call(head, head length, message, message length)` hands over a call to a service. The head is JSON, as below; `service`, `method`, and `path` are
  needed. The call is made after the handler has ended, and not at all if the handler fails. It returns `0` when the call was taken.
- `wait(head, head length, message, message length)` makes the call at once, and returns `0` when it has ended. The time does not count as the
  handler's own.
- `outcome(address, capacity)` copies the outcome, as `read` does, and returns its length either way: in `whispercms_outcome` the one that is
  handled, and otherwise that of the last `wait` that returned `0`. Before one, the length is 0.
- `content(address, capacity)` does the same with the bytes of the answer's content.

```json
{"service":"api.mail.example","method":"POST","path":"/v1/send?draft=0","headers":[["Content-Type","application/json"]],"note":"order 17","repeat":true,"seconds":10}
```

```json
{"service":"api.mail.example","note":"order 17","status":202,"headers":[["content-type","application/json"]],"content":27}
```

```json
{"service":"api.mail.example","note":"order 17","failure":"timed-out"}
```

What `call` and `wait` return when the call was not taken:

- `-2`: the extension is not granted `call-services`, or `wait-for-services`
- `-3`: it is not written as a call has to be
- `-4`: the service is not declared, not granted, or not granted for waiting
- `-5`: there is no room: too many calls wait, are under way, or were handed over by this handler
- `-6`: there were too many calls in this minute
- `-7`: more than 5 calls would follow from each other
- `-8`: the time for waiting is used up

`whispercms:settings.read(name, name length, address, capacity)` copies the value of the extension's own [setting](#settings)
called *name*, as JSON, as `read` does with the data of an event, and returns its whole length. The same name gives the same value until the server
stops. It returns:

- `-2`: the extension is not granted `read-settings`
- `-3`: the setting has no value
- `-4`: the extension declares no setting of this name; also for a name that is longer than 64 bytes or not UTF-8

A call that is not allowed where it is made returns `-1` and does nothing. It is counted, and told in
the log at most once a minute for each extension. The table of [phases](#phases) says which calls are
allowed where.

### Events

An **event** is something that happens in WhisperCMS. A plugin lists the events that it handles in
`events`, and WhisperCMS calls `whispercms_event(event, length)` for each: `event` is the number of the
event, and `length` the length of its data, which `read` gives.

| Number | Event | When | Capability |
| ------ | ----- | ---- | ---------- |
| 1 | `request.received` | A visitor's request has arrived, before it is answered. | `observe-requests` |
| 2 | `content.resolved` | The request's address was found to be a post, a page, or an item of a declared type. | `observe-requests` |
| 3 | `response.answering` | The answer is ready, before it is sent. | `observe-requests` |
| 4 | `response.sent` | The answer was sent, or the visitor went away. | `observe-requests` |
| 5 | `system.started` | An instance of the site was made, before a visitor gets it. | — |
| 6 | `system.stopping` | An instance ends: the server was told to stop, or another instance took its place. | — |
| 8 | `sitemap.entries` | The sitemap is about to be written, and some of its entries can be left out. | `guide-crawlers` |
| 9 | `sitemap.additions` | The sitemap is about to be written, and addresses can be added. | `guide-crawlers` |
| 10 | `content.changed` | Visitors find [other content](#hear-what-changed) than before. | `follow-content` |

A theme can list the two events of the sitemap, and no others. The number 7 is an [event of another plugin](#events-of-plugins), one that `listens` names. Its data has its name.

A change of the site's configuration is served by a [new instance](live-content.md#what-comes-into-force-by-itself) beside the present one. So for a while **a
plugin can exist twice in one server**, each with a memory of its own, and in two versions. The new one gets `system.started` before its first visitor, and
perhaps never gets one, if something else of the change fails. The former one gets `system.stopping` after its last request. Do nothing in either that
must happen only once.

A server that stops gives requests, and the handlers of `response.sent` and `system.stopping`, up to
30 seconds together. They run side by side, so the last `response.sent` can come after
`system.stopping`.

A handler sees what happens, and changes an answer only by its [proposals](#proposals).

### The data of an event

The data is JSON in UTF-8, without spaces, with the keys in the order below:

| Event | Data |
| ----- | ---- |
| `request.received` | `method`, `path`, `query` (or `null`), `feed` (`rss`, `atom`, or `null`), `headers`, `cut` |
| `content.resolved` | `kind` (`post`, `page`, or the name of a declared type), `address`, `cut` |
| `response.answering` | `status`, `feed`, `headers`, `cut` |
| `response.sent` | `status`, `feed`, `bytes` (of the body that was sent), `complete` (whether it was sent to its end), `milliseconds` (from the request to the end), `cut` |
| `system.started`, `system.stopping` | `commit` (the commit that the site is served from) |
| `sitemap.entries` | `entries`, at most 20 and as many as fit: of each its `kind` (`front`, `item`, `listing`, `term`, `author`, or `added`), `type` (the type of the items, or the taxonomy), `address`, `changed`, and `items` (how many a list has), but only what there is |
| `content.changed` | `changes`, 1 to 50: of each its `change` (`published`, `changed`, or `removed`), `kind`, `address`, and `former` (the address before, if it is another); `part` and `parts` (from 1) |
| `sitemap.additions` | `number` (0, and then one more each time that the last answer said that there are more) |

For example:

```json
{"method":"GET","path":"/blog/","query":"page=2","feed":null,"headers":{"accept":"text/html","user-agent":"Browser/1.0"},"cut":[]}
```

An event of another plugin has its full name, and the values that `listens` names for it, in the order of their names; one that is missing is
left out. Nothing of it is ever cut:

```json
{"event":"acme/shop:product.viewed","data":{"on_sale":true,"product":"/products/sale/boat/"}}
```

`headers` has these headers, when the request or the answer has them, with names in lower case and in
this order. No other header is ever passed, and neither is the visitor's address, a cookie, a
password, or the body.

| Of | Headers |
| -- | ------- |
| A request | `accept`, `accept-language`, `content-length`, `content-type`, `if-modified-since`, `if-none-match`, `origin`, `referer`, `user-agent` |
| An answer | `cache-control`, `content-length`, `content-type`, `etag`, `last-modified`, `location` |

The data of an event has at most 16 KiB, and each value at most 4 KiB. A longer value is cut at a
character, and so are the values that would make the data longer. A header's bytes other than visible
ASCII, spaces, and tabs are replaced by `�`. `cut` names each value that was cut or changed, such as
`["path","headers.user-agent"]`.

### Phases

A request goes through **phases** in this order, each once. A handler runs in one phase, and can call
only what that phase allows:

| Phase | What runs | Calls allowed |
| ----- | --------- | ------------- |
| start | `whispercms_start` | `log.write`, `settings.read` |
| observe | WhisperCMS gathers the request and finds its content | — |
| propose | handlers of `request.received` and `content.resolved`, in this order | `log.write`, `settings.read`, `events.read`, `content.find`, `content.read`, `response.propose`, `script.propose`, `plugin-events.emit`, `services.call` |
| answer | the theme's handler answers its route; then handlers of `response.answering`, with what propose allows but for `services.call` | `log.write`, `settings.read`, `theme.request`, `theme.found`, `theme.asset`, `theme.answer`, `content.find`, `content.read` |
| endpoint | instead of a theme's route, the handler of a plugin's endpoint; what it emits is handled before the answer is sent, and those handlers may only call `log.write`, `settings.read`, `events.read`, `services.call`, `content.find`, and `content.read` | `log.write`, `settings.read`, `content.find`, `content.read`, `plugin-events.emit`, `endpoint.request`, `endpoint.message`, `endpoint.answer`, `services.call`, `services.outcome`, `services.content`, `services-wait.wait` |
| outcome | outside any request, `whispercms_outcome`, and then handlers of what it emitted, which may only call `log.write`, `settings.read`, `events.read`, and `services.call` | `log.write`, `settings.read`, `plugin-events.emit`, `services.call`, `services.outcome`, `services.content` |
| apply | WhisperCMS applies to the page what plugins proposed and the theme accepts | — |
| finalize | handlers of `response.sent`, after the answer was sent | `log.write`, `settings.read`, `events.read`, `plugin-events.emit`, `services.call` |
| system | outside any request, handlers of `system.started`, `system.stopping`, and `content.changed` | `log.write`, `settings.read`, `events.read`, `content.find`, `content.read`, `plugin-events.emit`, `services.call` |
| sitemap | outside any request, handlers of `sitemap.entries` and `sitemap.additions` | `log.write`, `settings.read`, `events.read`, `content.find`, `content.read`, `sitemap.answer` |

The handlers of one event run one after another, in the [order of the plugins](#the-order-of-plugins). Then, before the next event, come the [events of plugins](#events-of-plugins) that they emitted. Their handlers
can call what the phase allows, but for `plugin-events.emit`.

### Budgets

The handlers of `request.received`, `content.resolved`, and `response.answering` share a budget of
40,000,000 units of work and 50 milliseconds of processor time for each request. Each handler gets an equal share,
and at most what an invocation may take: with 4 handlers, each gets 10,000,000 units and 12.5 milliseconds. One that uses up
its share takes nothing from the others. The
handler of an [endpoint](#endpoints) gets what an invocation may take, beside this budget. The
handlers of `response.sent` have a budget of the same size of their own, and handlers of the system's
events get what an invocation may take. A handler that does not run, because its extension is in
quarantine or no place is free, leaves its share unused. The [events that a handler emits](#leave-work-for-those-who-listen) are paid for with
what it left of its share.

A handler that fails, or runs out of its share, counts as a failure towards
[quarantine](#quarantine). The answer is as it would be without this handler.

By the clock, everything can take longer when the computer is busy. If the handlers of a request together take more than 50
milliseconds that way, they go on, and the log warns once a minute that visitors wait for them. All plugins that a request
calls have 1 second together. What is not done by then is `overdue`, without being a failure.

### An example

This is a whole module in WebAssembly's text form. It says hello in the log when a server starts:

```wat
(module
  (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "Hello from an extension")
  (func (export "whispercms_start")
    (drop (call $write (i32.const 1) (i32.const 0) (i32.const 23)))))
```

Save it as `hello.wat`, and translate it with `wat2wasm` of the
[WebAssembly Binary Toolkit](https://github.com/WebAssembly/wabt), or with `wasm-tools parse`:

```sh
wat2wasm hello.wat -o hello/module.wasm
```

Beside it goes the manifest `hello/extension.toml`:

```toml
schema = 1
id = "acme/hello"
version = "1.0.0"
kind = "plugin"
host_interface = "^0.3"

[capabilities.log]
need = "required"
```

This one writes the data of each visitor's request to the log, as JSON. Its manifest lists the event
and requests what it needs:

```wat
(module
  (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
  (import "whispercms:events" "read" (func $read (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (func (export "whispercms_event") (param $event i32) (param $length i32)
    (drop (call $read (i32.const 0) (i32.const 16384)))
    (drop (call $write (i32.const 1) (i32.const 0) (local.get $length)))))
```

```toml
schema = 1
id = "acme/requests"
version = "1.0.0"
kind = "plugin"
host_interface = "^0.3"
events = ["request.received"]

[capabilities.log]
need = "required"

[capabilities.observe-requests]
need = "required"
```

Then seal, sign, and check it as described below. Any language that produces a core module can be used;
for Rust and AssemblyScript, [the SDK](#write-a-plugin) writes the module and the manifest.

## Publish an extension

1. Make a key, once, and keep it safe. Give its fingerprint on your website:

   ```sh
   ssh-keygen -t ed25519 -f acme
   ssh-keygen -l -f acme.pub
   ```

2. Put the manifest, the module, and a theme's templates and assets in a folder, and seal it:

   ```sh
   whisper extension seal gallery
   ```

   This writes the list of files and shows the line that signs it.
3. Run that line with your key. WhisperCMS never reads a private key:

   ```sh
   ssh-keygen -Y sign -f acme -n whispercms-extension gallery/files.sha256
   ```

4. Check the result, as every site will:

   ```sh
   whisper extension validate gallery
   ```

After any change, seal and sign again. Everyone can compare the files with the list without
WhisperCMS: `cd gallery && shasum -a 256 -c files.sha256`.

## Problems

A package is refused with every problem that can be found, each with its file and what to do. The files in
`settings/` are checked in the same way.

| Code | Meaning | What to do |
| ---- | ------- | ---------- |
| `too-many-files` | The package has more files or folders than one may have. | Check that this is the folder of the package. |
| `is-link` | There is a link in the package. | Put the file itself in its place. |
| `unexpected-file` | A package, or the folder `extensions/` or `settings/`, has no place for this file. | Delete it, or move it elsewhere. |
| `too-many-settings` | The manifest declares more than 100 settings, fields of groups counted. | Declare fewer. |
| `settings-too-large` | The values of an extension take more than 64 KiB. | Make them shorter; what is long belongs in content or in a data file. |
| `unknown-environment` | A settings file is for an environment that the site does not have. | Correct its name, delete it, or add the environment to `site.toml`. |
| `unreadable` | A file or folder cannot be read. | Let the user who runs WhisperCMS read it. |
| `bad-file-name` | Not every platform can hold a file with this name. | Rename it, or delete it if a tool left it behind. |
| `duplicate-path` | The names of two files differ only in capitals. | Rename one of them. |
| `too-large` | A file, or the whole package, is larger than it may be. | Make it smaller. |
| `missing-file` | The manifest, the module, the list, or a file in the list is not there. | Get the package again; as its publisher, seal and sign it again. |
| `bad-file-list` | `files.sha256` is not as `whisper extension seal` writes it. | As its publisher, seal and sign it again. |
| `changed-file` | A file was changed after the package was signed. | Get the package again; as its publisher, seal and sign it again. |
| `unlisted-file` | A file was added after the package was signed. | Get the package again; as its publisher, seal and sign it again. |
| `unsigned` | The package has no signature. | Ask its publisher for a signed package; as its publisher, seal and sign it. |
| `bad-signature` | The signature was not made of this list, or not for an extension package. | Get the package again; as its publisher, sign it again. |
| `unknown-publisher` | The policy does not name the publisher. | Compare the fingerprint, then add the publisher to the policy. |
| `untrusted-key` | The policy gives the publisher other keys. | Ask the publisher whether the key is theirs, then add it to their `keys`. |
| `syntax` | The manifest is not valid TOML. | Correct it at the place that is shown. |
| `not-utf8` | The manifest is not UTF-8 text. | Save it as UTF-8. |
| `byte-order-mark` | The manifest starts with a byte-order mark. | Save it without one. |
| `unsupported-schema` | The manifest's `schema` is not `1`. | Update WhisperCMS, or use an older version of the extension. |
| `unknown-setting` | The manifest has a setting that does not exist. | Correct its name, or delete it. |
| `not-supported-yet` | The manifest has a setting for later versions of WhisperCMS. | Use a version of the extension without it. |
| `missing-setting` | The manifest lacks a required setting. | Add it. |
| `wrong-type` | A setting has the wrong kind of value. | Write it as the table above says. |
| `invalid-value` | A setting's value breaks its rule. | Write it as the table above says. |
| `credential-in-address` | `homepage` has a user name or password. | Delete it from the address. |
| `wrong-place` | The package is in a folder that belongs to another extension, or to none. | Use `whisper extension install`, which puts each in its folder. |
| `incompatible-host` | This version of WhisperCMS does not have the host interface that the extension requires. | Update WhisperCMS or the extension, as the message says. |
| `module-is-component` | The module is a WebAssembly component. | Build a core module, for example for `wasm32-unknown-unknown`. |
| `bad-module` | The module is not valid WebAssembly 2.0, or has vector instructions. | Build it again without vector instructions and later proposals. |
| `start-section` | The module runs code by being loaded. | Export the function as `whispercms_start` instead. |
| `memory-too-large` | The module's memory begins larger than an invocation may have. | Lower the memory that it begins with. |
| `too-complex` | Checking the module would take too long. | Make it smaller, or split very large functions. |
| `unknown-capability` | The manifest or the policy names a capability that does not exist. | Correct its name, or update WhisperCMS. |
| `unknown-event` | The manifest subscribes to an event that does not exist. | Correct its name, or update WhisperCMS. |
| `duplicate-event` | The manifest lists an event twice. | Delete one of them. |
| `theme-events` | A theme subscribes to events that only plugins can have. | Leave only `sitemap.entries` and `sitemap.additions` in `events`, or make it a plugin. |
| `plugin-event` | An event in `[emits]` or `[listens]` has a bad name or type, there are too many, a plugin listens to itself, a theme has either table, or `emit-events` is requested and nothing is declared. | Correct the event at the place that is shown. |
| `endpoint` | An endpoint in `[endpoints]` has a bad name, method, path, header, size, or proof, two have some of the same addresses, there are too many, a theme has the table, or `serve-endpoints` is requested and nothing is declared. | Correct the endpoint at the place that is shown. |
| `template-language` | A theme has templates and names no language, or one that this version does not have; or a plugin names one. | Name `jinja`, or delete `template_language` from a plugin. |
| `plugin-routes` | A plugin has `routes`, which only themes have. | Delete `routes`, or make it a theme. |
| `hierarchy-without-index` | A theme says `hierarchy = true` and has no `templates/index.html`, which shows whatever no other template does. | Add it, or delete the setting. |
| `offer-without-template` | A theme offers a template to authors that it does not have, or one that makes a feed. | Add the template, or delete the offer. |
| `plugin-templates` | A plugin has `[templates]`, which only themes have. | Delete it, or make it a theme. |
| `plugin-accepts` | A plugin has `[accepts]`, which only themes have. | Delete it, or make it a theme. |
| `not-a-child` | `[parent]` or `[defaults]` in a plugin, or `[defaults]` in a theme without a parent. | Delete it, or name the parent of the theme in `[parent]`. |
| `child-with-code` | A theme with a parent has a module, or something in its manifest that only code has a use for. | Delete it: the code of the parent runs. |
| `own-parent` | A theme names itself as its parent. | Name the theme that it builds on, or delete `[parent]`. |
| `parent-not-installed` | The parent of a theme is not installed in the site. | Install it. |
| `parent-refused` | The parent of a theme is installed, and is refused itself. | Do what its own problem says. |
| `parent-not-a-theme` | The parent of a theme is a plugin. | Correct `parent.id`. |
| `parent-has-parent` | The parent of a theme has a parent too. | Name a theme without a parent. |
| `parent-version` | The installed version of the parent is none that the theme works with. | Install a version of either that fits the other. |
| `case-differs` | A file of a theme has the name of one of its parent but for capitals. | Rename it to that name to take its place, or to another. |
| `setting-taken` | A theme declares a setting that its parent has too. | Rename it, or give the parent's another value in `[defaults]`. |
| `route-syntax` | A route is not written as routes are. | Write it as `GET post`, or as `GET /projects/{name}/`. |
| `route-method` | A route is for another method than `GET`. | Write `GET`, which also answers `HEAD`. |
| `route-kind` | A route names a page kind that does not exist. | Correct its name. |
| `route-twice` | Two routes are for the same pages or addresses. | Delete one of them. |
| `route-overlap` | Some addresses belong to two routes. | Change one of them, so that no address belongs to both. |
| `route-reserved` | A route is for addresses that WhisperCMS answers itself. | Choose an address with another beginning. |
| `route-too-many` | A theme has more than 200 routes. | Answer several addresses with one route that has names in it. |
| `route-fallback` | A theme has no route for the pages that no other route answers. | Add `"GET fallback"` to `routes`, and a handler for it. |
| `routes-without-handler` | A theme's module does not export `whispercms_route`. | Export it. |
| `not-for-kind` | The module uses or exports what only another kind of extension may. | Build it without that, or change `kind`. |
| `service` | A service in `[services]` has a bad host, description, or key, one is there twice, there are too many, a theme has the table, or `call-services` or `wait-for-services` is requested and no such service is declared. | Correct the service at the place that is shown. |
| `media-address` | An address in `[media]` is not `https://`, lacks or has a part in braces that it must or cannot have, or has a user, a port, or a part after `#`. | Correct the address at the place that is shown ([media](media.md#write-a-provider)). |
| `services-without-handler` | The manifest declares services, and the module does not export `whispercms_outcome`. | Export it, or delete `[services]`. |
| `handler-without-services` | The module exports `whispercms_outcome`, and the manifest declares no service. | Declare them in `[services]`, or delete the export. |
| `endpoints-without-handler` | The manifest declares endpoints, and the module does not export `whispercms_endpoint`. | Export it, or delete `[endpoints]`. |
| `handler-without-endpoints` | The module exports `whispercms_endpoint`, and the manifest declares no endpoint. | Declare each in `[endpoints]`, or delete the export. |
| `events-without-handler` | The manifest subscribes to events, and the module does not export `whispercms_event`. | Export it, or delete `events` and `[listens]`. |
| `handler-without-events` | The module exports `whispercms_event`, and the manifest subscribes to no event. | List the events in `events` or `[listens]`, or delete the export. |
| `unknown-import` | The module imports what the host interface does not have. | Build it without that import. |
| `wrong-import-type` | The module imports a function with another type than it has. | Declare it as the table of functions says. |
| `capability-not-requested` | The module uses a capability that its manifest does not request, or the manifest subscribes to events that need one. | Add the lines that are shown to the manifest. |
| `unknown-entry-point` | The module exports a name that begins with `whispercms_` and is never called. | Correct the name, or choose another. |
| `no-memory` | The module calls functions that read its memory, and does not export it. | Export the memory as `memory`. |
| `events-not-matched` | A plugin needs an event of another, and that one is not there, does not declare the event, or declares its values differently. | Install the other plugin, or versions that fit. The message names both and each value. |
| `capability-not-granted` | The policy does not grant the extension what it requires. | Add the lines that are shown to the policy, if you want to allow it. |
| `failed-start` | The extension failed when it was tried at the start. | Tell its publisher, or install another version. |
| `asset-type` | A file in `assets/` whose name does not end as those of the types that assets may have. | Rename it, or delete it. |
| `plugin-with-presentation` | A plugin has templates or assets. | Delete them, or make it a theme. |
| `theme-not-installed` | `site.theme` names a theme that is not installed. | Install it, or name another. |
| `theme-not-a-theme` | `site.theme` names a plugin. | Name a theme. |
| `theme-refused` | `site.theme` names a theme whose package has problems. | Correct them, or name another. |
| `plugin-not-installed` | `site.plugin_order` names a plugin that is not installed. | Install it, or delete its name. |
| `not-a-plugin` | `site.plugin_order` names a theme. | Delete its name: a theme handles no events. |
| `route-taken` | An address of the theme's own could also be that of content, an archive, a listing, a redirect, or media. Visitors would see that, not the theme's page. | Give what is there another address, or choose another theme. |
| `assets-taken` | Content, a listing, or an archive is at `/assets/` or below it, where the files of the theme are. | Give it another address, or choose another theme. |
| `unfinished-install` | An install was stopped while it replaced a package. | Run the install again. |
