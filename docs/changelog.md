# WhisperCMS Change Log

## Unreleased

- `whisper init <DIR>` creates a site: an empty Git repository on branch `main` holding a
  commented `site.toml`, and a local instance settings file.
- `whisper validate` checks the local instance settings and the site configuration, reports every
  problem with its file, line, and column (human-readable or JSON), and prints the configuration
  fingerprint. Invalid configuration exits with status 78; `init` exits with 73 when it cannot
  create the site.
- The configuration files are documented in `docs/guide/configuration.md`.
- Identities, roles, and policy: every privileged action is taken by an admin, system, or
  extension identity and allowed only by the site's policy, kept in `policy/` in the site
  repository. Roles are written in TOML, and Cedar policies may be added for what roles cannot
  express; Cedar decides every question. The default roles match WordPress's Administrator,
  Editor, Author, and Contributor.
- `whisper init` requires `--admin <NAME>`, the site's first administrator, and writes the
  default policy.
- `whisper policy validate` checks the policy and prints its fingerprint; `whisper validate`
  checks it too, after the configuration.
- The policy files are documented in `docs/guide/policy.md`.
- Secrets store: each instance keeps credentials, per environment, in one encrypted file in
  `secrets/` in its site directory, never in Git. Its protection key is in a file
  that WhisperCMS makes with the first secret, outside the site directory, in a key file of your own, or in the
  `WHISPER_SECRETS_KEY` variable, as the new `[secrets]` instance settings choose. Early builds kept it in the
  Keychain, the Credential Manager, or the Secret Service: whoever has such a store removes `secrets/store` and
  enters the secrets again. Only trusted
  core components read values, and extensions can never reach them.
- `whisper secret set`, `list`, `remove`, `rekey`, and `new-key` manage the store. No command
  takes a value as an argument or prints one. A wrong protection key exits with the new status 77.
- The secrets store is documented in `docs/guide/secrets.md`.
- `whisper pull` clones the site repository when the site directory has none, from a local path
  or an `https://` address, then brings every environment branch up to date and updates the
  working copy. Branches only fast-forward: one whose remote history was rewritten is refused
  (exit 65) while the others still move. A private remote gets the instance's `git.remote.token`,
  read only when the remote asks for credentials. SSH addresses are refused for now. No Git hook,
  filter, or user or system Git configuration is ever used.
- A `whisper pull` or `whisper serve` that was killed while it changed branches no longer stops the
  next one: the lock files it left in the repository are removed, and those of a running `git` are not.
- `whisper integrity` checks the site repository without changing it: every environment branch,
  every object in their histories, and the working copy. It exits 65 when the repository is not
  sound and with the new status 66 when there is no repository.
- The new optional `repository_certificate` setting trusts a self-hosted Git server's private
  certificate authority.
- `whisper secret` works before the first clone, accepting any valid `--environment`, so a private
  remote's token can be stored first.
- Both commands are documented in `docs/guide/usage.md`.
- Commit signer verification: an instance takes only commits signed with an admin's SSH key whom the
  policy allows to change every path the commit changes. Each commit is judged by the policy of its
  first parent, so nobody can give themselves access. `whisper pull` stops a branch before its first
  refused commit, says why, and exits 65; the other branches still move.
- The new `trusted_commit` instance setting names the commit an instance trusts; `whisper pull`
  needs it (exit 78).
- Admins have `keys` in `policy/identities.toml`, and the new `signers` policy files say who may
  change which paths. `whisper init` writes `policy/signers.toml`, which lets administrators change
  everything, and takes the first administrator's key with `--signing-key`.
- `whisper integrity` also reports a branch that is at an unverified commit.
- Posts and pages: a site's content is Markdown files under `content/posts/` and `content/pages/`
  in its repository, each starting with front matter in TOML (`+++`) or YAML (`---`): title, slug,
  status (`draft` or `published`), author, dates, excerpt, featured image, `sticky` for posts, and
  `parent` for pages. YAML means what the same TOML means; anchors, aliases, tags, and merge keys
  are refused.
- `whisper validate` checks every content file after the configuration and the policy: each file
  on its own, then unique slugs and paths, that every author is an admin in the policy, and that
  pages form a hierarchy without loops, at most 10 levels deep. Every problem is reported with its
  file, line, column, and fix; the valid report counts the posts and pages, and the JSON report
  gains `content`. Policy and content problems are reported in one run.
- Content is documented in `docs/guide/content.md`.
- Content index: posts and pages are read from an index in `index/` in the site directory, built
  from the checked-out commit and never edited by hand. A rebuild replaces it only when complete,
  so an interrupted or failed rebuild leaves the previous index; a damaged index, or one from
  another version of WhisperCMS, is rebuilt rather than converted.
- `whisper rebuild-index` checks the repository and the content as `whisper validate` does, then
  rebuilds the index. It refuses uncommitted changes to the content, policy, or `site.toml`, an
  unverified commit, and an interrupted update (65), and exits with the new status 75 when another
  process is using the index. It is documented in `docs/guide/usage.md`.
- Publishing states: posts and pages may be `draft`, `published`, `scheduled`, or `private`. A
  published or scheduled item is shown from its date, that instant included; a private one is
  only ever seen by admins; and a page is shown only when every page above it is. Scheduled items
  and published or private posts need a `date`. Sticky posts come first in the main listing of the
  latest posts. A hidden item is answered as a missing one.
- `whisper content list [--at MOMENT]` lists every post and page with its status and whether
  visitors see it at a moment, and when that next changes. It is documented in `docs/guide/usage.md`.
- The content index has schema version 2, so an index built by an earlier release is reported
  stale: run `whisper rebuild-index`.
- Taxonomies: posts are filed under hierarchical `categories` and flat `tags`, and a site may
  declare its own taxonomies in `site.toml`, under `[taxonomies.<slug>]`, for posts, pages, or
  both, with an optional `site.default_category`. Terms are defined in
  `content/taxonomies/<taxonomy>.toml` and listed in front matter by path or by an unambiguous last
  slug. `whisper validate` checks every term field, term file, and reference, with new problem
  codes (`unknown-term`, `ambiguous-term`, `missing-parent`, `duplicate-term`, `wrong-kind`,
  `reserved-name`).
