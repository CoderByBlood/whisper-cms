# Identities, roles, and policy

Every privileged action in WhisperCMS is taken by an **identity** and allowed only by **policy**
(Principles V and IX). Policy lives in the site repository, in `policy/`, so every change to it is
versioned, signed, and reviewed like content (Principle X). Each decision names the identity, the
action, the rule that decided it, and the fingerprint of the policy in force.

`whisper init <DIR> --admin <NAME>` writes the default policy for a new site, and
`whisper policy validate` checks it (`whisper validate` checks it too, after the configuration).

## Where policy lives

```text
<repository>/
├── site.toml
└── policy/
    ├── roles.toml          roles and what they grant (kind = "roles")
    ├── identities.toml     admins, system identities, extensions, and their roles
    ├── signers.toml        who may sign changes to which paths (kind = "signers")
    ├── publishers.toml     optional: whose extensions the site accepts (kind = "publishers")
    └── *.cedar             optional Cedar policies, for rules the TOML cannot express
```

Every `*.toml` file in `policy/` is read, and each says what it holds with `kind`; roles,
identities, signer rules, and publishers may be split across several files. Every `*.cedar` file is read as Cedar policy. Any
other entry is a problem (`unexpected-file`), and so is a link: policy files must be regular files.
Each file must be UTF-8 without a byte-order mark and at most 1 MiB.

## Identities

| Kind | Identifier | Who |
| ---- | ---------- | --- |
| admin | `admin:<name>` | A person who administers or writes the site. |
| system | `system:<name>` | Part of WhisperCMS itself. `system:server` is the only one so far. |
| extension | `extension:<publisher>/<name>` | An installed extension. |

