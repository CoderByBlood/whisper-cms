//! Process tests of the templates of themes in `whisper extension validate`, `extension install`,
//! `validate`, and `serve` (specs/023-template-engine/contracts/whisper-cli.md, US2).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::path::Path;

use serde_json::{Value, json};
use testkit::packages::{Package, modules};

use crate::extension_load::{codes, site, told};
use crate::extensions::{Shop, acme};

/// The theme `acme/gallery` with the templates `post`, `index`, and `parts/nav`, signed.
fn theme() -> Package {
    Package::theme("acme/gallery", "1.2.0")
        .with(
            "templates/index.html",
            b"<ul>{% for post in posts %}<li>{{ post }}</li>{% endfor %}</ul>\n",
        )
        .with("templates/parts/nav.html", b"<nav>{{ site.title }}</nav>\n")
        .signed(&acme())
        .unwrap()
}

/// The theme `acme/gallery` whose template `post` puts a value inside `<script>`, signed.
fn broken() -> Package {
    Package::theme("acme/gallery", "1.2.0")
        .with("templates/post.html", b"<script>{{ title }}</script>\n")
        .signed(&acme())
        .unwrap()
}

/// The codes of every problem in the JSON `report`.
fn problem_codes(report: &Value) -> Vec<&str> {
    let files = report["files"].as_array().unwrap();
    files
        .iter()
        .flat_map(|file| file["problems"].as_array().unwrap())
        .map(|problem| problem["code"].as_str().unwrap())
        .collect()
}

#[test]
fn a_theme_is_described_with_the_language_and_names_of_its_templates() {
    let shop = Shop::new();
    let folder = shop.offer("gallery", &theme());
    let (report, _) = shop.run(&["validate", &folder], 0);
    assert!(
        report.contains("\ntemplates  jinja, 3 templates\nsigned by  "),
        "{report}"
    );
    let report = shop.report(&["validate", &folder], 0);
    assert_eq!(
        report["extension"]["templates"],
        json!({ "language": "jinja", "names": ["index", "parts/nav", "post"] })
    );

    let plugin = Package::plugin("acme/gallery", "1.2.0")
        .signed(&acme())
        .unwrap();
    let folder = shop.offer("gallery", &plugin);
    let (report, _) = shop.run(&["validate", &folder], 0);
    assert!(!report.contains("templates"), "{report}");
    let report = shop.report(&["validate", &folder], 0);
    assert_eq!(report["extension"]["templates"], Value::Null);

    let folder = shop.offer("gallery", &theme());
    let site = ["install", folder.as_str(), "--site", "site/repository"];
    let report = shop.report(&site, 0);
    assert_eq!(report["extension"]["templates"]["names"][2], "post");
}

#[test]
fn a_problem_of_a_template_is_told_with_its_place_and_help_and_nothing_is_installed() {
    let shop = Shop::new();
    let folder = shop.offer("gallery", &broken());
    for command in [
        vec!["validate", &folder],
        vec!["install", &folder, "--site", "site/repository"],
    ] {
        let (output, errors) = shop.run(&command, 65);
        assert_eq!(output, "");
        assert!(
            errors.starts_with("error[template-unsafe-place]: "),
            "{errors}"
        );
        let file = Path::new(&Shop::shown(Path::new(&folder)))
            .join("templates")
            .join("post.html");
        assert!(
            errors.contains(&format!("  --> {}:1:9\n", file.display())),
            "{errors}"
        );
        assert!(errors.contains("  = help: "), "{errors}");
        let report = shop.report(&command, 65);
        assert_eq!(report["reason"], "template-unsafe-place");
        assert_eq!(problem_codes(&report), ["template-unsafe-place"]);
    }
    assert!(!shop.installed().exists(), "nothing is installed");
}

#[test]
fn an_installed_theme_whose_templates_do_not_compile_is_a_problem_of_the_site() {
    let shop = Shop::new();
    broken().write(&shop.installed()).unwrap();
    assert_eq!(codes(&shop), ["template-unsafe-place"]);
    theme().write(&shop.installed()).unwrap();
    assert_eq!(codes(&shop), Vec::<String>::new());
}

/// FR-014: the site is served without a theme whose templates do not compile.
#[test]
fn a_server_warns_of_a_theme_whose_templates_do_not_compile_and_serves_without_it() {
    let site = site(&[("acme/gallery", &broken())]);
    let (output, errors) = told(&site);
    assert!(output.contains("\nextensions  none\n"), "{output}");
    let warning = "warning: the extension extensions/acme/gallery is not loaded: ";
    assert!(errors.starts_with(warning), "{errors}");
    assert!(errors.contains(" (template-unsafe-place); "), "{errors}");
}

/// The fenced blocks of docs/guide/templates.md after its heading `## A small theme`, in order.
fn example() -> Vec<&'static str> {
    let docs = include_str!("../../../../docs/guide/templates.md");
    let after = docs
        .split_once("\n## A small theme\n")
        .map_or("", |(_, after)| after);
    after
        .split("```")
        .skip(1)
        .step_by(2)
        .map(|block| block.split_once('\n').map_or("", |(_, code)| code))
        .collect()
}

#[test]
fn the_small_theme_of_the_documentation_renders_as_it_says() {
    let blocks = example();
    let [manifest, base, nav, post, context, page] = blocks.as_slice() else {
        assert_eq!(blocks.len(), 6, "{blocks:?}");
        return;
    };
    let sandbox = crate::site::Sandbox::new().unwrap();
    let folder = sandbox.work().join("plain");
    std::fs::create_dir_all(folder.join("templates").join("parts")).unwrap();
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    for (path, text) in [
        ("extension.toml", manifest),
        ("assets/site.css", &"body { margin: 0 }\n"),
        ("templates/base.html", base),
        ("templates/parts/nav.html", nav),
        ("templates/post.html", post),
    ] {
        std::fs::write(folder.join(path), text).unwrap();
    }
    std::fs::write(folder.join("module.wasm"), modules::theme()).unwrap();
    std::fs::write(sandbox.work().join("context.toml"), context).unwrap();
    let args = [
        "theme",
        "render",
        "plain",
        "post",
        "--context",
        "context.toml",
        "--time-zone",
        "Europe/Lisbon",
    ];
    let output = sandbox.run(&args, &[]).unwrap();
    crate::site_repository::assert_status(&output, 0);
    assert_eq!(crate::process::text(&output.stdout), *page);
}