- The content index (schema 3) holds every term and assignment, and answers each term's visible
  posts and pages, and filters of up to 8 terms, at any moment; `whisper rebuild-index` reports the
  terms indexed.
- `whisper taxonomy list [--at MOMENT]` lists every taxonomy and its terms, with how many items
  hold each and how many visitors see.
- Custom content types: a site may declare its own kinds of content in `site.toml`, under
  `[types.<slug>]`, dated as posts are or hierarchical as pages are, with items in
  `content/<slug>/`. They are checked, indexed, listed, and classified by taxonomies exactly as
  posts and pages are.
- Custom fields: each kind, posts and pages included, may declare typed fields under
  `[fields.<kind>.<name>]`: text, long text, integer, decimal, boolean, date, choice, address,
  media, or a reference to another item, each optionally a list, required, defaulted, and limited
  by rules. Items give their values under a `fields` table in front matter, and `whisper validate`
  checks each, with the new problem code `unknown-reference`.
- The content index (schema 4) holds every custom item and its fields, and answers the items of
  any kind, and of a kind whose queryable fields meet up to 8 conditions, sorted by any of them, at
  any moment; `whisper rebuild-index` reports the items of each declared type.
- `whisper content list` lists custom items after pages, and `--type KIND` lists one kind.
  `whisper type list` lists every content type and its fields, in JSON as
  `docs/schemas/content-types.schema.json` describes. An index built with other taxonomies, types,
  or fields than `site.toml` declares is refused with the reason `other_configuration`.
- Permalinks: every post, page, custom item, term archive, date and author archive, and listing
  has one public address, from WordPress-style settings in a new `[permalinks]` table of
  `site.toml` (`posts`, `category_base`, `tag_base`, `author_base`, `page_base`, `date_base`, and
  `per_page`) and a `base` and `permalink` for each type and taxonomy. Pages are at their parents'
  slugs, and every archive and listing has numbered pages. The defaults are WordPress's, and
  `docs/guide/configuration.md` gives the structure of each of its common settings. `whisper validate`
  checks the settings, with the new problem codes `bad-structure` and `same-base`, and every
  item's address, with `address-collision`, `reserved-address`, and `no-address`.
- The content index (schema 6) stores every address and resolves any request to what it names at
  any moment, found, redirected to its canonical address, or not found, with a hidden item answered
  exactly as a missing one. `whisper rebuild-index` reports the addresses stored, and
  `whisper content list` shows each item's address; an index built with other permalinks is
  refused with the reason `other_configuration`.
- Taxonomies add less to a rebuild of the index, whose archives take fewer, longer rows.
- `whisper address resolve <ADDRESS> [--at MOMENT]` tells what an address names, in JSON as
  `docs/schemas/address-resolution.schema.json` describes.
- Redirects: `site.toml` declares them as `[[redirects]]` tables, each `from` a path `to` a path or
  an `https://` address, permanent or not, and of one address or of everything below it.
  `whisper validate` finds loops, duplicates, bad addresses, and redirects that content hides, with
  the new problem codes `redirect-loop`, `duplicate-redirect`, `bad-redirect`, and
  `redirect-hides-content`.
- An address that changed redirects to the present one by itself: after a new slug, date, category,
  parent, or file name with the same body, or a change of the permalink settings, for items, term
  archives, and listings with their numbered pages. The old addresses are found in the repository's
  history at each rebuild; `permalinks.automatic_redirects = false` turns this off.
- `whisper redirect list [--at MOMENT]` lists every redirect and where it leads, in JSON as
  `docs/schemas/redirect-list.schema.json` describes. `whisper address resolve` tells why an address
  redirects and whether for good, and `whisper rebuild-index` reports the redirects stored.
- The content index has schema 8: rebuild it with `whisper rebuild-index`.
- A large `site.toml` is read much more quickly, and may be 4 MiB long instead of 1 MiB.
- Content becomes safe HTML: CommonMark with GitHub's tables, strikethrough, task lists, footnotes,
  and bare links, and the HTML that text needs. Nothing in a body can run script, reach out of its
  place in the page, or make rendering slow. `[html]` in `site.toml` permits more elements and
  attributes; what would run script can never be permitted.
- A link written as the path of a content file leads to the item's present address, and is shown
  without a link while visitors do not see the item. Images come from `media/` or `https://`.
- Every heading has an anchor made from its text, and each item an outline.
- `whisper validate` and `whisper rebuild-index` check every body, with the new problem codes
  `unknown-link`, `bad-link`, `html-not-permitted`, and `too-complex`; content with broken links or
  other HTML that earlier builds accepted is now refused. No item may have an address below
  `/media/`.
- `whisper content render <ITEM> [--at MOMENT]` prints an item's HTML, or with its outline in JSON as
  `docs/schemas/content-render.schema.json` describes.
- A pull request that makes a hot path (building the index, resolving an address, rendering, or a policy
  decision) more than 5 % slower fails the new check `benchmarks (linux)`, unless
  `benchmark-explanations.toml` says why. `cargo xtask benchmarks` shows the times.
- `whisper serve` serves a site: it pulls and verifies the repository, checks the configuration, policy, and
  content, brings the index up to date, and then listens, on `127.0.0.1:8080` unless `--listen`,
  `WHISPER_LISTEN`, or `server.listen` says otherwise. It answers redirects, files in `media/`, and its health
  address `/_whisper/health`; until there are themes, pages say that none is installed. Ctrl+C or `SIGTERM`
  lets requests in progress finish.
- The new `[server]` instance settings are `listen` and `environment`.
- Addresses that start with `/_whisper/` are the server's: `whisper validate` refuses a redirect from below it
  (`reserved-address`) and such a base address.
