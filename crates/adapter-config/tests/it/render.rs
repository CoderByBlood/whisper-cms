//! Contract tests of the rendered starter files: each parses and validates back to the same
//! values and explains every setting.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use adapter_config::{parse, render_settings, render_site_configuration};
use application::configuration::{
    Overrides, Position, SETTINGS_SCHEMA, SITE_SCHEMA, SourceFile, validate_settings, validate_site,
};
use domain::configuration::{
    BaseAddress, BranchName, DirectHosts, EnvironmentName, Environments, InstanceSettings,
    InvalidValue, KeySourceSettings, OutboundSettings, ProxyAddress, ProxyUser, RepositorySource,
    ServerSettings, SiteConfiguration, SiteDescription, SiteDirectory, SiteTitle, TimeZoneName,
};
use domain::ingress::{CorsRule, CorsRules, Network, Origin, RateLimit, TrustedProxies};
use domain::repository::CommitId;
use domain::serving_way::{
    AuthorityAddress, AutomaticCertificate, CertificateSource, ContactAddress, HostName, HttpListen,
};

fn site(description: Option<&str>) -> Result<SiteConfiguration, InvalidValue> {
    Ok(SiteConfiguration::new(
        SiteTitle::new("Ann's \"notes\" \\ ☕")?,
        description.map(SiteDescription::new).transpose()?,
        BaseAddress::parse("http://localhost:8080/")?,
        TimeZoneName::parse("America/New_York")?,
        Environments::new(BTreeMap::from([
            (
                EnvironmentName::new("production")?,
                BranchName::new("main")?,
            ),
            (
                EnvironmentName::new("preview")?,
                BranchName::new("preview/next")?,
            ),
        ]))?,
    ))
}

fn file(path: &str, text: &str) -> Result<SourceFile, Vec<(Position, String)>> {
    parse(text).map(|root| SourceFile {
        path: PathBuf::from(path),
        root,
    })
}

#[test]
fn the_starter_site_configuration_validates_back_to_the_same_values() {
    for description in [None, Some("Line one\nline \"two\"")] {
        let site = site(description).unwrap();
        let text = render_site_configuration(&site);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, site, "{text}");
        assert_eq!(read.fingerprint(), site.fingerprint());
    }
}

#[test]
fn the_starter_site_configuration_explains_every_setting_and_shows_examples() {
    let text = render_site_configuration(&site(None).unwrap());
    for field in SITE_SCHEMA {
        assert!(
            text.contains(&format!("# {}\n", field.summary)),
            "{}",
            field.name
        );
    }
    assert!(text.contains("# description = "));
    assert!(text.contains("# staging = \"staging\""));
    assert!(text.contains("# default_category = "));
    assert!(text.contains("# theme = \"publisher/name\"\n"));
    assert!(text.contains("# [taxonomies.series]"));
    assert!(text.contains("# [types.recipes]"));
    assert!(text.contains("# [permalinks]\n"));
    assert!(text.contains("# per_page = 10\n"));
    assert!(text.contains("# automatic_redirects = true\n"));
    assert!(text.contains("# [[redirects]]\n"));
    assert!(text.contains("docs/guide/configuration.md"));
}

#[test]
fn a_site_s_own_ingress_rules_read_back_equal() {
    let plain = site(None).unwrap();
    let starter = render_site_configuration(&plain);
    for line in [
        "# [rate_limit]\n",
        "# requests_per_minute = 1200\n",
        "# burst = 600\n",
        "# [[cors]]\n",
    ] {
        assert!(starter.contains(line), "{line}");
    }
    let path = |text| CorsRule::parse_path(text, plain.base_address()).unwrap();
    let app = Origin::parse("https://app.example.com").unwrap();
    let cors = CorsRules::new(vec![
        CorsRule::everyone(path("/media/")),
        CorsRule::named(path("/"), vec![app]).unwrap(),
    ])
    .unwrap();
    for limit in [
        None,
        Some(RateLimit::default()),
        Some(RateLimit::new(60, Some(5)).unwrap()),
    ] {
        let with = plain.clone().with_rate_limit(limit).with_cors(cors.clone());
        let text = render_site_configuration(&with);
        let read = validate_site(&file("site.toml", &text).unwrap()).unwrap();
        assert_eq!(read.rate_limit(), limit, "{text}");
        assert_eq!(read.cors(), &cors, "{text}");
    }
    // The examples are valid settings.
    let text = starter
        .replace("# [rate_limit]", "[rate_limit]")
        .replace("# requests_per_minute", "requests_per_minute")
        .replace(
            "# [[cors]]\n# path = \"/media/\"\n# origins",
            "[[cors]]\npath = \"/media/\"\norigins",
        );
    let read = validate_site(&file("site.toml", &text).unwrap()).unwrap();
    assert_eq!(read.cors().iter().count(), 1);
}

