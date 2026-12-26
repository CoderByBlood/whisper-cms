//! The commands for the author of a child theme, on a computer that has nothing but `whisper`
//! (specs/033-child-themes US3 and contracts/whisper-cli.md).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use testkit::packages::Package;

use crate::child::{CHILD, child, show};
use crate::default_theme::{DEFAULT, VERSION, folder, shown_by_default, test_site};
use crate::extensions::{Shop, acme, check_report};
use crate::process::text;
use crate::sdk_serve::files_of;
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::assert_status;
use crate::type_list::conforms;

/// The files of a new child theme.
const FILES: [&str; 7] = [
    "extension.toml",
    "tests/pages.toml",
    "tests/site/site.toml",
    "tests/site/content/posts/first.md",
    "tests/site/content/pages/about.md",
    "README.md",
    ".gitignore",
];

/// No program can be found.
const NOTHING: [(&str, &str); 1] = [("PATH", "")];

/// What `whisper args` says to people in `shop`: its output, and then its errors.
fn said(shop: &Shop, args: &[&str], status: i32) -> String {
    let output = shop.whisper(args, &NOTHING);
    assert_status(&output, status);
    text(&output.stdout) + &text(&output.stderr)
}

/// The report in JSON of `whisper args`, as its schema has it.
fn report(shop: &Shop, args: &[&str], status: i32) -> Value {
    let args = [args, &["--format", "json"]].concat();
    let output = shop.whisper(&args, &NOTHING);
    assert_status(&output, status);
    assert_eq!(text(&output.stderr), "");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema = match args[..2] {
        ["theme", _] => include_str!("../../../../docs/schemas/theme-parts.schema.json"),
        ["extension", "test"] => {
            include_str!("../../../../docs/schemas/extension-test.schema.json")
        }
        _ => {
            check_report(&report);
            return report;
        }
    };
    let schema: Value = serde_json::from_str(schema).unwrap();
    let part = match report["outcome"].as_str().unwrap() {
        "passed" | "failed" => "tested",
        other => other,
    };
    conforms(&schema, &schema["$defs"][part], &report, "$");
    report
}

/// The reason of the refusal of `whisper args`, and what it says.
fn refused(shop: &Shop, args: &[&str], status: i32) -> (String, String) {
    let report = report(shop, args, status);
    assert_eq!(report["outcome"], "refused");
    let field = |name: &str| report[name].as_str().unwrap().to_owned();
    (field("reason"), field("message"))
}

/// A new child of `parent` in the folder `harbour`, whose path this gives.
fn new_child(shop: &Shop, parent: &str) -> String {
    let made = [
        "extension",
        "new",
        "harbour",
        "--id",
        CHILD,
        "--parent",
        parent,
    ];
    said(shop, &made, 0);
    arg(&shop.work().join("harbour"))
}

/// The package of a child theme in `folder`, sealed and signed.
fn signed(folder: &Path) -> Package {
    let files = files_of(folder).into_iter();
    let package = files.fold(child(""), |all, (path, bytes)| all.with(&path, &bytes));
    package.signed(&acme()).unwrap()
}

/// Writes `package` in the site of `shop`, as if it was installed.
fn install(shop: &Shop, id: &str, package: &Package) {
    let parts = id.split('/');
    let place = parts.fold(shop.site().join("extensions"), |all, part| all.join(part));
    package.write(&place).unwrap();
}

/// A theme without a parent, unlike the default theme.
fn plain(version: &str) -> Package {
    Package::theme("acme/plain", version).manifest_with("\"^0.3\"", "\"^0.3.9\"")
}