- A clone that is interrupted no longer leaves a half-made repository.
- A content file whose name writes an accent as a character of its own, as some systems do, can be indexed.
- **A server that other machines can reach no longer starts in plain HTTP.** Let it obtain a certificate by itself
  (`[server.automatic_certificate]`), name your own (`[server.certificate]`), or say that a proxy encrypts
  (`behind_proxy = true`). Servers on `127.0.0.1` behind a proxy on the same machine need no change.
  `docs/guide/https.md` says how, step by step.
- `whisper serve` serves sites over HTTPS, with TLS 1.3 and 1.2, HTTP/2 and HTTP/1.1. It obtains and renews
  certificates from Let's Encrypt or another ACME authority, and keeps them in the secrets store; or it reads your own
  and takes new files into use without a restart. Plain HTTP only leads to HTTPS.
- Answers of a site whose base address is `https://` have `Strict-Transport-Security`, also behind a proxy.
- The new `[server]` settings are `http_listen`, `additional_hosts`, and `behind_proxy`. The JSON of `whisper serve`
  gains `way`, `url`, and `certificate`, and `whisper validate` reports settings with which a server would not start.
- `whisper serve` checks every request before anything is looked up for it: one without a valid host or with a
  repeated header is refused with 400, an address over 8 KiB with 414, and a body over 1 MiB with 413.
- Each visitor may send 600 requests at once and 1,200 a minute, and have 100 connections open. `[rate_limit]` in
  `site.toml` sets other limits or none. Behind a proxy on another machine, name it in the new instance
  setting `server.trusted_proxies`; nginx must be told to send `X-Forwarded-For`.
- `[[cors]]` rules in `site.toml` let other websites' scripts read parts of the site.
- Extension packages: a plugin or a theme is a folder with a manifest, `extension.toml`, a WebAssembly module, and, for
  a theme, templates and assets, signed by its publisher with an SSH key. `whisper extension validate` checks one,
  `whisper extension seal` prepares one for its publisher to sign, and `whisper extension install` puts one in the
  working copy of a site. `docs/guide/extensions.md` describes them.
- A site accepts only extensions of publishers whose keys its policy has, in the new kind of policy file `publishers`.
  Earlier builds refuse a policy with such a file.
- `whisper serve` checks every extension of the commit at each start, and serves the site without those that are
  refused. `whisper validate` checks them too. The fingerprint of `whisper serve` covers the extensions, so it differs
  from that of earlier builds for the same commit.
- Extensions run in a sandbox, today once when a server starts: each call in a memory of its own, with limits on work, time,
  and memory, and without any way to files, the network, or other extensions. One that keeps failing is left alone
  for a while. The host interface is 0.2.0 and lets extensions write to the site's log.
- An extension requests what it uses in its manifest, as required or optional, and a site grants it by name in the new kind
  of policy file `grants`. `whisper extension install` and `validate` show the lines to add, and `whisper validate`
  tells where requests and grants differ. Earlier builds refuse a policy with such a file.
- Modules with vector instructions or a start section are refused.
- Events: a plugin lists the events it handles in `events` in its manifest, and WhisperCMS calls it for each. Requests
  have `request.received`, `content.resolved`, `response.answering`, and `response.sent`, which need the new capability
  `observe-requests`; the server has `system.started` and `system.stopping`. Events are only observed: no handler
  changes an answer yet. The host interface is 0.3.0, with `whispercms_event` and `whispercms:events` `read`.
- An event passes only a few listed headers, never cookies, credentials, the visitor's address, or the body. The
  handlers of a request share 40 million units of work and 50 milliseconds, so they delay an answer by at most that.
- A call that a phase does not allow returns -1, is counted, and is told in the log at most once a minute.
- A server that stops waits for the handlers of `response.sent` too, within the 30 seconds that requests get. Before,
  those of the last answers could be left out.
- `whisper serve` names the events of each extension, and warns of those left out for want of `observe-requests`.
  `whisper extension validate` and `install` list the events of a package. `whisper validate` reports the new
  problems `unknown-event`, `duplicate-event`, `events-without-handler`, `handler-without-events`, and `theme-events`.

- Templates: a theme's templates are written in `jinja`, the language of Jinja and Twig, which its manifest names in
  the new setting `template_language`. Every value is escaped for its place in the HTML, values in scripts, styles,
  event attributes, and unquoted attributes are refused, and only HTML that WhisperCMS cleaned is shown as it is.
  Templates are compiled whenever a theme is checked: `whisper validate`, `extension validate`, and `install` report
  their problems with file, line, and column, and `whisper serve` leaves out a theme whose templates do not compile.
  A page is at most 8 MiB, and its work is counted, so a template cannot run forever. See `docs/guide/templates.md`.
- `whisper theme render` renders a theme's template with a context from a JSON or TOML file, for theme authors.
- `whisper extension validate` and `install` name the language of a theme's templates and how many there are.
- A benchmark may state a bound: at most so many times the instructions of another benchmark. `benchmarks (linux)` fails
  when a bound does not hold, whatever the base costs; rendering a page is bound at four times the page written by hand.

- Extension SDK: plugins can be written in Rust, with the crate `whispercms`, or in AssemblyScript, with the package
  `@whispercms/sdk`, both from WhisperCMS's repository. Each has every event and command of host interface 0.3.0 with
  typed data: a handler is an ordinary function registered for its event, and an unknown event, the wrong data for an
  event, or two handlers for one event fail the build. Nothing of memory addresses, lengths, or JSON is left to the
  author. The Rust SDK needs Rust 1.100 and the target `wasm32-unknown-unknown`; the AssemblyScript one, Node.js 24.
- `whisper extension new` writes a new plugin project in either language, with a handler, a test file, and the next
  commands; it refuses a folder that is not empty and an invalid identity, and writes nothing then.
- `whisper extension build` compiles a project and writes its package folder: the module, and a manifest whose events
  and capabilities come from what the module does, and whose identity, version, and other settings come from
  `Cargo.toml` or `package.json`. It checks the package as a site would, and never seals or signs. A missing compiler
  exits with status 69.
