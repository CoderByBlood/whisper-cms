# Using WhisperCMS

`whisper` is one program: it creates a site, checks it, and serves it to visitors. Everything about a
site is in its Git repository; each machine that works with the site has a *site directory*, with a
clone of the repository, and a settings file ([Configuration](configuration.md)).

## Installation

There are no packages yet. Build the program with the Rust toolchain that `rust-toolchain.toml` names:
`cargo build --release` writes `target/release/whisper`. It runs on macOS, Windows, and Linux, and needs
the `git` program only for a repository at a local path.

## Run a server

`whisper serve` serves a site to its visitors, until it is stopped:

```text
$ whisper serve
repository  production  main  d0025bc40615
integrity   no problems
extensions  acme/gallery 1.2.0 (plugin) log; events system.started
index       reused, 1000 posts, 0 pages
search engines  may list this site
serving     http://127.0.0.1:8080/  fingerprint sha256:4be1…
```

The line `search engines` says whether [search engines may list the site](discovery.md#sites-that-nobody-should-find), and if not, why.

The line `theme` names the theme that shows the site, with how many routes and assets it has: `theme       acme/plain
1.0.0; routes 11; assets 2`. Otherwise it says `none; the built-in pages are shown`, or `acme/plain, not loaded; the
built-in pages are shown`, with a warning that says why. A route of the theme at an address that content has is a
warning too: visitors see the content.

The line `extensions` is there only when the site has any. It names the loaded ones, what each may use, and the
[events](extensions.md#events) that each was registered for. A plugin that subscribes to events of requests but
is not granted `observe-requests`, which it can do without, gets a warning that names the events it does not get. What may change
pages is there too: `propose-responses`, and `add-scripts`. The line `handlers` has the plugins of each event in the
[order in which they run](extensions.md#the-order-of-plugins), and the line `told` those who are told of each
[event of a plugin](extensions.md#events-of-plugins), by its full name, such as `told        acme/shop:product.viewed beta/notices`. One that is not
granted `observe-requests` is marked `(not during requests)`.

### `whisper serve [--listen ADDRESS] [--environment NAME] [--development [--dry-run]] [--format human|json]`

It does what `whisper pull` does at the first start, and always everything that `whisper integrity`, `whisper validate`, and `whisper rebuild-index` do,
in this order, and listens only when all of it has succeeded:

1. It clones the repository if there is none yet, and accepts only commits whose signers the policy
   allows. A refused commit is a warning: the site is served at its last verified commit. It does not pull: once it
   serves, it asks the remote, and the log says whether `whisper pull` would bring something new.
2. It checks the repository's integrity.
3. It checks the configuration and policy of the commit.
4. It checks every [extension](extensions.md) of the commit completely, its signature too, loads those
   that pass and are granted what they require, and tries each once. One that is refused or fails is a warning:
   the site is served without it. What a loaded extension may use, and where it runs, is in
   [Extensions](extensions.md#the-sandbox). Of the themes, only the one that `site.theme` names is loaded.
5. It checks the content of the commit, and indexes it, unless the index is already that of the commit.

For authors and administrators of plugins, `--development` shows in [headers of each page](extensions.md#see-what-plugins-do) which plugins
ran and what became of their proposals, and with `--dry-run` nothing of them is applied. Neither is a setting, so that neither stays
on by mistake. A server that other machines can reach, or that is behind a proxy, does not start with it (`development_exposed`, status 78).

What to serve and where are settings ([Configuration](configuration.md#local-instance-settings)):

- `--listen` (`WHISPER_LISTEN`, `server.listen`) is an IP address and a port. By default it is
  `127.0.0.1:8080`, which only the same machine can reach. For others, see [HTTPS](https.md).
- `--environment` (`WHISPER_ENVIRONMENT`, `server.environment`) is needed when the site has several.

New content is served [without a restart](live-content.md), within a minute after `whisper pull` or within seconds after a
push. So is a change of `site.toml`, the policy, an extension, or its settings, from a second instance that takes the place of the first. If the newest
commit cannot be served, a start serves the one that was served last, and [says so](live-content.md#when-the-server-starts-again). An environment that a new commit adds to `site.toml` can be served once
`whisper pull` has fetched its branch. While the server runs, `whisper pull`, commands that
read the index, such as `whisper content list`, and `whisper rebuild-index` work. Another server on the
same site directory is refused with 75: stop the first, or give each a site directory of its own.

The *fingerprint* identifies everything the answers come from: servers that report the same one, on any
platform, give the same answers at the same moment.

With `--format json` it writes one line when it serves, or one when it does not start
(`docs/schemas/serve.schema.json`). Problems are reported as the commands above report them, with their
[exit statuses](#exit-statuses), and those of certificates as [HTTPS](https.md#when-it-does-not-start) lists
them, mostly with 78; besides those, 69 says that the address cannot be listened on, and 73 that
the index or the folder for media cannot be written.

### What visitors get

- The [theme](themes.md) that `site.theme` names shows every page. Without one, and whenever it gives no answer, the
  content is shown on WhisperCMS's [built-in pages](themes.md#the-built-in-pages). What visitors may not see, such as a
  draft or a scheduled post, is not found (404), as an address with nothing is. A scheduled post appears at its
  moment without a restart.
- The files of the theme's `assets/` are at `/assets/…`, for a year when the address has their version.
- [Feeds](configuration.md#feeds) in RSS and Atom are at `/feed/` and `/feed/atom/`, and below the address of each term, author,
  and content type, unless the site turns them off. The theme can make them, and plugins can add to them. When many are asked for at
  once, a reader may be told to try again (503).
- [Redirects](#addresses), declared and automatic, keep the query of the request, unless the target has one.
- Files in the repository's `media/` folder are delivered at `/media/…`, below the site's base address:
  whole, in part, or not at all when the browser has them already. Names that start with `.` are not found.
  A file that could run script, such as an SVG, runs none. The files are first written to `cache/media/`
  in the site directory, which each start empties; never back it up.
- A site whose base address is `https://` tells browsers to use nothing else for a year, and is served with HTTP/2
  or HTTP/1.1 ([HTTPS](https.md#what-visitors-get)).
- Each visitor may send 600 requests at once and 1,200 a minute, unless the site
  [sets other limits](configuration.md#limits-for-visitors). More is refused (429) with the seconds to wait in
  `Retry-After`. Each may have 100 connections open; more are closed.
- Only `GET` and `HEAD` are offered (405), but for [endpoints of plugins](extensions.md#endpoints) that take `POST`. Refused before anything is looked up are requests that name no valid
  host or repeat a header that they may have once (400), an address over 8 KiB (414), a body over 1 MiB (413), and
  a head over 16 KiB or 100 headers (431). Bodies are never read, but for messages to such endpoints.
- Other websites' scripts may read what [the site permits them](configuration.md#other-websites), and nothing by
  default.
- `/_whisper/health` answers `healthy` (200) while the server accepts requests, for monitoring. Addresses
  that start with `/_whisper/` belong to the server, whatever the site's base address. Below `/_whisper/plugins/` are the
  [endpoints of plugins](extensions.md#endpoints), and everything else there is not found.

### Open a server to others

A server that other machines can reach encrypts, or it does not start. With a host name that leads to the
server, three settings are enough for it to obtain its certificate by itself: [HTTPS](https.md) says how, step by
step, and what the other ways are.

### Behind a proxy

A [proxy that encrypts](https.md#behind-a-proxy) can stand in front of the server. It must pass on the path as the
visitor sent it, that of `/_whisper/plugins/` too when plugins have [endpoints](extensions.md#its-address), whose messages it must leave as they are. `Host` changes no answer then: `site.base_address` says where the site is.

The limits are for each visitor, so the proxy must say who that is, in `X-Forwarded-For`. The server believes it
from the machines in [`server.trusted_proxies`](configuration.md#local-instance-settings), by default this machine
alone, and from nobody else. Of several addresses, the last that is not a trusted proxy counts, so what a visitor
writes there themselves changes nothing. Caddy and Apache send the header by themselves; nginx must be told:

```text
# Caddy
example.com {
    reverse_proxy 127.0.0.1:8080
}

# nginx, in the server's block
location / {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
}

# Apache, in the virtual host
AllowEncodedSlashes NoDecode
ProxyPass "/" "http://127.0.0.1:8080/" nocanon
```

When a trusted proxy does not send it, the server limits nobody, rather than all visitors together, and warns once
in its log. Each server counts for itself: behind a proxy that spreads visitors over three servers, a visitor may ask
three times as much.

### A proxy on the way out

In some networks a server reaches the internet only through a proxy. That is another proxy than the one that
visitors [come through](#behind-a-proxy). `whisper serve` uses it for two things: the [services that plugins
call](extensions.md#calling-services), and the authority that gives the server its [automatic
certificate](https.md#through-a-proxy). Name it in the instance settings:

```toml
[outbound]
proxy = "http://proxy.example.lan:3128"
proxy_user = "whisper"
direct = ["example.lan", "10.0.0.0/8"]
```

- `proxy_user` is needed only if the proxy asks for a user. Store the password, which never belongs in a settings file:
  `whisper secret set outbound.proxy.password --environment production`.
- `direct` names what is reached without the proxy: hosts, with every host below them, and addresses and networks.
  Services that the policy grants as [`internal`](extensions.md#services-in-your-own-network) are always called without it.
- Without `proxy`, the server uses what the variable `HTTPS_PROXY` or `ALL_PROXY` names, also in lower case, but for the hosts in
  `NO_PROXY`. `proxy = "none"` uses no proxy, whatever the variables say.

The server says at its start which one it uses and what named it, without the user and the password:

```text
proxy       proxy.example.lan:3128, from `outbound.proxy`
```

**Nothing goes around a proxy that does not work.** If its address or password cannot be used, the server warns at its start, and
serves the site. Until that is corrected, calls of plugins fail with `no-proxy`, and no certificate can be obtained. The log says when the
proxy stops leading to services, and when it leads there again.

Three things to know:

- The server asks the proxy to connect it to a host, and encrypts from itself to that host. The proxy learns the names of the
  hosts, and nothing else. If your proxy opens encrypted connections to look inside, it can read all of them, the keys of services too. Then the
  server must also trust the proxy's own authority, among those of its operating system.
- The proxy looks up the names of hosts, so the server cannot check that a name leads to the internet and not into your network. Let the proxy
  refuse addresses of your own network.
- Git and telemetry do not use these settings. `whisper pull` and the export of metrics follow the variables only.

### Stop a server

Press Ctrl+C, or send `SIGTERM` as service managers do. The server accepts no new visitors, finishes the
answers in progress for up to 30 seconds, writes `stopped`, and exits 0. A second signal ends the wait, and the
last line then says how many connections were closed early. Stopped before it serves, or killed, it leaves
nothing that the next start cannot use.

## Creating a site

`whisper init DIR --admin NAME --signing-key FILE` creates a site whose first administrator is
NAME and puts the SSH public key in FILE, such as `~/.ssh/id_ed25519.pub`, in the policy, so the
administrator's signed commits are accepted. Without `--signing-key`, add the key to
`policy/identities.toml` before the first commit. A file that cannot be read exits 66, and one that
does not hold a supported key exits 65; either way nothing is created.

The site is shown with the [default theme](default-theme.md): the command writes its files, the trust in its publisher, and what it
may do, and lists each. With `--no-theme` it writes none of them, and the site has the built-in pages.
[A new site](default-theme.md#a-new-site) goes from there to a page in the browser.

Sign commits with the same key: `git config gpg.format ssh` and
`git config user.signingkey ~/.ssh/id_ed25519.pub`, then `git commit -S`. Give the id of the first
commit to each instance as its `trusted_commit`.

## Writing content

Posts go in `content/posts/` and pages in `content/pages/` in the site repository, one Markdown
file each, starting with front matter in TOML or YAML ([Content](content.md)). Check them with
`whisper validate`, which checks the configuration and the policy first, then every content file:

```text
$ whisper validate
checked /sites/blog/repository/site.toml
…
checked 12 posts and 3 pages
configuration is valid
```

Each problem names its file, line, and column, and how to fix it; the last line names what is
invalid (`policy`, `content`, or `policy and content`), and the exit status is 78. With
`--format json` the report gains `"content": {"posts": 12, "pages": 3}`, or `null` when anything
is invalid. `whisper policy validate` does not check content.

## The site repository

The site lives in a Git repository at `<site directory>/repository`. Two commands work with it;
both find the instance as `whisper validate` does (`--settings`, `--site-dir`, `--repository`, and
their variables), and neither runs Git hooks, filters, or anything a repository configures, or
reads the user's or the system's Git configuration.

### `whisper pull [--environment NAME] [--format human|json]`

Clones the repository from the `repository` setting when the site directory has none, then
brings every environment branch named in `site.toml` up to date with the remote, as far as its
commits are verified, and updates the working copy to the checked-out branch.

- **Sources:** a local path (which needs the `git` program installed) or an `https://` address.
  SSH addresses are refused; use HTTPS with a token stored as `git.remote.token`
  ([Secrets](secrets.md)). A self-hosted server with a private certificate authority is trusted
  through the `repository_certificate` setting ([Configuration](configuration.md)).
- **Trusted commit:** the `trusted_commit` setting ([Configuration](configuration.md)) names the
  commit this instance trusts, on the remote's default branch. A clone starts there. Without the
  setting nothing is contacted (exit 78); a remote whose default branch lacks the commit is
  refused and leaves nothing behind (exit 65).
- **Signers:** every later commit must carry the SSH signature of an enabled admin whom the
  policy of the commit's first parent allows to change every path it changes
  ([Policy](policy.md#signers-file)). A branch stops before its first refused commit, which is
  reported with the reason, and nothing after it is used. Each commit is verified once.
- **Branches:** each moves only forward. A branch whose remote history was rewritten is refused
  and left where it was; the other branches still move. A branch that is missing on the remote
  is reported. All branches that move are moved together, or none is. A branch found at a refused
  commit moves back to its last verified one (`restored`), and a new branch with no verified commit
  is `not created`. A merge must keep the branch's own history as its first parent: merge into the
  branch, or rebase, never the branch into something else.
- **Working copy:** a file changed by hand stops its update, naming the file. An update that is
  interrupted is finished by the next pull.

```text
$ whisper pull
cloned https://git.example.com/example.git into /srv/whisper/example/repository
production  main     1a2b3c4d5e6f  current
staging     staging  1a2b3c4d5e6f  created
working copy unchanged
$ whisper pull
production  main     1a2b3c4d5e6f → 9f8e7d6c5b4a  fast-forward, 3 verified
staging     staging  1a2b3c4d5e6f → 0c1d2e3f4a5b  fast-forward, 1 verified
            refused 5b6c7d8e9f0a: admin:bo may not change policy/roles.toml (key SHA256:Xy…)
working copy updated to main 9f8e7d6c5b4a
```

To let a stopped branch move on, take the refused commit out of the remote's branch and push the
work again signed by an allowed admin, or, if its signer should have been allowed, have an
administrator change the policy in a commit before it.

A branch is verified from the commits this instance has already verified. An environment branch
that the instance has never had is therefore judged from the verified commit it starts from, by the
policy there: someone who can push, and whom an older policy allowed, could create it. Create every
environment branch, and pull it, before relying on a later policy to keep them out.

`--format json` prints one object:
`{"format":1,"cloned":…,"branches":[{"environment":…,"branch":…,"before":…,"after":…,"remote":…,"status":…,"verified":…,"refusal":…}],"working_copy":{"status":…,"from":…,"to":…}}`,
where a branch's `status` is `current`, `created`, `fast_forward`, `restored`, `refused`, or
`missing`, and the working copy's is `unchanged`, `updated`, or `finished`. `refusal` is `null` or
`{"commit":…,"signer":…,"key":…,"reason":…,"path":…,"rule":…}`, whose `reason` is `unsigned`,
`unsupported_signature`, `bad_signature`, `unknown_signer`, `disabled_signer`, `refused_path`,
`not_authorized`, `invalid_policy`, `invalid_parent_policy`, `unrelated_history`, or
`reversed_merge`.

### `whisper integrity [--format human|json]`

Checks the repository without changing anything and without contacting the remote: every
environment branch exists, every object in their histories is present and matches its id,
every branch is at a verified commit, and the working copy matches the checked-out commit.

```text
$ whisper integrity
production  main     9f8e7d6c5b4a
staging     staging  77aa88bb99cc
checked out: main 9f8e7d6c5b4a
the repository is sound
```

Each problem is one line (`missing branch: …`, `missing blob … in the history of environment …`,
`damaged object …: …`, `changed file: …`, `missing file: …`, `unverified branch: …`, `unfinished working-copy update to …`),
followed by `N problems: the repository is not sound`. `--format json` prints
`{"format":1,"sound":…,"heads":[…],"checked_out":…,"problems":[{"kind":…,…}]}`.

### Exit statuses

| Status | `whisper pull` | `whisper integrity` |
| ------ | -------------- | ------------------- |
| 0 | Every branch moved or was current. | The repository is sound. |
| 1 | A file could not be read or written. | A file could not be read. |
| 2 | Bad options, or an unknown or missing `--environment`. | Bad options. |
| 65 | A branch or a commit was refused, a branch is missing on the remote, the remote lacks the trusted commit, the working copy was changed by hand, or the repository is damaged. | The repository is not sound. |
| 66 | — | The site directory holds no repository. |
| 69 | The remote cannot be reached, or the secrets key is unavailable. | — |
| 73 | The site directory's `repository` exists and is not an empty directory or a repository. | — |
| 77 | The remote refused the credentials. | — |
| 78 | Invalid settings or `site.toml`, no `trusted_commit`, no `repository` to clone from, an SSH address, or an unusable `repository_certificate`. | Invalid settings or `site.toml`. |

## The content index

WhisperCMS reads posts, pages, and the items of the site's own content types from an index in `<site directory>/index/`, built from the
checked-out commit of the site repository. The index is derived: it holds nothing that is not in
the repository, so it can be deleted and rebuilt at any time. An index is used only by the version of WhisperCMS that built it, as
another one may read or clean content in another way: after an update, the first start of `whisper serve` builds it
again, once, and says `index       built for this version`; the other commands name both versions and ask for a rebuild.

### `whisper rebuild-index [--format human|json]`

Builds the index from the checked-out commit, after the same checks as `whisper validate`, and
replaces the previous index only when the new one is complete: a rebuild that fails or is
interrupted leaves the previous index as it was. It finds the instance as `whisper validate` does
(`--settings`, `--site-dir`, `--repository`, and their variables).

```text
$ whisper rebuild-index
indexed 3 posts, 2 pages, 4 recipes, 5 terms, 15 addresses, 2 declared and 4 automatic redirects from 5b6c7d8e9f0a (schema 20) in 0.2 s
```

When [components](components.md) or patterns in the content cannot be shown, it adds how many, and `whisper validate` finds them.

Each content type `site.toml` declares that has items is counted after posts and pages, by slug.
The addresses are those of every item that has one, every term's archive, and each kind's
listing (docs/guide/configuration.md, Permalinks). The redirects are those `site.toml` declares, and one
from each address that changed in the history of the checked-out commit (docs/guide/content.md, When an
address changes). A clone without its whole history cannot give them: clone it again in full, or
set `permalinks.automatic_redirects` to `false`.

It refuses, and leaves the index untouched, when:

- the site directory holds no repository (run `whisper init` or `whisper pull` first);
- nothing is checked out, or a working-copy update was interrupted (run `whisper pull` again);
- the checked-out commit is not one `whisper pull` verified;
- the working copy has uncommitted changes under `content/`, `policy/`, `extensions/`, or in `site.toml`,
  which it lists, one per line, as `added`, `changed`, or `deleted`: commit or discard them first;
- the configuration, the policy, or the content is invalid, which it reports as `whisper validate`
  does.

`--format json` prints `{"outcome":"built","commit":…,"schema_version":20,"posts":…,"pages":…,"custom":{"recipes":4},"terms":…,"addresses":…,"declared_redirects":…,"automatic_redirects":…,"components_not_shown":{"mistakes":0,"missing":0},"library_not_usable":[…],"seconds":…}`,
or `{"outcome":"refused"|"failed","reason":…,"message":…}`, with `changes` for uncommitted changes
and the `whisper validate` fields `format`, `valid`, and `files` for invalid content.

| Status | `whisper rebuild-index` |
| ------ | ----------------------- |
| 0 | The index was rebuilt. |
| 1 | The index could not be read or written. |
| 2 | Bad options. |
| 65 | Nothing checked out, an unfinished update, an unverified commit, uncommitted changes, or a damaged repository. |
| 66 | The site directory holds no repository. |
| 73 | The index folder cannot be created. |
| 75 | Another WhisperCMS process is rebuilding the index; wait for it to finish, and run the command again. |
| 78 | Invalid settings, `site.toml`, policy, or content. |

### `whisper content list [--at MOMENT] [--type KIND] [--format human|json]`

Lists every post, page, and item of a declared type in the index, with its status, its date in
the site's time zone, and whether visitors see it at a moment, then the next instant at which that changes
(docs/guide/content.md, Statuses and what visitors see). Posts come newest first, as administration lists
them; pages come depth first, each page's children by slug. Each declared type follows pages in a
section of its own, by slug, its items newest first if it is dated and depth first if it is
hierarchical. Each line ends with the item's address, written under the site's base address, or
`(no address)` for an item that has none yet, such as a draft without a date. `--type` lists one
kind only: `posts`, `pages`, or the slug of a declared type; any other is a bad option. It finds
the instance as `whisper validate` does.

`--at` takes a moment in UTC, as dates are stored, or in a form that is easier to type: a day (`2026-12-21`, its first
instant), a local date-time (`2026-12-21T09:00`) read in the site's time zone, or a date-time with
another offset (`2026-12-21T09:00:00+01:00`). Without `--at`, the moment is now. JSON gives every date
and moment in UTC.

```text
$ whisper content list --at 2026-12-21T08:00:00Z
at 2026-12-21T08:00:00+00:00 [Europe/London], commit 5b6c7d8e9f0a

posts
  hidden   scheduled  2026-12-21T09:00:00+00:00  -       2026/launch    https://example.com/2026/12/21/launch/
  visible  published  2026-12-17T00:00:00+00:00  sticky  2026/hello     https://example.com/2026/12/17/hello/
  hidden   private    2026-12-01T00:00:00+00:00  -       2026/internal  https://example.com/2026/12/01/internal/
  hidden   draft      -                          -       2026/notes     (no address)

pages
  visible  published  -                          about          https://example.com/about/
  hidden   draft      -                          about/team     https://example.com/about/team/

next change: 2026-12-21T09:00:00+00:00 [Europe/London]
```

It reads the index only, and refuses when the index was not built from the checked-out commit
with the site's time zone, types, taxonomies, and permalinks: run `whisper rebuild-index`, then
try again.

`--format json` prints `{"outcome":"listed","commit":…,"moment":…,"posts":[…],"pages":[…],"custom":{"recipes":[…]},"next_change":…}`,
each post `{"kind","path","status","date","sticky","visible","address"}`, with `address` `null`
when the item has none, each page the same without
`sticky`, and each item of a declared type as a post if its type is dated and as a page otherwise;
`moment` and `next_change` are UTC instants in RFC 3339, and `next_change` is `null` when nothing
is waiting. A refusal prints `{"outcome":"refused","reason":…,"message":…}`, where `reason` is
`no_repository`, `nothing_checked_out`, `no_index`, `stale_index`, `damaged_index`,
`other_program` (an index that another version of WhisperCMS built), `other_commit`, `other_time_zone`,
`other_configuration` (an index built with other taxonomies,
content types, fields, or permalinks than `site.toml` declares), or `unknown_kind`.

| Status | `whisper content list` |
| ------ | ---------------------- |
| 0 | The items were listed. |
| 1 | A file could not be read. |
| 2 | Bad options, including a moment that cannot be read or a kind the site does not have. |
| 65 | Nothing checked out, a damaged repository, or no index, or one that is stale, damaged, built by another version of WhisperCMS, or built from another commit, time zone, or configuration. |
| 66 | The site directory holds no repository. |
| 78 | Invalid settings or `site.toml`. |

### `whisper search <WORDS>... [--at MOMENT] [--type KIND]... [--limit NUMBER] [--format human|json]`

Shows what visitors find on the [search page](configuration.md#search) for these words at a moment, the best matches first, with
their addresses. `--at` takes a moment as `whisper content list` does, so an owner can see what a search will find once a
scheduled post appears. `--type` names a kind, also one that the site leaves out of its search page, and may be given several
times. `--limit` is the most results to show, from 1 to 100, and 20 without it.

<!-- example: search -->
```text
$ whisper search --at 2026-12-21T08:00:00Z the boats
at 2026-12-21T08:00:00+00:00 [UTC], commit 5b6c7d8e9f0a

2 results
    1  Wooden boats
       https://example.com/2026/12/17/wooden-boats/
    2  In the harbour
       https://example.com/2026/12/09/harbour/

not looked for, as they are very common or too many: the
```

Options come before the words. Quotes that belong to the search need quotes of the shell, and a search with a word to leave out
comes after `--`:

```sh
whisper search '"wooden boats"'
whisper search -- boats -harbour
```

It reads the index only, and refuses as `whisper content list` does. `--format json` prints
`{"outcome":"searched","commit","moment","total","items","ignored"}`, as the JSON Schema
[`docs/schemas/search.schema.json`](../schemas/search.schema.json) describes, each item
`{"kind","path","title","address","date","score"}`. Only the order of scores means something. A refusal has the reasons of
`whisper content list`, and `search_off` when the site turned searching off.

| Status | `whisper search` |
| ------ | ---------------- |
| 0 | The site was searched, also when nothing was found. |
| 2 | Bad options, including a moment that cannot be read or a kind the site does not have. |
| 65 | The site has no search, or as for `whisper content list`. |
| others | As for `whisper content list`. |

### `whisper content render <ITEM> [--at MOMENT] [--format human|json]`

Prints an item of the index as the safe HTML visitors get, its links leading to the present
addresses of the items they name (docs/guide/content.md, The body), and its [components](components.md) in their plain form. `ITEM` is the item's path under
`content/`, without `.md`. An item visitors do not see is printed too, so it can be checked before
it is published; but a link to an item they do not see at the moment is shown without a link, as
they would get it. `--at` and the instance are as for `whisper content list`.

```text
$ whisper content render pages/about
<h2 id="team">Team</h2>
<p>Write to <a href="/2026/12/17/hello/">us</a>.</p>
```

`--format json` prints `{"outcome":"rendered","commit","moment","item","html","outline"}`, as the
JSON Schema [`docs/schemas/content-render.schema.json`](../schemas/content-render.schema.json)
describes, `outline` holding each heading's `level`, `text`, and `anchor`, in order. A refusal is
that of `whisper content list`, with two more values of `reason`: `not_found`, when the site has no
such item, and `too_complex`, when its body is over a limit, which `whisper validate` reports.

| Status | `whisper content render` |
| ------ | ------------------------ |
| 0 | The item was printed. |
| 1 | A file could not be read. |
| 2 | Bad options, including a moment that cannot be read. |
| 65 | No such item, or one over a limit; nothing checked out, a damaged repository, or no index, or one that is stale, damaged, built by another version of WhisperCMS, or built from another commit, time zone, or configuration. |
| 66 | The site directory holds no repository. |
| 78 | Invalid settings or `site.toml`. |

### `whisper taxonomy list [--at MOMENT] [--format human|json]`

Lists every taxonomy in the index, `categories` and `tags` first, then the site's own by slug, and
each taxonomy's terms in path order, each below its parent. Each term shows its name, how many
items of each kind its taxonomy classifies hold it or a term below it, how many of those visitors
see at the moment, and
`undefined` when it is a flat taxonomy's term that no file defines (docs/guide/content.md, Taxonomies).
It takes the options of `whisper content list`.

```text
$ whisper taxonomy list --at 2026-12-21T08:00:00Z
moment: 2026-12-21T08:00:00+00:00 [Europe/London]

categories (Categories, hierarchical)
  guides     Guides     2 posts (1 visible)
    rust     Rust       1 post (1 visible)
  news       News       2 posts (0 visible)

tags (Tags)
  release    release    1 post (1 visible)  undefined

audience (Audience, posts and pages)
  beginners  beginners  0 posts (0 visible), 1 page (1 visible)  undefined

series (Series, hierarchical)
  (no terms)
```

It refuses as `whisper content list` does, including when the index was built with other taxonomy
declarations or another default category than `site.toml`'s: run `whisper rebuild-index`, then
try again.

`--format json` prints `{"outcome":"listed","commit":…,"moment":…,"taxonomies":[…]}`, each
taxonomy `{"slug","name","hierarchical","kinds","terms"}` and each term
`{"path","name","description","defined","posts","pages","visible_posts","visible_pages","custom"}`,
with `description` `null` when there is none and `custom` counting the items of each declared type
the taxonomy classifies, such as `{"recipes":{"total":3,"visible":3}}`. A refusal is that of
`whisper content list`.

| Status | `whisper taxonomy list` |
| ------ | ----------------------- |
| 0 | The terms were listed. |
| 1 | A file could not be read. |
| 2 | Bad options, including a moment that cannot be read. |
| 65 | Nothing checked out, a damaged repository, or no index, or one that is stale, damaged, built by another version of WhisperCMS, or built from another commit, time zone, or configuration. |
| 66 | The site directory holds no repository. |
| 78 | Invalid settings or `site.toml`. |

### `whisper type list [--format human|json]`

Lists posts, pages, then each content type `site.toml` declares, by slug: its name, whether its
items are dated, as posts are, or hierarchical, as pages are, how many items of it the index holds,
of any status, and its custom fields in the order `site.toml` declares them (docs/guide/configuration.md,
Custom fields). Each field shows its type, then `list`, `required`, `queryable`, and `searchable` when they
apply, its label and default when it has them, and its rules. It finds the instance as `whisper
validate` does, and has no `--at`: types do not change with the moment.

```text
$ whisper type list
posts  Posts  dated  12 items
  subtitle     text     max_length 200

pages  Pages  hierarchical  3 items
  (no fields)

recipes  Recipes  dated  4 items
  servings     integer  required  queryable  min 1  max 50
  cuisine      choice   queryable  default thai  values thai, french, mexican
  ingredients  text     list  queryable  searchable  max_count 100
```

It reads the index only, and refuses as `whisper content list` does.

`--format json` prints `{"outcome":"listed","commit":…,"types":[…]}`, as the JSON Schema
[`docs/schemas/content-types.schema.json`](../schemas/content-types.schema.json) describes: each type
`{"kind","name","hierarchical","items","fields"}` and each field
`{"name","label","type","list","required","queryable","searchable","default","rules"}`, with `default` `null`
when it has none and `rules` holding only the rules it declares. A refusal is that of
`whisper content list`.

| Status | `whisper type list` |
| ------ | ------------------- |
| 0 | The types were listed. |
| 1 | A file could not be read. |
| 2 | Bad options. |
| 65 | Nothing checked out, a damaged repository, or no index, or one that is stale, damaged, built by another version of WhisperCMS, or built from another commit, time zone, or configuration. |
| 66 | The site directory holds no repository. |
| 78 | Invalid settings or `site.toml`. |

## Extensions

What extensions and packages are, how to make and publish one, and every problem with what to do about it
are in [Extensions](extensions.md), how to write a plugin in [Write a plugin](extensions.md#write-a-plugin), and a theme in [Write a
theme](themes.md#write-a-theme).
With `--format json`, each command prints one document, as `docs/schemas/extension-report.schema.json`
describes, or `docs/schemas/extension-test.schema.json` for `whisper extension test`.

### `whisper extension install <FOLDER> [--replace] [--site REPOSITORY] [--format human|json]`

Checks the package in `FOLDER` completely, and puts it in the working copy of the site. Without `--site`, the
settings say which site, and `--settings` and `--site-dir` work as for `whisper validate`.

```text
$ whisper extension install gallery
installed acme/gallery 1.2.0, a plugin by acme, signed by SHA256:OFQ/ueQbrVt02DGMQdRjRubNIMqML7xSQLKEWcTyb24
in        /srv/site/repository/extensions/acme/gallery
It takes effect once it is committed and a server starts with that commit.
A signature says who made an extension, not that it is safe.
capabilities
  log  required  write lines to the site's log  not granted
To grant them, add this to policy/grants.toml and commit it:
  schema = 1
  kind = "grants"

  [grants."acme/gallery"]
  capabilities = ["log"]
```

The last part is there when the extension requests [capabilities](extensions.md#capabilities). What is not granted does
not keep it from being installed, and no command grants anything.

Nothing is committed, and nothing is changed when the package is refused. `--replace` puts another version in
the place of the installed one. When an install is interrupted, the next one first puts back what was there.

A [child theme](child-themes.md) is installed also when its parent is not there yet, or does not fit: the notice `parent-needed` says what is missing. A theme with which an installed child would no
longer work is refused with `child-does-not-fit`, each problem, and what to do; then nothing is written, and the status is 1.

### `whisper extension validate <FOLDER> [--site REPOSITORY] [--parent FOLDER] [--format human|json]`

Checks a package completely and reports every problem. With `--site`, it also checks whether the policy in that
working copy trusts the key that signed it, and shows what it grants of what the extension requests. Nothing of the
package is run.

```text
$ whisper extension validate gallery
acme/gallery 1.2.0, a plugin by acme
requires   host interface ^0.3; this version of WhisperCMS has 0.3.16
files      14, 1.3 MB
signed by  SHA256:OFQ/ueQbrVt02DGMQdRjRubNIMqML7xSQLKEWcTyb24
package    sha256:7b1912ea579f9ec27edb35d5c1a535076c6384e569778d9f645cacd638c26633
trust      not checked, like grants; name a site with --site
capabilities
  log  required  write lines to the site's log
events
  system.started  that the server is ready, and the commit it serves
```

The list `events` is there only when the plugin subscribes to any. It says what each event shows the plugin, and
the capability that it needs, if any. The lists `emits` and `listens to` have the [events of plugins](extensions.md#events-of-plugins) that the plugin
declares and those of others that it is told of, each with the names and types of its values. The list `endpoints` has the [endpoints](extensions.md#endpoints)
of a plugin, each with its methods, its full address where the site is known, and the proof that it needs, or that anybody can send messages to it:

```text
endpoints
  order-paid  POST https://example.com/_whisper/plugins/acme/shop/orders/{number}/paid
    The payment provider says that an order was paid.
    messages of up to 16384 bytes
    needs a signature of the form `stripe`, made with the secret `plugin.acme.shop.signing`
```

The list `services` has the [services](extensions.md#calling-services) that a plugin calls, each with what it is for, the secret of its key, and what the policy grants or lacks.

The list `settings` has the [settings](extensions.md#settings) that a site can give the extension, each with its type, its rules, and its default. With a site, it says where each has its value from in
every environment, never the value, and shows the lines for what is missing:

```text
settings
  currency (Currency): choice, one of `EUR`, `USD`; needed
    The currency of all prices.
    production: none
  days: integer, at least 1, at most 90; default 14
    production: default
  A site must give a value in settings/acme/shop/settings.toml, such as:
    schema = 1

    [settings]
    currency = "EUR"
  Everybody who can read the site's repository can read settings. Keep passwords and keys in the secrets store.
```

After it come the mistakes in the site's settings files for this extension. They do not keep it from being installed, but a server would not load it.

`whisper extension install --replace` also tells how endpoints, services, and settings changed, and warns of an endpoint that no longer needs a proof.

For a theme with [templates](templates.md), a line after `files` names their
language and how many there are, such as `templates  jinja, 12 templates`, and the JSON report lists their names. The list
`routes` has the [routes](themes.md#routes) that a theme answers.
A problem of a template is reported with its file, line, and column, and what to do, as every other problem is.

A [child theme](child-themes.md) is checked together with its parent, which is looked for [as every command does](#the-parent-of-a-child-theme). The report ends with what the child changes:

```text
acme/harbour 0.1.0, with its parent whispercms/default 0.1.4
  overrides templates/parts/footer.html
  adds      templates/category-news.html
parent     whispercms/default 0.1.4, the one that comes with whisper
```

### `whisper extension seal <FOLDER> [--format human|json]`

For publishers: checks a package that is not signed yet, writes the list of its files, `files.sha256`, and shows
the line that signs it. It never reads a private key. A signature that no longer fits is removed.

### The parent of a child theme

`extension new --parent`, `extension build`, `extension test`, `extension validate`, `theme parts`, `theme take`, and `theme render` need the parent of a [child theme](child-themes.md). They take the package folder that
`--parent` names; otherwise the theme that is installed in the site of `--site`, or of this machine's settings; otherwise the default theme, if that is the parent, which `whisper` has itself. The line `parent` says which one it is. When
there is none, the refusal's reason is `parent-not-found`, and the status is 66.

### Exit statuses of `install`, `validate`, and `seal`

| Status | Meaning |
| ------ | ------- |
| 0 | Done, or there was nothing to do. |
| 1 | An installed child theme does not fit the theme to install. Nothing is written. |
| 2 | Bad options, or the folder is inside the site's `extensions/`. |
| 65 | The package is refused, or another version is installed. |
| 66 | The folder, the site, or the parent of a child theme does not exist or cannot be read. |
| 73 | The list or the working copy cannot be written. |
| 75 | Another install is running. |
| 78 | The site's settings or policy are invalid. |

### `whisper extension new <FOLDER> --id PUBLISHER/NAME --language rust|assemblyscript [--kind plugin|theme] [--media] [--sdk SOURCE] [--format human|json]`

### `whisper extension new <FOLDER> --id PUBLISHER/NAME --parent PARENT [--site REPOSITORY] [--format human|json]`

For authors: writes the project of a new plugin, or of a theme with `--kind theme`, in `FOLDER`, which must not exist or must be empty. The plugin logs
the path of each request, and the project has a test file, a `README.md` with the next commands, and a
`.gitignore`; in Rust, also a test in Rust. [Start a project](extensions.md#start-a-project) describes it. A theme shows
every kind of page, in a light and a dark mode: [Write a theme](themes.md#start).

```text
$ whisper extension new hello --id acme/hello --language rust
wrote the plugin acme/hello, in Rust, in /home/ana/hello:
  Cargo.toml
  src/lib.rs
  tests/hello.toml
  tests/notice.toml
  tests/hello.rs
  README.md
  .gitignore
next:
  cd /home/ana/hello
  whisper extension build
  whisper extension test
  whisper extension seal package
  ssh-keygen -Y sign -f ~/.ssh/your-key -n whispercms-extension package/files.sha256
  whisper extension validate package
  whisper extension install package --site path/to/site
```

`--id` is the extension's identity, `publisher/name`. `--sdk` says where the project gets the SDK: a folder that
holds a checkout of WhisperCMS, or `git:<tag-or-commit>` of its repository. Without it, the project uses the
tag of this version of `whisper`, such as `git:v0.1.0`. Cargo or npm fetches the SDK when the project is first
built. All of the project is written, or nothing: when a file cannot be written, nothing of it is left.

With `--media`, the plugin [provides media](media.md#write-a-provider) instead of logging requests.

With `--parent` instead of `--language`, it is the project of a [child theme](child-themes.md), which has no code: a manifest, a test with a small site, a `README.md`, and a `.gitignore`. `PARENT` is a theme's package
folder, or its name if it is installed or is the default theme.

With `--format json`, the report's `outcome` is `written`, with the `folder`, `id`, `kind`, `language`, `parent`, and `files`. A
refusal's `reason` is `invalid-value`, `not-empty`, `cannot-write`, `parent-not-found`, `parent-not-a-theme`, or `parent-has-parent`.

| Status | Meaning |
| ------ | ------- |
| 0 | Written. |
| 2 | Bad options: an identity that is not `publisher/name`, an unknown language, `git:` without a tag or commit, or `--media` for a theme. |
| 73 | The folder is not empty, or the project cannot be written. Nothing is written. |

### `whisper extension build [PROJECT] [--out FOLDER] [--parent FOLDER] [--site REPOSITORY] [--format human|json]`

For authors: compiles the project of a plugin or a theme in `PROJECT`, the current folder without one, with `cargo` or with the
AssemblyScript compiler, and writes its package folder: `extension.toml` and `module.wasm` in `PROJECT/package`,
or in `--out`, with the `templates/` and `assets/` of a theme. In AssemblyScript, it also writes `assembly/settings.ts` for an extension with [settings](extensions.md#read-settings). The manifest comes from the project's settings and from what the module uses, as
[Build](extensions.md#build) and [The settings of a project](extensions.md#the-settings-of-a-project) describe.
The package is checked as every site will check it; it is not sealed or signed.

```text
$ whisper extension build
built /home/ana/hello/package
acme/hello 0.1.0, a plugin in rust
module     66882 bytes
capabilities
  log  required  write lines to the site's log
  observe-requests  required  receive the method, path, query, and some headers of each visitor request, and what other plugins tell about requests
events
  request.received  each visitor request: its method, path, query, and some of its headers  needs observe-requests

It is not sealed or signed. Seal it, sign its list of files as sealing shows, and check it:

  whisper extension seal /home/ana/hello/package
  whisper extension validate /home/ana/hello/package
```

A [child theme](child-themes.md) has nothing to compile: no other program runs, and the package is the project's `extension.toml`, `templates/`, and `assets/`, checked with [its parent](#the-parent-of-a-child-theme).

When the compiler stops, its output is shown as it gave it. A package folder that already holds other files than
a build writes is refused, but not for the temporary files of another build; a list of files and a signature that no longer fit are removed. A missing compiler is
named, with how to install it, such as Rust, its target `wasm32-unknown-unknown`, Node.js, or the project's
packages with `npm install`.

With `--format json`, the report's `outcome` is `built`, with the `package` folder, the `manifest`,
`module_bytes`, and `presentation_files`, the number of templates and assets. A refusal's `reason` is the code of the project's first problem, as for
[`whisper extension validate`](extensions.md#problems), or `not-found`, `unreadable`, `no-project`, `missing-tool`,
`compile-failed`, `refused`, `occupied`, or `io`.

| Status | Meaning |
| ------ | ------- |
| 0 | Built. |
| 2 | Bad options. |
| 65 | The project or its module is refused: the compiler stopped, the settings have problems, the folder has both or neither of `Cargo.toml` and `package.json`, an export is no event or route, a route is refused, the host would refuse the module, an event or an endpoint of a plugin is refused, or `optional` names something that the module does not use. |
| 66 | The project's folder does not exist or cannot be read. |
| 69 | A compiler is missing. |
| 73 | The package folder holds other files, or cannot be written. |

### `whisper extension test [PROJECT] [FILE...] [--package FOLDER] [--parent FOLDER] [--site REPOSITORY] [--format human|json]`

For authors: runs test files against the built package of the project in `PROJECT`, the current folder without
one, as a server would run it: the same sandbox, capabilities, budgets, and quarantine. No site, server, network,
or key is touched, and the package need not be signed. The package is `PROJECT/package`, or `--package`. Without
`FILE`, the tests are every `tests/*.toml` of the project, in the order of their names; `-` reads one from
standard input. [Test](extensions.md#test) describes test files.

```text
$ whisper extension test
tests/hello.toml
  ok    logs the path of each request
tests/notice.toml
  ok    shows a warning
  ok    tells an author what a notice can be
3 tests, 0 failed
```

For a theme, each step asks for an address of a small site, and the harness answers it as a server does:
[Test it](themes.md#test-it).

A failed test is marked `FAIL`, with each difference under it, named by its step and event:

```text
tests/hello.toml
  FAIL  logs the path of each request
        step 1 (request.received) lines: expected [info "/bye"], found [info "/hello"]
tests/notice.toml
  ok    shows a warning
  ok    tells an author what a notice can be
3 tests, 1 failed
```

Each test starts afresh, with its own grants, quarantine, and start. The lines that the plugin writes at
`warning` or `error` are also written to standard error, as a server writes them. A test file that is refused,
such as for an unknown key, is reported with its file, line, and column, and no test runs.

With `--format json`, the report's `outcome` is `passed` or `failed`, with `passed` and the results of each step of
each test in `files`. A refusal's `reason` is `not-built`, `no-tests`, `unreadable-test-file`, `invalid-test-file`, `invalid-site`,
`not-found`, `unreadable`, or the code of the package's first problem.

| Status | Meaning |
| ------ | ------- |
| 0 | Every test passed. |
| 1 | A test failed. |
| 2 | Bad options. |
| 65 | Nothing ran: the package is refused, a test file is refused or cannot be read, or the site of a theme's tests has problems. |
| 66 | Nothing ran: the project's folder or a test file does not exist, there is no built package, or there are no test files. |

### `whisper theme render <FOLDER> <TEMPLATE> [--context FILE] [--time-zone ZONE] [--parent FOLDER] [--site REPOSITORY] [--format human|json]`

For theme authors: renders the template `TEMPLATE` of the theme in `FOLDER`, such as `post` or `parts/nav`, and
prints the page. The folder need not be signed or installed; nothing is written, and the theme's module is not run.

```text
$ whisper theme render plain post --context context.toml --time-zone Europe/Lisbon
<!DOCTYPE html>
<html lang="en">
…
```

The context holds the values that the template shows: JSON, or TOML when the file's name ends in `.toml`. A value
written as `{"$html": "…"}` is HTML, cleaned as the body of a post is. Without `--context`, the template has no
values. A template of [XML](templates.md#xml-templates) is named with its ending, such as `feed.xml`. `--time-zone` is the zone that the `date` filter shows dates in, a name such as `Europe/Lisbon`; it is
`UTC` without one. [Templates](templates.md) describes the language and has a small theme to try.

When the theme's templates or the context have problems, every one is reported with its file, line, and column,
and nothing is rendered. When the rendering stops, its reason is reported with the template, line, and column
where it stopped: `too-large`, `too-much-work`, `wrong-kind`, or `no-template`. With `--format json`, it prints one
document, as `docs/schemas/theme-render.schema.json` describes.

| Status | Meaning |
| ------ | ------- |
| 0 | Rendered. |
| 1 | The theme or the context has problems, or the rendering stopped. |
| 2 | Bad options: an unknown time zone, or a name that is no template's. |
| 66 | The folder or the context file does not exist or cannot be read. |

### `whisper theme add [--site DIR] [--format human|json]`

Puts the [default theme](default-theme.md) in the working copy of a site, the current folder without `--site`: its files, the trust in its publisher,
what it may do, and the setting `site.theme`. It writes only what is missing, says what each file means and how to take it back, and commits
nothing. Run it again after an update of `whisper` to get a newer version of the theme.

It writes nothing at all when the theme's files in the site were changed, when they are of a newer version, or when the site trusts another key for
`whispercms`, and says so. A site that names another theme keeps it. With `--format json`, it prints one document, as
`docs/schemas/theme-add.schema.json` describes.

| Status | Meaning |
| ------ | ------- |
| 0 | Added, replaced, or there already. |
| 1 | Refused; nothing was written. |
| 2 | Bad options. |
| 66 | `DIR` is no working copy of a site. |
| 73 | A file cannot be written. What was there is as before. |
| 78 | The site's configuration or policy is invalid. |

### `whisper theme names <ADDRESS> [--site DIR] [--format human|json]`

For theme authors: prints the names of the templates that `ADDRESS` could be shown with, the most specific one first, and which of them the theme of
the site has. For a [child theme](child-themes.md), each that is there also says which of the two themes it is from. [Which template shows a page](themes.md#which-template-shows-a-page) has an example. Nothing need be committed, and nothing is
written. With `--format json`, it prints one document, as `docs/schemas/theme-names.schema.json` describes.

| Status | Meaning |
| ------ | ------- |
| 0 | Printed. |
| 2 | Bad options. |
| 65 | The site, or its theme, has problems. |
| 66 | `DIR` is no working copy of a site, or the theme is not there. |

### `whisper theme parts [PROJECT] [--parent FOLDER] [--site REPOSITORY] [--format human|json]`

For authors of [child themes](child-themes.md): lists every template, asset, and setting that a site is shown with, each `inherited` from the parent, `overridden` by the project in `PROJECT`, or `added` by it.

```text
$ whisper theme parts harbour
parent     whispercms/default 0.1.4, the one that comes with whisper
inherited  assets/mode.js
inherited  assets/site.css
…
overridden templates/parts/footer.html
```

### `whisper theme take <FILE>... [--project PROJECT] [--parent FOLDER] [--site REPOSITORY] [--format human|json]`

Copies files of the parent, such as `templates/parts/footer.html`, into the project of a child theme, where you change them. It takes all of them, or none.

With `--format json`, both print one document, as `docs/schemas/theme-parts.schema.json` describes. A refusal's `reason` is `already-there`, `not-in-parent`, `not-a-child`, `parent-not-found`,
`cannot-write`, or the code of a problem of either theme.

| Status | Meaning |
| ------ | ------- |
| 0 | Listed, or taken. |
| 1 | The project has such a file already, or the parent has none. Nothing is written. |
| 2 | Bad options. |
| 65 | The project is no child theme, or it or its parent has problems. |
| 66 | The project or the parent does not exist or cannot be read. |
| 73 | A file cannot be written. Nothing is left of the others. |

## Addresses

Every post, page, item of a declared type, term archive, date and author archive, and listing has
one public address, computed from `site.toml` (docs/guide/configuration.md, Permalinks).

### `whisper address resolve <ADDRESS> [--at MOMENT] [--format human|json]`

Tells what `ADDRESS` names for visitors at a moment, as the site will answer it: `found` when it
is written as its target's canonical address; `redirect` when a visitor is sent to another
address; or `not found`. A redirect is `canonical` when the address names the target but is written
otherwise, in other capitals, without its last `/`, or with other percent-encoding; `declared` when
`site.toml` redirects it; or `automatic` when what it named has another address now. It is
`permanent` unless a declared one on the way is not, and always leads straight to the last address. A hidden item, an archive or listing without a
visible item, a page beyond the last, and a malformed address are not found alike, so an address
tells nothing of what visitors cannot see. `ADDRESS` is a path or a full address under the site's
base address; a query and fragment are ignored. `--at` and the instance are as for
`whisper content list`.

```text
$ whisper address resolve /2026/12/17/Hello-World
redirect  canonical, permanent  post 2026/hello-world  https://example.com/2026/12/17/hello-world/

$ whisper address resolve /2026/12/17/hello/
redirect  automatic, permanent  post 2026/hello-world  https://example.com/2026/12/17/hello-world/

$ whisper address resolve /sale/
redirect  declared, temporary  https://shop.example.net/winter/

$ whisper address resolve /category/guides/page/2/
found  category guides, page 2  https://example.com/category/guides/page/2/

$ whisper address resolve /2026/12/
found  posts of December 2026  https://example.com/2026/12/

$ whisper address resolve /category/guides/feed/atom/
found  Atom feed of category guides  https://example.com/category/guides/feed/atom/

$ whisper address resolve /2027/01/01/draft/
not found
```

The targets are an item (`post 2026/hello`, `page about/team`, or a type's slug and the item's
path), a term archive (`category guides`, `tag release`, or a taxonomy's slug and the term's
path), a listing (`listing of posts`), the search page (`search`), a date archive (`posts of 17 December 2026`), and an author
archive (`posts by ana`); a numbered page adds `, page 2`. A feed is named with what it lists (`RSS feed of listing of posts`). It reads the index only, and refuses as
`whisper content list` does, except that a malformed address is answered `not found` without the
index being read.

`--format json` prints `{"outcome","commit","moment","target","page","address"}`, and for a
redirect `reason` and `permanent`, as the JSON Schema [`docs/schemas/address-resolution.schema.json`](../schemas/address-resolution.schema.json)
describes, with `outcome` `found`, `redirect`, or `not_found`, without `target`, `page`, and
`address` when it is `not_found`, and without `target` and `page` when a declared redirect leads
to an address that names nothing the site knows. `target` is `{"type":"item","kind","path"}`,
`{"type":"term","taxonomy","path"}`, `{"type":"listing","kind"}`,
`{"type":"search"}`, `{"type":"date","kind","year"}` with `month` and `day` when the archive has them, or
`{"type":"author","kind","name"}`. That of a feed is `{"type":"feed","format","of"}`, with `format` `rss` or `atom` and the
target that it lists in `of`. A refusal is that of `whisper content list`.

| Status | `whisper address resolve` |
| ------ | ------------------------- |
| 0 | The address was resolved: found, redirected, or not found. |
| 1 | A file could not be read. |
| 2 | Bad options, including a moment that cannot be read. |
| 65 | Nothing checked out, a damaged repository, or no index, or one that is stale, damaged, built by another version of WhisperCMS, or built from another commit, time zone, or configuration. |
| 66 | The site directory holds no repository. |
| 78 | Invalid settings or `site.toml`. |

### `whisper menu show [NAME] [--at MOMENT] [--format human|json]`

Shows the site's [menus](configuration.md#menus), or only the menu `NAME`, as visitors see them at a moment,
and tells why an entry is left out. `--at` and the instance are as for `whisper content list`.

```text
$ whisper menu show
moment: 2026-12-27T09:00:00+00:00 [UTC]

main (primary)
  Sea & Salt       /
  About            /about/
    The team       /about/team/
    - Our history  pages/history: left out, its date has not come; visitors see it from 2027-01-01T08:00:00Z on
  Boats            /category/boats/
```

The locations that the menu is assigned to are in brackets, and the regions with a [widget](widgets.md) that shows it, such as
`widget in sidebar`, with a note for each that the theme does not have.
A line with `-` is an entry that visitors do not see. Entries that plugins add are not shown, as they depend on
the page.

| Reason | Meaning |
| ------ | ------- |
| `missing` | The site has no such item or term. |
| `draft`, `private` | The item has this status. |
| `scheduled` | The date of the item has not come. |
| `parent-hidden` | Visitors do not see a page above the item. |
| `unlisted` | The type, or a tag that is defined nowhere, has nothing that visitors see; or the posts have no page of their own beside the front page. |
| `below-left-out` | The entry above it in the menu is left out. |
| `empty-heading` | It leads nowhere, and nothing below it is shown. |

`--format json` prints `{"outcome":"listed","commit","moment","menus"}`, as the JSON Schema
[`docs/schemas/menu-show.schema.json`](../schemas/menu-show.schema.json) describes. Refusals and exit statuses
are those of `whisper content list`, and also:

| Status | When |
| ------ | ---- |
| 1 | The site has no menu `NAME` (`unknown-menu`). |

### `whisper region show [NAME] [--at MOMENT] [--format human|json]`

Shows the [regions](configuration.md#widgets) of the site's theme and of `site.toml`, or only the region `NAME`, with their widgets as visitors see
them at a moment, and tells why a widget is left out. `--at` and the instance are as for `whisper content list`.

```text
$ whisper region show
moment: 2026-12-27T09:00:00+00:00 [UTC]

sidebar
  search           Search
  recent-posts     Recent posts: 5 items
  - tag-cloud      Tags: left out, there is nothing to list yet
  acme/shop:offers Offers: given for each page

footer (not in the theme)
  html (no title)
```

A line with `-` is a widget that visitors do not see. What a plugin gives depends on the page, so it is not shown.

| Reason | Meaning |
| ------ | ------- |
| `nothing-to-list` | Visitors see nothing that it could list. |
| `no-search` | The site has [no search](configuration.md#search). |
| `missing` | The term, the plugin, or the widget of a plugin that it names is not there. |
| `html` | Its HTML has something that content may not have, or an `id`, or nothing. |
| `empty-menu` | Visitors see no entry of its menu. |
| `not-loaded` | Its plugin has problems, which `whisper validate` tells. |
| `not-granted` | The policy does not grant its plugin `propose-responses`. |
| `discarded` | The theme refuses the widgets of plugins. |

`--format json` prints `{"outcome":"listed","commit","moment","regions"}`, as the JSON Schema
[`docs/schemas/region-show.schema.json`](../schemas/region-show.schema.json) describes. Refusals and exit statuses
are those of `whisper content list`, and also:

| Status | When |
| ------ | ---- |
| 1 | Neither the site nor its theme has a region `NAME` (`unknown-region`). |

### `whisper component list [NAME] [--site REPOSITORY] [--format human|json]`

Lists the [components](components.md) that the site's plugins offer to authors, each with its values, an example to copy, and how often content uses it.
It reads the files of the working copy, needs no index and no network, and changes nothing. It finds the instance as `whisper validate` does.

```text
$ whisper component list acme-hello-notice
acme-hello-notice  A notice that stands out from the text around it (acme/hello)
  kind             note or warning; "note" if left out: How much it matters

  <acme-hello-notice>

  Text

  </acme-hello-notice>

used 2 times in 2 files
  content/posts/soup.md:12:1
  content/patterns/letters.md:1:1
```

With `NAME`, it shows only that component, and each place where it is used. That also finds the uses of one whose plugin was removed.

`--format json` prints `{"outcome":"listed","components"}`, as the JSON Schema
[`docs/schemas/component-list.schema.json`](../schemas/component-list.schema.json) describes.

| Status | `whisper component list` |
| ------ | ------------------------ |
| 0 | Listed, also when there is none. |
| 1 | No plugin has the component `NAME`, and no content uses it (`unknown-component`); the nearest name is suggested. |
| 2 | Bad options. |
| 78 | Invalid settings, `site.toml`, policy, or content. |

### `whisper library list [--site REPOSITORY] [--format human|json]`

Lists the [libraries](media.md#media-with-a-service) that `site.toml` names, each with its plugin, the hosts that visitors load its media from, or why it cannot be used, and how many items use it.
It reads the files of the working copy, needs no index and no network, asks no service, and changes nothing. It finds the instance as `whisper validate` does.

```text
$ whisper library list
photos    acme/photocloud, from regatta.photocloud.example; used in 2 items
podcasts  acme/sound cannot be used: the policy does not grant it `serve-media`; used in 1 item
```

`--format json` prints `{"outcome":"listed","sources"}`, with each place where content uses one, as the JSON Schema
[`docs/schemas/library-list.schema.json`](../schemas/library-list.schema.json) describes.

| Status | `whisper library list` |
| ------ | ---------------------- |
| 0 | Listed, also when there is none, or one cannot be used. |
| 2 | Bad options. |
| 78 | Invalid settings, `site.toml`, policy, or content. |

### `whisper redirect list [--at MOMENT] [--format human|json]`

Lists every redirect of the site, in the order of their addresses: the ones `site.toml` declares
(docs/guide/configuration.md, Redirects) and the ones made because an address changed (docs/guide/content.md,
When an address changes). `--at` and the instance are as for `whisper content list`.

```text
$ whisper redirect list
/2026/12/17/hello/  automatic  permanent  https://example.com/2026/12/17/hello-world/  since 3f2a9c41d07e
/docs/v1/*          declared   permanent  https://example.com/docs/
/old-shop/          declared   permanent  https://example.com/shop/  (leads nowhere)
```

Each line shows the old address, with `*` when everything below it is redirected too; whether the
redirect is declared or automatic, permanent or temporary; where it leads at the moment, every
other redirect followed; and, for an automatic one, the commit since which the address no longer
names what it leads to. `(leads nowhere)` marks a declared redirect to an address of the site that
names nothing visitors see, and an automatic one whose item or archive they do not see. A redirect
to a file the site serves some other way is marked too, so a mark is not always a mistake. An
address that is both declared and the old address of an archive is listed once for each: the
archive's numbered pages still redirect by themselves.

`--format json` prints `{"outcome":"listed","commit","moment","redirects"}`, each redirect with
`from`, `reason`, `permanent`, `below`, `leads`, `to`, and `since`, as the JSON Schema
[`docs/schemas/redirect-list.schema.json`](../schemas/redirect-list.schema.json) describes. Refusals
and exit statuses are those of `whisper content list`.
