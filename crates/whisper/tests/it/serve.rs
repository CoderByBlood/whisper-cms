//! Process tests of starting `whisper serve` (specs/018-server-runtime/contracts/whisper-cli.md;
//! FR-001 to FR-009, SC-003, SC-008, SC-009).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::fs;
use std::net::TcpListener;
use std::process::{Output, Stdio};
use std::thread;
use std::time::Instant;

use serde_json::Value;

use crate::living::git;
use crate::process::{command, text};
use crate::serving::{Serving, whisper};
use crate::site_repository::{
    IDENTITIES, ONE, Site, TOKEN, TWO, assert_status, identities, short, site_toml,
};
use crate::type_list::conforms;

const HELLO: &[u8] = b"+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\n+++\nBody\n";

const HEALTH: &str = "/_whisper/health";

pub fn follows_the_schema(report: &Value) {
    let schema: Value =
        serde_json::from_str(include_str!("../../../../docs/schemas/serve.schema.json")).unwrap();
    let kind = if report["outcome"] == "serving" {
        "serving"
    } else {
        "refused"
    };
    conforms(&schema, &schema["$defs"][kind], report, "$");
}

/// Runs `whisper serve` where it cannot start.
fn serve(site: &Site, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut all = vec!["serve"];
    all.extend(args);
    site.whisper(&all, env, None)
}

/// Asserts that `whisper serve` does not start, for people and as JSON, with `status`, `reason`, and
/// `said` on standard error, and never says that it serves. Paths in `said` are written with `/`.
fn refused(site: &Site, args: &[&str], status: i32, reason: &str, said: &str) {
    let output = serve(site, args, &[]);
    assert_status(&output, status);
    let errors = text(&output.stderr).replace('\\', "/");
    assert!(errors.contains(said), "{errors}");
    assert!(!text(&output.stdout).contains("serving"), "{errors}");
    let mut json = args.to_vec();
    json.extend(["--format", "json"]);
    let output = serve(site, &json, &[]);
    assert_status(&output, status);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    follows_the_schema(&report);
    assert_eq!(report["outcome"], "refused");
    assert_eq!(report["reason"], reason, "{report}");
}

/// A site with one post, cloned.
fn pulled(environments: &str) -> Site {
    let site = Site::new(environments);
    site.commit("main", &[("content/posts/hello.md", HELLO)]);
    assert_status(&site.pull(&[]), 0);
    site
}

#[test]
fn the_first_start_clones_and_indexes_and_the_next_reuses() {
    let site = Site::new(ONE);
    let commit = site.commit("main", &[("content/posts/hello.md", HELLO)]);
    let first = Serving::start(&site, &[]);
    follows_the_schema(&first.report);
    assert_eq!(first.report["commit"], commit.as_str());
    assert_eq!(first.report["environment"], "production");
    assert_eq!(first.report["index"], "built");
    assert_eq!(first.get(HEALTH).status, 200);
    let fingerprint = first.report["fingerprint"].clone();
    // While it runs, no other server starts on its site directory, but the index can be built again.
    let again = ["--listen", "127.0.0.1:0"];
    refused(&site, &again, 75, "in_use", "another server");
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    assert_eq!(first.get("/").status, 200);
    first.kill();

    let second = Serving::pulled(&site, &[]);
    assert_eq!(second.report["index"], "reused");
    assert_eq!(second.report["fingerprint"], fingerprint);
    second.kill();

    // Another commit is another state, once somebody pulled it.
    site.commit("main", &[("content/posts/hello.md", HELLO), ("a", b"a")]);
    let third = Serving::pulled(&site, &[]);
    // Nothing but content could differ, so the index is brought to it (specs/039-live-content-updates).
    assert_eq!(third.report["index"], "updated");
    assert_ne!(third.report["fingerprint"], fingerprint);
    third.kill();
}

#[test]
fn each_step_is_told_and_an_address_that_is_taken_is_named() {
    let site = pulled(ONE);
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    let output = serve(&site, &["--listen", &address], &[]);
    assert_status(&output, 69);
    let commit = site.head("main");
    assert_eq!(
        text(&output.stdout),
        format!(
            "repository  production  main  {}\nintegrity   no problems\n\
             theme       none; the built-in pages are shown\n\
             index       built, 1 post, 0 pages\n",
            short(&commit)
        )
    );
    let errors = text(&output.stderr);
    assert!(
        errors.starts_with(&format!("error: cannot listen on {address}: ")),
        "{errors}"
    );
    assert!(errors.contains("--listen"), "{errors}");
    refused(
        &site,
        &["--listen", &address],
        69,
        "address_unavailable",
        "cannot listen",
    );
}