- `whisper extension test` runs test files, written in TOML, against a built package as a server would run it: the
  same sandbox, capabilities, budgets, and quarantine, without a site, a server, the network, or a key. A test sends
  events, chooses the grants, and says what each event must give: the outcome, the lines logged, the calls denied, and
  more. A failed test shows each difference and exits with status 1. The plugin's warnings and errors are logged as a
  server logs them.
- The crate `whispercms-test` runs the same tests from Rust, so `cargo test` runs them.
- `docs/guide/extensions.md` now starts with writing a plugin, in both languages, and describes test files.
  `docs/schemas/extension-test.schema.json` describes the JSON of `whisper extension test`, and
  `docs/schemas/extension-report.schema.json` that of `new` and `build`.

- Themes: the theme that the new setting `site.theme` names shows the site. Its handlers, written in Rust or
  AssemblyScript, choose a template and its values for each kind of page: the front page, posts, pages, items and
  listings of declared types, archives, and *not found*. A theme can answer addresses of its own, look up published
  content with the new capability `read-content`, set the status and listed headers, and redirect. Without one, or when
  it fails, visitors get the content on built-in pages; *This site has no theme installed yet* is gone. See
  `docs/guide/themes.md`.
- A theme's `assets/` are served at `/assets/`. `asset("site.css")` in a template gives an address with a version, which
  browsers keep for a year.
- The host interface is 0.3.1: `whispercms_route`, `whispercms:theme`, and `whispercms:content`. A theme lists its `routes` in
  the manifest, and always has `GET fallback`; themes made before need both. Requests have a new phase, *answer*: handlers
  of `request.received` and `content.resolved` now run before the page is made, and those of `response.answering` after.
- Pages have an `ETag`, `Cache-Control: no-cache` unless the theme says otherwise, and a `Content-Security-Policy` that a theme
  can only make stricter.
- `whisper validate` reports a named theme that cannot show the site (`theme-not-installed`, `theme-not-a-theme`,
  `theme-refused`), addresses of a theme that the site needs (`route-taken`, `assets-taken`), and, as a notice, that
  themes are installed and none is named. `whisper serve` has a line `theme`.
- `whisper extension new --kind theme` writes a whole theme with a light and a dark mode. `whisper extension build` packs
  templates and assets, and `whisper extension test` asks a theme for addresses of a small site, as a server would.
- New metrics: `whisper.theme.answers`, `whisper.theme.answer.duration`, and `whisper.theme.lookups`.

- Plugins can change what visitors get, by proposals: a status, a redirect, headers with content policies and caching among them, entries of
  the head, HTML, and scripts. WhisperCMS checks each, the theme accepts or refuses kinds of them, and WhisperCMS applies the rest. A
  plugin that fails changes nothing. See *Proposals* in `docs/guide/extensions.md`.
- New capabilities: `propose-responses`, and `add-scripts`, whose grant names in `scripts` the addresses that scripts may come from. Whoever controls
  such an address can change what visitors see and read what they enter.
- A theme says in `[accepts]` what it refuses of plugins, and everything is accepted without it. `request.status` tells it which status a plugin
  proposed.
- The setting `site.plugin_order` names the plugins that run first. Without it they run in the order of their names, as before.
- `whisper serve --development` shows in headers of each page which plugins ran and what became of their proposals, and `--dry-run` applies
  none. Neither works for a server that others can reach.
- The host interface is 0.3.2: `whispercms:response` and `whispercms:script`, each with `propose`. Both SDKs have them, and extensions made
  before run unchanged.
- Test files can give and expect proposals: `scripts`, `proposals`, `refused`, and `decisions`.
- `whisper validate` reports an order that names something that is no installed plugin (`plugin-not-installed`, `not-a-plugin`), and gives the
  notice `never-accepted` for a plugin that may propose what the theme never accepts.
- New metrics: `whisper.proposals` and `whisper.proposals.refused`.

- Plugins can tell other plugins what happens in them, by events of their own: `[emits]` in the manifest declares each with the names and types
  of its values, and `[listens]` of another plugin names it and the values it uses. WhisperCMS checks that the two fit before a server
  starts, sends only checked copies, never runs one plugin inside another, and lets events cause no further events. See *Events of plugins* in
  `docs/guide/extensions.md`.
- The new capability `emit-events` lets a plugin send events. **`observe-requests` now includes what other plugins tell about requests**: what is emitted
  while a visitor's request is handled reaches only plugins that have it.
- The handlers of the events that one handler emitted share what it left of its own work and time, so other plugins have no less.
- `whisper validate` reports a plugin that needs an event which does not fit (`events-not-matched`), and gives the notices `events-left-out`,
  `never-emitted`, and `requests-not-observed`. `whisper serve` has a line `told`.
- The host interface is 0.3.3: `whispercms:plugin-events` with `emit`, and the event number 7. Both SDKs have typed events, `event!` in Rust and classes that the
  build writes in AssemblyScript, and extensions made before run unchanged.
- Test files can send events of other plugins with `values` and `during`, and expect `emitted` and `not_emitted`. `whispercms-test` has
  `Step::plugin_event`, `Expect::emitted`, and `Expect::not_emitted`.
- New metrics: `whisper.events.emitted` and `whisper.events.refused`.
- Giving the events of a request to plugins costs about a tenth less work than before, measured with five plugins that do nothing.
- Fixed: plugins that work long after answers were sent (`response.sent`) could keep other visitors waiting, without end if 64 requests were in
  that state. That work now gets at most half of the processors, and waits for its turn without a thread.

- Plugins can answer at addresses of their own, `/_whisper/plugins/<publisher>/<name>/…`, such as for webhooks, payment callbacks, and calendars:
  `[endpoints]` in the manifest declares each. The new capability `serve-endpoints` permits it, and without it nothing is there. Answers have fixed lists of
  statuses, types, and headers, never HTML or cookies, and run nothing in a browser. See *Endpoints* in `docs/guide/extensions.md`.
