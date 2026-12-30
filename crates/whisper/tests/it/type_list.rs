//! Process tests of `whisper type list` (specs/013-custom-content-types/contracts/whisper-cli.md;
//! US5, SC-005).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::indexed::{present, present_folder};
use crate::process;
use crate::site_repository;

use std::process::Output;

use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexRebuild, IndexStore};
use domain::configuration::TimeZoneName;
use domain::repository::CommitId;
use serde_json::Value;

use process::text;
use site_repository::{ONE, Site, assert_status, site_toml};

const TYPES: &str = "\n[types.recipes]\nname = \"Recipes\"\n\n[types.docs]\nname = \"Docs\"\nhierarchical = true\n\n\
    [fields.posts.subtitle]\ntype = \"text\"\nmax_length = 200\n\n\
    [fields.recipes.servings]\ntype = \"integer\"\nrequired = true\nqueryable = true\nmin = 1\nmax = 50\n\n\
    [fields.recipes.cuisine]\ntype = \"choice\"\nqueryable = true\nvalues = [\"thai\", \"french\", \"mexican\"]\ndefault = \"thai\"\n\n\
    [fields.recipes.ingredients]\ntype = \"text\"\nlist = true\nqueryable = true\nmax_count = 100\ndefault = [\"salt\", \"water\"]\n\n\
    [fields.recipes.rating]\ntype = \"decimal\"\nmin = 0.5\n\n\
    [fields.recipes.cooked_on]\ntype = \"date\"\nmin = 2020-01-01T00:00:00Z\n\n\
    [fields.recipes.vegan]\ntype = \"boolean\"\ndefault = false\n\n\
    [fields.recipes.related]\ntype = \"reference\"\nlist = true\nkinds = [\"recipes\"]\n\n\
    [fields.recipes.notes]\ntype = \"long_text\"\nlabel = \"Kitchen notes\"\nmin_length = 2\n";
const HELLO: &[u8] = b"+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\n[fields]\nsubtitle = \"First\"\n+++\n";
const SOUP: &[u8] = b"+++\ntitle = \"Soup\"\nauthor = \"ana\"\ndate = 2026-12-10T00:00:00Z\n[fields]\nservings = 4\ningredients = [\"salt\"]\n+++\n";
const STEW: &[u8] =
    b"---\ntitle: Stew\nauthor: ana\ndate: 2026-12-12T00:00:00Z\nfields:\n  servings: 2\n---\n";
const INTRO: &[u8] = b"---\ntitle: Intro\nauthor: ana\n---\n";

/// A site declaring `recipes` and `docs` and fields for posts and recipes, with a post, two
/// recipes, and a doc, pulled and indexed.
fn typed() -> Site {
    let site = Site::new(ONE);
    let toml = site_toml(ONE) + TYPES;
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/2026/hello.md", HELLO),
            ("content/recipes/2026/soup.md", SOUP),
            ("content/recipes/2026/stew.md", STEW),
            ("content/docs/intro.md", INTRO),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    site
}

