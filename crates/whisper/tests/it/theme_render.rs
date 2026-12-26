//! Process tests of `whisper theme render` (specs/023-template-engine/contracts/whisper-cli.md,
//! US4).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use testkit::packages::Package;

use crate::process::text;
use crate::site::{Sandbox, arg};
use crate::site_repository::assert_status;
use crate::type_list::conforms;

/// A sandbox with the unsigned theme `acme/plain` in `theme`, whose template `post` is `post`.
fn theme(post: &str) -> Sandbox {
    let sandbox = Sandbox::new().unwrap();
    Package::theme("acme/plain", "1.0.0")
        .with("templates/post.html", post.as_bytes())
        .with(
            "templates/parts/when.html",
            b"<time>{{ post.date|date(\"%Y-%m-%d %H:%M %Z\") }}</time>",
        )
        .with(
            "templates/broken.html",
            b"{% for x in post.title %}{{ x }}{% endfor %}",
        )
        .with(
            "templates/endless.html",
            b"<p>\n{% for i in range(9999) %}{% for j in range(9999) %}{{ j }}{% endfor %}{% endfor %}",
        )
        .write(&sandbox.work().join("theme"))
        .unwrap();
    sandbox
}

/// The folder of the theme as the command names it: without links, and on Windows without
/// short names such as `RUNNER~1` or the `\\?\` prefix.
fn folder(sandbox: &Sandbox) -> PathBuf {
    let resolved = sandbox.work().join("theme").canonicalize().unwrap();
    PathBuf::from(arg(&resolved).trim_start_matches(r"\\?\"))
}

/// Writes `text` to the file `name` in the working directory.
fn write(sandbox: &Sandbox, name: &str, text: &str) {
    fs::write(sandbox.work().join(name), text).unwrap();
}

/// Runs `whisper theme render args`, which must end with `status`: its output and its errors.
fn render(sandbox: &Sandbox, args: &[&str], status: i32) -> (String, String) {
    let args: Vec<&str> = ["theme", "render"]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    let output = sandbox.run(&args, &[]).unwrap();
    assert_status(&output, status);
    (text(&output.stdout), text(&output.stderr))
}

/// The JSON report of `whisper theme render args`, which must end with `status`, checked against
/// its schema.
fn report(sandbox: &Sandbox, args: &[&str], status: i32) -> Value {
    let args: Vec<&str> = args.iter().copied().chain(["--format", "json"]).collect();
    let (report, errors) = render(sandbox, &args, status);
    assert_eq!(errors, "");
    let report: Value = serde_json::from_str(&report).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../docs/schemas/theme-render.schema.json"
    ))
    .unwrap();
    let part = match report["outcome"].as_str().unwrap() {
        "rendered" => "rendered",
        "failed" => "failed",
        _ => "refused",
    };
    conforms(&schema, &schema["$defs"][part], &report, "$");
    report
}

const POST: &str = "<h1>{{ post.title }}</h1>{{ post.body }}{% include \"parts/when\" %}\
                    <p>{{ post.views }} {{ post.rating }} {{ post.draft }} {{ post.tags|join(\", \") }}</p>";

#[test]
fn a_template_is_rendered_with_a_json_or_toml_context_in_a_time_zone() {
    let sandbox = theme(POST);
    write(
        &sandbox,
        "context.json",
        r#"{"post": {"title": "Tom & <Jerry>", "body": {"$html": "<b>Hi</b> <a href=\"/x\">x</a>"},
            "date": "2026-03-01T23:30:00Z", "views": 3, "rating": 4.5, "draft": false,
            "tags": ["a", "b"], "gone": null}}"#,
    );
    write(
        &sandbox,
        "context.toml",
        "[post]\ntitle = \"Tom & <Jerry>\"\nbody = { \"$html\" = \"<b>Hi</b> <a href=\\\"/x\\\">x</a>\" }\n\
         date = \"2026-03-01T23:30:00Z\"\nviews = 3\nrating = 4.5\ndraft = false\ntags = [\"a\", \"b\"]\n",
    );
    let page = "<h1>Tom &amp; &lt;Jerry&gt;</h1><p><b>Hi</b> <a href=\"/x\">x</a></p>\n\
                <time>2026-03-02 08:30 JST</time><p>3 4.5 False a, b</p>";
    for context in ["context.json", "context.toml"] {
        let args = [
            "theme",
            "post",
            "--context",
            context,
            "--time-zone",
            "Asia/Tokyo",
        ];
        let (output, errors) = render(&sandbox, &args, 0);
        assert_eq!((output.as_str(), errors.as_str()), (page, ""), "{context}");
        assert_eq!(
            report(&sandbox, &args, 0),
            json!({ "format": 1, "outcome": "rendered", "html": page })
        );
    }
    let (output, _) = render(&sandbox, &["theme", "parts/when"], 0);
    assert_eq!(output, "<time></time>", "no context, in UTC");
    assert!(
        !sandbox.work().join("theme").join("files.sha256").exists(),
        "nothing is written"
    );
}

