//! Building `AssemblyScript` projects with the project's own compiler and Binaryen
//! (specs/024-extension-sdk research R5, R6, R11).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use adapter_toolchain::Compilers;
use application::extensions::{Toolchain, ToolchainError};
use domain::extension::EventName;
use domain::extension::project::{Built, Language};

use crate::support::{decides_about_the_sitemap, fixture, host_functions, scratch, shape, write};

fn compile(project: &Path) -> Result<Built, ToolchainError> {
    Compilers::new().compile(project, Language::AssemblyScript)
}

/// What the build said, when it did not build.
fn said(result: Result<Built, ToolchainError>) -> String {
    result.map_or_else(
        |error| error.to_string(),
        |built| format!("built {:?}", built.handled),
    )
}

fn system_temp() -> Result<tempfile::TempDir, String> {
    tempfile::tempdir().map_err(|error| error.to_string())
}

#[test]
fn settings_come_from_package_json() -> Result<(), String> {
    let compilers = Compilers::new();
    let optional = compilers
        .settings(
            &fixture("assemblyscript", "optional"),
            Language::AssemblyScript,
        )
        .map_err(|error| error.to_string())?;
    assert_eq!(optional.optional, ["log"]);
    assert_eq!(optional.name.as_deref(), Some("Optional"));
    let root = system_temp()?;
    write(root.path(), &[("package.json", "{\"version\": ")])?;
    let broken = compilers.settings(root.path(), Language::AssemblyScript);
    let reason = broken
        .err()
        .map_or_else(String::new, |error| error.to_string());
    assert!(reason.contains("is not JSON"), "{reason}");
    Ok(())
}

#[test]
fn a_plugin_compiles_through_the_generated_entry_without_a_start() -> Result<(), ToolchainError> {
    let project = fixture("assemblyscript", "two");
    let built = compile(&project)?;
    assert_eq!(
        built.handled,
        BTreeSet::from([EventName::RequestReceived, EventName::SystemStarted])
    );
    assert_eq!(built.host_interface.to_string(), "^0.3");
    let (imports, exports, start) = shape(&built.module);
    assert_eq!(imports, host_functions());
    assert_eq!(exports, ["memory", "whispercms_event"]);
    assert!(!start);
    let entry = fs::read_to_string(project.join("target/whispercms/entry.ts")).unwrap_or_default();
    assert!(
        entry.contains("handlers.systemStarted = plugin.systemStarted;"),
        "{entry}"
    );
    let again = compile(&project)?;
    assert_eq!(
        again.module, built.module,
        "the same project gives the same module"
    );
    let start = compile(&fixture("assemblyscript", "start"))?;
    assert_eq!(shape(&start.module).1, ["memory", "whispercms_start"]);
    let none = compile(&fixture("assemblyscript", "none"))?;
    assert_eq!(
        (none.handled, shape(&none.module).1),
        (BTreeSet::new(), vec!["memory".to_owned()])
    );
    Ok(())
}

/// specs/038-sitemaps-discovery contracts/sdk.md: only a module with these handlers can answer about the sitemap.
#[test]
fn plugins_and_themes_decide_about_the_sitemap() -> Result<(), ToolchainError> {
    decides_about_the_sitemap("assemblyscript", compile)
}

#[test]
fn mistakes_are_refused_naming_them() {
    let unknown = said(compile(&fixture("assemblyscript", "broken-unknown-event")));
    assert!(
        unknown.starts_with("`assembly/index.ts` exports `requestRecieved`, which is not an event; the events are `requestReceived`, `contentResolved`,"),
        "{unknown}"
    );
    let top = said(compile(&fixture("assemblyscript", "top-level")));
    assert_eq!(
        top,
        "top-level code must not call the host; move it into a handler or `start`"
    );
    let wrong = said(compile(&fixture("assemblyscript", "broken-wrong-data")));
    assert!(
        wrong.contains("TS2322") && wrong.contains("plugin.requestReceived"),
        "{wrong}"
    );
    let twice = said(compile(&fixture("assemblyscript", "broken-twice")));
    assert!(
        twice.contains("TS2300") && twice.contains("requestReceived"),
        "{twice}"
    );
}