#[test]
fn a_site_s_own_redirects_read_back_equal() {
    use domain::redirect::{Declared, Destination, Redirects};
    let plain = site(None).unwrap();
    let base = plain.base_address();
    let redirect = |from: &str, to: &str, permanent, below| {
        Declared::new(
            Declared::source(from, base).unwrap(),
            Destination::parse(to, base).unwrap(),
            permanent,
            below,
        )
        .unwrap()
    };
    let declared = vec![
        redirect("/z/", "/café.pdf", true, false),
        redirect("/Alte-Seite/", "https://other.example/x/", false, true),
    ];
    for redirects in [
        Redirects::new(false, Vec::new()).unwrap(),
        Redirects::new(true, declared).unwrap(),
    ] {
        let with = plain.clone().with_redirects(redirects);
        let text = render_site_configuration(&with);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, with, "{text}");
    }
    // The starter file's example is valid once its marks are removed.
    let example = render_site_configuration(&plain)
        .replace("# [[redirects]]\n# from", "[[redirects]]\nfrom")
        .replace("# to = ", "to = ");
    let read = validate_site(&file("/s/site.toml", &example).unwrap()).unwrap();
    assert_eq!(read.redirects().declared().len(), 1);
}

#[test]
fn a_site_s_own_html_reads_back_equal() {
    use domain::html::{AttributeName, ElementName, PermittedHtml};
    let plain = site(None).unwrap();
    let names = |names: &[&str]| -> std::collections::BTreeSet<AttributeName> {
        names
            .iter()
            .map(|name| AttributeName::parse(name).unwrap())
            .collect()
    };
    let element = |name: &str, own: &[&str]| (ElementName::parse(name).unwrap(), names(own));
    for (everywhere, elements) in [
        (names(&["class", "role"]), [].into()),
        (
            names(&[]),
            [element("nav", &[]), element("p", &["style"])].into(),
        ),
        (
            names(&["class"]),
            [element("iframe", &["src", "width"])].into(),
        ),
    ] {
        let html = PermittedHtml::built_in()
            .with(everywhere, elements)
            .unwrap();
        let with = plain.clone().with_html(html);
        let text = render_site_configuration(&with);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, with, "{text}");
    }
    // The starter file's example is valid once its marks are removed.
    let starter = render_site_configuration(&plain);
    let example = [
        "[html]",
        "attributes = [\"class\"]",
        "[html.elements]",
        "iframe = [",
    ]
    .iter()
    .fold(starter, |text, line| {
        let marked = format!("\n# {line}");
        assert!(text.contains(&marked), "{text}");
        text.replace(&marked, &format!("\n{line}"))
    });
    let read = validate_site(&file("/s/site.toml", &example).unwrap()).unwrap();
    assert!(read.html().permits("iframe"));
    assert!(read.html().permits_attribute("p", "class", "x"));
}

#[test]
fn a_site_s_own_permalinks_and_bases_read_back_equal() {
    use domain::address::{PerPage, Permalinks, Segment, Structure};
    use domain::content::{
        ContentKind, ContentType, ContentTypes, Taxonomies, Taxonomy, TaxonomySlug, TermName,
        TypeSlug,
    };
    let segment = |text: &str| Segment::new(text).unwrap();
    let kind = |slug: &str| ContentKind::Custom(TypeSlug::new(slug).unwrap());
    let types = ContentTypes::new(vec![
        ContentType::new(kind("recipes"), TermName::new("Recipes").unwrap(), false)
            .with_address(
                Some(segment("food")),
                Some(Structure::parse("/food/{year}/{slug}/").unwrap()),
            )
            .unwrap(),
        ContentType::new(kind("docs"), TermName::new("Docs").unwrap(), true)
            .with_address(Some(segment("handbook")), None)
            .unwrap(),
    ])
    .unwrap();
    let audience = Taxonomy::new(
        TaxonomySlug::new("audience").unwrap(),
        TermName::new("Audience").unwrap(),
        false,
        [ContentKind::Post].into_iter().collect(),
    )
    .unwrap()
    .with_base(Some(segment("for")));
    let permalinks = Permalinks {
        posts: Structure::parse("/{category}/{slug}/").unwrap(),
        category_base: segment("topics"),
        tag_base: segment("labels"),
        author_base: segment("by"),
        page_base: segment("p"),
        date_base: Some(segment("archive")),
        per_page: PerPage::new(25).unwrap(),
        search: Some(segment("find")),
        feeds: Some(segment("news")),
        front: domain::address::FrontPage::new(
            domain::content::ContentPath::new("welcome").unwrap(),
            Some(domain::content::ContentPath::new("team/news").unwrap()),
        ),
    };
    let alone = Permalinks {
        front: domain::address::FrontPage::new(
            domain::content::ContentPath::new("welcome").unwrap(),
            None,
        ),
        ..permalinks.clone()
    };
    for permalinks in [permalinks, alone, Permalinks::default()] {
        let site = site(None)
            .unwrap()
            .with_permalinks(permalinks.clone())
            .unwrap()
            .with_taxonomies(Taxonomies::new(vec![audience.clone()], None).unwrap())
            .with_content_types(types.clone())
            .unwrap();
        let text = render_site_configuration(&site);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, site, "{text}");
        assert_eq!(read.fingerprint(), site.fingerprint());
        let set = permalinks != Permalinks::default();
        assert_eq!(text.contains("\n[permalinks]\n"), set, "{text}");
    }
}

