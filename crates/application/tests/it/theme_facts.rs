//! What a theme is told of a request and of what was found (specs/025-theme-runtime FR-010, FR-011,
//! data-model.md *The data that a theme gets*).

use application::extensions::RequestFacts;
use application::proposals::BeforePage;
use application::serving::Answers as _;

use domain::extension::ShownText;
use domain::media::{Library, MediaProvider, ProviderValues, Widths, WrittenVariants};

use crate::history::{SITE, published};
use crate::served::{BLOG, Served, ask};
use crate::themed::{asking, called, found, now, post, site, site_at, site_with};

/// A site shown through a theme that answers everything.
fn shown(files: &[(&str, &str)]) -> Served {
    asking(site(files), &[])
}

const TERMS: &str = "[[terms]]\npath = \"guides\"\nname = \"Guides\"\ndescription = \"How to.\"\n\
                     [[terms]]\npath = \"guides/rust\"\nname = \"Rust\"\n";

#[test]
fn a_post_has_all_its_fields() {
    let fields = "updated = 2026-01-05T00:00:00Z\nexcerpt = \"Short.\"\nfeatured_image = { file = \"2026/a b.jpg\", alt = \"A bowl\" }\n\
                  sticky = true\ncategories = [\"guides/rust\"]\ntags = [\"new\"]";
    let served = shown(&[
        ("content/taxonomies/categories.toml", TERMS),
        ("content/posts/hello.md", &post("Hello", 2, fields, "Hi\n")),
        ("media/2026/a b.jpg", "picture"),
    ]);
    assert_eq!(
        found(&served, "/2026/01/02/hello/"),
        concat!(
            r#"{"item":{"address":"/2026/01/02/hello/","author":"ana","author_address":"/author/ana/","#,
            r#""body":{"$value":"found.item.body"},"date":"2026-01-02T00:00:00Z","#,
            r#""excerpt":"Short.","fields":{},"image":"/media/2026/a%20b.jpg","kind":"post","#,
            r#""picture":{"address":"/media/2026/a%20b.jpg","alt":"A bowl","decorative":false,"#,
            r#""name":"a b.jpg","size":7,"type":"image/jpeg"},"#,
            r#""slug":"hello","sticky":true,"terms":{"categories":[{"address":"#,
            r#""/category/guides/rust/","name":"Rust","path":"guides/rust","slug":"rust"}],"#,
            r#""tags":[{"address":"/tag/new/","name":"new","path":"new","slug":"new"}]},"#,
            r#""title":"Hello","type":"post","updated":"2026-01-05T00:00:00Z"},"kind":"post"}"#
        )
    );
}