- WhisperCMS checks who sent a message before a plugin runs: signatures as GitHub, Stripe, Shopify, Slack, and Standard Webhooks make them, and
  tokens in a header, as GitLab sends them. The secret is in the secrets store, as `plugin.<publisher>.<name>.<secret>`, and no plugin ever gets it.
- `whisper serve` takes `POST` with a message at the addresses of endpoints that have it, and nowhere else. **Below `/_whisper/`, every address that is
  neither the server's own nor an endpoint's is now not found (404) for every method**, with a page of the server's own, where other methods than `GET` and `HEAD` got 405 before. A
  proxy in front of the server must pass on `/_whisper/plugins/`.
- `whisper extension validate` and `install`, and `whisper serve`, list the endpoints of each plugin with their full addresses and the proof that each needs.
  Replacing a plugin tells which endpoints changed, and gives the notice `proof-dropped` for one that no longer needs a proof.
- The host interface is 0.3.4: `whispercms:endpoint` with `request`, `message`, and `answer`, and the export `whispercms_endpoint`. Both SDKs have
  endpoints, `endpoint!` in Rust and `whispercms.endpoints` of `package.json` in AssemblyScript, and extensions made before run unchanged.
- Test files can call endpoints with `call`, `method`, `message`, `message_file`, `sign`, and `signed_at`, with `secrets` made up for the test, and expect `status`, `type`,
  `headers`, `redirect`, `content`, and `content_file`. `whispercms-test` has `Step::call`, `Test::secret`, and the same expectations.
- New metrics: `whisper.endpoint.requests`, `whisper.endpoint.duration`, `whisper.endpoint.unproven`, and `whisper.endpoint.messages.held`.

- Plugins can call services on the internet, such as to send an email, check a payment, or ask a model: `[services]` in the manifest declares each, and the policy grants each by its
  name, with the new capability `call-services`. A call is made after the handler that asks for it, so no page waits, and the plugin is told what came of it. WhisperCMS repeats what is
  safe to repeat, and pauses a service that keeps failing. See *Calling services* in `docs/guide/extensions.md`.
- The key of a service is in the secrets store, as `plugin.<publisher>.<name>.<secret>`. WhisperCMS adds it to each call, and no plugin ever gets it.
- With `wait-for-services`, an endpoint may wait for the answer of a service that the policy says it may wait for, at most 3 seconds in all. Pages never do.
- Calls go only to the internet, encrypted, unless the policy grants a service as `internal`.
- **`whisper serve` can reach the internet through a proxy**, for these calls and for automatic certificates: `[outbound]` in the instance settings, with the password in the secret
  `outbound.proxy.password`. **A server that has `HTTPS_PROXY` or `ALL_PROXY` set now uses that proxy to obtain its certificate, where it went around it before.** For an authority that the proxy does not reach, name its
  host in `NO_PROXY`, or set `outbound.proxy = "none"`.
- `whisper extension validate` and `install`, and `whisper serve`, list the services of each plugin, with the secrets they need and the grants that are missing.
- The host interface is 0.3.5: `whispercms:services` with `call`, `outcome`, and `content`, `whispercms:services-wait` with `wait`, and the export `whispercms_outcome`. Both SDKs have services, `service!` in Rust and
  `whispercms.services` of `package.json` in AssemblyScript, and extensions made before run unchanged.
- Test files say with `services` which calls a plugin makes and what is answered, and expect `refused_calls`. No test uses the network.
- New metrics: `whisper.service.calls`, `whisper.service.duration`, `whisper.service.repeats`, `whisper.service.waiting`, and `whisper.service.held`.
- **Dates are stored in UTC.** `date`, `updated`, and date fields in front matter, and the `default`, `min`, and `max` of date fields in `site.toml`, are written as `2026-12-17T08:30:00Z`. Days, local times, and other
  offsets are refused. `site.time_zone` holds the rules for showing dates, and `whisper content list` shows them in it (in UTC in JSON). The index has schema version 9: run `whisper rebuild-index`, or start the server.

- Plugins and themes can have settings: `[settings.<name>]` in the manifest declares each with a type and rules, and the site gives values in `settings/<publisher>/<name>/settings.toml`, and in
  `settings.<environment>.toml` what differs in one environment. `whisper validate`, `whisper extension install`, and `whisper serve` check them: every mistake is told with its line and never with its value, and
  stops only the extension that it concerns. See *Settings* in `docs/guide/extensions.md`.
- The new capability `read-settings` lets an extension read its own settings, and no others.
- The templates of a theme have the values as `settings`. The new filter `css` shows a colour or a number in `<style>` and in `style="…"`, where templates could show no value before.
- `whisper extension validate` and `install`, and `whisper serve`, list the settings of each extension and where each has its value from, and the first two show the lines to write. Replacing an extension tells which settings changed, and
  which values no longer fit.
- The host interface is 0.3.6: `whispercms:settings` with `read`. Both SDKs have typed settings, `setting!` in Rust and `whispercms.settings` of `package.json` in AssemblyScript, and extensions made before run unchanged.
- Test files give settings with `settings`, and name those that must be refused with `refused_settings`. `whispercms-test` has `Test::settings` and `Test::refuses_setting`. **`moment` and `signed_at` of test files must be in UTC**,
  as every stored date.
- **The content index has a new engine**, and schema version 10: run `whisper rebuild-index`, or start the server, which builds it again. The file `index/content.redb` of an
  earlier version is not used any more and can be deleted.
- Commands that read the index, such as `whisper content list`, work while a server runs and while the index is rebuilt, and no longer exit 75. `whisper rebuild-index` works beside a server
  too; the server takes the new index at its next start. A second server on one site directory is refused as before.
- The index stores the finished HTML of every item, so the first visitor of a page waits no longer than the next. Building the index takes longer for it.
- **Visitors can search a site**, at `/search/`: titles, excerpts, bodies, the names of terms, and custom fields with the new `searchable = true`. Words in quotes are found together, and `-word` leaves items out. A
  search finds only what visitors may see. `/?s=…` leads there. The built-in pages have the box and the page.