#[test]
fn a_site_s_theme_reads_back_equal() {
    let theme = domain::policy::ExtensionId::parse("acme/plain").unwrap();
    let site = site(None).unwrap().with_theme(Some(theme));
    let text = render_site_configuration(&site);
    let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
    assert_eq!(read, site, "{text}");
    assert_eq!(read.fingerprint(), site.fingerprint());
    assert!(!text.contains("# theme = "), "{text}");
}

#[test]
fn a_site_s_icon_and_rules_for_crawlers_read_back_equal() {
    use domain::configuration::{CrawlerName, CrawlerPath, CrawlerRules, Rules};
    use domain::media::MediaReference;
    let rules = |allow: &[&str], disallow: &[&str]| {
        let paths = |all: &[&str]| {
            all.iter()
                .map(|one| CrawlerPath::new(one).unwrap())
                .collect()
        };
        Rules::new(paths(allow), paths(disallow)).unwrap()
    };
    let named = |name: &str, own: Rules| (CrawlerName::new(name).unwrap(), own);
    let plain = site(None).unwrap();
    for (all, crawlers) in [
        (rules(&["/a/\"b\"/"], &["/a/", "/*.pdf$"]), vec![]),
        (
            rules(&[], &["/a/"]),
            vec![named("GPTBot", rules(&["/b/"], &["/"]))],
        ),
        (
            rules(&[], &[]),
            vec![named("a", rules(&[], &[])), named("-_", rules(&["/"], &[]))],
        ),
    ] {
        let crawlers = CrawlerRules::new(all, crawlers.into_iter().collect()).unwrap();
        let icon = MediaReference::parse("brand/icon.png").unwrap();
        let with = plain.clone().with_crawlers(crawlers).with_icon(Some(icon));
        let text = render_site_configuration(&with);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, with, "{text}");
        assert_eq!(read.fingerprint(), with.fingerprint());
        assert_ne!(with.fingerprint(), plain.fingerprint());
    }
    // The starter file's examples are valid once their marks are removed.
    let starter = render_site_configuration(&plain);
    let lines = [
        "icon = \"icon.png\"",
        "[robots]",
        "disallow = [\"/drafts/\"]",
        "allow = [\"/drafts/open/\"]",
        "[robots.crawlers.GPTBot]",
        "disallow = [\"/\"]",
    ];
    let example = lines.iter().fold(starter, |text, line| {
        let marked = format!("\n# {line}\n");
        assert!(text.contains(&marked), "{text}");
        text.replace(&marked, &format!("\n{line}\n"))
    });
    let read = validate_site(&file("/s/site.toml", &example).unwrap()).unwrap();
    assert_eq!(read.crawlers().named().len(), 1);
}

#[test]
fn a_site_s_order_of_plugins_reads_back_equal() {
    let ids = ["beta/b", "acme/a"].map(|id| domain::policy::ExtensionId::parse(id).unwrap());
    let order = domain::extension::PluginOrder::new(ids.to_vec()).unwrap();
    let site = site(None).unwrap().with_plugin_order(order);
    let text = render_site_configuration(&site);
    let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
    assert_eq!(read, site, "{text}");
    assert_eq!(read.fingerprint(), site.fingerprint());
    assert!(!text.contains("# plugin_order = "), "{text}");
}

#[test]
fn a_site_s_own_taxonomies_and_default_category_read_back_equal() {
    use domain::content::{ContentKind, Taxonomies, Taxonomy, TaxonomySlug, TermName, TermPath};
    use std::collections::BTreeSet;
    let declared = |slug: &str, name: &str, hierarchical: bool, kinds: &[ContentKind]| {
        Taxonomy::new(
            TaxonomySlug::new(slug).unwrap(),
            TermName::new(name).unwrap(),
            hierarchical,
            kinds.iter().copied().collect::<BTreeSet<_>>(),
        )
        .unwrap()
    };
    let taxonomies = Taxonomies::new(
        vec![
            declared("series", "Series \"one\"", true, &[ContentKind::Post]),
            declared(
                "audience",
                "Audience",
                false,
                &[ContentKind::Post, ContentKind::Page],
            ),
        ],
        Some(TermPath::new("news/general").unwrap()),
    )
    .unwrap();
    let site = site(None).unwrap().with_taxonomies(taxonomies);
    let text = render_site_configuration(&site);
    let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
    assert_eq!(read, site, "{text}");
    assert_eq!(read.fingerprint(), site.fingerprint());
    assert!(!text.contains("# [taxonomies.series]"), "{text}");
    assert!(!text.contains("# default_category"), "{text}");
}

