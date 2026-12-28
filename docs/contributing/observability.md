# Observability and Errors

How WhisperCMS code reports failures and makes itself observable. Every crate follows these
conventions (constitution Principle XIII; arc42 sections 8.10 and 8.11). `cargo xtask check`
enforces the mechanical parts; reviews check the rest. Decisions and alternatives:
`specs/003-observability-errors/research.md` and AD-043.

## Errors

- **Library crates define typed errors.** Each fallible operation returns an error enum (or a
  struct, when there is one kind) derived with `thiserror`. One variant per way the operation can
  fail, so callers match on kinds instead of reading messages.
- **Carry the context needed to act.** Each variant holds the file, setting, identifier, or
  operation involved, as typed fields. Its message says what failed in the system's terms:
  `cannot read site configuration {path}`, not `I/O error`.
- **Keep the cause.** Wrap a lower-level error with `#[source]` (or `#[from]` when the conversion
  is unambiguous). Do not repeat the cause's text in your own message: the report shows both, so
  add context instead of restating.
- **No catch-all errors in libraries.** `anyhow`, `eyre`, `color_eyre`, and `Box<dyn Error>` are
  allowed only in binaries (`src/main.rs`, `src/bin/`) and `xtask`. The `untyped-error` source
  rule fails on them in any other `src/` file, naming the file and line.
- **No panics for failures.** `unwrap`, `expect`, and `panic!` are denied outside tests by the lint
  table; return the error instead.
- **Sensitive values stay wrapped** inside errors too (see *Sensitive values*).

### Reporting errors to operators

Binaries turn their top-level error into a report on standard error, outermost first:

```text
error: self-test failed (unavailable)
caused by: self-test step 1 could not complete
caused by: simulated unavailable failure while checking the telemetry with secret [redacted]
```

One `error:` line for the error, one `caused by:` line per `source()`. Continuation lines of a
multi-line message are indented by two spaces. Standard output carries only the command's results.

## Exit statuses

Binaries map each variant of their top-level error to one of these statuses. A status never
changes meaning once released; a new kind of failure uses an existing status or a new number.

| Status | Meaning |
| ------ | ------- |
| 0 | Success. |
| 1 | Failure: an internal or otherwise unclassified error, or a test of `whisper extension test` that failed. |
| 2 | Usage error: invalid options, arguments, or settings values, such as an identity for `whisper extension new` that is not `publisher/name`. |
| 65 | Invalid input data (`EX_DATAERR`), such as a pull that refuses a rewritten branch, an unsound repository, an extension package that is refused, a plugin project that `whisper extension build` refuses or cannot compile, or a test file that `whisper extension test` refuses. |
| 66 | An input does not exist (`EX_NOINPUT`): `whisper integrity` or `whisper rebuild-index` finds no site repository, there is no folder for `whisper extension`, or `whisper extension test` finds no built package or no test files. |
| 69 | An external resource is unavailable (`EX_UNAVAILABLE`), such as a remote to clone from, the address `whisper serve` should listen on, or a compiler that `whisper extension build` needs. |
| 73 | A file or directory could not be created (`EX_CANTCREAT`), as when `whisper serve` cannot write its folder for media, `whisper init` or `whisper extension new` meets a non-empty directory, `whisper init` an existing settings file, `whisper extension new` cannot write the project, the content index's folder cannot be created, `whisper extension` cannot write the list or the working copy, or `whisper extension build` cannot write the package folder or finds other files in it. |
| 75 | Try again later (`EX_TEMPFAIL`): another WhisperCMS process has the content index open, or is installing an extension. |
| 77 | Permission denied (`EX_NOPERM`): the protection key does not open the secrets store, or a Git remote refuses the credentials. |
| 78 | Invalid configuration (`EX_CONFIG`). |

## Output

Only binaries write to standard output and standard error. Standard output carries a command's
results; diagnostics and error reports go to standard error. Library code reports through
`tracing` events and returned errors, never by printing: the `direct-print` source rule fails on
`print!`, `println!`, `eprint!`, `eprintln!`, and `dbg!` in any `src/` file outside
`src/main.rs`, `src/bin/`, and `xtask`. Writing to a writer the caller passes in (`writeln!(out,
…)`) is fine.

A visitor must not be able to fill the log: what they send leads to at most `info` events, or to one warning for the
whole run. The HTTP/2 library `h2` warns more often, so it is silent unless the log filter names it (`h2=warn`).

## Sensitive values