#[test]
fn problems_of_the_theme_are_told_with_file_line_and_column() {
    let sandbox = theme("<script>{{ post.title }}</script>");
    let (output, errors) = render(&sandbox, &["theme", "post"], 1);
    assert_eq!(output, "");
    assert!(
        errors.starts_with("error[template-unsafe-place]: "),
        "{errors}"
    );
    let file = folder(&sandbox).join("templates").join("post.html");
    assert!(
        errors.contains(&format!("  --> {}:1:9\n", file.display())),
        "{errors}"
    );
    let report = report(&sandbox, &["theme", "post"], 1);
    assert_eq!(report["outcome"], "refused");
    assert_eq!(report["reason"], "template-unsafe-place");
    assert_eq!(report["files"][0]["problems"][0]["line"], 1);
}

#[test]
fn problems_of_the_context_are_told() {
    let sandbox = theme(POST);
    let cases = [
        ("syntax.json", "{\"post\": \n", "syntax", Some((2, 0))),
        ("list.json", "[1]", "wrong-type", None),
        ("null.json", "{\"tags\": [null]}", "invalid-value", None),
        (
            "mixed.json",
            "{\"a\": {\"$html\": \"x\", \"b\": 1}}",
            "invalid-value",
            None,
        ),
        ("number.json", "{\"a\": {\"$html\": 1}}", "wrong-type", None),
        (
            "script.json",
            "{\"a\": {\"$html\": \"<script>x</script>\"}}",
            "html-not-permitted",
            None,
        ),
        ("bytes.json", "\u{0}", "syntax", Some((1, 1))),
        (
            "script.toml",
            "a = { \"$html\" = \"<script>x</script>\" }\n",
            "html-not-permitted",
            Some((1, 17)),
        ),
    ];
    for (name, text, code, at) in cases {
        write(&sandbox, name, text);
        let args = ["theme", "post", "--context", name];
        let (output, errors) = render(&sandbox, &args, 1);
        assert_eq!(output, "");
        assert!(
            errors.starts_with(&format!("error[{code}]: ")),
            "{name}: {errors}"
        );
        assert!(errors.contains("  = help: "), "{name}: {errors}");
        let report = report(&sandbox, &args, 1);
        assert_eq!(report["reason"], code, "{name}");
        let problem = &report["files"][0]["problems"][0];
        let position = problem["line"].as_u64().zip(problem["column"].as_u64());
        assert_eq!(position, at, "{name}");
    }
    fs::write(sandbox.work().join("latin.json"), b"\xff").unwrap();
    let (_, errors) = render(&sandbox, &["theme", "post", "--context", "latin.json"], 1);
    assert!(errors.starts_with("error[not-utf8]: "), "{errors}");
}

#[test]
fn a_rendering_that_fails_is_told_with_its_place() {
    let sandbox = theme(POST);
    write(&sandbox, "context.json", "{\"post\": {\"title\": 1}}");
    let args = ["theme", "broken", "--context", "context.json"];
    let (output, errors) = render(&sandbox, &args, 1);
    assert_eq!(output, "");
    let file = folder(&sandbox).join("templates").join("broken.html");
    assert_eq!(
        errors,
        format!(
            "error[wrong-kind]: a value is not of the kind that its use needs\n  --> {}:1:13\n",
            file.display()
        )
    );
    let failure = json!({ "reason": "wrong-kind", "template": "broken", "line": 1, "column": 13 });
    assert_eq!(
        report(&sandbox, &args, 1),
        json!({ "format": 1, "outcome": "failed", "failure": failure })
    );
    let endless = report(&sandbox, &["theme", "endless"], 1);
    assert_eq!(endless["failure"]["reason"], "too-much-work");
    assert_eq!(endless["failure"]["line"], 2, "the line where it stopped");
    let missing = report(&sandbox, &["theme", "gone"], 1);
    assert_eq!(missing["failure"]["reason"], "no-template");
    let plugin = Sandbox::new().unwrap();
    Package::plugin("acme/gallery", "1.0.0")
        .write(&plugin.work().join("plugin"))
        .unwrap();
    let none = report(&plugin, &["plugin", "post"], 1);
    assert_eq!(
        none["failure"],
        json!({ "reason": "no-template", "template": "post", "line": 0, "column": 0 })
    );
}