#[test]
fn a_site_s_own_types_and_a_taxonomy_of_them_read_back_equal() {
    use domain::content::{
        ContentKind, ContentType, ContentTypes, Taxonomies, Taxonomy, TaxonomySlug, TermName,
        TypeSlug,
    };
    let kind = |slug: &str| ContentKind::Custom(TypeSlug::new(slug).unwrap());
    let types = ContentTypes::new(vec![
        ContentType::new(
            kind("recipes"),
            TermName::new("Recipes \"all\"").unwrap(),
            false,
        ),
        ContentType::new(kind("docs"), TermName::new("Docs").unwrap(), true),
    ])
    .unwrap();
    let cuisines = Taxonomy::new(
        TaxonomySlug::new("cuisines").unwrap(),
        TermName::new("Cuisines").unwrap(),
        false,
        [kind("recipes"), ContentKind::Post].into_iter().collect(),
    )
    .unwrap();
    let site = site(None)
        .unwrap()
        .with_taxonomies(Taxonomies::new(vec![cuisines], None).unwrap())
        .with_content_types(types)
        .unwrap();
    let text = render_site_configuration(&site);
    let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
    assert_eq!(read, site, "{text}");
    assert_eq!(read.fingerprint(), site.fingerprint());
    assert!(!text.contains("# [types.recipes]"), "{text}");
}

/// specs/034-navigation-menus contracts/configuration.md.
#[test]
fn menus_of_every_kind_are_written_and_read_back_equal() {
    let toml = "schema = 1\n[site]\ntitle = \"A\"\nbase_address = \"https://a.example/\"\n[environments]\nproduction = \"main\"\n\
                [menus]\nmain = [{ front_page = true }, { label = \"More \\\"x\\\"\", below = [{ item = \"pages/a/b\" }, { term = \"tags:c\" }] }, \
                { listing = \"posts\" }, { address = \"mailto:a@b.example\", label = \"Mail\" }]\nempty = []\n\
                [menu_locations]\nprimary = \"main\"\n";
    let site = validate_site(&file("/s/site.toml", toml).unwrap()).unwrap();
    let text = render_site_configuration(&site);
    let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
    assert_eq!(read, site, "{text}");
    assert!(!text.contains("# [menu"), "{text}");
    // The example is right once it is no comment.
    let starter = render_site_configuration(&self::site(None).unwrap());
    let from = starter.find("# [menus]").unwrap();
    let to = starter.find("# primary = \"main\"\n").unwrap() + "# primary = \"main\"\n".len();
    let example = starter.get(from..to).unwrap();
    let live: String = { example.lines() }
        .filter(|line| !line.starts_with("# The menu"))
        .flat_map(|line| [line.trim_start_matches("# "), "\n"])
        .collect();
    let read = validate_site(&file("/s/site.toml", &starter.replace(example, &live)).unwrap());
    assert_eq!(read.unwrap().menus().all().len(), 1);
}

/// specs/035-theme-regions-widgets contracts/configuration.md.
#[test]
fn widgets_of_every_kind_are_written_and_read_back_equal() {
    let toml = "schema = 1\n[site]\ntitle = \"A\"\nbase_address = \"https://a.example/\"\n[environments]\nproduction = \"main\"\n\
                [menus]\nmain = []\n[regions]\nfooter = []\nsidebar = [{ widget = \"search\", title = \"\" }, \
                { widget = \"recent-posts\", title = \"New \\\"x\\\"\", term = \"tags:c\", count = 3, dates = true }, \
                { widget = \"recent-posts\" }, { widget = \"categories\", counts = true, nested = false }, \
                { widget = \"tag-cloud\", taxonomy = \"categories\", count = 7 }, \
                { widget = \"archives\", by = \"year\", count = 2, counts = true }, \
                { widget = \"html\", html = \"<p title='a'>\\n\\\"b\\\"</p>\" }, { widget = \"menu\", menu = \"main\" }, \
                { widget = \"acme/shop:offers\" }]\n";
    let site = validate_site(&file("/s/site.toml", toml).unwrap()).unwrap();
    let text = render_site_configuration(&site);
    let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
    assert_eq!(read, site, "{text}");
    assert_eq!(read.fingerprint(), site.fingerprint());
    assert!(!text.contains("# [regions]"), "{text}");
    // The example is right once it is no comment.
    let starter = render_site_configuration(&self::site(None).unwrap());
    let from = starter.find("# [regions]").unwrap();
    let to = from + starter.get(from..).unwrap().find("# ]\n").unwrap() + "# ]\n".len();
    let example = starter.get(from..to).unwrap();
    let live: String = { example.lines() }
        .flat_map(|line| [line.trim_start_matches("# "), "\n"])
        .collect();
    let read = validate_site(&file("/s/site.toml", &starter.replace(example, &live)).unwrap());
    let read = read.unwrap();
    let placed = read.regions().all().values().map(Vec::len);
    assert_eq!(placed.collect::<Vec<_>>(), [4]);
}