fn list(site: &Site, args: &[&str]) -> Output {
    let mut all = vec!["type", "list"];
    all.extend(args);
    site.whisper(&all, &[], None)
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn every_type_is_listed_with_its_fields_and_its_items() {
    let site = typed();
    let output = list(&site, &[]);
    assert_status(&output, 0);
    let expected = "posts  Posts  dated  1 item\n\
         \x20 subtitle     text       max_length 200\n\
         \n\
         pages  Pages  hierarchical  0 items\n\
         \x20 (no fields)\n\
         \n\
         docs  Docs  hierarchical  1 item\n\
         \x20 (no fields)\n\
         \n\
         recipes  Recipes  dated  2 items\n\
         \x20 servings     integer    required  queryable  min 1  max 50\n\
         \x20 cuisine      choice     queryable  default thai  values thai, french, mexican\n\
         \x20 ingredients  text       list  queryable  default salt, water  max_count 100\n\
         \x20 rating       decimal    min 0.5\n\
         \x20 cooked_on    date       min 2020-01-01T00:00:00Z\n\
         \x20 vegan        boolean    default false\n\
         \x20 related      reference  list  kinds recipes\n\
         \x20 notes        long_text  label Kitchen notes  min_length 2\n";
    assert_eq!(text(&output.stdout), expected);
}

#[test]
fn the_json_listing_follows_its_schema() {
    let site = typed();
    let output = list(&site, &["--format", "json"]);
    assert_status(&output, 0);
    let report = json(&output);
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../docs/schemas/content-types.schema.json"
    ))
    .unwrap();
    conforms(&schema, &schema, &report, "$");
    assert_eq!(report["commit"], site.head("main").as_str());
    let kinds: Vec<&str> = report["types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|listed| listed["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["posts", "pages", "docs", "recipes"]);
    let recipes = &report["types"][3];
    assert_eq!(recipes["name"], "Recipes");
    assert_eq!(recipes["hierarchical"], false);
    assert_eq!(recipes["items"], 2);
    let fields = recipes["fields"].as_array().unwrap();
    assert_eq!(
        fields[0],
        serde_json::json!({"name": "servings", "label": "servings", "type": "integer",
            "list": false, "required": true, "queryable": true, "searchable": false, "default": null,
            "rules": {"min": 1, "max": 50}})
    );
    let field = |name: &str| fields.iter().find(|field| field["name"] == name).unwrap();
    assert_eq!(field("cuisine")["default"], "thai");
    assert_eq!(
        field("cuisine")["rules"],
        serde_json::json!({"values": ["thai", "french", "mexican"]})
    );
    assert_eq!(field("ingredients")["list"], true);
    assert_eq!(
        field("ingredients")["default"],
        serde_json::json!(["salt", "water"])
    );
    assert_eq!(
        field("ingredients")["rules"],
        serde_json::json!({"max_count": 100})
    );
    assert_eq!(field("rating")["rules"], serde_json::json!({"min": 0.5}));
    assert_eq!(
        field("cooked_on")["rules"],
        serde_json::json!({"min": "2020-01-01T00:00:00Z"})
    );
    assert_eq!(field("vegan")["default"], false);
    assert_eq!(
        field("related")["rules"],
        serde_json::json!({"kinds": ["recipes"]})
    );
    assert_eq!(field("notes")["label"], "Kitchen notes");
    assert_eq!(
        field("notes")["rules"],
        serde_json::json!({"min_length": 2})
    );
    assert_eq!(report["types"][1]["fields"], serde_json::json!([]));
}

/// The JSON refusal of `output`, after checking its exit status.
fn refused(output: &Output, status: i32, reason: &str) {
    assert_status(output, status);
    let report = json(output);
    let field = |name: &str| report.get(name).and_then(Value::as_str);
    assert_eq!(field("outcome"), Some("refused"));
    assert_eq!(field("reason"), Some(reason));
    assert!(field("message").is_some());
}

#[test]
fn an_index_that_does_not_match_the_site_is_refused_with_65() {
    let site = typed();
    // An index of this commit and time zone built without the declared types.
    {
        let index = present(&site);
        let rebuild = index
            .rebuild(&domain::content::ContentTypes::default())
            .unwrap();
        rebuild
            .commit(&IndexBuild {
                schema_version: INDEX_SCHEMA_VERSION,
                program: application::index::PROGRAM.to_owned(),
                commit: CommitId::parse(&site.head("main")).unwrap(),
                zone: TimeZoneName::parse("UTC").unwrap(),
                posts: 0,
                pages: 0,
                taxonomies: domain::content::Taxonomies::default(),
                types: domain::content::ContentTypes::default(),
                custom: std::collections::BTreeMap::new(),
                permalinks: domain::address::Permalinks::default(),
                redirects: testkit::content::default_redirects()
                    .digest(testkit::content::sample_base()),
                html: domain::html::PermittedHtml::built_in().digest(),
                components: domain::component::Components::NONE.digest(),
                library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
                authors: domain::configuration::Fingerprint::of(b"ana"),
                from_library: std::collections::BTreeMap::new(),
                not_shown: application::index::UsesNotShown::default(),
                language: None,
                former_page_bases: Vec::new(),
                line: 1,
                digest: domain::configuration::Fingerprint::of(b"index"),
            })
            .unwrap();
    }
    refused(
        &list(&site, &["--format", "json"]),
        65,
        "other_configuration",
    );
    let output = list(&site, &[]);
    assert_status(&output, 65);
    assert!(
        text(&output.stderr)
            .starts_with("error: the content index was built with another configuration"),
        "{}",
        text(&output.stderr)
    );
    // A field's rule changed, committed and pulled but not indexed.
    let toml = site_toml(ONE) + &TYPES.replace("max_length = 200\n", "max_length = 100\n");
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    refused(&list(&site, &["--format", "json"]), 65, "other_commit");
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    assert_status(&list(&site, &[]), 0);
}