#[test]
fn an_option_comes_before_a_variable_and_a_variable_before_the_settings() {
    let site = pulled(TWO);
    let taken: Vec<TcpListener> = (0..3)
        .map(|_| TcpListener::bind("127.0.0.1:0").unwrap())
        .collect();
    let addresses: Vec<String> = taken
        .iter()
        .map(|listener| listener.local_addr().unwrap().to_string())
        .collect();
    let [set, variable, option] = <[String; 3]>::try_from(addresses).unwrap();
    let server = format!("[server]\nlisten = \"{set}\"\nenvironment = \"staging\"\n");
    site.settings(&site.origin.display().to_string(), &server);
    let variables = [
        ("WHISPER_LISTEN", variable.as_str()),
        ("WHISPER_ENVIRONMENT", "production"),
    ];
    let options = ["--listen", option.as_str(), "--environment", "staging"];
    for (args, env, address, environment) in [
        (&[][..], &[][..], &set, "staging"),
        (&[], &variables, &variable, "production"),
        (&options, &variables, &option, "staging"),
    ] {
        let output = serve(&site, args, env);
        assert_status(&output, 69);
        let start = format!("repository  {environment}  ");
        assert!(text(&output.stdout).starts_with(&start), "{args:?}");
        let error = format!("cannot listen on {address}: ");
        assert!(text(&output.stderr).contains(&error), "{args:?}");
    }
    let output = serve(&site, &[], &[("WHISPER_LISTEN", "localhost")]);
    assert_status(&output, 78);
}

#[test]
fn an_environment_must_be_one_of_the_site_s() {
    let site = pulled(TWO);
    refused(
        &site,
        &[],
        2,
        "environment_required",
        "(production, staging); name the one to serve with --environment",
    );
    refused(
        &site,
        &["--environment", "testing"],
        2,
        "unknown_environment",
        "testing",
    );
    for bad in [["--environment", "Not One"], ["--listen", "localhost:80"]] {
        assert_status(&serve(&site, &bad, &[]), 2);
    }
}

#[test]
fn what_does_not_stop_the_start_is_a_warning() {
    // Listening comes last, and ends each start here.
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    let site = pulled(ONE);
    let verified = site.head("main");
    let bad = site.commit_by("bo", "main", &[("README.md", b"Another\n")]);
    // Somebody got it without `whisper pull`, which would have refused it.
    let origin = site.origin.display().to_string();
    git(&site, &["pull", "--quiet", "--ff-only", &origin, "main"]);
    let output = serve(&site, &["--listen", &address], &[]);
    assert_status(&output, 69);
    let errors = text(&output.stderr);
    let said = format!("production (main): commit {} was refused", short(&bad));
    assert!(errors.contains(&said), "{errors}");
    assert!(text(&output.stdout).contains(short(&verified)));

    // Neither a remote with another history nor one that is gone keeps it from starting: it is not asked before.
    site.git.rewrite(&site.origin, "main").unwrap();
    for remote in [&origin, "https://127.0.0.1:1/site.git"] {
        site.settings(remote, "");
        let output = serve(&site, &["--listen", &address], &[]);
        assert_status(&output, 69);
        assert!(text(&output.stdout).contains(short(&verified)));
        assert!(!text(&output.stderr).contains("warning"), "{output:?}");
    }
}

#[test]
fn what_is_missing_from_the_settings_is_named() {
    let site = Site::new(ONE);
    let settings = site.work.join("settings.toml");
    let whole = fs::read_to_string(&settings).unwrap();
    let without = |name: &str| {
        let kept = whole.lines().filter(|line| !line.starts_with(name));
        fs::write(&settings, kept.collect::<Vec<_>>().join("\n")).unwrap();
    };
    without("trusted_commit");
    refused(&site, &[], 78, "no_trusted_commit", "trusted_commit");
    without("repository");
    refused(&site, &[], 78, "no_source", "repository");
    fs::write(&settings, "schema = 1\nunknown = 2\n").unwrap();
    refused(&site, &[], 78, "invalid", "unknown");
    site.settings(
        &site.origin.display().to_string(),
        "repository_certificate = \"none.pem\"",
    );
    refused(&site, &[], 78, "invalid_certificate", "none.pem");
    let output = command(&["serve"], &[]).output().unwrap();
    assert_status(&output, 2);
    assert!(text(&output.stderr).contains("WHISPER_SETTINGS"));
}