/// specs/037-media-references contracts/configuration.md.
#[test]
fn libraries_are_written_and_read_back_equal() {
    let toml = "schema = 1\n[site]\ntitle = \"A\"\nbase_address = \"https://a.example/\"\n[environments]\nproduction = \"main\"\n\
                [library.photos]\nplugin = \"acme/photocloud\"\nvalues = { account = \"regatta\", \"plan\" = \"b-2\" }\n\
                [library.sounds]\nplugin = \"acme/sounds\"\n[media]\nvariants = \"photos\"\n";
    let site = validate_site(&file("/s/site.toml", toml).unwrap()).unwrap();
    assert_eq!(site.library().iter().count(), 2);
    let text = render_site_configuration(&site);
    let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
    assert_eq!(read, site, "{text}");
    assert_eq!(read.fingerprint(), site.fingerprint());
    // The examples are right once they are no comments.
    let mut starter = render_site_configuration(&self::site(None).unwrap());
    for line in [
        "[library.photos]",
        "plugin = \"acme/photocloud\"",
        "values = { account = \"regatta\" }",
        "[media]",
        "variants = \"photos\"",
    ] {
        let comment = format!("\n# {line}\n");
        assert_eq!(starter.matches(&comment).count(), 1, "{comment}");
        starter = starter.replace(&comment, &format!("\n{line}\n"));
    }
    let read = validate_site(&file("/s/site.toml", &starter).unwrap()).unwrap();
    assert!(read.library().variants().is_some());
}

#[test]
fn items_with_custom_fields_of_every_type_read_back_equal_in_both_formats() {
    use adapter_config::DocumentFrontMatter;
    use application::content::{
        ContentFile, FrontMatterFormat, SiteRules, validate_content_file, write_content_file,
    };
    use testkit::content::{
        SAMPLE_ZONE, sample_field_items, sample_field_types, sample_taxonomies,
    };
    let items = sample_field_items();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].details().fields.len(), 10, "every type");
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let rules = SiteRules {
        zone: &zone,
        taxonomies: &sample_taxonomies(),
        types: &sample_field_types(),
        permalinks: &domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects(),
        base: testkit::content::sample_base(),
        html: testkit::content::default_html(),
        language: None,
        components: domain::component::Components::NONE,
        library: domain::media::Library::NONE,
        files: domain::discovery::DiscoveryFiles::default(),
        icon: None,
    };
    for item in items {
        for format in FrontMatterFormat::ALL {
            let file = ContentFile {
                format,
                item: item.clone(),
                body: "Body\n".to_owned(),
            };
            let text = write_content_file(&DocumentFrontMatter, &file);
            let path = format!("{}/{}.md", item.kind().folder(), item.path());
            let read = validate_content_file(
                &item.id(),
                Path::new(&path),
                text.as_bytes(),
                &DocumentFrontMatter,
                rules,
            )
            .unwrap_or_else(|invalid| panic!("{invalid:?}\n{text}"));
            assert_eq!(read.item, item, "{text}");
            assert_eq!(text.matches("fields").count(), 1, "{text}");
        }
    }
    // No default is added: an item without fields writes none.
    let plain = testkit::content::sample_items().remove(0);
    let file = ContentFile {
        format: FrontMatterFormat::Toml,
        item: plain,
        body: String::new(),
    };
    assert!(!write_content_file(&DocumentFrontMatter, &file).contains("fields"));
}