- `language` under `[site]` names the site's language. For 18 languages a search also finds other forms of a word and ignores very common ones; `whisper validate` gives the notice `search-without-rules` for a site
  without one of these. `[search]` changes the address (`base`), leaves types out (`leave_out`), or turns searching off (`enabled = false`). **`/search/` is now an address of the site's own**: `whisper validate` names content that is in its way.
- `whisper search` shows what a search finds, now or at a moment.
- Themes have the route `search`, `site.search` and `site.language` in every template, and lookups by words: `Items::of("post").words("boats")`. New themes have a search box and page. See *Add a search* in `docs/guide/themes.md`.
- The host interface is 0.3.7, with `words` and `order = "match"` in lookups of `whispercms:content`. Extensions made before run unchanged.
- New metrics: `whisper.search.searches` and `whisper.search.duration`. What visitors search for is never logged.
- **Sites have feeds**, in RSS at `/feed/` and in Atom at `/feed/atom/`: of the newest posts, and below the address of each term, author, and content type, of what is listed there. They have the full text, or only summaries, and nothing
  that visitors may not see. Readers see an entry as new only once, whatever becomes of its address. Pages name their feeds, so that readers find them.
- `[feeds]` in `site.toml` changes the address (`base`), the number of entries (`entries`), and what they show (`text`), or turns feeds off (`enabled = false`). **`/feed/` and `…/feed/` are now addresses of the site's own**: `whisper validate`
  names content that is in the way. The endings of WordPress, such as `/feed/rss2/` and `/?feed=rss2`, lead there.
- Themes can make feeds: routes `feed`, `feed:rss`, and `feed:atom`, also at addresses of their own, such as a podcast's, with templates that end in `.xml` and the filters `rss_date` and `atom_date`. WhisperCMS checks every such feed, and sends
  its own when it is wrong. All templates have `site.feeds`, and pages that list items `found.feeds`. See *Feeds* in `docs/guide/themes.md`.
- Plugins can add to feeds: 43 elements, those of podcasts among them, for the feed or for its entries, and HTML at the start or the end of texts. `[accepts.feeds]` says what a theme accepts there. See *Additions to feeds* in `docs/guide/extensions.md`.
- Events of requests and answers say in `feed` which format is asked for, and nothing for a page.
- `whisper address resolve` names feeds, `whisper theme render` renders templates of XML, and test files expect the `entries` of a feed.
- The host interface is 0.3.8. Extensions made before run unchanged. The index has schema version 11: run `whisper rebuild-index`, or start the server.
- `roxmltree` reads finished feeds.
- **WhisperCMS has a default theme**, `whispercms/default`, which a new site is shown with: posts, pages, items of your own types, archives, the search, and what is not found, on small and large screens,
  in light and in dark, made for WCAG 2.2 AA. `whisper init` adds it, with the trust in its publisher and what it may do, unless it is told `--no-theme`. `whisper theme add` puts it, or a newer version, in a
  site that exists. See `docs/guide/default-theme.md`.
- **A page can be the front page**: `[front_page]` in `site.toml` names it, and another page at whose address the latest posts are. While visitors do not see it, the home address has the posts.
- **The home address is always found**, also while a site has no posts.
- **A theme can leave the choice of its templates to WhisperCMS**, by their names, as in WordPress: `category-news.html` shows the category `news`, without a change of code. `whisper theme names` lists the names for an
  address, `X-Whisper-Template` those that were tried, and test files expect them with `expect.tried`. The build and `whisper validate` warn of a name that no page can have.
- Posts, pages, and items can ask for a template that the theme offers, with `template`. **`template` is now a field of its own**: a taxonomy can no longer have that name.
- Themes can ask for the posts before and after one (`site.around`), for the pages below one (`Items::of("page").below(…)`), and for the listings of a site (`site.listings`). `found` has `front`, `posts_page`, and the addresses of the
  `first` and `last` page of a list, and the item of a page has `author_address` and `parents`.
- The starter of themes is the default theme under another name. Its tests show every kind of page. Themes made from the former one go on as they are.
- `cargo xtask check` has one more guardrail, `accessibility`, which opens every page of the default theme in a browser.
- The host interface is 0.3.9. Extensions made before run unchanged. The index has schema version 13: run `whisper rebuild-index`, or start the server.
- **A theme can build on another one**: a child theme has only the templates, partials, assets, and values of settings that differ, and no code. Everything else is its parent's, and stays up to date with it. `{% extends "parent:layout" %}`
  uses the parent's own template. `whisper extension new --parent` starts one, `whisper theme parts` lists what can be changed, and `whisper theme take` copies a file of the parent to start from. See `docs/guide/child-themes.md`.
- `whisper validate` and `whisper extension install` check a child with its parent. A new version of a parent that an installed child would not work with is refused before anything is written. When the two do not fit at a start, visitors get the built-in pages.
- `whisper theme names`, the start report, and the header `X-Whisper-Template-Theme` of development tell which theme a template is from, and test files expect it with `expect.theme`.
- The default theme has two new places for child themes: the block `head`, for a style of their own, and `brand`, for a logo.
- The host interface is 0.3.10, which child themes need. Extensions made before run unchanged.
- **Sites have menus**: `[menus]` in `site.toml` lists pages, posts, terms, listings, the front page, and any other address, on up to five levels, and `[menu_locations]` says where the theme shows them. An entry has the title and the
  address that its page has now, and is left out while visitors may not see the page. `whisper validate` names what leads nowhere, and `whisper menu show` lists each menu and says why an entry is left out. See `docs/guide/menus.md`.