#[test]
fn a_child_is_made_tested_and_shown_with_nothing_but_whisper() {
    let shop = Shop::new();
    let made = [
        "extension",
        "new",
        "harbour",
        "--id",
        CHILD,
        "--parent",
        DEFAULT,
    ];
    let words = said(&shop, &made, 0);
    assert!(
        words.starts_with("wrote the child theme acme/harbour, in "),
        "{words}"
    );
    assert!(words.contains("\n  whisper theme parts\n"), "{words}");
    let from = format!("parent     {DEFAULT} {VERSION}, the one that comes with whisper\n");
    assert!(words.ends_with(&from), "{words}");
    let project = arg(&shop.work().join("harbour"));
    let (package, id) = (format!("{project}/package"), ["--id", CHILD]);
    let again = [
        &["extension", "new", "other"],
        &id[..],
        &["--parent", DEFAULT],
    ]
    .concat();
    let written = report(&shop, &again, 0);
    assert_eq!(written["files"], json!(FILES));
    assert_eq!(written["language"], json!(null));
    let default = json!({"id": DEFAULT, "version": VERSION, "from": "whisper"});
    assert_eq!(written["parent"], default);
    // Unchanged, it builds, passes its tests, and is valid.
    let built = report(&shop, &["extension", "build", &project], 0);
    assert_eq!(built["parent"], default);
    assert_eq!(built["module_bytes"], json!(null));
    assert_eq!(built["presentation_files"], json!(0));
    let own = fs::read(Path::new(&project).join("extension.toml")).unwrap();
    assert_eq!(
        files_of(Path::new(&package)),
        [("extension.toml".to_owned(), own)]
    );
    let tested = report(&shop, &["extension", "test", &project], 0);
    assert_eq!(tested["parent"], default);
    assert_eq!(tested["files"][0]["tests"][0]["passed"], json!(true));
    said(&shop, &["extension", "seal", &package], 0);
    signed(Path::new(&package))
        .write(Path::new(&package))
        .unwrap();
    let valid = said(&shop, &["extension", "validate", &package], 0);
    let theirs = format!("acme/harbour 0.1.0, with its parent {DEFAULT} {VERSION}\n");
    assert!(valid.contains(&theirs), "{valid}");
    assert!(valid.ends_with(&from), "{valid}");
    // Its pages are the parent's.
    let site = shown_by_default(&test_site());
    let addresses = ["/", "/2026/12/17/first/", "/about/team/", "/nothing/"];
    let pages = |server: &Serving| addresses.map(|address| server.get(address).text());
    let before = pages(&Serving::start(&site, &[]));
    show(&site, signed(Path::new(&package)));
    assert_eq!(pages(&Serving::start(&site, &[])), before);
}