#[test]
fn declared_fields_of_every_type_read_back_equal() {
    let declared = r#"schema = 1

[site]
title = "Example"
base_address = "https://example.com/"
time_zone = "Europe/London"

[environments]
production = "main"

[types.recipes]
name = "Recipes"

[fields.recipes.servings]
type = "integer"
required = true
queryable = true
min = 1
max = 50
label = "Servings \"total\""

[fields.recipes.rating]
type = "decimal"
default = 3
min = -0.5
max = 5.25

[fields.recipes.cooked_on]
type = "date"
min = 2020-01-01T00:00:00Z
default = 2026-01-01T08:30:00Z

[fields.recipes.cuisine]
type = "choice"
values = ["thai", "french"]
default = "french"

[fields.recipes.ingredients]
type = "text"
list = true
min_length = 2
max_length = 200
min_count = 1
max_count = 100
default = ["salt", "pepper"]

[fields.recipes.related]
type = "reference"
list = true
kinds = ["recipes", "posts"]
default = ["recipes/2026/soup"]

[fields.recipes.notes]
type = "long_text"
default = "line one\nline two"

[fields.recipes.source]
type = "address"
default = "https://example.com/a"

[fields.recipes.photo]
type = "media"
default = "2026/soup.jpg"

[fields.recipes.vegan]
type = "boolean"
default = false

[fields.posts.subtitle]
type = "text"
"#;
    let site = validate_site(&file("/s/site.toml", declared).unwrap()).unwrap();
    let text = render_site_configuration(&site);
    let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
    assert_eq!(read, site, "{text}");
    assert_eq!(read.fingerprint(), site.fingerprint());
    assert!(!text.contains("# [fields.posts.subtitle]"), "{text}");
    assert!(
        text.contains("[fields.posts.subtitle]\ntype = \"text\"\n"),
        "{text}"
    );
    let starter = render_site_configuration(
        &site
            .with_content_types(domain::content::ContentTypes::default())
            .unwrap(),
    );
    assert!(starter.contains("# [fields.posts.subtitle]"), "{starter}");
}

#[test]
fn the_settings_file_validates_back_to_the_same_values() {
    let directory = SiteDirectory::new(std::env::temp_dir().join("site \"q\"")).unwrap();
    let sources = [
        None,
        Some(RepositorySource::parse("git@example.com:me/site.git", Path::new("/")).unwrap()),
        Some(RepositorySource::Local(std::env::temp_dir().join("repo"))),
    ];
    let key_file = std::env::temp_dir().join("whisper \"key\"");
    let keys = [
        KeySourceSettings::Platform,
        KeySourceSettings::file(key_file, &directory).unwrap(),
        KeySourceSettings::Environment,
    ];
    let certificates = [
        None,
        Some(std::env::temp_dir().join("git \"authority\".pem")),
        None,
    ];
    let commit = CommitId::from_bytes([0xab; 20]);
    let commits = [None, Some(commit), None];
    let servers = [
        ServerSettings::default(),
        ServerSettings {
            listen: ServerSettings::listen("[::]:80").unwrap(),
            environment: Some(EnvironmentName::new("staging").unwrap()),
            trusted_proxies: TrustedProxies::new(vec![
                Network::parse("10.0.0.0/8").unwrap(),
                Network::parse("2001:db8::1").unwrap(),
            ])
            .unwrap(),
            http_listen: HttpListen::Off,
            additional_hosts: vec![HostName::parse("www.example.com").unwrap()],
            certificate: Some(CertificateSource::Own {
                chain: std::env::temp_dir().join("chain \"1\".pem"),
                key: std::env::temp_dir().join("key.pem"),
            }),
            behind_proxy: true,
            notices: Some(domain::notice::NoticeSender::Gitlab),
        },
        ServerSettings {
            trusted_proxies: TrustedProxies::new(Vec::new()).unwrap(),
            http_listen: HttpListen::At("0.0.0.0:80".parse().unwrap()),
            certificate: Some(CertificateSource::Automatic(AutomaticCertificate {
                contact: ContactAddress::parse("me@example.com").ok(),
                authority: AuthorityAddress::parse("https://acme.example/dir").unwrap(),
                authority_root: Some(std::env::temp_dir().join("root.pem")),
            })),
            ..ServerSettings::default()
        },
    ];
    let outbound = [
        OutboundSettings::Variables,
        OutboundSettings::Direct,
        OutboundSettings::Proxy {
            address: ProxyAddress::parse("https://[::1]:3128").unwrap(),
            user: ProxyUser::new("whi\"sper").ok(),
            direct: DirectHosts::new(vec!["example.lan".to_owned(), "10.0.0.0/8".to_owned()])
                .unwrap(),
        },
    ];
    let servers = servers.into_iter().zip(outbound);
    let others = certificates.into_iter().zip(commits).zip(servers);
    for ((repository, secrets), ((certificate, commit), (server, outbound))) in
        sources.into_iter().zip(keys).zip(others)
    {
        let settings = InstanceSettings::new(directory.clone(), repository)
            .with_repository_certificate(certificate)
            .with_trusted_commit(commit)
            .with_secrets(secrets)
            .with_server(server)
            .with_outbound(outbound);
        let text = render_settings(&settings);
        let path = std::env::temp_dir().join("instance.toml");
        let read = validate_settings(
            Some(&file(&path.to_string_lossy(), &text).unwrap()),
            &Overrides::default(),
        )
        .unwrap();
        assert!(read == settings, "the settings read back differ");
        for field in SETTINGS_SCHEMA {
            assert!(
                text.contains(&format!("# {}\n", field.summary)),
                "{}",
                field.name
            );
        }
    }
}

