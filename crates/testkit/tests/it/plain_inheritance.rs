//! The plain reading of the rules is itself right for what is written in the spec.

use testkit::plain_inheritance::{PlainTheme, plain_theme, random_pair};

/// A theme with `files`, each of which has `name` as its text.
fn theme(name: &str, files: &[&str]) -> PlainTheme {
    let files = files.iter();
    PlainTheme {
        files: files
            .map(|file| ((*file).to_owned(), name.to_owned()))
            .collect(),
        ..PlainTheme::default()
    }
}

fn offering(theme: PlainTheme, template: &str, kind: &str) -> PlainTheme {
    PlainTheme {
        offers: [(template.to_owned(), kind.to_owned())].into(),
        ..theme
    }
}

#[test]
fn what_the_child_does_not_have_is_the_parents() {
    let parent = theme("parent", &["templates/index.html", "assets/site.css"]);
    let parent = offering(parent, "index", "post");
    let child = theme("child", &["assets/site.css", "templates/wide.html"]);
    let mut child = offering(child, "wide", "page");
    let both = plain_theme(&child, &parent).unwrap();
    let files: Vec<_> = both.files.iter().collect();
    let has = |name: &str, own| (name.to_owned(), own);
    assert_eq!(
        files,
        [
            (&"assets/site.css".to_owned(), &has("child", true)),
            (&"templates/index.html".to_owned(), &has("parent", false)),
            (&"templates/wide.html".to_owned(), &has("child", true)),
        ]
    );
    assert_eq!(both.offers.get("wide").map(String::as_str), Some("page"));
    assert_eq!(both.refused.len(), 0);
    child.accepts = [("scripts".to_owned(), false), ("status".to_owned(), true)].into();
    let mut strict = parent;
    strict.accepts = [("status".to_owned(), false), ("headers".to_owned(), false)].into();
    let both = plain_theme(&child, &strict).unwrap();
    assert!(both.refused.iter().eq(["headers", "scripts"]));
}

#[test]
fn some_pairs_do_not_fit() {
    let parent = theme("parent", &["assets/site.css"]);
    let alone = theme("child", &[]);
    assert!(plain_theme(&alone, &parent).is_some());
    assert_eq!(
        plain_theme(&theme("child", &["assets/Site.css"]), &parent),
        None
    );
    assert_eq!(
        plain_theme(&offering(alone.clone(), "wide", "page"), &parent),
        None
    );
    let declaring = |theme: PlainTheme| PlainTheme {
        settings: ["accent".to_owned()].into(),
        ..theme
    };
    let giving = PlainTheme {
        defaults: [("accent".to_owned(), "red".to_owned())].into(),
        ..alone.clone()
    };
    assert_eq!(plain_theme(&giving, &parent), None);
    assert!(plain_theme(&giving, &declaring(parent.clone())).is_some());
    assert_eq!(plain_theme(&declaring(alone), &declaring(parent)), None);
}

#[test]
fn random_pairs_are_the_same_each_time_and_fit_as_often_as_not() {
    let fit = (0..1_000).filter(|seed| {
        let (child, parent) = random_pair(*seed);
        assert_eq!(
            (&child, &parent),
            (&random_pair(*seed).0, &random_pair(*seed).1)
        );
        plain_theme(&child, &parent).is_some()
    });
    let fit = fit.count();
    assert!((250..900).contains(&fit), "{fit}");
}

#[test]
fn the_tables_of_a_manifest_say_everything() {
    let whole = PlainTheme {
        files: theme("", &["templates/wide.html"]).files,
        offers: [("wide".to_owned(), "page".to_owned())].into(),
        accepts: [("status".to_owned(), true)].into(),
        settings: ["tone".to_owned()].into(),
        defaults: [("accent".to_owned(), "red".to_owned())].into(),
    };
    assert_eq!(
        whole.tables(),
        "[defaults]\naccent = \"red\"\n[settings.tone]\ntype = \"text\"\n[capabilities.read-settings]\n\
         need = \"optional\"\n[accepts]\nstatus = true\n[templates.offers.wide]\nname = \"One\"\n\
         kinds = [\"page\"]\n"
    );
    assert_eq!(PlainTheme::default().tables(), "");
}