- **Themes declare locations** for menus, `[templates.locations.<name>]`, and every template has `menus`, with the current page marked. Loops can show themselves again, `{% for … recursive %}` and `loop(…)`, for entries below entries.
- The default theme, now 0.1.1, shows a menu in the header (`primary`) and at the end of each page (`footer`), and the built-in pages show `primary`. Run `whisper theme add` for it. **If a child of it has a copy of `templates/parts/words.html`**, add the
  new words `menu`, `under`, and `foot` from `extensions/whispercms/default/templates/parts/words.html`: without them the headings of the menus, which screen readers read, are empty.
- **Plugins can add entries to menus**, before or after the owner's: `MenuItem` in Rust and AssemblyScript, in `request.received` and `content.resolved`. They are proposals, so a theme can refuse them, with `menus = false` below `accepts`.
- The host interface is 0.3.11. Extensions made before run unchanged. The index stays as it is.
- **Sites have widgets**: `[regions]` in `site.toml` places them in the regions of the theme, such as its sidebar: the newest posts, categories, a tag cloud, a search, archives, a menu, HTML of your own, and those of plugins. They
  show only what visitors may see, and one with nothing to show is left out. `whisper validate` names what cannot be shown, and `whisper region show` lists each region and says why a widget is left out. See `docs/guide/widgets.md`.
- **Themes declare regions**, `[templates.regions.<name>]`, and every template has `regions`, with each widget as plain HTML and as values, to give it a form of its own.
- The default theme, now 0.1.2, has the region `sidebar` beside the content of every page, with a partial for each kind of widget. Run `whisper theme add` for it. **If a child of it has a copy of `templates/layout.html`**, it goes on
  as it is, without the sidebar: add the block `sidebar` from the new one after `main`. **If it has a copy of `templates/parts/words.html`**, add the new words from the new one too: without them, headings are empty.
- **Plugins can offer widgets**: they declare them, `[widgets.<name>]`, owners place them, and `Widget` in Rust and AssemblyScript gives what each shows for a page, in `request.received` and `content.resolved`. They are proposals, so a theme can
  refuse them, with `widgets = false` below `accepts`.
- The host interface is 0.3.12. Extensions made before run unchanged. The index stays as it is.
- **Posts can use components**: plugins declare them, `[components.<name>]`, with typed values and a plain form, and authors write them as tags, `<acme-shop-notice kind="warning">`, with Markdown inside. No code of a plugin runs for them, and they need
  no grant. `whisper validate` names every mistake with its place, `whisper component list` lists what there is and where it is used, and a mistake or a missing plugin costs visitors no word of the author. See `docs/guide/components.md`.
- **Patterns** are pieces of text in `content/patterns/` that posts show with `<use-pattern name="…" />`: change the file, and every post changes. **`patterns` is now a reserved name**: a content type can no longer have it.
- **Themes and child themes can show a component in their own way**, with a template `templates/components/<tag>.html`. Feeds and the built-in pages have the plain form.
- Test files can test components, with `component`, and new plugins begin with one, `notice`.
- The host interface is 0.3.13. Extensions made before run unchanged. The index has schema version 14: run `whisper rebuild-index`, or start the server.
- **Pictures need a text**: every picture in content says what it shows, with `alt`, or that it tells a reader nothing. **A site with a picture that does neither is not valid any more**: `whisper validate` names each with its place. Write the
  text between the brackets of `![…](…)`, and `featured_image = { file = "soup.jpg", alt = "…" }` or `decorative = true` in front matter. The same holds for the value of a component that shows a picture. See `docs/guide/content.md`.
- **Files in `media/` that content names must be there**: a missing one is the problem `unknown-media`, with the nearest name.
- **Posts, pages, and items of declared types have a `gallery` and `attachments`**, in their front matter. **Both are now reserved names**: a field or taxonomy can no longer have them. The search finds items by the texts of their media.
- **Media with a service**: `[library.<name>]` in `site.toml` names a place outside the site, a plugin makes the addresses, and content writes `library:photos/2026/start.jpg`. Visitors load such media directly from the service, which the policy
  must allow with `serve-media` and `media`. `whisper library list` lists the libraries and where they are used. See `docs/guide/media.md`.
- **Plugins can provide media**, with a declaration and without code: `whisper extension new --media` begins one, and tests have `library`.
- **Themes get media with their texts, sizes, and widths**: `item.picture`, `item.gallery`, `item.attachments`, and `item.media`, the filters `picture` and `file_size`, and `Medium` in Rust and AssemblyScript. `item.image` stays.
- Pictures in `media/` get their width and height in the page, so the text does not jump while they load.
- The default theme, now 0.1.3, and the built-in pages show the texts of pictures, galleries, and attachments. Run `whisper theme add` for it. **If a child of it has a copy of `templates/parts/item.html`**, it goes on without a gallery: add the line
  `{%- include "parts/media" %}` from the new one. **If it has a copy of `templates/parts/words.html`**, add the new words `attachments`, `a-picture`, `a-sound`, and `a-video`.
- The address that a front page had before is kept, as a redirect, also when only a page above it came or went.
- The host interface is 0.3.14. Extensions made before run unchanged. The index has schema version 15: run `whisper rebuild-index`, or start the server.
- **Sites have a sitemap** at `/sitemap.xml`, with everything that visitors can read and nothing else. The server writes it when something changes, stores it in the index, and only reads it for requests. `[sitemap]` in `site.toml` leaves out
  types, taxonomies, and authors. See `docs/guide/discovery.md`.
- **Only one environment is for search engines**: `production`, the only one, or the one that `discovery.public_environment` names. Every other one sends `X-Robots-Tag: noindex, nofollow` with each answer. **A site with several environments of
  which none is called `production` is not valid any more** until it names its public one. `search_engines = false` keeps out all of them. `whisper serve` says at its start whether search engines may list the site.
- **`robots.txt`** is written from `[robots]`, with rules for all crawlers and for single ones. Those for all also hold for crawlers with rules of their own.
- **Sites have an icon**: `site.icon` names a square PNG, and `/favicon.ico` leads to it.
- **A redirect from the address of one of these files is now an error**, unless the file is turned off.
- **Templates have `discovery`**: `{{ discovery.head }}` writes the canonical address, what search engines may do, and the icon. The default theme, now 0.1.4, the starters, and the built-in pages have it. Run `whisper theme add` for it. **If a
  child of the default theme has a copy of `templates/layout.html`**, add the line to its head.