/// specs/036-content-components contracts/sdk.md: a form may be a list of lines, and values keep their order.
#[test]
fn components_come_from_package_json() -> Result<(), String> {
    let root = scratch()?;
    let read = |components: &str| -> Result<_, String> {
        let package =
            format!("{{\"version\": \"1.0.0\", \"whispercms\": {{\"components\": {components}}}}}");
        write(root.path(), &[("package.json", &package)])?;
        Ok(Compilers::default().settings(root.path(), Language::AssemblyScript))
    };
    let facts = "{\"facts\": {\"description\": \"Facts\", \"form\": [\"<p>{{ time }}\", \"{{ at }}</p>\"], \
                 \"values\": {\"time\": {\"type\": \"integer\"}, \"at\": {\"type\": \"date\"}}}}";
    let settings = read(facts)?.map_err(|error| format!("{error:?}"))?;
    let [facts] = settings.components.all() else {
        return Err(format!("{settings:?}"));
    };
    assert_eq!(facts.form().as_str(), "<p>{{ time }}\n{{ at }}</p>");
    let names: Vec<_> = facts
        .values()
        .iter()
        .map(|one| one.name().as_str())
        .collect();
    assert_eq!(names, ["time", "at"]);
    let refused = |components: &str| -> Result<String, String> {
        match read(components)? {
            Err(ToolchainError::Refused { reason }) => Ok(reason),
            other => Err(format!("{other:?}")),
        }
    };
    let wrong = "{\"facts\": {\"description\": \"Facts\", \"form\": \"<p>{{ time }}</p>\"}}";
    assert_eq!(
        refused(wrong)?,
        "`whispercms.components.\"facts\".form`, line 1, column 4: `time` is not a value of this component; \
         correct the form; its rules are in docs/guide/components.md#the-plain-form"
    );
    let twice = refused("{\"facts\": {}, \"facts\": {}}")?;
    assert!(
        twice.starts_with("`whispercms.components`: `facts` is there twice"),
        "{twice}"
    );
    Ok(())
}

/// specs/037-media-references contracts/sdk.md: media with or without components.
#[test]
fn media_come_from_package_json() -> Result<(), String> {
    let root = scratch()?;
    let read = |whispercms: &str| -> Result<_, String> {
        let package = format!("{{\"version\": \"1.0.0\", \"whispercms\": {{{whispercms}}}}}");
        write(root.path(), &[("package.json", &package)])?;
        Ok(Compilers::default().settings(root.path(), Language::AssemblyScript))
    };
    let media = "\"media\": {\"description\": \"Photos\", \"address\": \"https://{account}.a.example/{name}\", \
                 \"values\": {\"account\": {\"description\": \"x\"}}}";
    let key = "\"components\": {\"key\": {\"description\": \"x\", \"form\": \"<p>x</p>\"}}";
    for (said, components) in [(media.to_owned(), 0), (format!("{key}, {media}"), 1)] {
        let settings = read(&said)?.map_err(|error| format!("{error:?}"))?;
        assert_eq!(settings.components.all().len(), components);
        let hosts = settings
            .media
            .as_ref()
            .map(domain::media::MediaProvider::hosts);
        assert_eq!(hosts, Some(["{account}.a.example"].into()));
    }
    let wrong = media.replace("{name}", "{nam}");
    let Err(ToolchainError::Refused { reason }) = read(&wrong)? else {
        return Err("a wrong address was read".to_owned());
    };
    assert!(
        reason.starts_with("`whispercms.media.address`, character "),
        "{reason}"
    );
    assert!(reason.ends_with("did you mean `{name}`?"), "{reason}");
    Ok(())
}

/// specs/038-sitemaps-discovery contracts/configuration.md: rules for crawlers, alone.
#[test]
fn rules_for_crawlers_come_from_package_json() -> Result<(), String> {
    let root = scratch()?;
    let read = |rules: &str| -> Result<_, String> {
        let package =
            format!("{{\"version\": \"1.0.0\", \"whispercms\": {{\"discovery\": {rules}}}}}");
        write(root.path(), &[("package.json", &package)])?;
        Ok(Compilers::default().settings(root.path(), Language::AssemblyScript))
    };
    let good = "{\"disallow\": [\"/cart/\"], \"crawlers\": {\"GPTBot\": {\"disallow\": [\"/\"]}}}";
    let settings = read(good)?.map_err(|error| format!("{error:?}"))?;
    assert_eq!(settings.crawlers.all().disallow().len(), 1);
    assert_eq!(settings.crawlers.named().len(), 1);
    let Err(ToolchainError::Refused { reason }) = read("{\"disallow\": [\"a\"]}")? else {
        return Err("a wrong path was read".to_owned());
    };
    assert!(
        reason.contains("`whispercms.discovery.disallow`"),
        "{reason}"
    );
    Ok(())
}