#[test]
fn files_of_the_parent_are_listed_and_taken_over() {
    let shop = Shop::new();
    let project = new_child(&shop, DEFAULT);
    let at = ["--project", &project];
    let take = |files: &[&'static str]| -> Vec<&str> { [&["theme", "take"], files, &at].concat() };
    let [footer, style] = ["templates/parts/footer.html", "assets/site.css"];
    let words = said(&shop, &take(&[footer]), 0);
    assert!(
        words.ends_with("took       templates/parts/footer.html\n"),
        "{words}"
    );
    let taken = report(&shop, &take(&[style, style]), 0);
    assert_eq!(taken["files"], json!([style]));
    let own = |path: &str| fs::read(Path::new(&project).join(path));
    for path in [footer, style] {
        assert_eq!(own(path).unwrap(), fs::read(folder().join(path)).unwrap());
    }
    // One that is there stays as it is, and then none is taken.
    fs::write(Path::new(&project).join(footer), "mine").unwrap();
    for files in [["assets/mode.js", footer], [footer, "templates/404.html"]] {
        let (reason, message) = refused(&shop, &take(&files), 1);
        assert_eq!(reason, "already-there");
        assert!(message.contains(footer), "{message}");
        assert!(own(files[0]).is_ok_and(|text| text == b"mine") || own(files[0]).is_err());
        assert!(own("templates/404.html").is_err());
    }
    assert_eq!(own(footer).unwrap(), b"mine");
    // Only templates and assets of the parent can be had, whatever the path.
    let outside = [
        "../extension.toml",
        "module.wasm",
        "extension.toml",
        "templates/fotter.html",
    ];
    for file in outside {
        let (reason, message) = refused(&shop, &take(&["templates/404.html", file]), 1);
        assert_eq!(reason, "not-in-parent", "{file}");
        assert!(message.contains("; the closest is `"), "{message}");
        assert!(own("templates/404.html").is_err());
    }
    fs::write(Path::new(&project).join("templates/x.html"), "").unwrap();
    // What there is now.
    let listed = report(&shop, &["theme", "parts", &project], 0);
    let state = |name: &str| {
        let parts = listed["parts"].as_array().unwrap();
        let part = parts.iter().find(|part| part["name"] == name).unwrap();
        (part["kind"].clone(), part["state"].clone())
    };
    assert_eq!(state(footer), (json!("template"), json!("overridden")));
    assert_eq!(
        state("templates/x.html"),
        (json!("template"), json!("added"))
    );
    assert_eq!(state(style), (json!("asset"), json!("overridden")));
    assert_eq!(
        state("assets/mode.js"),
        (json!("asset"), json!("inherited"))
    );
    let words = said(&shop, &["theme", "parts", &project], 0);
    assert!(
        words.contains("\noverridden templates/parts/footer.html\n"),
        "{words}"
    );
    let built = report(&shop, &["extension", "build", &project], 0);
    assert_eq!(built["overrides"], json!([style, footer]));
    assert_eq!(built["adds"], json!(["templates/x.html"]));
}

/// Where a folder is needed, the project has a file.
#[test]
fn nothing_is_left_of_files_that_cannot_all_be_taken() {
    let shop = Shop::new();
    let theirs = plain("1.0.0").with("assets/z.css/b.css", b"b");
    shop.offer("plain", &theirs);
    let project = new_child(&shop, "plain");
    let own = Path::new(&project).join("assets");
    fs::create_dir(&own).unwrap();
    fs::write(own.join("z.css"), "mine").unwrap();
    let files = [
        "assets/z.css/b.css",
        "templates/post.html",
        "assets/css/site.css",
    ];
    let place = ["--project", &project, "--parent", "plain"];
    let take = [&["theme", "take"], &files[..], &place].concat();
    let (reason, _) = refused(&shop, &take, 73);
    assert_eq!(reason, "cannot-write");
    let left = files_of(Path::new(&project));
    let left = left.iter().map(|(path, _)| path.as_str());
    let left: Vec<_> = left.filter(|path| !FILES.contains(path)).collect();
    assert_eq!(left, ["assets/z.css"]);
}

/// `--parent`, then the site, then the default theme (research R12).
#[test]
fn the_parent_is_where_it_is_looked_for_first() {
    let shop = Shop::new();
    let offered = shop.offer("plain", &plain("1.3.0"));
    let project = new_child(&shop, &offered);
    let manifest = fs::read_to_string(Path::new(&project).join("extension.toml")).unwrap();
    assert!(
        manifest.contains("id = \"acme/plain\"\nversion = \"^1.3.0\""),
        "{manifest}"
    );
    let build = ["extension", "build", &project];
    let parts = ["theme", "parts", &project];
    // Nowhere.
    let (reason, message) = refused(&shop, &build, 66);
    assert_eq!(reason, "parent-not-found");
    assert!(message.contains("it is not installed in "), "{message}");
    assert_eq!(refused(&shop, &parts, 66).0, "parent-not-found");
    // Without settings there is no site to look in.
    let nowhere = [NOTHING[0], ("WHISPER_SETTINGS", "none.toml")];
    let output = shop.whisper(&build, &nowhere);
    assert_status(&output, 66);
    assert!(!text(&output.stderr).contains("not installed in"));
    // In the folder, in the site that the settings name, and in one that is named.
    let from = |args: &[&str]| {
        let parent = &report(&shop, args, 0)["parent"];
        (parent["from"].clone(), parent["version"].clone())
    };
    let named = |more: &[&'static str]| from(&[&build, more].concat());
    assert_eq!(
        named(&["--parent", "plain"]),
        (json!("folder"), json!("1.3.0"))
    );
    install(&shop, "acme/plain", &plain("1.4.0"));
    assert_eq!(named(&[]), (json!("site"), json!("1.4.0")));
    assert_eq!(
        named(&["--parent", "plain"]),
        (json!("folder"), json!("1.3.0"))
    );
    let other = shop.work().join("other/extensions/acme/plain");
    plain("1.5.0").write(&other).unwrap();
    assert_eq!(named(&["--site", "other"]), (json!("site"), json!("1.5.0")));
    // A name finds the same.
    let new = |parent: &str| {
        let args = [
            "extension",
            "new",
            "p",
            "--id",
            "acme/p",
            "--parent",
            parent,
        ];
        args.map(str::to_owned)
    };
    let made = new("acme/plain");
    let made: Vec<_> = made.iter().map(String::as_str).collect();
    assert_eq!(from(&made), (json!("site"), json!("1.4.0")));
    // What is named and is not it.
    let elsewhere = |more: &[&'static str]| refused(&shop, &[&build, more].concat(), 66);
    shop.offer("other-theme", &Package::theme("acme/other", "1.0.0"));
    let (reason, message) = elsewhere(&["--parent", "other-theme"]);
    assert_eq!(reason, "parent-not-found");
    assert!(
        message.ends_with("this is acme/other, and the parent is acme/plain"),
        "{message}"
    );
    assert_eq!(elsewhere(&["--parent", "nowhere"]).0, "parent-not-found");
    assert_eq!(elsewhere(&["--site", "nowhere"]).0, "not-found");
    // One with problems of its own, which are told of its files.
    shop.offer("plain", &plain("1.3.0").with("templates/a.txt", b""));
    let broken = [&build[..], &["--parent", "plain"]].concat();
    let words = said(&shop, &broken, 65);
    assert!(words.contains("the parent is invalid"), "{words}");
    // One of a version that does not fit, which is told of the project.
    install(&shop, "acme/plain", &plain("2.0.0"));
    let (reason, _) = refused(&shop, &build, 65);
    assert_eq!(reason, "parent-version");
    let words = said(&shop, &parts, 65);
    assert!(
        words.contains("the theme with its parent is invalid"),
        "{words}"
    );
}

#[test]
fn what_cannot_be_a_child_is_not_written() {
    let shop = Shop::new();
    let new = |parent: &str, more: &[&'static str]| -> Vec<String> {
        let args = [
            "extension",
            "new",
            "p",
            "--id",
            "acme/p",
            "--parent",
            parent,
        ];
        args.iter()
            .chain(more)
            .map(|one| (*one).to_owned())
            .collect()
    };
    let told = |args: Vec<String>, status| {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        refused(&shop, &args, status).0
    };
    assert_eq!(told(new("acme/nope", &[]), 66), "parent-not-found");
    assert_eq!(told(new("no theme", &[]), 66), "parent-not-found");
    shop.offer("child", &Package::child(CHILD, "1.0.0", (DEFAULT, "^0.1")));
    assert_eq!(told(new("child", &[]), 65), "parent-has-parent");
    shop.offer("plugin", &Package::plugin("acme/plugin", "1.0.0"));
    assert_eq!(told(new("plugin", &[]), 65), "parent-not-a-theme");
    fs::create_dir(shop.work().join("p")).unwrap();
    fs::write(shop.work().join("p/mine"), "").unwrap();
    assert_eq!(told(new(DEFAULT, &[]), 73), "not-empty");
    // Of the ways to say what to make, one, and only one.
    for more in [
        ["--language", "rust"],
        ["--kind", "theme"],
        ["--sdk", "git:v1"],
    ] {
        let args = new(DEFAULT, &more);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        said(&shop, &args, 2);
    }
    let words = said(&shop, &["extension", "new", "q", "--id", "acme/q"], 2);
    assert!(
        words.contains("--language") && words.contains("--parent"),
        "{words}"
    );
    // The commands for children refuse other projects.
    let plain = shop.offer("plain", &plain("1.0.0"));
    let (reason, _) = refused(&shop, &["theme", "parts", &plain], 65);
    assert_eq!(reason, "not-a-child");
    let (reason, _) = refused(&shop, &["extension", "build", &plain], 65);
    assert_eq!(reason, "not-a-child");
    let missing = ["theme", "take", "assets/a.css", "--project"];
    let gone = [&missing[..], &["nowhere"]].concat();
    assert_eq!(refused(&shop, &gone, 66).0, "not-found");
    let empty = [&missing[..], &["plugin"]].concat();
    assert_eq!(refused(&shop, &empty, 65).0, "not-a-child");
    // One with a mistake of its own.
    let project = new_child(&shop, DEFAULT);
    fs::write(Path::new(&project).join("extension.toml"), "schema = 1\n").unwrap();
    let (reason, _) = refused(&shop, &["theme", "parts", &project], 65);
    assert_eq!(reason, "missing-setting");
}

/// FR-025: without its parent, a package is never called good.
#[test]
fn a_package_whose_parent_is_not_there_is_checked_as_far_as_it_can_be() {
    let shop = Shop::new();
    let child = Package::child(CHILD, "1.0.0", ("acme/plain", "^1"));
    let child = child.with("templates/post.html", b"{% include \"parts/x\" %}");
    let package = shop.offer("package", &child.clone().signed(&acme()).unwrap());
    let validate = ["extension", "validate", &package];
    let (reason, message) = refused(&shop, &validate, 66);
    assert_eq!(reason, "parent-not-found");
    assert!(
        message.contains("but not whether it fits its parent"),
        "{message}"
    );
    // With it, what does not fit is told.
    let words = {
        install(&shop, "acme/plain", &plain("1.0.0"));
        said(&shop, &validate, 65)
    };
    assert!(words.contains("parts/x"), "{words}");
    let theirs = plain("1.0.0").with("templates/parts/x.html", b"x");
    shop.offer("plain", &theirs);
    let named = [&validate[..], &["--parent", "plain"]].concat();
    let valid = report(&shop, &named, 0);
    assert_eq!(valid["parent"]["from"], "folder");
    assert_eq!(valid["overrides"], json!(["templates/post.html"]));
    // Another extension has no parent.
    let other = shop.offer("other", &plain("1.0.0").signed(&acme()).unwrap());
    let valid = report(&shop, &["extension", "validate", &other], 0);
    assert_eq!(
        (&valid["parent"], &valid["adds"]),
        (&json!(null), &json!([]))
    );
}

/// FR-031: a test says which theme a template must be from.
#[test]
fn a_test_of_a_child_expects_templates_of_one_of_the_two() {
    let shop = Shop::new();
    let project = new_child(&shop, DEFAULT);
    let place = Path::new(&project).join("tests/pages.toml");
    let written = fs::read_to_string(&place).unwrap();
    let expecting = |theme: &str| {
        let expected = format!("status = 200\ntheme = \"{theme}\"\n");
        fs::write(&place, written.replacen("status = 200\n", &expected, 1)).unwrap();
    };
    let tested = |status| {
        said(&shop, &["extension", "build", &project], 0);
        report(&shop, &["extension", "test", &project], status)
    };
    expecting(DEFAULT);
    tested(0);
    expecting(CHILD);
    let failed = tested(1);
    let step = &failed["files"][0]["tests"][0]["steps"][0];
    let difference = &step["differences"][0];
    assert_eq!(difference["field"], "theme");
    assert_eq!(difference["found"], DEFAULT);
    let take = [
        "theme",
        "take",
        "templates/home.html",
        "--project",
        &project,
    ];
    said(&shop, &take, 0);
    let passed = tested(0);
    let step = &passed["files"][0]["tests"][0]["steps"][0];
    assert_eq!(step["answer"]["theme"], CHILD);
    // A package that does not fit the parent has no tests.
    let nowhere = ["extension", "test", &project, "--parent", "nowhere"];
    assert_eq!(refused(&shop, &nowhere, 66).0, "parent-not-found");
}

/// `whisper theme render`, for a child and its parent.
#[test]
fn a_template_of_either_theme_is_rendered() {
    let shop = Shop::new();
    let theirs = plain("1.0.0")
        .with("templates/theirs.html", b"theirs, {% include \"part\" %}")
        .with("templates/part.html", b"their part")
        .with("templates/broken.html", b"{{ range(-1, 2, 0) }}");
    let theirs = shop.offer("plain", &theirs);
    let child = Package::child(CHILD, "1.0.0", ("acme/plain", "^1"));
    let child = child.with("templates/part.html", b"our part");
    let folder = shop.offer("child", &child);
    let render = |name: &'static str| ["theme", "render", &folder, name].map(str::to_owned);
    let run = |name, more: &[&str], status| {
        let args = render(name);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        said(&shop, &[&args, more].concat(), status)
    };
    let with = ["--parent", &theirs];
    assert_eq!(run("theirs", &with, 0), "theirs, our part");
    let broken = run("broken", &with, 1);
    let place = Path::new(&Shop::shown(Path::new(&theirs))).join("templates");
    let place = place.join("broken.html").display().to_string();
    assert!(broken.contains(&place), "{broken}");
    assert!(run("theirs", &[], 66).contains("the parent acme/plain was not found"));
    // Problems of the child, and of the two together.
    let alone = child.clone().with("templates/a.txt", b"");
    shop.offer("child", &alone);
    assert!(run("theirs", &with, 1).contains("the theme is invalid"));
    shop.offer(
        "child",
        &child.with("templates/part.html", b"{% include \"no\" %}"),
    );
    let words = run("theirs", &with, 1);
    assert!(
        words.contains("the theme with its parent is invalid"),
        "{words}"
    );
}