- **Plugins can read published content**, with `read-content`: the item that a page shows, others, lists, and the text of each without markup, in handlers and at endpoints.
- **Themes and plugins can filter the sitemap and add to it**, with the function `sitemap` and `sitemap_additions`, and tell crawlers what not to read, with a declaration. Both need the new capability `guide-crawlers`. The guide has a whole SEO plugin.
- A canonical address that a plugin proposes takes the place of the one in the page.
- Test files can have the folder of a `site` for plugins too, the item that a page `shows`, `kept_out`, and the steps `sitemap` and `robots`.
- `whisper validate` has the new notices `robots-elsewhere`, `later-value`, and `discovery-not-used`. `whisper address resolve` knows the new addresses.
- The counter `whisper.theme.lookups` is now `whisper.extension.lookups`, with the label `asker`.
- Extensions are limited by the processor time that they use, and no longer by the clock. A busy computer can no longer stop a
  plugin that did nothing wrong, take what it adds from a page, or put it in quarantine. The limits stay: 100 milliseconds for an
  invocation, and 50 for the handlers of a request together. When these take longer by the clock, they go on, and the log warns
  once a minute; the new counter `whisper.extension.delays` counts such requests. All plugins that a request calls have 1 second
  by the clock together. What is not done then ends with the new outcome `overdue`, which is no failure.
- The host interface is 0.3.15. Extensions made before run unchanged; built themes that use `discovery` need it. The index has schema version 16: run `whisper rebuild-index`, or start the server.
- **A running server shows new content without a restart.** It looks at its own copy of the repository once a minute, checks what is new there as `whisper pull` does, and serves it. See `docs/guide/live-content.md`.
- **A changed configuration needs no restart either.** For a commit that changes `site.toml`, the policy, an extension, or its settings, the server makes a second instance of the site and tries a page of each kind. Then
  visitors get the new one, and nobody is refused or cut off. If anything fails, the site stays as it is, and the log says why. Settings of the machine, secrets, and a new version of WhisperCMS still need a restart.
- **A start whose newest commit has a mistake serves the commit that was served last**, and warns. So a server that starts is no proof that the newest commit works: scripts look at `held_back` in the output of `whisper serve --format json`.
- **Taking a right away always takes effect.** A commit after which the policy no longer allows an extension, or no longer trusts its publisher, is served without that extension, and the log warns. Without its theme, the site has the built-in pages.
- A change of a title, a menu, a widget, or a limit does not build the index again. The folder `index/` has another layout, and schema version 19: the first start builds it again.
- A commit that came while others were being verified could be served without a check of its signer. Now only what was verified is served.
- **GitHub, GitLab, and Forgejo can tell the server of a push**, so that a change is there within seconds: `from` in `[server.notices]` of the settings of the machine, and the secret `repository.notice`. Without that the server takes no notices.
- **`whisper serve` does not pull any more.** It clones the repository at its first start, and otherwise serves what is there. Run `whisper pull` before a restart if you want what is new at the remote. The log says after each start whether there is something.
- **What you push is public at once.** Keep what is not finished a `draft`, or on another branch.
- Plugins can be told what visitors find published, changed, or taken away, with the event `content.changed` and the new capability `follow-content`. In the events of a server's start and stop they can now read published content. Test files can
  send the event.
- The folder `ops/` in the site directory has up to where plugins were told, and which commit was served last. It is not in Git: copy it with your backup.
- A start after a commit that changed only content brings the index to it, and does not build it from the beginning.
- A fetch from an `https://` remote is given up after 10 minutes, or 30 seconds in which nothing comes.
- New metrics and spans say what a server took up, what waits, since when, and why: `docs/contributing/observability.md`.
- The host interface is 0.3.16. Extensions made before run unchanged. The index has another schema version: run `whisper rebuild-index`, or start the server.
- **Templates are checked more strictly, and a theme that worked before can be refused.** There were places in which a value could still add script or a `javascript:` address. Each problem names its line and what to write instead, and
  `docs/guide/templates.md` has examples. Run `whisper validate` with the new version before you update the server: a theme that is refused leaves the site with the built-in pages. Refused now are:
  - a name of a tag or an attribute that depends on an `if` or a loop, as in `<div {% if on %}hid{% endif %}den>`. Write the whole name in each branch;
  - a `:` after a value that begins an address, and a value after a scheme that is not permitted. Give the whole address as one value;
  - a value in `<meta http-equiv="refresh">`. Let the handler answer with a redirect;
  - a value after CDATA, `<title/>`, or `<script/>` inside `<svg>`, `<math>`, or `<select>`, which browsers read in different ways. Write `<title></title>`, and leave out CDATA;
  - `{{ super() }}`, or a block inside another one, in another place than the layout has it.
- **Values in attributes that HTMX runs are refused**: `hx-on:…`, `hx-vals`, `hx-vars`, `hx-headers`, `hx-request`, `hx-trigger`, `hx-sse`, and `hx-ws`. Put the value in a hidden field that `hx-include` names. Those in `hx-get` and
  the other addresses of HTMX are checked as links are. `[html]` in `site.toml` cannot permit those that HTMX runs.
- Cleaning of HTML knows every way in which browsers end a comment and an element such as `<style>`. What a plugin adds with a comment that never ends is left out.
- **The first start after an update builds the index again**, and takes as long as `whisper rebuild-index`: pages are cleaned by the rules of the new version. `whisper serve` says `built for this version`. Commands that only read the
  index refuse one of another version with the new reason `other_program`. The index has schema version 20.
- A feed of a type with parents is as quick as any other: 3 instead of 500 milliseconds with 10,000 items. Feeds that a plugin adds to and rebuilds with categories take less time too.

## v0.0.1

- Initial Version