/// specs/025-theme-runtime contracts/sdk-assemblyscript.md: what `package.json` says of routes.
#[test]
fn mistakes_in_the_routes_of_a_theme_are_refused_naming_them() -> Result<(), String> {
    // Below the fixtures, where the compiler and the SDK are found.
    let target = fixture("assemblyscript", "theme-small/target");
    let root = fs::create_dir_all(&target)
        .and_then(|()| tempfile::tempdir_in(&target))
        .map_err(|error| error.to_string())?;
    let page = "import { Answer, Request } from \"@whispercms/sdk\";\n\
                export function fallback(request: Request): Answer {\n  \
                return Answer.page(\"index\");\n}\n";
    let of = |ours: &str| -> Result<String, String> {
        let package = format!("{{\"whispercms\": {ours}}}");
        write(
            root.path(),
            &[("package.json", &package), ("assembly/index.ts", page)],
        )?;
        Ok(said(compile(root.path())))
    };
    let unbound = "`whispercms.routes` of `package.json` must bind each route to the name of a \
                   function, such as `{ \"archive:categories\": \"category\" }`";
    for (ours, expected) in [
        (r#"{"kind": "theme", "routes": ["home"]}"#, unbound),
        (r#"{"kind": "theme", "routes": {"home": 1}}"#, unbound),
        (r#"{"routes": 1}"#, unbound),
        (
            r#"{"routes": {"home": "fallback"}}"#,
            "`package.json` has `whispercms.routes`, which only themes have; delete it, or say \
             `\"kind\": \"theme\"` in `whispercms`",
        ),
        (
            r#"{"kind": "tool"}"#,
            "`whispercms.kind` of `package.json` must be `plugin` or `theme`",
        ),
        (
            r#"{"kind": 1}"#,
            "`whispercms.kind` of `package.json` must be `plugin` or `theme`",
        ),
        (
            r#"{"kind": "theme", "routes": {"home": "front"}}"#,
            "`whispercms.routes` of `package.json` binds `home` to `front`, which \
             `assembly/index.ts` does not export",
        ),
    ] {
        assert_eq!(of(ours)?, expected, "{ours}");
    }
    let unknown = of(r#"{"kind": "theme", "routes": {"front": "fallback"}}"#)?;
    assert!(
        unknown.starts_with("the route `GET front` is refused: "),
        "{unknown}"
    );
    Ok(())
}

#[test]
fn missing_tools_are_named_with_how_to_install_them() -> Result<(), String> {
    let missing = Compilers::with_programs("cargo", "/no/such/node").compile(
        &fixture("assemblyscript", "hello"),
        Language::AssemblyScript,
    );
    assert_eq!(
        missing.err(),
        Some(ToolchainError::Missing {
            tool: "/no/such/node".to_owned(),
            install: "install Node.js 24 or later from https://nodejs.org".to_owned()
        })
    );
    let root = system_temp()?;
    let project = root.path().join("plugin");
    write(
        &project,
        &[("package.json", "{}"), ("assembly/index.ts", "")],
    )?;
    let tool = |result: Result<Built, ToolchainError>| match result {
        Err(ToolchainError::Missing { tool, .. }) => tool,
        other => said(other),
    };
    assert_eq!(tool(compile(&project)), "assemblyscript");
    write(
        root.path(),
        &[("node_modules/assemblyscript/bin/asc.js", "")],
    )?;
    assert_eq!(tool(compile(&project)), "binaryen");
    write(
        root.path(),
        &[("node_modules/binaryen/bin/wasm-ctor-eval", "")],
    )?;
    assert_eq!(tool(compile(&project)), "@whispercms/sdk");
    let sdk = "node_modules/@whispercms/sdk/package.json";
    write(
        root.path(),
        &[(
            sdk,
            "{\"whispercms\": {\"entryVersion\": 2, \"hostInterface\": \"^0.3\"}}",
        )],
    )?;
    let unknown = said(compile(&project));
    assert!(
        unknown.contains("which writes entry version 1"),
        "{unknown}"
    );
    Ok(())
}

/// A project for one test below the fixtures, where the compiler and the SDK are found.
fn below_the_fixtures() -> Result<tempfile::TempDir, String> {
    let target = fixture("assemblyscript", "subscriber/target");
    fs::create_dir_all(&target)
        .and_then(|()| tempfile::tempdir_in(&target))
        .map_err(|error| error.to_string())
}

/// What `assembly/events.ts` begins with, for a project that listens only.
const GENERATED: &str = "// Written by `whisper extension build` from `whispercms` of `package.json`; do not \
                         change it.\n\nimport { PluginValues } from \"@whispercms/sdk\";\n";

/// specs/081-plugin-events/contracts/sdk.md: the classes that the build writes.
#[test]
fn the_classes_of_events_are_written_from_package_json() -> Result<(), String> {
    let root = below_the_fixtures()?;
    let file = root.path().join("assembly/events.ts");
    let read = || fs::read_to_string(&file).unwrap_or_default();
    let project = |ours: &str, index: &str| -> Result<String, String> {
        let package = format!("{{\"whispercms\": {ours}}}");
        write(
            root.path(),
            &[("package.json", &package), ("assembly/index.ts", index)],
        )?;
        Ok(said(compile(root.path())))
    };
    let ours = r#"{"listens": {"acme/till:cart-2.paid": {"values": {
        "class": "text", "emit": "number?", "constructor": "text[]?", "sold": "boolean?"
    }}}}"#;
    let index = "import { Cart2Paid } from \"./events\";\n\
                 export function cart2Paid(event: Cart2Paid): void {\n  \
                 if (event.hasSold && event.class == \"\" && event.emit_ > 0 && event.constructor_ != null) unreachable();\n}\n";
    assert_eq!(project(ours, index)?, "built {}");
    let expected = format!(
        "{GENERATED}\n{}",
        r#"/** The event `acme/till:cart-2.paid`. */
export class Cart2Paid {
  /** Its name. */
  static readonly NAME: string = "acme/till:cart-2.paid";
  /** The value `class`. */
  class: string;
  /** The value `emit`, if `hasEmit`. */
  emit_: f64 = 0;
  /** Whether `emit` is there. */
  hasEmit: bool = false;
  /** The value `constructor`; `null` when it is missing. */
  constructor_: string[] | null = null;
  /** The value `sold`, if `hasSold`. */
  sold: bool = false;
  /** Whether `sold` is there. */
  hasSold: bool = false;

  constructor(class_: string) {
    this.class = class_;
  }

  /** Reads it from its values; only what the build writes calls it. */
  static read(values: PluginValues): Cart2Paid {
    const event = new Cart2Paid(values.text("class"));
    if (values.has("emit")) {
      event.emit_ = values.number("emit");
      event.hasEmit = true;
    }
    if (values.has("constructor")) {
      event.constructor_ = values.texts("constructor");
    }
    if (values.has("sold")) {
      event.sold = values.boolean("sold");
      event.hasSold = true;
    }
    return event;
  }
}
"#
    );
    assert_eq!(read(), expected);
    let entry = fs::read_to_string(root.path().join("target/whispercms/entry.ts"));
    let entry = entry.unwrap_or_default();
    assert!(entry.contains("    plugin.cart2Paid(event);\n"), "{entry}");

    // The second time, nothing changes, and the file is left alone.
    let changed = || fs::metadata(&file).and_then(|file| file.modified()).ok();
    let before = changed();
    assert_eq!(project(ours, index)?, "built {}");
    assert_eq!((read(), changed()), (expected, before));

    let ours = r#"{"emits": {"paid": {"description": "It ends */ here.", "as": "TillPaid", "values": {
        "amount": "number", "note": "text?", "count": "integer?"
    }}}}"#;
    let index = "import { SystemStarted } from \"@whispercms/sdk\";\n\
                 import { TillPaid } from \"./events\";\n\
                 export function systemStarted(_: SystemStarted): void {\n  new TillPaid(1).emit();\n}\n";
    assert_eq!(project(ours, index)?, "built {SystemStarted}");
    let text = read();
    let sender = r#"  emit(): Emitted {
    const values = new PluginValues();
    values.addNumber("amount", this.amount);
    const note_ = this.note;
    if (note_ != null) values.addText("note", note_);
    if (this.hasCount) values.addInteger("count", this.count);
    return values.emit(TillPaid.NAME);
  }