#[test]
fn an_index_is_read_while_it_is_rebuilt_and_a_missing_one_is_refused() {
    let site = typed();
    {
        let held = present(&site);
        let _rebuild = held
            .rebuild(&domain::content::ContentTypes::default())
            .unwrap();
        assert_status(&list(&site, &["--format", "json"]), 0);
    }
    std::fs::remove_file(present_folder(&site).join("meta.json")).unwrap();
    refused(&list(&site, &["--format", "json"]), 65, "no_index");
}

#[test]
fn bad_options_settings_or_repositories_are_refused() {
    let site = typed();
    // `type list` lists the index's types, which do not change with the moment: it has no `--at`.
    assert_status(&list(&site, &["--at", "2026-12-21"]), 2);
    assert_status(&list(&site, &["--format", "yaml"]), 2);
    // A `site.toml` declaring a reserved type, in the working copy.
    let toml = site_toml(ONE) + TYPES + "\n[types.taxonomies]\nname = \"Terms\"\n";
    let file = site.repository().join("site.toml");
    let committed = std::fs::read(&file).unwrap();
    std::fs::write(&file, toml).unwrap();
    let output = list(&site, &[]);
    assert_status(&output, 78);
    assert!(
        text(&output.stderr).contains("reserved-name"),
        "{}",
        text(&output.stderr)
    );
    refused(&list(&site, &["--format", "json"]), 78, "invalid");
    std::fs::write(&file, committed).unwrap();
    assert_status(&list(&site, &[]), 0);
    site.settings(&site.origin.display().to_string(), "unknown_setting = 1");
    refused(&list(&site, &["--format", "json"]), 78, "invalid");
    let bare = Site::new(ONE);
    std::fs::create_dir_all(bare.repository()).unwrap();
    std::fs::write(bare.repository().join("site.toml"), site_toml(ONE)).unwrap();
    refused(&list(&bare, &["--format", "json"]), 66, "no_repository");
}

/// Checks `value`, at `at`, against the keywords of `schema` that docs/schemas uses: `$ref`,
/// `type`, `const`, `enum`, `required`, `properties`, `additionalProperties`, `items`, and
/// `minimum`.
pub(crate) fn conforms(root: &Value, schema: &Value, value: &Value, at: &str) {
    if let Some(reference) = schema["$ref"].as_str() {
        let name = reference.strip_prefix("#/$defs/").unwrap();
        return conforms(root, root["$defs"].get(name).unwrap(), value, at);
    }
    if let Some(types) = schema.get("type") {
        let types: Vec<&str> = types.as_array().map_or_else(
            || vec![types.as_str().unwrap()],
            |types| types.iter().map(|t| t.as_str().unwrap()).collect(),
        );
        assert!(
            types.iter().any(|name| is_type(value, name)),
            "{at}: {value} is not of type {types:?}"
        );
    }
    if let Some(constant) = schema.get("const") {
        assert_eq!(value, constant, "{at}");
    }
    if let Some(values) = schema["enum"].as_array() {
        assert!(values.contains(value), "{at}: {value} not in {values:?}");
    }
    // Of numbers only: `null` may be permitted beside them, and `type` tells what is.
    if let (Some(minimum), Some(number)) = (schema["minimum"].as_f64(), value.as_f64()) {
        assert!(number >= minimum, "{at}: {value} < {minimum}");
    }
    if let Some(object) = value.as_object() {
        for name in schema["required"].as_array().into_iter().flatten() {
            assert!(
                object.contains_key(name.as_str().unwrap()),
                "{at}: no {name}"
            );
        }
        for (name, field) in object {
            let property = schema["properties"].get(name).unwrap_or(&Value::Null);
            assert!(
                !property.is_null() || schema["additionalProperties"] != false,
                "{at}: {name} is not in the schema"
            );
            if !property.is_null() {
                conforms(root, property, field, &format!("{at}.{name}"));
            }
        }
    }
    if let (Some(values), Some(items)) = (value.as_array(), schema.get("items")) {
        for (index, item) in values.iter().enumerate() {
            conforms(root, items, item, &format!("{at}[{index}]"));
        }
    }
}

/// Whether `value` is of the JSON Schema type `name`.
fn is_type(value: &Value, name: &str) -> bool {
    match name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        _ => value.is_null(),
    }
}