#[test]
fn a_clone_that_cannot_be_made_is_refused() {
    let site = Site::new(ONE);
    site.settings("https://127.0.0.1:1/site.git", "");
    refused(&site, &[], 69, "unreachable", "127.0.0.1");
    let server = site.serve(Some(TOKEN));
    refused(&site, &[], 2, "environment_required", "--environment");
    let named = ["--environment", "production"];
    refused(&site, &named, 77, "credentials_refused", "git.remote.token");
    drop(server);
}

#[test]
fn a_repository_with_problems_is_refused() {
    let site = pulled(ONE);
    let post = site.repository().join("content/posts/hello.md");
    fs::write(&post, "changed").unwrap();
    refused(&site, &[], 65, "not_sound", "content/posts/hello.md");
    refused(&site, &[], 65, "not_sound", "whisper integrity");
    fs::write(&post, HELLO).unwrap();
    let staging = site.git.run(&site.origin, &["branch", "-D", "staging"]);
    staging.unwrap();
    let toml = site_toml(TWO);
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    // A pull learns of the new environment, and the next one looks for its branch.
    assert_status(&site.pull(&[]), 0);
    refused(
        &site,
        &["--environment", "staging"],
        65,
        "missing_branch",
        "staging",
    );
}

#[test]
fn a_commit_that_is_not_valid_is_refused_with_its_problems() {
    for (file, bytes, said) in [
        ("site.toml", &b"schema = 1\n"[..], "site.toml"),
        (
            "content/posts/bad.md",
            b"+++\ntitle = 1\n+++\n",
            "content/posts/bad.md",
        ),
    ] {
        let site = pulled(ONE);
        site.commit("main", &[(file, bytes)]);
        assert_status(&site.pull(&[]), 0);
        refused(&site, &[], 78, "invalid", said);
    }
}

#[test]
fn a_trusted_commit_s_invalid_policy_is_refused() {
    // Only the trusted commit can bring one: every later commit with one is refused itself.
    let mut site = Site::new(ONE);
    site.trusted = site.commit("main", &[("policy/roles.toml", b"nothing = 1\n")]);
    site.settings(&site.origin.display().to_string(), "");
    refused(&site, &[], 78, "invalid", "policy/roles.toml");
}

#[test]
fn folders_that_cannot_be_written_are_named() {
    let site = pulled(ONE);
    let folder = site.work.join("site");
    fs::write(folder.join("cache"), "a file").unwrap();
    refused(&site, &[], 73, "unwritable", "cache");
    fs::remove_dir_all(folder.join("index")).unwrap();
    fs::write(folder.join("index"), "a file").unwrap();
    refused(&site, &[], 73, "unwritable", "index");
    fs::remove_file(folder.join("serve.lock")).unwrap();
    fs::create_dir(folder.join("serve.lock")).unwrap();
    refused(&site, &[], 73, "unwritable", "cannot write to");
}

#[test]
fn a_start_after_one_that_was_killed_is_a_normal_start() {
    const POINTS: u32 = 10;
    let site = Site::new(ONE);
    let body = "A line of the body of a post, to give it some weight.\n".repeat(20);
    let posts: Vec<(String, String)> = (0..300)
        .map(|at| {
            let hello = text(HELLO);
            (format!("content/posts/p{at}.md"), format!("{hello}{body}"))
        })
        .collect();
    let files: Vec<(&str, &[u8])> = posts
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_bytes()))
        .collect();
    site.commit("main", &files);
    let started = Instant::now();
    let first = Serving::start(&site, &[]);
    let whole = started.elapsed();
    let fingerprint = first.report["fingerprint"].clone();
    first.kill();
    for point in 0..POINTS {
        fs::remove_dir_all(site.work.join("site")).unwrap();
        let mut child = whisper(&site, &["serve", "--listen", "127.0.0.1:0"], &[])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        thread::sleep(whole * point / POINTS);
        child.kill().unwrap();
        child.wait().unwrap();
        let next = Serving::start(&site, &[]);
        assert_eq!(next.report["fingerprint"], fingerprint, "killed at {point}");
        next.kill();
    }
}