A name is 1 to 64 lowercase letters, digits, `-`, `_`, and `.`, starting with a letter or digit.
Display names (an admin's `name`) are shown to people only: they never appear in decisions, logs,
metrics, or traces.

Whatever any policy says, these rules always hold:

- an identity that is not in the policy is denied everything;
- a disabled admin is denied everything;
- an extension may only ever be allowed `proposal.submit`; a system identity only
  `proposal.record` and `proposal.apply`; and everything else only an admin;
- a policy must give at least one enabled admin `policy.change`, so it can always be changed.

## Actions

| Action | Kind | Acts on | Description |
| ------ | ---- | ------- | ----------- |
| `content.create` | admin | item | Create a post or page. |
| `content.edit` | admin | item | Edit a post or page. |
| `content.publish` | admin | item | Publish or schedule a post or page. |
| `content.unpublish` | admin | item | Withdraw a published post or page. |
| `content.delete` | admin | item | Delete a post or page. |
| `media.upload` | admin | site | Upload a media file. |
| `media.delete` | admin | item | Delete a media file. |
| `taxonomy.manage` | admin | site | Create, rename, and delete categories and tags. |
| `proposal.decide` | admin | site | Approve or reject a change proposal. |
| `configuration.change` | admin | site | Change the site configuration. |
| `extension.manage` | admin | site | Install, enable, disable, and remove extensions. |
| `identity.manage` | admin | site | Add, change, and disable identities. |
| `policy.change` | admin | site | Change roles and policies. |
| `repository.change` | admin | path | Sign commits that change a path of the site repository. |
| `proposal.submit` | extension | site | Submit a change proposal. |
| `proposal.record` | system | site | Record a change proposal in the operational store. |
| `proposal.apply` | system | site | Apply an approved change proposal to the site repository. |

An item action is about one item, which has a kind (`post`, `page`, or `media`), an owner (an
identity), and a status (`draft`, `scheduled`, `published`, or `private`). A grant of an item
action can be limited to items the acting identity owns, and to some kinds and statuses.

A path action is about one path of the site repository. `repository.change`, the only one, is never
granted in a role: it is granted by the rules of a [signers file](#signers-file).

## Roles

A role grants actions, and may include other roles, whose grants it then also has. A role's grants
are all it allows: nothing is allowed unless a grant allows it.

```toml
schema = 1
kind = "roles"

# Writes and edits their own draft posts, but cannot publish them.
[roles.contributor]
description = "Writes and edits their own draft posts, but cannot publish them."
includes = []
grants = [
  { action = "content.create", own = true, kinds = ["post"] },
  { action = "content.edit", own = true, kinds = ["post"], statuses = ["draft"] },
  { action = "content.delete", own = true, kinds = ["post"], statuses = ["draft"] },
]
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `schema` | integer | yes | — | The schema version of this file. |
| `kind` | string | yes | — | What the file defines: `roles`, `identities`, `signers`, `publishers`, or `grants`. |
| `roles.<name>` | table | yes | — | A role; the file must define at least one. |
| `roles.<name>.description` | string | no | — | What the role is for. |
| `roles.<name>.includes` | array of strings | no | `[]` | Roles whose grants this role also has. |
| `roles.<name>.grants` | array of tables | no | `[]` | The actions the role allows. |
| `roles.<name>.grants[].action` | string | yes | — | The action allowed, from the action catalogue. |
| `roles.<name>.grants[].own` | boolean | no | `false` | Only items the acting identity owns; item actions only. |
| `roles.<name>.grants[].kinds` | array of strings | no | `any` | Only items of these kinds; item actions only. |
| `roles.<name>.grants[].statuses` | array of strings | no | `any` | Only items in these statuses; item actions only. |

Roles may not include each other in a cycle, and a role that grants an action may only be given
to the kinds of identity the action allows.

### The default roles

`whisper init` writes four admin roles equivalent to WordPress's, and one role each for the
server and for extensions:

| Action | Contributor | Author | Editor | Administrator |
| ------ | ----------- | ------ | ------ | ------------- |
| `content.create` | own posts | own posts | posts and pages | posts and pages |
| `content.edit` | own draft posts | own posts | posts and pages | posts and pages |
| `content.publish` | — | own posts | posts and pages | posts and pages |
| `content.unpublish` | — | own posts | posts and pages | posts and pages |
| `content.delete` | own draft posts | own posts | posts and pages | posts and pages |
| `media.upload` | — | yes | yes | yes |
| `media.delete` | — | own media | any | any |
| `taxonomy.manage` | — | — | yes | yes |
| `proposal.decide` | — | — | yes | yes |
| `configuration.change` | — | — | — | yes |
| `extension.manage` | — | — | — | yes |
| `identity.manage` | — | — | — | yes |
| `policy.change` | — | — | — | yes |

Each role includes the one to its left. The `server` role grants `proposal.record` and
`proposal.apply`, and the `extension` role grants `proposal.submit`.

## Identities file

```toml
schema = 1
kind = "identities"

[admins.ana]
name = "Ana Lima"
roles = ["administrator"]
keys = ["ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI… ana@laptop"]

[systems.server]
roles = ["server"]

[extensions."*"]
roles = ["extension"]
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `schema` | integer | yes | — | The schema version of this file. |
| `kind` | string | yes | — | What the file defines: `roles`, `identities`, `signers`, `publishers`, or `grants`. |
| `admins.<name>` | table | no | — | An admin identity, `admin:<name>`. |
| `admins.<name>.name` | string | yes | — | The admin's name as shown to people. |
| `admins.<name>.roles` | array of strings | yes | — | The roles the admin holds. |
| `admins.<name>.disabled` | boolean | no | `false` | Whether the admin is denied everything. |
| `admins.<name>.keys` | array of strings | no | `[]` | The SSH public keys the admin signs commits with, one line each. |
| `systems.<name>` | table | no | — | A system identity, `system:<name>`; `server` is the only one. |
| `systems.<name>.roles` | array of strings | yes | — | The roles the system identity holds. |
| `extensions.<id>` | table | no | — | An extension, `publisher/name`, or `"*"` for every extension. |
| `extensions.<id>.roles` | array of strings | yes | — | The roles the extension holds. |

An extension holds the roles given to `"*"` and those given to it by name.

A key is one line of an OpenSSH public key file, such as `~/.ssh/id_ed25519.pub`. The accepted types
are `ssh-ed25519`, `sk-ssh-ed25519@openssh.com` (a security key), `ecdsa-sha2-nistp256`, and
`ecdsa-sha2-nistp384`; RSA keys are refused. The comment after the key is ignored. An admin may have
several keys, but no two admins may share one.

`extension.manage` is for the admin client of a later version. `whisper extension install` asks no policy
whether its user may install: it changes only files of a working copy, as any editor can. What counts is the
signed commit that brings the extension to a server, and the rules for `extensions/*` and `policy/*` in a signers
file decide who may sign it.

## Signers file

Every commit an instance takes must be signed by an admin whose key is in `identities.toml`, and that
admin must be allowed `repository.change` for every path the commit changes. The rules of signers
files grant it; a path no rule matches can be changed by no one.

```toml
schema = 1
kind = "signers"

# Administrators may change every path.
[[rules]]
paths = ["*"]
roles = ["administrator"]

# Editors, and Bo whatever their roles, may change content and media.
[[rules]]
paths = ["content/*", "media/*"]
roles = ["editor"]
admins = ["bo"]

# Cleo alone, besides administrators, may install extensions of publishers that the site trusts already.
[[rules]]
paths = ["extensions/*"]
admins = ["cleo"]
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `schema` | integer | yes | — | The schema version of this file. |
| `kind` | string | yes | — | What the file defines: `roles`, `identities`, `signers`, `publishers`, or `grants`. |
| `rules` | array of tables | yes | — | Who may change which paths; the file must have at least one rule. |
| `rules[].paths` | array of strings | yes | — | The paths, at least one; `*` matches any characters, also `/`. |
| `rules[].roles` | array of strings | no | `[]` | The roles whose holders may change them. |
| `rules[].admins` | array of strings | no | `[]` | The admins who may change them, whatever their roles. |

Paths are relative to the top of the repository, with `/` between names. A rule names at least one
role or admin, and is itself named `policy/<file>#rules[<n>]` in decisions, counting from 0. A holder
of a role that includes a named role is covered too.

A commit is judged by the policy of its first parent, never by its own, so nobody can give themselves
access: an administrator adds a new admin's key in one commit, and that admin's own commits are
accepted after it. A commit that leaves the site with an invalid policy is refused. Removing a key or
disabling an admin refuses their later commits and leaves earlier ones accepted. The first commit an
instance trusts is named in its [settings](configuration.md) as `trusted_commit`.

Anyone who may change `policy/*` can give themselves every other right, so grant it as carefully as
`policy.change`. Because merge commits are judged like any other, a merge made by a hosting service's
button is accepted only if an admin's SSH key signed it.

## Publishers file

A site accepts only extensions whose publisher it trusts ([extensions](extensions.md)). A new site
trusts one, the WhisperCMS project, for the [default theme](default-theme.md#whom-the-site-trusts-and-how-to-take-it-back):
`whisper init` and `whisper theme add` write its key to `policy/whispercms-publisher.toml`, and with
`--no-theme` the first does not. An administrator adds the key of any other publisher here before the first
install; no command does it for them.

```toml
schema = 1
kind = "publishers"

[publishers.acme]
keys = ["ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIC7pTlN1laDT6iFyPKIt8hD5lCF+l35ER6mNseZFEha0"]
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `schema` | integer | yes | — | The schema version of this file. |
| `kind` | string | yes | — | What the file defines: `roles`, `identities`, `signers`, `publishers`, or `grants`. |
| `publishers.<name>` | table | yes | — | A publisher whose extensions the site accepts; the file must name at least one. |
| `publishers.<name>.keys` | array of strings | yes | — | The SSH public keys the publisher signs with, one line each, at least one. |

The name is the one before the `/` in the names of the publisher's extensions. Get a key, or its
fingerprint, from a place you trust, such as the publisher's own website, and not from the package
that it signed. Keys have the same types as admins' keys, and one key belongs to at most one
publisher. Extensions are checked again at every start, and whenever a change of the policy comes into force. A
server that runs does not drop an extension by itself, though: if a removed key leaves one refused, the
change [is not in force](live-content.md#why-is-my-post-not-there) until a commit removes that extension too.

Releases of WhisperCMS before this kind of file was added refuse a policy that has one.

## Grants file

An extension can use a part of WhisperCMS only if it asks for that capability in its manifest and the
site grants it here ([extensions](extensions.md#capabilities)). [Components](components.md) for the text of posts need no
grant, as no code of a plugin runs for them. A new site grants
the default theme what it needs, in `policy/whispercms-grants.toml`, and nothing to anybody else. `whisper extension install` and `whisper extension validate`
show what an extension asks for, and the lines to add; no command adds them.

```toml
schema = 1
kind = "grants"

[grants."acme/gallery"]
capabilities = ["log"]
```

| Setting | Type | Required | Default | Meaning |
| ------- | ---- | -------- | ------- | ------- |
| `schema` | integer | yes | — | The schema version of this file. |
| `kind` | string | yes | — | What the file defines: `roles`, `identities`, `signers`, `publishers`, or `grants`. |
| `grants.<id>` | table | yes | — | An extension, `publisher/name`; the file must name at least one. |
| `grants.<id>.capabilities` | array of strings | yes | — | The capabilities that the site grants the extension, at least one. |
| `grants.<id>.scripts` | array of strings | no | — | The addresses that its scripts may come from, 1 to 20; needed with `add-scripts`, and only with it. |
| `grants.<id>.media` | array of strings | no | — | The hosts that its media may come from, 1 to 20; needed with `serve-media`, and only with it. |
| `grants.<id>.services` | array of strings or tables | no | — | The services that it may call, 1 to 20, each a host or a table with the settings below; needed with `call-services`, and only with it. |
| `grants.<id>.services.host` | string | yes | — | The service's host, with its port if that is not 443. |
| `grants.<id>.services.internal` | boolean | no | `false` | Whether the host may have addresses of the server's own network. |
| `grants.<id>.services.encrypted` | boolean | no | `true` | Whether calls are encrypted; `false` only with `internal`. |
| `grants.<id>.services.wait` | boolean | no | `false` | Whether the plugin's endpoints may wait for it; needs `wait-for-services`. |

An address in `scripts` is an `https://` one without a user name, a query, or a fragment. One that ends in `/`, such as `https://stats.example/js/`, permits
everything below it; any other permits only itself. Whoever controls such an address controls what your visitors see and can read what they enter on a page.

Two capabilities decide what plugins learn of your visitors. `observe-requests` lets a plugin receive the method, path, query, and some headers
of each visitor request, and what other plugins tell about requests. `emit-events` lets a plugin
send events to other plugins, which can tell them about visitors' requests. What a plugin emits while a visitor's request is handled reaches only plugins that have `observe-requests`, so no plugin can pass on what
you did not permit the other to see ([events of plugins](extensions.md#who-is-told-and-when)).

`serve-endpoints` lets a plugin answer at addresses of its own, to which anybody on the internet can send messages. Before you grant it, see in what
`whisper extension install` lists which addresses these are, and which of them need a proof of who sent a message
([endpoints](extensions.md#endpoints)). Without the grant, none of them is there.

`call-services` lets a plugin send messages to the services in `services`, and to no others. What it learns, it can send there: if it also has `observe-requests` or
endpoints, or hears events of other plugins, that includes what these tell of your visitors. `whisper extension install` shows each service with what the plugin
says it is for, the key it needs, and the line that grants it. Grant only services that you trust with this. `wait-for-services` lets its endpoints make a caller wait, for at most 3 seconds, until a
service with `wait = true` has answered; pages never wait. `internal = true` lets the plugin reach a machine in your own network, so give it only to a service that is meant to be there
([calling services](extensions.md#calling-services)).

`serve-media` lets visitors load [media](media.md#media-with-a-service) from the hosts in `media`, and from no others. Each of these hosts learns the network
addresses of your visitors, and often which page they read. No code of the plugin runs for that.

`read-content` lets a theme or a plugin read all that you published, and nothing that visitors cannot see. A plugin that also has `call-services` or `serve-endpoints` can
pass it on, all at once.

`guide-crawlers` lets a theme or a plugin decide what search engines find: it can leave addresses out of the [sitemap](discovery.md), add addresses to it, and tell crawlers what not to
read. It cannot shut out all crawlers.

`read-settings` lets an extension read the [settings](extensions.md#settings) that you give it in `settings/<publisher>/<name>/`, and nothing else. An extension that
needs them is not loaded without the grant.

Every extension is named by its full name. There are no grants for all extensions or for all of one
publisher, so installing another extension never gives it anything. A running server takes up a changed grant [by
itself](live-content.md#what-comes-into-force-by-itself). Taking away a right that an extension needs, or a publisher, always
takes effect: the extension is not loaded any more, and without its theme a site has the built-in pages. Grants say what an extension can reach, and an extension's roles say what it may do
there.

Releases of WhisperCMS before this kind of file was added refuse a policy that has one.

## Cedar policies

Roles and signer rules cover most needs. For rules they cannot express, such as forbidding something whatever any
role grants, add `*.cedar` files to `policy/`. WhisperCMS evaluates every question with
[Cedar](https://www.cedarpolicy.com/): the roles and signer rules are translated into Cedar `permit`
policies, and the Cedar files are evaluated with them. A `forbid` that applies always wins over any `permit`.

```cedar
// Pages are never deleted, whatever a role grants.
@id("no-page-deletes")
forbid(principal, action == Whisper::Action::"content.delete", resource)
when { context.item.kind == "page" };

// Only Ana changes the policy, whatever a signers file grants.
@id("ana-alone-changes-policy")
forbid(principal, action == Whisper::Action::"repository.change", resource)
when { context.path like "policy/*" && principal.id != "admin:ana" };
```

Each policy is named by its `@id` annotation, or else as `policy/<file>.cedar#<n>` for the n-th
policy of its file; names must differ. Policies are checked against this schema in Cedar's strict
mode:

```cedar
namespace Whisper {
  entity Role in [Role];
  entity Admin in [Role] { id: String };
  entity System in [Role] { id: String };
  entity Extension in [Role] { id: String };
  entity Site;
  type Item = { kind: String, owner: String, status: String };
  action "content.edit" appliesTo { principal: [Admin], resource: [Site], context: { item: Item } };
  action "media.upload" appliesTo { principal: [Admin], resource: [Site], context: {} };
  action "repository.change" appliesTo { principal: [Admin], resource: [Site], context: { path: String } };
  // … one action per entry of the action catalogue, each for the kinds it allows.
}
```

- A role is `Whisper::Role::"<name>"`, and an identity is a member of the roles it holds and,
  through them, of the roles they include.
- An identity's `id` is its identifier, such as `"admin:ana"`; an item's `owner` is one too, so
  `context.item.owner == principal.id` means "the acting identity owns the item".
- The only resource is `Whisper::Site::"site"`.
- Cedar's extension functions (`ip`, `decimal`, `datetime`, `duration`) are not available.
- A `permit` for extension or system identities of an action they may never be allowed is
  refused, as it is in a role.

## The policy fingerprint

`whisper validate` and `whisper policy validate` print the policy fingerprint,
`sha256:<64 hex digits>`. It depends only on the rules: comments, formatting, and the order of
files, roles, grants, and identities never change it, and any change to a rule does. Every decision
names the fingerprint of the policy that made it.

## Problems

Problems are reported like configuration problems ([configuration](configuration.md#problems)),
with these codes as well:

| Code | Meaning |
| ---- | ------- |
| `unsupported-kind` | A policy file's `kind` is not `roles`, `identities`, `signers`, `publishers`, or `grants`. |
| `unexpected-file` | An entry in `policy/` that is not a `*.toml` or `*.cedar` file. |
| `unknown-action` | A grant names an action that is not in the catalogue; a close name is suggested. |
| `unknown-role` | A role is included or given but not defined; a close name is suggested. |
| `duplicate-role` | Two roles have the same name. |
| `duplicate-identity` | An identity or a publisher is defined twice. |
| `duplicate-key` | Two publishers have the same key, so a signature would not name one of them. |
| `role-cycle` | Roles include each other in a cycle. |
| `forbidden-grant` | A role is given to a kind of identity that may never be allowed one of its actions. |
| `condition-on-site-action` | `own`, `kinds`, or `statuses` limit a grant of an action that is not about an item. |
| `no-administrator` | No enabled admin may perform `policy.change`. |
| `cedar-syntax` | A Cedar file is not valid Cedar. |
| `cedar-invalid` | A Cedar policy does not fit the schema, uses an extension function, shares a name, or permits what the constitution forbids. |
