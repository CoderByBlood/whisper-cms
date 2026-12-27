//! The schemas of the policy files, as data (data-model.md "Policy files"). The reference tables
//! in docs/guide/policy.md list the same fields, which a test checks. `<name>` and `<id>` stand for keys
//! the owner chooses; `[]` for each entry of an array.

use crate::configuration::{Field, FieldKind};

/// Settings every policy file has.
pub const COMMON_SCHEMA: &[Field] = &[
    Field {
        name: "schema",
        kind: FieldKind::Integer,
        required: true,
        default: None,
        summary: "The schema version of this file.",
    },
    Field {
        name: "kind",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "What the file defines: `roles`, `identities`, `signers`, `publishers`, or `grants`.",
    },
];

/// A file of `kind = "roles"`.
pub const ROLES_SCHEMA: &[Field] = &[
    Field {
        name: "roles.<name>",
        kind: FieldKind::Table,
        required: true,
        default: None,
        summary: "A role; the file must define at least one.",
    },
    Field {
        name: "roles.<name>.description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What the role is for.",
    },
    Field {
        name: "roles.<name>.includes",
        kind: FieldKind::StringArray,
        required: false,
        default: Some("[]"),
        summary: "Roles whose grants this role also has.",
    },
    Field {
        name: "roles.<name>.grants",
        kind: FieldKind::TableArray,
        required: false,
        default: Some("[]"),
        summary: "The actions the role allows.",
    },
    Field {
        name: "roles.<name>.grants[].action",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The action allowed, from the action catalogue.",
    },
    Field {
        name: "roles.<name>.grants[].own",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Only items the acting identity owns; item actions only.",
    },
    Field {
        name: "roles.<name>.grants[].kinds",
        kind: FieldKind::StringArray,
        required: false,
        default: Some("any"),
        summary: "Only items of these kinds; item actions only.",
    },
    Field {
        name: "roles.<name>.grants[].statuses",
        kind: FieldKind::StringArray,
        required: false,
        default: Some("any"),
        summary: "Only items in these statuses; item actions only.",
    },
];

/// A file of `kind = "identities"`.
pub const IDENTITIES_SCHEMA: &[Field] = &[
    Field {
        name: "admins.<name>",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "An admin identity, `admin:<name>`.",
    },
    Field {
        name: "admins.<name>.name",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The admin's name as shown to people.",
    },
    Field {
        name: "admins.<name>.roles",
        kind: FieldKind::StringArray,
        required: true,
        default: None,
        summary: "The roles the admin holds.",
    },
    Field {
        name: "admins.<name>.disabled",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether the admin is denied everything.",
    },
    Field {
        name: "admins.<name>.keys",
        kind: FieldKind::StringArray,
        required: false,
        default: Some("[]"),
        summary: "The SSH public keys the admin signs commits with, one line each.",
    },
    Field {
        name: "systems.<name>",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "A system identity, `system:<name>`; `server` is the only one.",
    },
    Field {
        name: "systems.<name>.roles",
        kind: FieldKind::StringArray,
        required: true,
        default: None,
        summary: "The roles the system identity holds.",
    },
    Field {
        name: "extensions.<id>",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "An extension, `publisher/name`, or `\"*\"` for every extension.",
    },
    Field {
        name: "extensions.<id>.roles",
        kind: FieldKind::StringArray,
        required: true,
        default: None,
        summary: "The roles the extension holds.",
    },
];

/// A file of `kind = "signers"`.
pub const SIGNERS_SCHEMA: &[Field] = &[
    Field {
        name: "rules",
        kind: FieldKind::TableArray,
        required: true,
        default: None,
        summary: "Who may change which paths; the file must have at least one rule.",
    },
    Field {
        name: "rules[].paths",
        kind: FieldKind::StringArray,
        required: true,
        default: None,
        summary: "The paths, at least one; `*` matches any characters, also `/`.",
    },
    Field {
        name: "rules[].roles",
        kind: FieldKind::StringArray,
        required: false,
        default: Some("[]"),
        summary: "The roles whose holders may change them.",
    },
    Field {
        name: "rules[].admins",
        kind: FieldKind::StringArray,
        required: false,
        default: Some("[]"),
        summary: "The admins who may change them, whatever their roles.",
    },
];

/// A file of `kind = "publishers"`.
pub const PUBLISHERS_SCHEMA: &[Field] = &[
    Field {
        name: "publishers.<name>",
        kind: FieldKind::Table,
        required: true,
        default: None,
        summary: "A publisher whose extensions the site accepts; the file must name at least one.",
    },
    Field {
        name: "publishers.<name>.keys",
        kind: FieldKind::StringArray,
        required: true,
        default: None,
        summary: "The SSH public keys the publisher signs with, one line each, at least one.",
    },
];

/// A file of `kind = "grants"`.
pub const GRANTS_SCHEMA: &[Field] = &[
    Field {
        name: "grants.<id>",
        kind: FieldKind::Table,
        required: true,
        default: None,
        summary: "An extension, `publisher/name`; the file must name at least one.",
    },
    Field {
        name: "grants.<id>.capabilities",
        kind: FieldKind::StringArray,
        required: true,
        default: None,
        summary: "The capabilities that the site grants the extension, at least one.",
    },
    Field {
        name: "grants.<id>.scripts",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The addresses that its scripts may come from, 1 to 20; needed with `add-scripts`, and only with it.",
    },
    Field {
        name: "grants.<id>.media",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The hosts that its media may come from, 1 to 20; needed with `serve-media`, and only with it.",
    },
    Field {
        name: "grants.<id>.services",
        kind: FieldKind::StringOrTableArray,
        required: false,
        default: None,
        summary: "The services that it may call, 1 to 20, each a host or a table with the settings below; needed with `call-services`, and only with it.",
    },
    Field {
        name: "grants.<id>.services.host",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The service's host, with its port if that is not 443.",
    },
    Field {
        name: "grants.<id>.services.internal",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether the host may have addresses of the server's own network.",
    },
    Field {
        name: "grants.<id>.services.encrypted",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("true"),
        summary: "Whether calls are encrypted; `false` only with `internal`.",
    },
    Field {
        name: "grants.<id>.services.wait",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether the plugin's endpoints may wait for it; needs `wait-for-services`.",
    },
];