#[test]
fn a_page_has_its_parent_and_no_field_that_is_not_set() {
    let served = shown(&[
        ("content/pages/about.md", &published("", "Us\n")),
        (
            "content/pages/team.md",
            &published("parent = \"about\"", "We\n"),
        ),
    ]);
    let team = found(&served, "/about/team/");
    assert!(
        team.contains(r#""parent":{"address":"/about/","title":"T"}"#),
        "{team}"
    );
    for unset in [
        "date",
        "updated",
        "image",
        "sticky",
        "picture",
        "gallery",
        "attachments",
        "media",
    ] {
        assert!(!team.contains(&format!("\"{unset}\"")), "{unset}: {team}");
    }
    assert!(!found(&served, "/about/").contains("parent"));
}

#[test]
fn the_page_of_an_item_knows_all_that_is_above_it() {
    let served = shown(&[
        ("content/pages/about.md", &published("", "Us\n")),
        (
            "content/pages/team.md",
            &published("parent = \"about\"", "We\n"),
        ),
        (
            "content/pages/ana.md",
            &published("parent = \"team\"", "I\n"),
        ),
    ]);
    let ana = found(&served, "/about/team/ana/");
    let parents = concat!(
        r#""parents":[{"address":"/about/","title":"T"},"#,
        r#"{"address":"/about/team/","title":"T"}]"#
    );
    assert!(ana.contains(parents), "{ana}");
}

#[test]
fn the_page_of_a_dated_item_knows_where_its_author_s_items_are() {
    let served = shown(&[
        ("content/posts/a.md", &post("A", 2, "", "Text\n")),
        ("content/recipes/soup.md", &post("Soup", 2, "", "Hi\n")),
        ("content/pages/about.md", &published("", "Us\n")),
    ]);
    let a = found(&served, "/2026/01/02/a/");
    assert!(a.contains(r#""author_address":"/author/"#), "{a}");
    let address = a.split(r#""author_address":""#).nth(1).unwrap();
    let address = address.split('"').next().unwrap();
    assert!(titles(&found(&served, address)).contains(&"A"));
    // The items of a listing, and pages, have none.
    assert!(!found(&served, "/").contains("author_address"));
    assert!(!found(&served, "/about/").contains("author_address"));
}

#[test]
fn an_item_of_a_declared_type_has_its_custom_fields_with_defaults() {
    let best = "\n[fields]\nservings = 4\nrating = 4\nvegan = true\nseason = 2026-03-01T00:00:00Z\n\
                subtitle = \"Hot\"\ningredients = [\"lime\", \"rice\"]\nnotes = \"Long\"\n\
                source = \"https://example.org/soup\"\nphoto = { file = \"soup.jpg\", alt = \"Soup\" }\nmore = [\"a.mp3\", \"b.pdf\"]\n\
                related = [\"recipes/curry\", \"recipes/secret\"]\nbest = \"recipes/secret\"";
    let hidden = post("Secret", 3, "", "No\n").replace("published", "draft");
    let served = shown(&[
        ("content/recipes/soup.md", &post("Soup", 2, best, "Hi\n")),
        ("content/recipes/curry.md", &post("Curry", 3, "", "Hi\n")),
        ("content/recipes/secret.md", &hidden),
        ("media/soup.jpg", "picture"),
        ("media/a.mp3", "sound"),
        ("media/b.pdf", "text"),
    ]);
    let soup = found(&served, "/recipes/soup/");
    let fields = concat!(
        r#""fields":{"cuisine":"thai","ingredients":["lime","rice"],"#,
        r#""more":["/media/a.mp3","/media/b.pdf"],"notes":"Long","#,
        r#""photo":"/media/soup.jpg","rating":4.0,"#,
        r#""related":[{"address":"/recipes/curry/","title":"Curry"}],"#,
        r#""season":"2026-03-01T00:00:00Z","servings":4,"source":"https://example.org/soup","#,
        r#""subtitle":"Hot","vegan":true}"#
    );
    assert!(soup.contains(fields), "{soup}");
    let media = concat!(
        r#""media":{"more":[{"address":"/media/a.mp3","name":"a.mp3","size":5,"type":"audio/mpeg"},"#,
        r#"{"address":"/media/b.pdf","name":"b.pdf","size":4,"type":"application/pdf"}],"#,
        r#""photo":{"address":"/media/soup.jpg","alt":"Soup","decorative":false,"name":"soup.jpg","#,
        r#""size":7,"type":"image/jpeg"}}"#
    );
    assert!(soup.contains(media), "{soup}");
    assert!(soup.contains(r#""kind":"item""#) && soup.contains(r#""type":"recipes""#));
    assert!(!soup.contains("ecret"), "{soup}");
    assert_eq!(
        called(&served)
            .1
            .matches(r#""found":"item:recipes""#)
            .count(),
        1
    );
}

#[test]
fn an_image_elsewhere_keeps_its_address() {
    let image = "featured_image = { file = \"https://example.org/a.jpg\", alt = \"A\" }";
    let served = shown(&[("content/posts/a.md", &post("A", 2, image, "Hi\n"))]);
    let text = found(&served, "/2026/01/02/a/");
    assert!(
        text.contains(r#""image":"https://example.org/a.jpg""#),
        "{text}"
    );
}

#[test]
fn media_have_all_that_is_known_of_them() {
    let fields = "featured_image = { file = \"line.svg\", decorative = true }\n\
                  gallery = [{ file = \"big.png\", alt = \"Big\", caption = \"At dawn\" }, \
                  { file = \"https://example.org/a\", alt = \"A\", width = 30, height = 20 }]\n\
                  attachments = [{ file = \"route.pdf\", name = \"The route\" }, { file = \"data.xyz\" }]";
    let big = testkit::conformance::picture_reader::png(400, 300);
    let big = String::from_utf8_lossy(&big).into_owned();
    let served = shown(&[
        ("content/posts/a.md", &post("A", 2, fields, "Hi\n")),
        ("content/posts/b.md", &post("B", 1, "", "Hi\n")),
        ("media/line.svg", "<svg/>"),
        ("media/big.png", &big),
        ("media/route.pdf", "%PDF"),
        ("media/data.xyz", "x"),
    ]);
    let text = found(&served, "/2026/01/02/a/");
    for part in [
        concat!(
            r#""picture":{"address":"/media/line.svg","alt":"","decorative":true,"#,
            r#""name":"line.svg","size":6,"type":"image/svg+xml"}"#
        ),
        r#""gallery":[{"address":"/media/big.png","alt":"Big","caption":"At dawn","decorative":false,"#,
        concat!(
            r#"{"address":"https://example.org/a","alt":"A","decorative":false,"height":20,"#,
            r#""name":"a","width":30}]"#
        ),
        concat!(
            r#""attachments":[{"address":"/media/route.pdf","name":"The route","size":4,"#,
            r#""type":"application/pdf"},{"address":"/media/data.xyz","name":"data.xyz","size":1}]"#
        ),
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    // A listing shows the picture of each item, and nothing of its gallery and attachments.
    let home = found(&served, "/");
    assert_eq!(home.matches("\"picture\":").count(), 1, "{home}");
    for only_on_its_page in ["gallery", "attachments", "big.png", "route"] {
        assert!(!home.contains(only_on_its_page), "{home}");
    }
}

#[test]
fn a_picture_of_a_library_has_its_variants() {
    let field = "featured_image = { file = \"library:photos/2026/a b.jpg\", alt = \"A bowl\" }";
    let source = "[library.photos]\nplugin = \"acme/photocloud\"\n";
    let post = post("A", 2, field, "Hi\n");
    let mut served = site_with(SITE, source, &[("content/posts/a.md", &post)]);
    let site = served.site.library();
    let (name, source) = site.iter().next().unwrap();
    let variants = WrittenVariants {
        widths: Widths::new(&[320, 640]).unwrap(),
        address: "https://a.example/{width}/{name}",
        local: None,
    };
    let about = ShownText::new("x", ShownText::DESCRIPTION).unwrap();
    let provider = MediaProvider::new(
        about,
        ProviderValues::default(),
        "https://a.example/{name}",
        Some(variants),
    );
    served.library = Library::granted(name.clone(), source, &provider.unwrap()).unwrap();
    let text = found(&asking(served, &[]), "/2026/01/02/a/");
    let variants = concat!(
        r#""variants":[{"address":"https://a.example/320/2026/a%20b.jpg","width":320},"#,
        r#"{"address":"https://a.example/640/2026/a%20b.jpg","width":640}]"#
    );
    assert!(text.contains(variants), "{text}");
}

#[test]
fn an_excerpt_that_is_not_given_is_the_first_55_words_of_the_text() {
    let words = |count: usize| {
        let words: Vec<String> = (1..=count).map(|number| format!("w{number}")).collect();
        words.join(" ")
    };
    let served = shown(&[
        ("content/posts/long.md", &post("Long", 2, "", &words(60))),
        (
            "content/posts/short.md",
            &post("Short", 2, "", "One <b>two</b>\n"),
        ),
    ]);
    let long = found(&served, "/2026/01/02/long/");
    assert!(
        long.contains(&format!("\"excerpt\":\"{}", words(55))),
        "{long}"
    );
    assert!(!long.contains("w56"), "{long}");
    // In a listing the excerpt is there, and the body is not.
    let home = found(&served, "/");
    assert!(home.contains(&words(55)) && !home.contains("w56"));
    assert!(!home.contains("body"), "{home}");
}

/// Twenty-five posts, the newest `P25`.
fn many() -> Vec<(String, String)> {
    (1..=25)
        .map(|day| {
            let topic = if day > 13 {
                "categories = [\"news\"]"
            } else {
                ""
            };
            (
                format!("content/posts/p{day:02}.md"),
                post(&format!("P{day:02}"), day, topic, "Hi\n"),
            )
        })
        .collect()
}

/// The titles in `json`, in order.
fn titles(json: &str) -> Vec<&str> {
    json.split("\"title\":\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

#[test]
fn a_listing_knows_its_pages() {
    let files = many();
    let mut files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let news = "[[terms]]\npath = \"news\"\nname = \"News\"\n";
    files.push(("content/taxonomies/categories.toml", news));
    let served = shown(&files);
    let second = found(&served, "/page/2/");
    let expected: Vec<String> = (6..=15).rev().map(|day| format!("P{day:02}")).collect();
    assert_eq!(titles(&second), expected);
    for part in [
        r#""first":"/""#,
        r#""kind":"home","last":"/page/3/""#,
        r#""next":"/page/3/""#,
        r#""page":2,"pages":3,"previous":"/","total":25,"type":"post""#,
    ] {
        assert!(second.contains(part), "{part}: {second}");
    }
    let first = found(&served, "/");
    assert!(first.contains(r#""last":"/page/3/""#) && first.contains(r#""next":"/page/2/""#));
    assert!(!first.contains("previous") && !first.contains(r#""first""#));
    let last = found(&served, "/page/3/");
    assert!(last.contains(r#""first":"/""#) && last.contains(r#""previous":"/page/2/""#));
    assert!(!last.contains("next") && !last.contains(r#""last""#));
    let archive = found(&served, "/category/news/page/2/");
    assert_eq!(titles(&archive), ["P15", "P14"]);
    assert!(
        archive.contains(r#""previous":"/category/news/""#),
        "{archive}"
    );
    assert!(archive.contains(r#""page":2,"pages":2"#) && archive.contains(r#""total":12"#));
    // Counted once for each listing.
    assert_eq!(found(&served, "/"), first);
}

#[test]
fn each_kind_of_archive_says_what_it_is_of() {
    let topics = "[[terms]]\npath = \"a\"\nname = \"A\"\ndescription = \"First.\"\n\
                  [[terms]]\npath = \"a/b\"\nname = \"B\"\n";
    let served = shown(&[
        ("content/taxonomies/topics.toml", topics),
        (
            "content/posts/x.md",
            &post("X", 2, "topics = [\"a/b\"]", "Hi\n"),
        ),
        ("content/pages/y.md", &published("topics = [\"a\"]", "Hi\n")),
        (
            "content/recipes/z.md",
            &post("Z", 4, "topics = [\"a/b\"]", "Hi\n"),
        ),
    ]);
    let top = found(&served, "/topics/a/");
    assert!(
        top.contains(concat!(
            r#""term":{"address":"/topics/a/","description":"First.","name":"A","parents":[],"#,
            r#""path":"a","slug":"a","taxonomy":"topics"}"#
        )),
        "{top}"
    );
    assert!(top.contains(r#""kind":"archive""#), "{top}");
    assert!(
        top.contains(r#""pages":1"#) && top.contains(r#""total":3"#),
        "{top}"
    );
    let inner = found(&served, "/topics/a/b/");
    let parents = r#""parents":[{"address":"/topics/a/","name":"A","path":"a","slug":"a"}]"#;
    assert!(
        inner.contains(parents) && !inner.contains("description"),
        "{inner}"
    );
    for (request, kind, about) in [
        ("/2026/", "date-archive", r#""date":{"year":2026}"#),
        (
            "/2026/01/",
            "date-archive",
            r#""date":{"month":1,"year":2026}"#,
        ),
        (
            "/2026/01/02/",
            "date-archive",
            r#""date":{"day":2,"month":1,"year":2026}"#,
        ),
        ("/author/ana/", "author-archive", r#""author":"ana""#),
        ("/recipes/", "listing", r#""type":"recipes""#),
    ] {
        let text = found(&served, request);
        assert!(text.contains(&format!("\"kind\":\"{kind}\"")), "{text}");
        assert!(text.contains(about), "{request}: {text}");
        assert!(text.contains(r#""total":1"#), "{request}: {text}");
    }
    assert_eq!(found(&served, "/nothing/"), r#"{"kind":"not-found"}"#);
}

#[test]
fn a_request_has_nothing_that_tells_who_asked() {
    let served = asking(site_at(BLOG, &[]), &[]);
    let asked = || RequestFacts {
        method: "HEAD".to_owned(),
        path: "/blog/x/".to_owned(),
        query: Some("q=boats&q=2".to_owned()),
        headers: vec![
            ("cookie".to_owned(), b"secret".to_vec()),
            ("authorization".to_owned(), b"secret".to_vec()),
            ("x-forwarded-for".to_owned(), b"192.0.2.1".to_vec()),
            ("accept-language".to_owned(), b"en".to_vec()),
        ],
    };
    let finding = served.find("/blog/x/", None, now()).unwrap();
    served
        .answer(finding, &BeforePage::default(), asked, now())
        .unwrap();
    assert_eq!(
        called(&served).1,
        concat!(
            r#"{"cut":[],"found":"not-found","headers":{"accept-language":"en"},"method":"GET","#,
            r#""moment":"2026-06-01T00:00:00Z","path":"/blog/x/","query":{"q":["boats","2"]},"#,
            r#""route":"fallback","segments":{},"site":{"address":"https://example.com/blog/","#,
            r#""feeds":{"atom":"/blog/feed/atom/","rss":"/blog/feed/"},"#,
            r#""home":"/blog/","search":"/blog/search/","time_zone":"UTC","title":"Example"}}"#
        )
    );
}

#[test]
fn a_request_is_never_larger_than_64_kib() {
    let served = shown(&[]);
    let long = "a=%00&".repeat(20_000);
    ask(&served, &format!("/?{long}"), now()).unwrap();
    let (_, request, _) = called(&served);
    assert!(request.len() <= 64 << 10, "{}", request.len());
    assert!(request.contains(r#""cut":["query"]"#));
}