Wrap every secret, credential, and visitor's personal datum in `domain::Sensitive<T>` as soon as
it enters the system. Its `Display` and `Debug` are always `[redacted]`, so it is redacted in log
lines, span and event fields, exported telemetry, and error messages without further care. It
does not implement `Serialize` or `PartialEq`, so it cannot be written out or compared by
accident.

- Read the value only with `expose()` or `into_exposed()`, at the point where it must leave the
  wrapper, such as sending a credential to the service it belongs to. Reviews search for these.
- Never log, record, or put into an error message a value taken out with `expose()`.
- Metric labels are `'static` strings from fixed sets, so a sensitive value can never be a label. The
  only exception has its own method, `Metrics::set_certificate`: the names and the issuer of the
  certificate that a server shows to everyone who connects.

## Spans and events

Code emits spans and events with the [`tracing`](https://docs.rs/tracing) crate. Only binaries
install a subscriber, built by `adapter-telemetry`; libraries never set up output.

- **Which crates instrument.** `application` instruments its use cases, adapters instrument their
  I/O, and binaries instrument commands and requests. `domain` stays pure: it emits nothing and
  never depends on a telemetry crate. `tracing-subscriber` and the OpenTelemetry SDK are banned
  from `domain` and `application` (`telemetry-backend` in `crates/xtask/banned-core-crates.toml`).
- **Span names** are `whisper.<area>.<operation>` in lowercase with `_` inside words, such as
  `whisper.command` or `whisper.content.publish`. Open one span per use case or unit of I/O, with
  `tracing::info_span!` or `#[tracing::instrument]`. Spans nest, so work can be followed from a
  command or request through every layer; each span records its parent.
- **Fields** are lowercase `snake_case`, typed values rather than formatted text
  (`page = %path`, `attempt = 3`), and never sensitive values unless wrapped (see
  *Sensitive values*). Record a result that is known only later with
  `tracing::field::Empty` and `span.record(...)`.
- **Use-case spans so far.** `whisper.index.rebuild` (field `outcome`, and once built the numbers
  of `custom_items`, the items of declared types, of `queryable_fields` the types declare, and of
  `addresses` and `redirects` stored) around a rebuild of the content index, within it
  `whisper.redirects.derive` (field `outcome`, `derived` or `failed`, and the numbers of `commits`
  read and of `automatic` redirects found) around finding the addresses that changed, `whisper.content.list` (fields `commit`, `moment`, and
  the numbers of `posts`, `pages`, and `custom` items listed) around `whisper content list`,
  `whisper.taxonomy.list` (fields `commit`, `moment`, and the numbers of `taxonomies` and `terms`
  listed) around `whisper taxonomy list`, and `whisper.type.list` (field `outcome`, `listed` or the
  refusal's reason, and the number of `types` listed) around `whisper type list`,
  `whisper.redirect.list` (field `outcome`, as that of `whisper.type.list`, and the number of
  `redirects` listed) around `whisper redirect list`, and
  `whisper.address.resolve` (fields `outcome`, `found`, `redirect` to a canonical address, `declared`,
  `automatic`, `not_found`, or `malformed`,
  and `target`, the kind of what was found: `item`, `term`, `date`, `author`, or `listing`) around
  `whisper address resolve`, and `whisper.content.render` (fields `outcome`, `rendered`, `not_found`,
  `too_complex`, or the reason the index was refused; `kind`, `post`, `page`, or `custom`; and the number of `links` in the body) around `whisper content
  render`. For `whisper serve`: `whisper.server.start` (field `outcome`, `ready` or the reason it does not start),
  with a `whisper.server.start.step` (field `step`: `repository`, `integrity`, `configuration`, `extensions`, or `content`) for
  each step, and `whisper.http.request` (fields `method` and `outcome`, as the metric `whisper.http.requests`)
  around each request. `whisper.extension.invoke` (fields `extension`, its name, `entry`, `outcome`, as the metric
  `whisper.extension.invocations`, and `work`, the units it did) around each invocation of an extension.
  `whisper.extension.dispatch` (fields `event`, its name, which is the full one for an event of a plugin, and `handlers`, how many subscribe to it) around the handlers of
  each event, with their invocations in it. `whisper.template.render` (fields `theme`, `template`, and `outcome` and
  `reason`, as the metric `whisper.template.renderings`) around each rendering of a template.
  `whisper.menus.prepare` (fields `menus` and `entries`, how many there are) and `whisper.regions.prepare`
  (fields `regions` and `widgets`, how many there are) around finding out what visitors see of the menus and widgets.
  `whisper.proposals.apply` (field `applied`, how many) around putting the proposals of plugins into an answer.
  `whisper.sitemap.write` (fields `reason`, `none` for a new or changed site, `moment` when time changes what is
  shown, or `retry`; `outcome`, `stored` or `failed`; and the numbers of `entries` and `files`) around each
  writing of the sitemap.
  `whisper.extension.build` (fields `language`, `rust` or `assemblyscript`; `outcome`, `built` or
  `refused`; and `reason`, `none`, `no-project`, `missing-tool`, `compile-failed`, `refused`,
  `occupied`, `io`, or the code of the first problem) around `whisper extension build`.
  `whisper.extension.test` (fields `extension`, its name; `tests`, how many ran; and `failed`, how
  many did not pass) around the tests of `whisper extension test`, with the invocations of each in
  it. None records an address, where a redirect leads, path, title, name, slug, field value, body,
  or anything of an event's data.
- **Events** say what happened in a short lowercase sentence without a trailing full stop, with the
  details as fields: `tracing::warn!(attempt, "retrying the push")`.
- **What an extension writes** is the field `text` of an event `an extension says`, with the extension's name in `extension`,
  and never the message of an event. Control characters in it are shown, not written, and only so many lines are
  (docs/guide/extensions.md). A handler that is skipped, as its extension is in quarantine or there was no free place, is the
  `debug` event `a handler was skipped` with `extension`, `event`, and `outcome`. A call that its phase does not allow is
  the `warn` event `an extension made a call that its phase does not allow` with `extension`, `entry`, `call`, and
  `times`, at most once a minute for each extension; it is counted every time.
- **A template that fails to render** is the `warn` event `a template failed to render` with `theme` (the one that the template is from), `template` (the
  partial or layout where it failed), `line`, `column`, and `reason`, and never a value of what it was rendered with
  (docs/guide/templates.md).
- **Levels:**

  | Level | Use it for |
  | ----- | ---------- |
  | `error` | An operation failed and the operator should act. |
  | `warn` | Something unexpected that the system handled, such as a retry or dropped telemetry. |
  | `info` | Milestones of normal operation: started, loaded, published. |
  | `debug` | Details that explain a decision, for developers. |
  | `trace` | Step-by-step detail, such as each item of a loop. |

## Metrics

Metrics go through the `Metrics` port of `application::telemetry` (static dispatch, no global
recorder). A metric is a `Counter` (a total that only increases), a `Histogram` (a distribution,
for durations and sizes), or a `Gauge` (a current value).

- **Declare every metric once** as a constant in `application::telemetry::catalogue` and add it to
  `CATALOGUE`. Exporters create instruments only for catalogue entries, so an undeclared metric is
  never sent. Add its row to the table below in the same change; a test checks that every entry
  has one.
- **Names** are `whisper.` followed by dot-separated lowercase segments (letters, digits, `_`,
  starting with a letter), named for what is measured: `whisper.command.duration`. The unit is a
  field, never a suffix: no `_seconds`, `_bytes`, or `_total`.
- **Units** are `Unit::Seconds` (durations, as `f64` seconds), `Unit::Bytes`, or `Unit::Count`.
- **Labels** are keys declared on the descriptor, with `'static` values from a small, fixed set,
  such as an outcome or a command name. Never use an identifier, path, or user input as a label
  value: the type makes this hard, and reviews reject it.
- `catalogue_findings` checks these rules for the whole catalogue in a test.

### Metric catalogue

| Metric | Kind | Unit | Labels | Meaning |
| ------ | ---- | ---- | ------ | ------- |
| `whisper.command.duration` | histogram | `s` | `command`, `outcome` | Wall time of one `whisper` command; `outcome` is `success` or the failure kind (`usage`, `invalid_input`, `no_input`, `invalid_configuration`, `cannot_create`, `no_permission`, `temporary_failure`, `unavailable`, `failure`). |
| `whisper.configuration.load.duration` | histogram | `s` | `outcome` | Time to read and validate configuration once; `outcome` is `valid` or `invalid`. Recorded inside span `whisper.configuration.load`, whose `layer` is `instance` or `site`. |
| `whisper.policy.load.duration` | histogram | `s` | `outcome` | Time to load, validate, and compile the policy set once; `outcome` is `valid` or `invalid`. Recorded inside span `whisper.policy.load`. |
| `whisper.policy.decisions` | counter | `1` | `outcome`, `reason` | Authorization decisions; `outcome` is `allow` or `deny`, and `reason` is `granted`, `not-granted`, `forbidden-by-policy`, `forbidden`, `disabled`, `unknown-identity`, or `wrong-resource`. Each decision also emits a `debug` event, `policy decision`, with the identity, action, outcome, reason, deciding rule, and policy fingerprint; never a display name. |
| `whisper.secrets.operations` | counter | `1` | `operation`, `outcome` | Operations on the secrets store; `operation` is `set`, `list`, `remove`, `read`, or `rekey`, and `outcome` is `success` or the kind of error (`key_unavailable`, `key_invalid`, `key_file_exposed`, `wrong_key`, `damaged`, `unsupported_version`, `missing`, `reserved`, `unknown_environment`, `invalid_environment`, `full`, `key_not_replaceable`, `io`). Each operation runs in span `whisper.secrets.operation` with its `operation`, `outcome`, and, where they apply, `environment`, `name`, and `reader`; never a value, its length, or a hash of it (docs/guide/secrets.md). |
| `whisper.git.operations` | counter | `1` | `operation`, `outcome` | Operations on the site repository; `operation` is `open`, `clone`, `pull`, `verify`, `signers`, `read`, or `list`, and `outcome` is `success` or the kind of error (`no_repository`, `no_source`, `no_trusted_commit`, `trusted_commit_missing`, `unsupported_remote`, `destination_not_empty`, `unreachable`, `credentials_refused`, `credentials`, `environment_required`, `working_copy_changed`, `damaged`, `unknown_environment`, `missing_branch`, `not_found`, `not_a_file`, `not_a_directory`, `too_large`, `refused_path`, `invalid_certificate`, `io`). Each operation runs in span `whisper.git.operation` with its `operation`, `outcome`, and, for reads, `environment`; never a path's content, a token, or an address with credentials (docs/guide/usage.md). |
| `whisper.git.duration` | histogram | `s` | `operation` | Time to clone, pull, or verify the site repository, or to verify the signers of new commits (`signers`). |
| `whisper.git.commits` | counter | `1` | `outcome`, `reason` | Commits whose signer was verified; `outcome` is `accepted` or `refused`, and `reason` is `none` or why it was refused, as `whisper pull --format json` names it (docs/guide/usage.md). Each refusal also emits a `warn` event, `commit refused`, with the commit, identity, key fingerprint, reason, and path; never a signature, a key's comment, or a display name. |
| `whisper.extension.checks` | counter | `1` | `operation`, `outcome`, `reason` | Extension packages checked; `operation` is `validate`, `seal`, `install`, or `load`, `outcome` is `accepted` or `refused`, and `reason` is `none` or the code of the first problem (docs/guide/extensions.md). Each check runs in span `whisper.extension.check` with its `operation`, `folder`, `outcome`, and `reason`, and at a start `settings`, how many the extension declares; never with what is in a file. |
| `whisper.extension.check.duration` | histogram | `s` | `operation` | Time to check an extension package. Packages that are loaded share the check of their modules, so each time includes the wait for the others. |
| `whisper.extension.invocations` | counter | `1` | `entry`, `outcome` | Invocations of extensions, the trial at the start among them; `entry` is `start`, `event`, `route`, `endpoint`, or `outcome` (of a call to a service), and `outcome` is `completed`, `fault`, `out-of-work`, `out-of-time`, `overdue` when the clock ended it as the computer was busy, `busy` when there was no free place, or `quarantined` when the extension was not asked. Which extension it was is in the logs and in the span `whisper.extension.invoke`. |
| `whisper.extension.invocation.duration` | histogram | `s` | `entry` | Time that an invocation of an extension took, with the wait for a free place. |
| `whisper.extension.denials` | counter | `1` | `capability` | Calls of extensions that were denied, as the policy does not grant the capability. |
| `whisper.extension.quarantines` | counter | `1` | `change` | Changes of quarantine; `change` is `began`, `extended`, or `ended`. |
| `whisper.extension.lines` | counter | `1` | `outcome` | Lines of extensions for the log; `outcome` is `written` or `left-out`. |
| `whisper.extension.out_of_phase` | counter | `1` | `call` | Calls of extensions that their phase does not allow, such as `events.read` in `whispercms_start`; the call gave `-1`. |
| `whisper.events.emitted` | counter | `1` | `outcome` | Events that plugins emitted and that were taken; `outcome` is `sent`, `unheard` when nobody may receive it, or `discarded` when its handler failed, or left too little of its share for the calls that it would cause. An event's values are never recorded. |
| `whisper.events.refused` | counter | `1` | `reason` | Events of plugins that were refused when they were emitted; `reason` is `malformed`, `too-many`, `too-large`, `not-declared`, or `values`. The first of an extension in a minute is also a `warn` event, `an event of a plugin was refused`, with the `extension` and the `reason`. |
| `whisper.service.calls` | counter | `1` | `outcome` | Calls of plugins to services; `outcome` is `answered`, the kind of the failure (`not-permitted`, `not-found`, `no-proxy`, `no-connection`, `bad-certificate`, `timed-out`, `broken-off`, `too-large`, `bad-answer`, `gave-key`, `no-key`, or `paused`), `refused` when the call was not taken, `dropped` for one that ended while its plugin was in quarantine, or `lost` at a stop. Each call that was taken is a span `whisper.service.call` with the `extension`, the `host`, the `method`, the `outcome`, the `status`, and the number of `attempts`, and a link to what caused it. The first refused call of a plugin in a minute for each reason is a `warn` event, `a call of a plugin to a service was refused`. That a service is paused is a `warn` event, and that it works again an `info` event. Paths, queries, header values, messages, answers, notes, and keys are never recorded. |
| `whisper.service.duration` | histogram | `s` | none | Time from the first attempt of a call to the end of its last one. |
| `whisper.service.repeats` | counter | `1` | none | Attempts after the first one of a call. |
| `whisper.service.waiting` | gauge | `1` | none | Calls that wait to be made. |
| `whisper.service.held` | gauge | `By` | none | Messages and notes of calls that are held until their plugins are told. |
| `whisper.extension.handled` | counter | `1` | `event`, `outcome` | Handlers that a dispatch of an event reached; `event` is `plugin` for every event of a plugin, so that no plugin can add series. `outcome` is `completed`, `failed`, `quarantined`, or `busy`, and for an event of a plugin also `used-up`, when the handler used up its part of what the emitter left, or `too-little`, when no handler ran as the parts would have been too small. Each of these two is also a `warn` event with the `extension`, at most once a minute for each, and neither counts towards quarantine. Their invocations are also counted in `whisper.extension.invocations` with `entry` `event`. |
| `whisper.extension.delays` | counter | `1` | — | Requests whose handlers took longer by the clock than the 50 ms of processor time that they have together: the computer was busy, and the visitor waited. |
| `whisper.extension.dispatch.duration` | histogram | `s` | `event` | Time that the handlers of an event took together; `event` is `plugin` for every event of a plugin. |
| `whisper.content.items` | counter | `1` | `kind`, `outcome` | Content items checked by `whisper validate`; `kind` is `post`, `page`, or `custom` for every declared type, and `outcome` is `valid` or `invalid`. Recorded inside span `whisper.content.check`, whose `outcome` field is `valid` or `invalid`. Paths, titles, slugs, and authors are never labels. |
| `whisper.index.items` | counter | `1` | `kind` | Items written to the content index by a rebuild; `kind` is `post`, `page`, or `custom` for every declared type. Paths, titles, slugs, bodies, and commits are never labels or span fields. |
| `whisper.index.rebuild.duration` | histogram | `s` | none | Time to rebuild the content index with `whisper rebuild-index`, recorded for each build. Recorded inside span `whisper.index.rebuild`, whose `outcome` field is `built`, `refused`, or `failed`. |
| `whisper.http.requests` | counter | `1` | `method`, `outcome`, `protocol` | Requests answered by `whisper serve`; `method` is `get`, `head`, or `other`, `protocol` is `1.0`, `1.1`, or `2`, and `outcome` is `health`, `page` (of the theme), `built_in` (a built-in page, as the theme gave none), `theme_failed` (500, at an address of the theme's own, or a built-in page that could not be made), `theme_unavailable` (503, at an address of the theme's own while the theme cannot run), `search_busy` (503, too many searches at the same time), `feed_busy` (503, too many feeds and searches at the same time), `sitemap` (a file of the sitemap), `robots` (`robots.txt`), `sitemap_writing` (503, while the first sitemap after a change is written), `redirect`, `media` (a whole file), `endpoint` (what a plugin answered at an address of its own), `endpoint_unavailable` (503 there), `partial`, `not_modified`, `bad_range`, `not_found`, `malformed`, `failed`, or, for what never reached the site: `rate_limited`, `bad_host`, `repeated_header`, `address_too_long`, `body_too_large`, `preflight` (a browser's question for another website), `bad_method`, `misdirected` (421, for a host that is not the site's), `other_host` (sent from an additional host to the site), `to_https` (sent from plain HTTP to HTTPS), `proof` (a certificate authority's question), `unproven` (401, a request to an endpoint of a plugin without a right proof), `message_too_slow` (408), `head_too_large`, or `unreadable`, for what is not HTTP. Each request runs in span `whisper.http.request` with its `method`, `outcome`, and `status`, and emits an `info` event, `request answered`; one that failed also emits an `error` event, `a request could not be answered`, with the `reason` and the `reference` that the visitor was shown. A request that is `unreadable` or `head_too_large` has only the event `request refused`, with its `outcome`. When a trusted proxy does not say whom it passes requests on for, a `warn` event says so once. Origins, hosts, `X-Forwarded-For`, addresses, queries, visitors' network addresses, cookies, and other headers are never recorded. |
| `whisper.http.request.duration` | histogram | `s` | `outcome` | Time until the answer to a request was ready to be sent; sending it is not counted, as it depends on the visitor. |
| `whisper.endpoint.requests` | counter | `1` | `outcome` | Requests to endpoints of plugins that are registered, whatever became of them; `outcome` is `answered`, `not-modified`, `failed`, `quarantined`, `busy` (no free place in time), `no-secret`, `unproven`, `too-large`, `too-slow`, `no-room` (too many messages at once), or `left` (the caller left before its message was there). Each runs in span `whisper.endpoint.request` with its `plugin`, `endpoint` (its name in the manifest), `address` (as it is declared, with the names of its varying segments), and `outcome`. No query, varying segment, header's value, message, secret, or proof is ever recorded. |
| `whisper.endpoint.duration` | histogram | `s` | `outcome` | Time until the answer of an endpoint was ready, with the arrival of the message and the wait for a place. |
| `whisper.git.notices` | counter | `1` | `outcome` | Notices of new commits; `outcome` is `taken`, `missing`, `malformed`, `repeated`, `time`, or `wrong` for the proof, `too_large`, `too_slow`, `busy` (four others were being read), or `left`. Each refusal is also a `warn` event with the `reason`, at most once a minute for each. |
| `whisper.endpoint.unproven` | counter | `1` | `reason` | Requests refused for their proof; `reason` is `missing`, `malformed`, `repeated`, `time` (signed more than 5 minutes before or after now), or `wrong`. Each is also a `warn` event with the `plugin`, the `endpoint`, and the `reason`, at most once a minute for each. |
| `whisper.endpoint.messages.held` | gauge | `By` | none | Memory reserved for messages to endpoints at this moment. |
| `whisper.http.connections.refused` | counter | `1` | `reason` | Connections that `whisper serve` closed; `reason` is `too_many` (their visitor had 100 open), `not_a_proxy` (behind a proxy: they came neither from a trusted proxy nor from this machine), or `abusive` (they did what no browser does, such as cancelling requests without end). Each also emits an `info` event, `connection refused`, with its `reason`, which does not say whose. |
| `whisper.tls.handshakes` | counter | `1` | `outcome` | Handshakes of encrypted connections; `outcome` is `ok`, `proof` (the certificate authority looked for a proof), `unknown_name` (for a host name that is not the site's), `no_certificate` (there is none yet), `not_tls`, `timed_out`, or `failed`. No address and no name asked for is recorded. |
| `whisper.certificate.remaining` | gauge | `s` | none | Time until the certificate in use ends; below 0 when it has ended. Alert on less than 7 days. |
| `whisper.certificate.in_use` | gauge | `1` | `names`, `issuer` | 1 for the certificate in use, and 0 for those before it. Its labels are the certificate's own text, which every visitor is shown. The end is in the `info` event `a certificate is in use`. |
| `whisper.certificate.attempts` | counter | `1` | `outcome` | Attempts of `whisper serve` to obtain a certificate by itself; `outcome` is `success`, `unreachable`, `proxy` (the proxy did not lead to the authority), `timed_out`, `refused`, `unknown_account`, `unproved`, `no_way`, `invalid`, or `not_stored`. Each runs in span `whisper.certificate.attempt` with its `outcome`. One that failed emits a `warn` event, `no certificate was obtained`, with the `error` and when the `next` attempt is. A certificate that should have been renewed emits a `warn` event once a day, `the certificate was not renewed`, and in its last 7 days an `error` event, `the certificate was not renewed and ends soon`. Keys and the account are never recorded. |
| `whisper.git.fetches` | counter | `1` | `outcome` | Fetches from the remote after a notice, with those that are tried again; `outcome` is `fetched`, or why nothing came, as in `whisper.git.operations`, such as `unreachable` or `too_slow`. Each runs in span `whisper.git.fetch` with its `outcome`. |
| `whisper.git.fetch.duration` | histogram | `s` | `outcome` | Time that such a fetch took. |
| `whisper.git.remote.ahead` | gauge | `1` | none | 1 if the remote had commits, when the server started, that were not here, and 0 if not. A remote that could not be asked leaves it out. |
| `whisper.live.updates` | counter | `1` | `outcome` | Commits that a running server took up, `taken_up`, and what kept it from doing so, once for each: `swap`, `invalid`, `refused`, `behind`, `rewritten`, `missing`, or `failed`. Each look at the repository runs in span `whisper.live.look`, and bringing the index to a commit in span `whisper.live.update` in it, with the `commit` and the number of `items` changed. |
| `whisper.live.update.duration` | histogram | `s` | `outcome` | Time that taking up a commit took until visitors had it, or finding out why not. |
| `whisper.instance.swaps` | counter | `1` | `outcome` | Changes of the configuration for which a second instance was made: `swapped`, or the step at which that failed, which is `repository`, `integrity`, `configuration`, `extensions`, `content`, `certificate`, `started`, `sitemap`, `pages`, or `exchange`. Each runs in span `whisper.instance.swap` with its `commit`, and the spans of a start are in it. |
| `whisper.instance.swap.duration` | histogram | `s` | `outcome` | Time until the new instance had the visitors, or failed. |
| `whisper.instance.present` | gauge | `1` | none | Instances in memory: the present one, and former ones that still finish requests. |
| `whisper.live.waiting` | gauge | `1` | `reason` | 1 for the reason why the newest commit is not served, and 0 for the others; `reason` is that of `whisper.live.updates`, without `taken_up` and `failed`. Alert on any that stays 1. |
| `whisper.live.waiting.since` | gauge | `s` | none | When that began, in seconds since 1970; 0 if nothing waits. |
| `whisper.live.changes.told` | counter | `1` | `outcome` | Changes of content that plugins were told of; `outcome` is `told`, or `failed`, once, when what changed could not be found out. Each telling runs in span `whisper.live.tell` with its `commit`. |
| `whisper.sitemap.written` | counter | `1` | `outcome` | Writings of the sitemap by `whisper serve`; `outcome` is `stored`, or `failed` when it is tried again later. A site that does not change has none, however often crawlers ask. |
| `whisper.content.renders` | counter | `1` | `outcome` | Asks for an item's rendered content by `whisper serve`; `outcome` is `stored` when the index had it, `made` when it had to be rendered, or `reused` when what was kept in memory is still right. Which item is never recorded. Pages, listings without an excerpt of their own, and lookups of a theme ask. |
| `whisper.template.renderings` | counter | `1` | `outcome`, `reason` | Renderings of a theme's templates; `outcome` is `rendered` or `failed`, and `reason` is `none` or why it failed: `no-template`, `wrong-kind`, `too-much-work`, or `too-large` (docs/guide/templates.md). Which theme and template is in the logs and in the span `whisper.template.render`. |
| `whisper.template.render.duration` | histogram | `s` | `outcome` | Time that a rendering of a template took. |
| `whisper.proposals` | counter | `1` | `kind`, `decision` | Proposals of plugins that were taken, by what became of them; `kind` is `status`, `redirect`, `header`, `meta`, `link`, `html`, `element`, `script`, `menu`, or `widget`, and `decision` is `applied`, `discarded`, `conflict`, `no-place`, `not-here`, `too-large`, or `no-theme`. |
| `whisper.proposals.refused` | counter | `1` | `reason` | Proposals that were refused when they were made; `reason` is one of [the reasons](../guide/extensions.md#refused-proposals). The first of an extension in a minute is also a `warn` event with the `extension` and the `reason`. What was proposed is never recorded. |
| `whisper.theme.answers` | counter | `1` | `outcome` | Pages and feeds that a theme was wanted for by `whisper serve`; `outcome` is `page`, `redirect`, `unread` (the site itself could not be read), or why a built-in page or none was shown: `no-theme`, `no-route` (it has no route for feeds), `failed`, `quarantined`, or `busy`. Each runs in span `whisper.theme.answer` with its `route`, `outcome`, and number of `lookups`. One that failed emits a `warn` event, `a theme failed to answer`, with the `theme`, the `route`, and the `reason`. Queries, headers, and what a template is rendered with are never recorded. |
| `whisper.theme.answer.duration` | histogram | `s` | `outcome` | Time until such a page was ready to be sent. |
| `whisper.extension.lookups` | counter | `1` | `asker`, `outcome` | What themes and plugins asked of the site; `asker` is `theme`, `plugin`, or `sitemap` (a theme or plugin that is asked about the sitemap), `outcome` is `found`, `nothing`, `refused` (it was no lookup, or one too many), or `failed` (the site could not be read). What was asked is never recorded. |
| `whisper.search.searches` | counter | `1` | `outcome` | Searches of the site, by visitors, by themes, and by `whisper search`; `outcome` is `found`, `nothing`, `busy` (too many others searched), or `failed` (the index could not be read). Each runs in span `whisper.search` with its number of `words` and of `results` and its `outcome`. A search without a word to look for is none. What was searched for is never recorded. |
| `whisper.search.duration` | histogram | `s` | `outcome` | Time that a search took, its wait for a place included. |

## Instrumenting a use case

The sample below is the test `crates/testkit/tests/it/telemetry.rs`; run it with
`cargo test -p testkit --test it telemetry::`.

```rust
fn publish(page: &str, metrics: &impl Metrics) -> usize {
    let span = tracing::info_span!("whisper.sample.publish", page, words = tracing::field::Empty);
    let _entered = span.enter();
    let words = {
        let _render = tracing::debug_span!("whisper.sample.render").entered();
        tracing::debug!(bytes = page.len(), "rendered the page");
        page.split_whitespace().count()
    };
    span.record("words", words);
    tracing::info!(words, "published the page");
    metrics.record(&PUBLISH_DURATION, 0.25, &[Label::new("outcome", "success")]);
    words
}
```

In the contract test, `testkit::telemetry::capture` runs the operation with a capturing
subscriber, for the current thread only, and a `FakeMetrics` to pass in. It returns the operation's result and
a `Captured` value with the spans (name, parent, fields), events (level, target, message, fields,
enclosing spans), and metric values:

```rust
let (words, captured) = capture(|metrics| publish("hello brave new world", metrics));
assert_eq!(captured.spans[1].parent.as_deref(), Some("whisper.sample.publish"));
assert_eq!(captured.events[0].message, "rendered the page");
assert_eq!(captured.metrics[0].name, "whisper.sample.publish.duration");
```

Assert on names, fields, and values that are part of the operation's contract, not on formatting.
A new port implementation runs `testkit::conformance::metrics::check`.

## Export

`whisper` can push metrics, and optionally spans, to an
[OpenTelemetry](https://opentelemetry.io/) collector over OTLP/HTTP with protobuf bodies. Export
is off unless an endpoint is given; diagnostics on standard error work the same either way.

| Option | Variable | Meaning |
| ------ | -------- | ------- |
| `--otlp-endpoint <URL>` | `WHISPER_OTLP_ENDPOINT` | The collector's base address, such as `http://localhost:4318`. Metrics go to `<URL>/v1/metrics` and spans to `<URL>/v1/traces`. |
| `--otlp-spans` | `WHISPER_OTLP_SPANS` | Push spans too. Without an endpoint it does nothing. |
| `--otlp-allow-insecure-remote` | `WHISPER_OTLP_ALLOW_INSECURE_REMOTE` | Allow an endpoint on another host. |

An option wins over its variable. A bad endpoint is a usage error (exit status 2).

- **No TLS yet.** Only `http://` is accepted; `https://` is refused (TD-14). An endpoint other
  than `localhost`, `127.0.0.0/8`, or `::1` is refused unless remote export is allowed, because
  telemetry would then cross the network unencrypted. Run a collector on the same host, and let
  it forward over TLS.
- **What is sent.** Every metric in the catalogue, and with `--otlp-spans` every span at `info`
  level or above, with its fields, parent, and trace. Spans from the exporter's own stack
  (`opentelemetry*`, `hyper`, `reqwest`, `h2`, `tower`) are never sent. Sensitive values arrive as
  `[redacted]`. Each process is identified by the resource attributes `service.name` (`whisper`),
  `service.version`, and `service.instance.id`, a random 32-hex-digit id per process.
- **Bounded memory.** Spans wait in a queue of at most 2,048; when it is full, new spans are
  dropped, and the exporter reports how many in a diagnostic. (The standard `OTEL_BSP_*`
  variables can change these defaults.) Each metric keeps at most 2,000
  label combinations; values beyond that are folded into one overflow series.
- **Bounded time.** One export request may take 1 s. At exit, `whisper` waits at most 1.5 s for
  the last export, then gives up. A collector that is down, slow, or refusing never changes the
  exit status or the command's output: the exporter's own diagnostics and one `warn` line from
  `adapter-telemetry` say what was lost.

To try it, run a collector such as the OpenTelemetry Collector with its OTLP/HTTP receiver on
port 4318, then:

```sh
whisper --otlp-endpoint http://localhost:4318 --otlp-spans self-test
```
