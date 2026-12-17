# Data Model: Identities, Roles, and Policy Engine

Types are named as they appear in code. Domain types are built only through checked constructors,
whose errors (`InvalidValue`, extended) name the rule and never the rejected value.

## Domain types (`domain::policy`)

| Type | Rule | Notes |
|------|------|-------|
| `IdentityKind` | `Admin`, `System`, `Extension` | `as_str`: `admin`, `system`, `extension` |
| `IdentityName` | 1–64 characters: lowercase ASCII letters, digits, `-`, `_`, `.`; starts with a letter or digit | admin and system names |
| `ExtensionId` | `publisher/name`, each part an `IdentityName` | extension identities |
| `IdentityId` | `Admin(IdentityName)`, `System(SystemIdentity)`, `Extension(ExtensionId)`; `Display` and `parse` as `kind:name` | `admin:ana`, `system:server`, `extension:acme/seo` |
| `SystemIdentity` | fixed set: `Server` | later features add more |
| `DisplayName` | 1–200 characters, no control characters, no leading or trailing whitespace | admin display names |
| `RoleName` | same rule as `IdentityName` | `administrator`, `editor`, … |
| `Action` | closed enum, the catalogue in research R8 | `as_str`, `parse`, `ALL`, `description()`, `scope()` (`Item` or `Site`), `allowed_kinds()` |
| `ItemKind` | `post`, `page`, `media` | features 09, 13 extend; `media` is the item of `media.delete` (research R8) |
| `Status` | `draft`, `scheduled`, `published`, `private` | |
| `Condition` | `own: bool`, `kinds: BTreeSet<ItemKind>` (empty = any), `statuses: BTreeSet<Status>` (empty = any) | only on item actions |
| `Grant` | `action: Action`, `condition: Condition` | a condition on a site action is invalid |
| `Role` | `name`, `description: Option<DisplayName>`, `includes: BTreeSet<RoleName>`, `grants: Vec<Grant>` | |
| `AdminIdentity` | `name: IdentityName`, `display: DisplayName`, `roles: BTreeSet<RoleName>`, `disabled: bool` | |
| `Assignment` | identities of one kind and their roles: `systems: BTreeMap<SystemIdentity, BTreeSet<RoleName>>`, `extensions: BTreeMap<ExtensionSelector, BTreeSet<RoleName>>` | `ExtensionSelector` is `All` or `One(ExtensionId)` |
| `PolicySet` | roles, admins, assignments; constructor `PolicySet::new` checks: every included and assigned role exists, no cycle among roles, every grant reachable by an identity is allowed for that identity's kind (R5), at least one active admin may change policy | built only from valid parts |
| `PolicyFingerprint` | SHA-256 over the canonical encoding (research R9), `Display` as `sha256:<hex>` | the Cedar part is supplied as sorted canonical strings |
| `Resource` | `Site`, or `Item { kind: ItemKind, owner: IdentityId, status: Status }` | must match the action's scope |
| `Question` | `identity: IdentityId`, `action: Action`, `resource: Resource` | |
| `Reason` | `Granted { rule }`, `NotGranted`, `ForbiddenByPolicy { rule }`, `Forbidden` (constitution), `Disabled`, `UnknownIdentity`, `WrongResource` | `rule` is a `RuleId` |
| `RuleId` | a generated grant's `<source>#<role>:<action>[condition]`, such as `policy/roles.toml#author:content.publish[own,kinds=post]`; a Cedar policy's `@id`, or `policy/editors.cedar#2` | from `Role::rule(grant)`; content-based, so order does not change it (research R6) |
| `Decision` | `question`, `allowed: bool`, `reason: Reason`, `policy: PolicyFingerprint` | read through accessors; `allowed` is derived from the reason, so it is true only with `Granted` |

`InvalidValue` gains `NotAnIdentity`, `UnknownAction`, `UnknownSystemIdentity`,
`UnknownRole { role }`, `RoleCycle { roles }`, `ForbiddenGrant { action, kind }`,
`ConditionOnSiteAction`, `NoAdministrator`.

## Policy files (TOML)

### Common

| Setting | Type | Required | Rule |
|---------|------|----------|------|
| `schema` | integer | yes | `1` |
| `kind` | string | yes | `roles` or `identities`; later kinds are `unsupported-kind` |

### `kind = "roles"`

| Setting | Type | Required | Rule |
|---------|------|----------|------|
| `roles.<name>` | table | at least one | `<name>` is a `RoleName`; a name defined in two files is `duplicate-role` |
| `roles.<name>.description` | string | no | `DisplayName` |
| `roles.<name>.includes` | array of strings | no | each an existing role; no cycles |
| `roles.<name>.grants` | array of tables | no | each a grant |
| `…grants[i].action` | string | yes | an `Action` name; suggestion when misspelled |
| `…grants[i].own` | boolean | no, `false` | item actions only |
| `…grants[i].kinds` | array of strings | no, any | `ItemKind` names; item actions only |
| `…grants[i].statuses` | array of strings | no, any | `Status` names; item actions only |

### `kind = "identities"`

| Setting | Type | Required | Rule |
|---------|------|----------|------|
| `admins.<name>` | table | no | `<name>` is an `IdentityName`; defined twice is `duplicate-identity` |
| `admins.<name>.name` | string | yes | `DisplayName` |
| `admins.<name>.roles` | array of strings | yes | existing roles |
| `admins.<name>.disabled` | boolean | no, `false` | |
| `systems.<name>` | table | no | `<name>` is a `SystemIdentity` |
| `systems.<name>.roles` | array of strings | yes | existing roles, allowed for system identities |
| `extensions.<id>` | table | no | `<id>` is an `ExtensionId` or `"*"` |
| `extensions.<id>.roles` | array of strings | yes | existing roles granting only `proposal.submit` |

## New problem codes

`unknown-action`, `unknown-role`, `duplicate-role`, `duplicate-identity`, `role-cycle`,
`forbidden-grant`, `condition-on-site-action`, `no-administrator`, `unsupported-kind`,
`unexpected-file`, `cedar-syntax`, `cedar-invalid`. Existing codes (`unknown-setting`,
`missing-setting`, `wrong-type`, `invalid-value`, `unsupported-schema`, file-reading codes) are
reused.

## Load states

```text
policy/ listed ──► each file read ──► TOML files validated ──► PolicySet::new ──► engine.compile
   │ ReadError        │ ReadError        │ problems              │ problems          │ problems
   └──────────────────┴──────────────────┴───────────────────────┴───────────────────┴──► Invalid
                                                                                     └──► LoadedPolicy
```

All or nothing: any problem in any file makes the whole policy set invalid (FR-015).

## Decision flow (`authorize`)

1. Unknown identity → `UnknownIdentity`; disabled admin → `Disabled`.
2. Identity kind not in `action.allowed_kinds()` → `Forbidden`.
3. Resource does not match the action's scope → `WrongResource`.
4. Ask the engine: `permit` determining and no `forbid` → `Granted { rule }`; a `forbid`
   determining → `ForbiddenByPolicy { rule }`; nothing determining → `NotGranted`.