#[test]
fn a_start_after_one_that_was_killed_while_it_moved_a_branch_is_a_normal_start() {
    let site = pulled(ONE);
    site.commit("main", &[("content/posts/new.md", text(HELLO).as_bytes())]);
    let git = site.work.join("site/repository/.git");
    let records = git.join("whisper/references");
    fs::create_dir_all(&records).unwrap();
    fs::write(records.join("0"), "refs/heads/main\npacked-refs\n").unwrap();
    let lock = git.join("refs/heads/main.lock");
    fs::write(&lock, "").unwrap();
    Serving::start(&site, &[]).kill();
    assert!(!lock.exists());
}

/// The fingerprint of the fixed site below, which every platform must give. It changes with the
/// program's index schema and with what is indexed; then start the test, see that only that changed,
/// and write the new one here.
const FIXED: &str = "sha256:27558c2368e981305c03b55c8c21c8fea93fb42417a98df93ddce7cb7fe3e834";

/// A commit of the `git fast-import` stream of the fixed site.
fn fixed_commit(time: u32, from: &str, files: &[(&str, &str)]) -> String {
    let blobs: Vec<String> = files
        .iter()
        .map(|(path, bytes)| format!("M 100644 inline {path}\ndata {}\n{bytes}\n", bytes.len()))
        .collect();
    let blobs = blobs.concat();
    format!(
        "commit refs/heads/plain\ncommitter F <f@example.com> {time} +0000\ndata 1\nc\n{from}{blobs}\n"
    )
}

#[test]
fn every_platform_gives_the_same_fingerprint_to_the_same_commit() {
    let site = Site::new(ONE);
    let toml = format!(
        "{}\n[types.recipes]\nname = \"Recipes\"\n\n\
         [fields.recipes.minutes]\ntype = \"integer\"\n\n\
         [[redirects]]\nfrom = \"/old/\"\nto = \"/about/\"\n",
        site_toml(ONE)
    );
    let post = |title: &str, more: &str| {
        format!(
            "+++\ntitle = \"{title}\"\nauthor = \"ana\"\nstatus = \"published\"\n\
             date = 2026-12-17T00:00:00Z\n{more}+++\nA [link](../pages/about.md).\r\nEnd\n"
        )
    };
    let people = identities(crate::site_repository::PEOPLE);
    let stream = fixed_commit(
        1_790_000_000,
        &format!("from {}\n", site.trusted),
        &[
            ("site.toml", &toml),
            (IDENTITIES, &people),
            (
                "content/pages/about.md",
                "---\ntitle: About\nauthor: ana\nstatus: published\n---\nUs\n",
            ),
            (
                "content/posts/first.md",
                &post("First", "categories = [\"news\"]\ntags = [\"a\", \"b\"]\n"),
            ),
            // Composed and decomposed, which file systems treat differently.
            ("content/posts/caf\u{e9}.md", &post("Caf\u{e9}", "")),
            ("content/posts/zu\u{308}ge.md", &post("Zu\u{308}ge", "")),
            (
                "content/posts/Upper Case.md",
                &post("Upper", "slug = \"upper\"\n"),
            ),
            (
                "content/recipes/soup.md",
                &post("Soup", "\n[fields]\nminutes = 30\n"),
            ),
            (
                "content/taxonomies/categories.toml",
                "[[terms]]\npath = \"news\"\nname = \"News\"\n",
            ),
            ("media/A picture.jpg", "jpeg"),
        ],
    ) + &fixed_commit(
        1_790_000_100,
        "",
        &[(
            "content/posts/first.md",
            &post("Renamed", "slug = \"renamed\"\n"),
        )],
    );
    let commit = site.import(&stream);
    let server = Serving::start(&site, &[]);
    assert_eq!(server.report["commit"], commit.as_str());
    assert_eq!(server.report["fingerprint"], FIXED);
    server.kill();
}