#[test]
fn the_signers_file_says_who_may_change_what() {
    let text = adapter_config::render_signers(&application::policy::default_signers());
    assert!(
        text.ends_with("[[rules]]\npaths = [\"*\"]\nroles = [\"administrator\"]\nadmins = []\n"),
        "{text}"
    );
    assert!(text.contains("kind = \"signers\""), "{text}");
    assert!(text.contains("Reference: docs/guide/policy.md"), "{text}");
}

/// A policy set of `roles` with the starter identities of `admin:<admin>`, an extension of its
/// own, and a second, disabled admin.
fn policy_set(
    roles: Vec<domain::policy::Role>,
    admin: &str,
) -> Result<(domain::policy::PolicySet, application::policy::Identities), String> {
    use domain::policy::{
        AdminIdentity, DisplayName, ExtensionId, ExtensionSelector, IdentityName, PolicySet,
        RoleName,
    };
    let text = |e: InvalidValue| e.to_string();
    let mut identities = application::policy::Identities::starter(
        IdentityName::new(admin).map_err(text)?,
        DisplayName::new("Ana \"the admin\" Lima ☕").map_err(text)?,
        vec![
            testkit::git::Signer::new(1)?.key().clone(),
            testkit::git::Signer::new(2)?.key().clone(),
        ],
    );
    identities.admins.push(AdminIdentity::new(
        IdentityName::new("old").map_err(text)?,
        DisplayName::new("Old").map_err(text)?,
        [RoleName::new("author").map_err(text)?].into(),
        true,
    ));
    identities.extensions.insert(
        ExtensionSelector::One(ExtensionId::parse("acme/seo.tools").map_err(text)?),
        [RoleName::new("extension").map_err(text)?].into(),
    );
    let set = PolicySet::new(
        roles,
        identities.admins.clone(),
        identities.systems.clone(),
        identities.extensions.clone(),
        application::policy::default_signers(),
    )
    .map_err(|e| format!("{e:?}"))?;
    Ok((set, identities))
}

#[test]
fn the_starter_policy_validates_back_to_the_same_values() {
    use adapter_config::{render_identities, render_roles, render_signers};
    use application::policy::{default_roles, default_signers, validate_policy_files};
    for admin in ["ana", "ana.lima", "0-admin_x"] {
        let (set, identities) = policy_set(default_roles(), admin).unwrap();
        let roles = render_roles(&default_roles());
        let people = render_identities(&identities);
        let signers = render_signers(&default_signers());
        let files = [
            file("/s/policy/roles.toml", &roles).unwrap(),
            file("/s/policy/identities.toml", &people).unwrap(),
            file("/s/policy/signers.toml", &signers).unwrap(),
        ];
        let read = validate_policy_files(Path::new("/s/policy"), &files).unwrap();
        assert_eq!(read, set, "{roles}\n{people}");
        assert_eq!(render_roles(&default_roles()), roles, "rendering is stable");
    }
}

#[test]
fn the_starter_policy_explains_each_role_and_section() {
    use adapter_config::{render_identities, render_roles};
    use application::policy::default_roles;
    let roles = render_roles(&default_roles());
    for role in default_roles() {
        let description = role.description().unwrap().as_str();
        assert!(
            roles.contains(&format!("# {description}\n[roles.{}]", role.name())),
            "{}",
            role.name()
        );
    }
    assert!(roles.contains("Reference: docs/guide/policy.md"));
    let (_, identities) = policy_set(default_roles(), "ana").unwrap();
    let people = render_identities(&identities);
    for section in [
        "# Admins:",
        "# System identities:",
        "# Extensions, by `publisher/name`",
    ] {
        assert!(people.contains(section), "{section}\n{people}");
    }
    assert!(
        people.contains("[extensions.\"acme/seo.tools\"]"),
        "{people}"
    );
    assert!(
        people.contains("[admins.old]\nname = \"Old\"\nroles = [\"author\"]\ndisabled = true"),
        "{people}"
    );
}

#[test]
fn roles_without_descriptions_render_and_validate_back() {
    use adapter_config::{render_identities, render_roles, render_signers};
    use application::policy::{default_roles, default_signers, validate_policy_files};
    use domain::policy::{DisplayName, Role};
    let roles: Vec<Role> = default_roles()
        .into_iter()
        .enumerate()
        .map(|(n, role)| {
            let description = match n {
                0 => None,
                1 => Some(DisplayName::new("Says \"hi\" ☕").unwrap()),
                _ => role.description().cloned(),
            };
            Role::new(
                role.name().clone(),
                description,
                role.includes().clone(),
                role.grants().cloned().collect::<Vec<_>>(),
            )
        })
        .collect();
    let (set, identities) = policy_set(roles.clone(), "ana").unwrap();
    let text = render_roles(&roles);
    assert!(!text.contains("# \n"), "{text}");
    assert!(text.contains("\n\n[roles.contributor]\nincludes"), "{text}");
    assert!(text.contains("# Says \"hi\" ☕\n[roles.author]"), "{text}");
    let files = [
        file("/s/policy/roles.toml", &text).unwrap(),
        file("/s/policy/identities.toml", &render_identities(&identities)).unwrap(),
        file(
            "/s/policy/signers.toml",
            &render_signers(&default_signers()),
        )
        .unwrap(),
    ];
    assert_eq!(
        validate_policy_files(Path::new("/s/policy"), &files).unwrap(),
        set
    );
}