#[test]
fn what_cannot_be_read_or_used_is_refused() {
    let sandbox = theme(POST);
    let (_, errors) = render(&sandbox, &["nowhere", "post"], 66);
    assert!(
        errors.starts_with("error: nowhere: it does not exist"),
        "{errors}"
    );
    let unread = report(&sandbox, &["theme", "post", "--context", "gone.json"], 66);
    assert_eq!(unread["reason"], "not-found");
    let folder = report(&sandbox, &["theme", "post", "--context", "theme"], 66);
    assert_eq!(folder["reason"], "unreadable");
    write(&sandbox, "file", "");
    let file = report(&sandbox, &["file", "post"], 66);
    assert_eq!(file["files"], json!([]));
    for args in [
        vec!["theme", "post", "--time-zone", "Mars/Olympus"],
        vec!["theme", "../post"],
        vec!["theme"],
    ] {
        render(&sandbox, &args, 2);
    }
}

/// specs/031-feeds/contracts/whisper-cli.md.
#[test]
fn a_template_of_a_feed_is_rendered_as_xml() {
    let sandbox = Sandbox::new().unwrap();
    Package::theme("acme/plain", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.8\"")
        .manifest_with("[\"GET fallback\"]", "[\"GET fallback\", \"GET feed\"]")
        .with(
            "templates/feed.xml",
            b"<title>{{ title }}</title><updated>{{ at|atom_date }}</updated>",
        )
        .write(&sandbox.work().join("theme"))
        .unwrap();
    write(
        &sandbox,
        "c.toml",
        "title = \"A & <b>\"\nat = 2026-12-21T09:00:00Z\n",
    );
    let args = ["theme", "feed.xml", "--context", "c.toml"];
    let expected = "<title>A &amp; &lt;b&gt;</title><updated>2026-12-21T09:00:00Z</updated>";
    assert_eq!(render(&sandbox, &args, 0).0, expected);
    assert_eq!(report(&sandbox, &args, 0)["html"], expected);
}

/// A theme that declares locations gets `menus` as on a site that assigned none, unless the context has some
/// (specs/034-navigation-menus contracts/whisper-cli.md).
#[test]
fn a_theme_with_locations_has_its_menus() {
    let sandbox = Sandbox::new().unwrap();
    let post = "{{ menus.primary.assigned }}{{ menus.primary.entries|length }}\
                {% for one in menus.primary.entries %}{{ one.label }}{% endfor %}";
    Package::theme("acme/plain", "1.0.0")
        .manifest_with("host_interface = \"^0.3\"", "host_interface = \"^0.3.11\"")
        .stating("[templates.locations.primary]\ndescription = \"The header\"\n")
        .with("templates/post.html", post.as_bytes())
        .write(&sandbox.work().join("theme"))
        .unwrap();
    let (output, _) = render(&sandbox, &["theme", "post"], 0);
    assert_eq!(output, "False0");
    let menus = r#"{"menus": {"primary": {"assigned": true, "entries": [{"label": "Home"}]}}}"#;
    write(&sandbox, "context.json", menus);
    let (output, _) = render(&sandbox, &["theme", "post", "--context", "context.json"], 0);
    assert_eq!(output, "True1Home");
}

/// The same for regions (specs/035-theme-regions-widgets contracts/whisper-cli.md).
#[test]
fn a_theme_with_regions_has_them_without_widgets() {
    let sandbox = Sandbox::new().unwrap();
    let post = "{{ regions.sidebar.widgets|length }}{{ menus.primary.assigned }}\
                {% for one in regions.sidebar.widgets %}{{ one.html }}{% endfor %}";
    Package::theme("acme/plain", "1.0.0")
        .manifest_with("host_interface = \"^0.3\"", "host_interface = \"^0.3.12\"")
        .stating("[templates.regions.sidebar]\ndescription = \"Beside\"\n")
        .with("templates/post.html", post.as_bytes())
        .write(&sandbox.work().join("theme"))
        .unwrap();
    let (output, _) = render(&sandbox, &["theme", "post"], 0);
    assert_eq!(output, "0");
    let regions = r#"{"regions": {"sidebar": {"widgets": [{"html": {"$html": "<p>x</p>"}}]}}}"#;
    write(&sandbox, "context.json", regions);
    let (output, _) = render(&sandbox, &["theme", "post", "--context", "context.json"], 0);
    assert_eq!(output, "1<p>x</p>\n");
}