"#;
    assert!(text.contains(sender), "{text}");
    assert!(
        text.contains("/** It ends * / here. */\nexport class TillPaid {"),
        "{text}"
    );
    assert!(
        text.contains("import { Emitted, PluginValues } from"),
        "{text}"
    );

    // Without events, nothing is left of those before.
    assert_eq!(
        project("{}", "export function start(): void {}")?,
        "built {}"
    );
    assert_eq!(read().lines().count(), 1, "{}", read());
    fs::remove_file(&file).map_err(|error| error.to_string())?;
    assert_eq!(
        project("{}", "export function start(): void {}")?,
        "built {}"
    );
    assert!(!file.exists());
    Ok(())
}

#[test]
fn mistakes_in_the_events_of_plugins_are_refused_naming_them() -> Result<(), String> {
    let root = below_the_fixtures()?;
    let of = |ours: &str, index: &str| -> Result<String, String> {
        let package = format!("{{\"whispercms\": {ours}}}");
        write(
            root.path(),
            &[("package.json", &package), ("assembly/index.ts", index)],
        )?;
        Ok(said(compile(root.path())))
    };
    let shape = "`whispercms.emits` and `whispercms.listens` of `package.json` must give each event an object \
                 with its `values`, such as `{ \"product.viewed\": { \"values\": { \"product\": \"text\" } } }`: ";
    let paid = "`acme/till:paid` of `whispercms.listens` of `package.json`";
    let told = |rest: &str| format!("{paid} {rest}");
    let cases = [
        (r#"{"emits": ["a"]}"#, shape.to_owned()),
        (r#"{"emits": {"a": {"valus": {}}}}"#, shape.to_owned()),
        (r#"{"listens": {"acme/till:paid": {"description": ""}}}"#, shape.to_owned()),
        (r#"{"emits": {"A": {}}}"#, "the event `A` is refused: its name must be".to_owned()),
        (
            r#"{"listens": {"acme/till:paid": {"values": {"a": "date"}}}}"#,
            "the event `acme/till:paid` is refused: its value `a` must be `text`".to_owned(),
        ),
        (
            r#"{"kind": "theme", "emits": {"a": {}}}"#,
            "`package.json` has `whispercms.emits` or `whispercms.listens`, which only plugins have; \
             delete it"
                .to_owned(),
        ),
        (
            r#"{"kind": "theme", "listens": {"acme/till:paid": {}}}"#,
            "`package.json` has `whispercms.emits` or `whispercms.listens`".to_owned(),
        ),
        (
            r#"{"listens": {"acme/till:paid": {"as": "paid"}}}"#,
            told("has the name `paid`, which a class cannot have: `as` must be letters and digits"),
        ),
        (
            r#"{"listens": {"acme/till:paid": {"as": "Paid-2"}}}"#,
            told("has the name `Paid-2`, which a class cannot have"),
        ),
        (
            r#"{"listens": {"acme/till:content.resolved": {}}}"#,
            "`acme/till:content.resolved` of `whispercms.listens` of `package.json` would be handled by \
             `contentResolved`, which has another meaning; give it another name with `\"as\"`, such as \
             `\"as\": \"TheirContentResolved\"`"
                .to_owned(),
        ),
        (
            r#"{"listens": {"acme/till:start": {}}}"#,
            "`acme/till:start` of `whispercms.listens` of `package.json` would be handled by `start`".to_owned(),
        ),
        (
            r#"{"listens": {"acme/till:memory": {}}}"#,
            "`acme/till:memory` of `whispercms.listens` of `package.json` would be handled by `memory`".to_owned(),
        ),
        (
            r#"{"emits": {"paid": {}}, "listens": {"acme/till:paid": {}}}"#,
            format!(
                "`paid` of `whispercms.emits` of `package.json` and {paid} would both have the class \
                 `Paid`; give one of them another name with `\"as\"`"
            ),
        ),
        (
            r#"{"listens": {"acme/till:paid": {}}}"#,
            told(
                "has no handler; export `paid(event: Paid): void` from `assembly/index.ts`, or delete it",
            ),
        ),
    ];
    for (ours, expected) in cases {
        let said = of(ours, "")?;
        assert!(said.starts_with(&expected), "{ours}: {said}");
    }
    // A handler that no event has.
    let unknown = of("{}", "export function paid(): void {}")?;
    assert!(
        unknown.starts_with("`assembly/index.ts` exports `paid`, which is not an event;")
            && unknown.ends_with(
                "a handler for each event of another plugin that `whispercms.listens` of `package.json` \
                 names, a function for each endpoint of its `whispercms.endpoints`, and `onOutcome` when it \
                 has `whispercms.services`"
            ),
        "{unknown}"
    );
    // A handler for another event's class.
    let other = "import { SystemStarted } from \"@whispercms/sdk\";\n\
                 export function paid(event: SystemStarted): void {}\n";
    let wrong = of(r#"{"listens": {"acme/till:paid": {}}}"#, other)?;
    assert!(
        wrong.contains("TS2322") || wrong.contains("TS2345"),
        "{wrong}"
    );

    Ok(())
}

#[test]
fn a_file_that_the_build_did_not_write_is_kept() -> Result<(), String> {
    let root = below_the_fixtures()?;
    let of = |ours: &str, index: &str| -> Result<String, String> {
        let package = format!("{{\"whispercms\": {ours}}}");
        write(
            root.path(),
            &[("package.json", &package), ("assembly/index.ts", index)],
        )?;
        Ok(said(compile(root.path())))
    };
    let own = "export const MINE: i32 = 1;\n";
    write(root.path(), &[("assembly/events.ts", own)])?;
    assert_eq!(
        of(r#"{"emits": {"paid": {}}}"#, "")?,
        "`assembly/events.ts` exists, and the build did not write it: it writes the classes of the events \
         that `package.json` declares there; give your file another name"
    );
    let kept = fs::read_to_string(root.path().join("assembly/events.ts"));
    assert_eq!(kept.unwrap_or_default(), own);
    // It is in nobody's way while there are no such events.
    assert_eq!(of("{}", "")?, "built {}");
    Ok(())
}

#[test]
fn classes_that_cannot_be_written_are_a_mistake() -> Result<(), String> {
    let root = below_the_fixtures()?;
    let package = r#"{"whispercms": {"emits": {"paid": {}}}}"#;
    let files = [("package.json", package), ("assembly/index.ts", "")];
    write(root.path(), &files)?;
    fs::create_dir(root.path().join("assembly/events.ts")).map_err(|error| error.to_string())?;
    let unwritten = said(compile(root.path()));
    assert!(
        unwritten.contains("events.ts` cannot be written: "),
        "{unwritten}"
    );
    Ok(())
}

/// specs/027-plugin-endpoints/contracts/sdk.md: what `package.json` says of endpoints.
#[test]
fn mistakes_in_the_endpoints_are_refused_naming_them() -> Result<(), String> {
    let root = below_the_fixtures()?;
    let of = |ours: &str, index: &str| -> Result<String, String> {
        let package = format!("{{\"whispercms\": {ours}}}");
        write(
            root.path(),
            &[("package.json", &package), ("assembly/index.ts", index)],
        )?;
        Ok(said(compile(root.path())))
    };
    let shape = "`whispercms.endpoints` of `package.json` must give each endpoint an object with its `method` \
                 and `path`, such as `{ \"order-paid\": { \"method\": \"POST\", \"path\": \
                 \"orders/{number}/paid\" } }`: ";
    let taken = |name: &str, function: &str, why: &str| {
        format!(
            "the endpoint `{name}` of `package.json` would be answered by the function `{function}`, {why}; \
             give the endpoint another name"
        )
    };
    let get = r#"{"method": "GET", "path": "a"}"#;
    let other = r#"{"method": "GET", "path": "b"}"#;
    let one = |name: &str| format!("{{\"endpoints\": {{\"{name}\": {get}}}}}");
    let meaning = "which has another meaning";
    let cases = [
        (r#"{"endpoints": ["a"]}"#.to_owned(), shape.to_owned()),
        (
            r#"{"endpoints": {"a": {"methods": "GET"}}}"#.to_owned(),
            shape.to_owned(),
        ),
        (
            r#"{"endpoints": {"a": {"proof": {"by": "a"}}}}"#.to_owned(),
            shape.to_owned(),
        ),
        (
            one("A"),
            "the endpoint `A` is refused: its name ".to_owned(),
        ),
        (
            r#"{"endpoints": {"a": {"largest_message": 0}}}"#.to_owned(),
            "the endpoint `a` is refused: `method` must be `GET` or `POST`; `path` is missing; \
             `largest_message` "
                .to_owned(),
        ),
        (
            format!("{{\"endpoints\": {{\"a\": {get}, \"a\": {other}}}}}"),
            "the endpoint `a` is refused: it is declared twice".to_owned(),
        ),
        (
            format!("{{\"endpoints\": {{\"a\": {get}, \"b\": {get}}}}}"),
            "the endpoint `b` has some of the addresses of `a`".to_owned(),
        ),
        (
            format!("{{\"kind\": \"theme\", \"endpoints\": {{\"a\": {get}}}}}"),
            "`package.json` has `whispercms.endpoints`, which only plugins have; delete it"
                .to_owned(),
        ),
        (one("start"), taken("start", "start", meaning)),
        (one("memory"), taken("memory", "memory", meaning)),
        (
            one("request-received"),
            taken("request-received", "requestReceived", meaning),
        ),
        (
            one("delete"),
            taken("delete", "delete", "which AssemblyScript reserves"),
        ),
        (
            format!(
                "{{\"listens\": {{\"acme/till:order.paid\": {{}}}}, \"endpoints\": {{\"order-paid\": {get}}}}}"
            ),
            taken(
                "order-paid",
                "orderPaid",
                "which handles an event of another plugin",
            ),
        ),
        (
            format!("{{\"endpoints\": {{\"a-1\": {get}, \"a1\": {other}}}}}"),
            taken("a1", "a1", "which answers at the endpoint `a-1` too"),
        ),
        (
            one("order-paid"),
            "`order-paid` of `whispercms.endpoints` of `package.json` has no function; export \
             `orderPaid(request: EndpointRequest): Answer` from `assembly/index.ts`, or delete it"
                .to_owned(),
        ),
    ];
    for (ours, expected) in cases {
        let said = of(&ours, "")?;
        assert!(said.starts_with(&expected), "{ours}: {said}");
    }
    Ok(())
}

/// specs/028-outbound-network/contracts/sdk.md: what `package.json` says of services.
#[test]
fn mistakes_in_the_services_are_refused_naming_them() -> Result<(), String> {
    let root = below_the_fixtures()?;
    let of = |ours: &str, index: &str| -> Result<String, String> {
        let package = format!("{{\"whispercms\": {ours}}}");
        write(
            root.path(),
            &[("package.json", &package), ("assembly/index.ts", index)],
        )?;
        Ok(said(compile(root.path())))
    };
    let shape = "`whispercms.services` of `package.json` must give each host an object, such as `{ \
                 \"api.mail.example\": { \"key\": { \"bearer\": \"mail\" } } }`: ";
    let hosts: Vec<_> = (0..21)
        .map(|one| format!("\"s{one}.example\": {{}}"))
        .collect();
    let many = format!("{{\"services\": {{{}}}}}", hosts.join(","));
    let cases = [
        (r#"{"services": ["a.example"]}"#, shape),
        (r#"{"services": {"a.example": {"waits": true}}}"#, shape),
        (
            r#"{"services": {"a.example": {"key": {"token": "a"}}}}"#,
            shape,
        ),
        (
            r#"{"services": {"https://a.example": {}}}"#,
            "the service `https://a.example` is refused: its host must be a host in lower case",
        ),
        (
            r#"{"services": {"a.example": {"key": {"header": "X-Key"}}}}"#,
            "the service `a.example` is refused: `key` must be `{ bearer = ",
        ),
        (
            r#"{"services": {"a.example": {}, "a.example:443": {}}}"#,
            "the service `a.example:443` is refused: it is declared twice",
        ),
        (&many, "the services of the plugin "),
        (
            r#"{"kind": "theme", "services": {"a.example": {}}}"#,
            "`package.json` has `whispercms.services`, which only plugins have; delete it",
        ),
        (
            r#"{"services": {"a.example": {}}}"#,
            "`whispercms.services` of `package.json` has services, and nothing is told what came of the \
             calls; export `onOutcome(outcome: Outcome): void` from `assembly/index.ts`",
        ),
        (
            r#"{"endpoints": {"on-outcome": {"method": "GET", "path": "a"}}}"#,
            "the endpoint `on-outcome` of `package.json` would be answered by the function `onOutcome`, \
             which has another meaning; ",
        ),
        (
            r#"{"listens": {"acme/till:on.outcome": {}}}"#,
            "`acme/till:on.outcome` of `whispercms.listens` of `package.json` would be handled by \
             `onOutcome`, which has another meaning; ",
        ),
    ];
    for (ours, expected) in cases {
        let said = of(ours, "")?;
        assert!(said.starts_with(expected), "{ours}: {said}");
    }
    // A handler that nothing tells, and one of something else.
    let handler = "import { Outcome } from \"@whispercms/sdk/service\";\n\
                   export function onOutcome(outcome: Outcome): void {}\n";
    let unknown = of("{}", handler)?;
    assert!(
        unknown.starts_with("`assembly/index.ts` exports `onOutcome`, which is not an event;"),
        "{unknown}"
    );
    let services = r#"{"services": {"a.example": {}}}"#;
    assert_eq!(of(services, handler)?, "built {}");
    let other = "import { SystemStarted } from \"@whispercms/sdk\";\n\
                 export function onOutcome(event: SystemStarted): void {}\n";
    let wrong = of(services, other)?;
    assert!(
        wrong.contains("TS2322") || wrong.contains("TS2345"),
        "{wrong}"
    );
    Ok(())
}

#[test]
fn an_endpoint_has_a_function_that_gives_an_answer_of_endpoints() -> Result<(), String> {
    let root = below_the_fixtures()?;
    let package = r#"{"whispercms": {"endpoints": {"a": {"method": "GET", "path": "a"}}}}"#;
    let of = |index: &str| -> Result<String, String> {
        let files = [("package.json", package), ("assembly/index.ts", index)];
        write(root.path(), &files)?;
        Ok(said(compile(root.path())))
    };
    // A function that gives the answer of a theme.
    let theirs = "import { Answer } from \"@whispercms/sdk\";\n\
                  import { EndpointRequest } from \"@whispercms/sdk/endpoint\";\n\
                  export function a(request: EndpointRequest): Answer { return Answer.page(\"a\"); }\n";
    let wrong = of(theirs)?;
    assert!(wrong.contains("TS2322"), "{wrong}");
    // The other exports of the entry are there too.
    let all = "import { ResponseSent } from \"@whispercms/sdk\";\n\
               import { Answer, EndpointRequest } from \"@whispercms/sdk/endpoint\";\n\
               export function start(): void {}\n\
               export function responseSent(event: ResponseSent): void {}\n\
               export function a(request: EndpointRequest): Answer { return Answer.status(202); }\n";
    assert_eq!(of(all)?, "built {ResponseSent}");
    Ok(())
}

/// specs/029-extension-configuration/contracts/sdk.md: what `package.json` says of settings.
#[test]
fn mistakes_in_the_settings_are_refused_naming_them() -> Result<(), String> {
    let root = below_the_fixtures()?;
    let of = |settings: &str| -> Result<String, String> {
        let package = format!("{{\"whispercms\": {{\"settings\": {settings}}}}}");
        let files = [
            ("package.json", package.as_str()),
            ("assembly/index.ts", ""),
        ];
        write(root.path(), &files)?;
        Ok(said(compile(root.path())))
    };
    let shape = "`whispercms.settings` of `package.json` must give each setting an object, such as `{ \
                 \"days\": { \"type\": \"integer\", \"default\": 14 } }`: ";
    let both = "`rates` of `whispercms.settings` of `package.json` ";
    let group = |name: &str, class: &str| {
        format!(r#""{name}": {{"type": "group", {class} "fields": {{"a": {{"type": "text"}}}}}}"#)
    };
    let [bad, taken] = ["rate", "Settings"]
        .map(|class| format!("{{{}}}", group("rates", &format!("\"as\": \"{class}\","))));
    let number = format!("{{{}}}", group("rates", "\"as\": 1,"));
    let same = format!(
        "{{{}, {}}}",
        group("rates", ""),
        group("costs", "\"as\": \"Rates\",")
    );
    let cases = [
        (r#"["days"]"#, shape.to_owned()),
        (r#"{"days": {"type": "text", "type": "text"}}"#, format!("{shape}`type` is there twice")),
        (
            r#"{"links": {"type": "group", "default": [{"to": "/a", "to": "/b"}]}}"#,
            format!("{shape}`to` is there twice"),
        ),
        (
            r#"{"days": {"type": "integer", "max": 9223372036854775808}}"#,
            format!(
                "{shape}invalid value: integer `9223372036854775808`, expected a whole number of at most \
                 9223372036854775807"
            ),
        ),
        (r#"{"days": {"type": "text", "default": null}}"#, "`settings.days.default` ".to_owned()),
        (r#"{"days": 14}"#, "`settings.days` ".to_owned()),
        (r#"{"days": {"type": "number"}}"#, "`settings.days.type` names no type".to_owned()),
        (
            r#"{"days": {"type": "date", "default": "2026-12-24T08:00:00+02:00"}}"#,
            "`settings.days.default` ".to_owned(),
        ),
        (
            r#"{"days": {"type": "text", "as": "Days"}}"#,
            "`days` of `whispercms.settings` of `package.json` has `as`, which names the class for the \
             entries of a group; delete it"
                .to_owned(),
        ),
        (&bad, format!("{both}has the name `rate`, which a class cannot have")),
        (&number, format!("{both}has the name ``, which a class cannot have")),
        (&taken, format!("{both}would have the class `Settings`, which has another meaning")),
        (&same, format!("`costs` and {both}would both have the class `Rates`")),
        (
            r#"{"a_b": {"type": "text"}, "a__b": {"type": "text"}}"#,
            "`a_b` and `a__b` of `whispercms.settings` of `package.json` would both be `aB` in \
             `assembly/settings.ts`; give one of them another name"
                .to_owned(),
        ),
        (
            r#"{"has_a": {"type": "text"}, "a": {"type": "integer"}}"#,
            "`has_a` and `a` of `whispercms.settings` of `package.json` would both be `hasA`".to_owned(),
        ),
        (
            r#"{"g": {"type": "group", "fields": {"a": {"type": "boolean"}, "has_a": {"type": "text"}}}}"#,
            "`a` and `has_a` of `fields` of `g` of `whispercms.settings` of `package.json` would both be \
             `hasA`"
                .to_owned(),
        ),
    ];
    for (settings, expected) in cases {
        let said = of(settings)?;
        assert!(said.starts_with(&expected), "{settings}: {said}");
    }
    // Every mistake at once.
    let said = of(r#"{"a": {"type": "text", "as": "A"}, "b": {"type": "none"}}"#)?;
    assert!(
        said.contains("`a` of ") && said.contains("\n`settings.b.type` "),
        "{said}"
    );
    Ok(())
}

/// Names that mean something in `AssemblyScript` are no trouble, nor is a file that is no longer needed.
#[test]
fn the_classes_of_settings_are_written_from_package_json() -> Result<(), String> {
    let root = below_the_fixtures()?;
    let file = root.path().join("assembly/settings.ts");
    let project = |ours: &str, index: &str| -> Result<String, String> {
        let package = format!("{{\"whispercms\": {ours}}}");
        let files = [
            ("package.json", package.as_str()),
            ("assembly/index.ts", index),
        ];
        write(root.path(), &files)?;
        Ok(said(compile(root.path())))
    };
    let names = [
        "class",
        "get",
        "set",
        "static",
        "constructor",
        "read",
        "default",
        "this",
        "private",
        "abstract",
        "as",
        "declare",
        "delete",
        "from",
        "in",
        "is",
        "keyof",
        "module",
        "namespace",
        "null",
        "of",
        "override",
        "readonly",
        "type",
        "void",
        "await",
        "enum",
    ];
    let all = names
        .map(|name| format!("\"{name}\": {{\"type\": \"integer\"}}"))
        .join(", ");
    let ours =
        format!(r#"{{"settings": {{{all}, "s": {{"type": "group", "fields": {{{all}}}}}}}}}"#);
    let index = "import { Settings, S } from \"./settings\";\n\
                 export function start(): void {\n  const s = Settings.read();\n  \
                 if (s == null || !s.hasClass || s.class_ > 0 || s.constructor_ > 0 || s.read > 0 || s.get > s.set) return;\n  \
                 const all = s.s;\n  if (all != null) one(all[0]);\n}\n\
                 function one(s: S): void {\n  if (s.constructor_ > s.class_) unreachable();\n}\n";
    assert_eq!(project(&ours, index)?, "built {}");
    let written = fs::read_to_string(&file).unwrap_or_default();
    assert!(
        written.starts_with(
            "// Written by `whisper extension build` from `whispercms` of `package.json`; do not change it.\n"
        ),
        "{written}"
    );
    assert_eq!(project("{}", "")?, "built {}");
    let emptied = fs::read_to_string(&file).unwrap_or_default();
    assert_eq!(emptied.lines().count(), 1, "{emptied}");
    write(root.path(), &[("assembly/settings.ts", "// Mine.\n")])?;
    let refused = project(&ours, "")?;
    assert_eq!(
        refused,
        "`assembly/settings.ts` exists, and the build did not write it: it writes the classes of the \
         settings that `package.json` declares there; give your file another name"
    );
    assert_eq!(fs::read_to_string(&file).unwrap_or_default(), "// Mine.\n");
    Ok(())
}