#[test]
fn a_site_s_language_and_search_read_back_equal() {
    use domain::address::{Permalinks, Segment};
    use domain::content::ContentKind;

    let plain = site(None).unwrap();
    let language = domain::search::Language::new("pt-BR").unwrap();
    let all = [ContentKind::Post, ContentKind::Page];
    let moved = Permalinks {
        search: Some(Segment::new("busca").unwrap()),
        ..Permalinks::default()
    };
    let off = Permalinks {
        search: None,
        ..Permalinks::default()
    };
    let mut fingerprints = vec![plain.fingerprint()];
    for site in [
        plain.clone().with_language(Some(language)),
        plain
            .clone()
            .with_search_leaving_out(all.into_iter().collect()),
        plain
            .clone()
            .with_search_leaving_out([ContentKind::Page].into_iter().collect()),
        plain.clone().with_permalinks(moved).unwrap(),
        plain.with_permalinks(off).unwrap(),
    ] {
        let text = render_site_configuration(&site);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, site, "{text}");
        assert_eq!(read.fingerprint(), site.fingerprint());
        assert!(!fingerprints.contains(&site.fingerprint()), "{text}");
        fingerprints.push(site.fingerprint());
    }
}

/// Each setting of `[feeds]` is written as it is read, and changes the fingerprint
/// (specs/031-feeds contracts/configuration.md).
#[test]
fn a_site_s_feeds_read_back_equal() {
    use domain::address::{Permalinks, Segment};
    use domain::configuration::{FeedEntries, FeedSettings, FeedText};

    let plain = site(None).unwrap();
    let with_base = |feeds: Option<&str>| {
        let feeds = feeds.map(|base| Segment::new(base).unwrap());
        let permalinks = Permalinks {
            feeds,
            ..Permalinks::default()
        };
        plain.clone().with_permalinks(permalinks).unwrap()
    };
    let with_settings = |entries, text| {
        let entries = FeedEntries::new(entries).unwrap();
        plain.clone().with_feeds(FeedSettings { entries, text })
    };
    let written = render_site_configuration(&plain);
    assert!(written.contains("# [feeds]\n"), "{written}");
    let mut fingerprints = vec![plain.fingerprint()];
    for site in [
        with_base(Some("rss")),
        with_base(None),
        with_settings(100, FeedText::Full),
        with_settings(10, FeedText::Summary),
    ] {
        let text = render_site_configuration(&site);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, site, "{text}");
        assert!(!fingerprints.contains(&site.fingerprint()), "{text}");
        fingerprints.push(site.fingerprint());
    }
}

/// Each setting of `[discovery]` and `[sitemap]` is written as it is read, and changes the fingerprint
/// (specs/038-sitemaps-discovery contracts/configuration.md).
#[test]
fn what_crawlers_are_told_reads_back_equal() {
    use domain::configuration::{Discovery, EnvironmentName, SitemapSettings};
    use domain::content::{ContentKind, TaxonomySlug};

    let plain = site(None).unwrap();
    let discovery = |search_engines, public: Option<&str>| {
        let public = public.map(|name| EnvironmentName::new(name).unwrap());
        plain.clone().with_discovery(Discovery {
            search_engines,
            public,
        })
    };
    let sitemap = |sitemap| plain.clone().with_sitemap(sitemap);
    let all = SitemapSettings::default;
    let written = render_site_configuration(&plain);
    for table in ["# [discovery]\n", "# [sitemap]\n"] {
        assert!(written.contains(table), "{written}");
    }
    let mut fingerprints = vec![plain.fingerprint()];
    for site in [
        discovery(false, None),
        discovery(true, Some("production")),
        sitemap(SitemapSettings {
            enabled: false,
            ..all()
        }),
        sitemap(SitemapSettings {
            without_types: [ContentKind::Post, ContentKind::Page].into(),
            ..all()
        }),
        sitemap(SitemapSettings {
            without_taxonomies: [TaxonomySlug::categories(), TaxonomySlug::tags()].into(),
            ..all()
        }),
        sitemap(SitemapSettings {
            authors: false,
            ..all()
        }),
    ] {
        let text = render_site_configuration(&site);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, site, "{text}");
        assert!(!fingerprints.contains(&site.fingerprint()), "{text}");
        fingerprints.push(site.fingerprint());
    }
}
