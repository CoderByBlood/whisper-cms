//! New configuration files, with a comment explaining every setting.

use domain::address::Permalinks;
use domain::media::LibrarySources;
use domain::menu::{Entry, MenuTarget, Menus};
use domain::widget::{Heading, Kind, Regions, Widget};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use application::configuration::{Field, SETTINGS_SCHEMA, SITE_SCHEMA};
use application::policy::Identities;
use domain::configuration::{
    CrawlerPath, CrawlerRules, Discovery, FeedSettings, InstanceSettings, KeySourceSettings,
    OutboundSettings, RepositorySource, ServerSettings, SiteConfiguration, SitemapSettings,
};
use domain::content::{ContentId, ContentKind, ContentTypes, FieldDeclaration, FieldValue};
use domain::html::PermittedHtml;
use domain::ingress::{Origin, RateLimit};
use domain::policy::{
    ExtensionSelector, Grant, IdentityName, POLICY_SCHEMA, PathPattern, Role, RoleName, SignerRule,
};
use domain::serving_way::{AuthorityAddress, CertificateSource, HostName, HttpListen};

/// The starter site configuration for `site`: every setting with a comment saying what it is,
/// and commented-out examples of a description, a default category, a second environment, a
/// taxonomy, a content type, a custom field, the permalink settings, a redirect, more HTML for
/// content, the limit for visitors, and a rule for other websites, when `site` has none of its own.
#[must_use]
pub fn render_site_configuration(site: &SiteConfiguration) -> String {
    let mut text = String::from(
        "# WhisperCMS site configuration. It is versioned with the site, and every instance of \
         the site\n# reads it. Reference: docs/guide/configuration.md\n",
    );
    setting(&mut text, SITE_SCHEMA, "schema", &site.schema().to_string());
    text.push_str("\n[site]");
    setting(
        &mut text,
        SITE_SCHEMA,
        "site.title",
        &quote(site.title().as_str()),
    );
    let description = site.description().map_or_else(
        || "# description = \"Notes on examples\"".to_owned(),
        |d| format!("description = {}", quote(d.as_str())),
    );
    comment(&mut text, SITE_SCHEMA, "site.description");
    text.push_str(&description);
    text.push('\n');
    setting(
        &mut text,
        SITE_SCHEMA,
        "site.base_address",
        &quote(site.base_address().as_str()),
    );
    setting(
        &mut text,
        SITE_SCHEMA,
        "site.time_zone",
        &quote(site.time_zone().as_str()),
    );
    comment(&mut text, SITE_SCHEMA, "site.language");
    let (mark, language) = site
        .language()
        .map_or(("# ", "en"), |own| ("", own.as_str()));
    let _ = writeln!(text, "{mark}language = {}", quote(language));
    let default_category = site.taxonomies().default_category().map_or_else(
        || "# default_category = \"uncategorized\"".to_owned(),
        |path| format!("default_category = {}", quote(path.as_str())),
    );
    comment(&mut text, SITE_SCHEMA, "site.default_category");
    text.push_str(&default_category);
    text.push('\n');
    let theme = site.theme().map_or_else(
        || "# theme = \"publisher/name\"".to_owned(),
        |id| format!("theme = {}", quote(&id.to_string())),
    );
    comment(&mut text, SITE_SCHEMA, "site.theme");
    text.push_str(&theme);
    text.push('\n');
    icon_line(&mut text, site);
    plugin_order(&mut text, site);
    comment(&mut text, SITE_SCHEMA, "environments");
    text.push_str("[environments]\n");
    for (name, branch) in site.environments().iter() {
        let _ = writeln!(text, "{name} = {}", quote(branch.as_str()));
    }
    text.push_str("# staging = \"staging\"\n");
    comment(&mut text, SITE_SCHEMA, "taxonomies");
    let mut declared = site.taxonomies().declared().peekable();
    if declared.peek().is_none() {
        text.push_str(
            "# [taxonomies.series]\n# name = \"Series\"\n# hierarchical = true\n# kinds = [\"posts\"]\n",
        );
    }
    for taxonomy in declared {
        let kinds: Vec<String> = taxonomy
            .kinds()
            .iter()
            .map(|kind| quote(kind.folder()))
            .collect();
        let _ = writeln!(
            text,
            "[taxonomies.{}]\nname = {}\nhierarchical = {}\nkinds = [{}]",
            taxonomy.slug(),
            quote(taxonomy.name().as_str()),
            taxonomy.hierarchical(),
            kinds.join(", ")
        );
        if let Some(base) = taxonomy.base() {
            let _ = writeln!(text, "base = {}", quote(base.as_str()));
        }
    }
    types_and_fields(&mut text, site.content_types());
    permalinks_table(&mut text, site);
    search_table(&mut text, site);
    feeds_table(&mut text, site);
    discovery_table(&mut text, site.discovery());
    sitemap_table(&mut text, site.sitemap());
    robots_tables(&mut text, site.crawlers());
    front_page_table(&mut text, site);
    menu_tables(&mut text, site.menus());
    region_tables(&mut text, site.regions());
    library_tables(&mut text, site.library());
    redirect_tables(&mut text, site);
    html_table(&mut text, site.html());
    rate_limit_table(&mut text, site.rate_limit());
    cors_tables(&mut text, site);
    text
}

/// Appends the setting `site.icon`, or an example, commented out.
fn icon_line(text: &mut String, site: &SiteConfiguration) {
    comment(text, SITE_SCHEMA, "site.icon");
    let icon = site.icon().map(ToString::to_string);
    let (mark, icon) = { icon.as_deref() }.map_or(("# ", "icon.png"), |own| ("", own));
    let _ = writeln!(text, "{mark}icon = {}", quote(icon));
}

/// Appends the order of the plugins, or an example of one.
fn plugin_order(text: &mut String, site: &SiteConfiguration) {
    let names = site.plugin_order().names().iter();
    let names: Vec<_> = names.map(|id| quote(&id.to_string())).collect();
    let order = if names.is_empty() {
        "# plugin_order = [\"publisher/name\"]".to_owned()
    } else {
        format!("plugin_order = [{}]", names.join(", "))
    };
    comment(text, SITE_SCHEMA, "site.plugin_order");
    text.push_str(&order);
    text.push('\n');
}

/// Appends the `[types.<slug>]` table of each declared type, and the `[fields.<kind>.<name>]`
/// table of each field, or commented-out examples of both when there are none.
fn types_and_fields(text: &mut String, content_types: &ContentTypes) {
    comment(text, SITE_SCHEMA, "types");
    let mut types = content_types.declared().peekable();
    if types.peek().is_none() {
        text.push_str("# [types.recipes]\n# name = \"Recipes\"\n# hierarchical = false\n");
    }
    for declared in types {
        let _ = writeln!(
            text,
            "[types.{}]\nname = {}\nhierarchical = {}",
            declared.kind().folder(),
            quote(declared.name().as_str()),
            declared.hierarchical(),
        );
        if let Some(base) = declared.base() {
            let _ = writeln!(text, "base = {}", quote(base.as_str()));
        }
        if let Some(structure) = declared.permalink() {
            let _ = writeln!(text, "permalink = {}", quote(&structure.to_string()));
        }
    }
    comment(text, SITE_SCHEMA, "fields");
    let mut kinds = content_types
        .iter()
        .filter(|declared| !declared.fields().is_empty())
        .peekable();
    if kinds.peek().is_none() {
        text.push_str("# [fields.posts.subtitle]\n# type = \"text\"\n# max_length = 200\n");
    }
    for declared in kinds {
        for field in declared.fields() {
            field_table(text, declared.kind().folder(), field);
        }
    }
}

/// Appends the `[permalinks]` table with every setting of `site`, each with a comment saying what
/// it is; commented out when all are the defaults.
fn permalinks_table(text: &mut String, site: &SiteConfiguration) {
    let permalinks = site.permalinks();
    let automatic = site.redirects().automatic();
    let defaults = Permalinks {
        search: permalinks.search.clone(),
        feeds: permalinks.feeds.clone(),
        front: permalinks.front.clone(),
        ..Permalinks::default()
    };
    let prefix = if permalinks == &defaults && automatic {
        "# "
    } else {
        ""
    };
    let date_base = permalinks
        .date_base
        .as_ref()
        .map_or("", |base| base.as_str());
    let _ = write!(
        text,
        "\n# The addresses of posts, archives, and numbered pages.\n{prefix}[permalinks]\n"
    );
    for (name, value) in [
        ("posts", quote(&permalinks.posts.to_string())),
        ("category_base", quote(permalinks.category_base.as_str())),
        ("tag_base", quote(permalinks.tag_base.as_str())),
        ("author_base", quote(permalinks.author_base.as_str())),
        ("page_base", quote(permalinks.page_base.as_str())),
        ("date_base", quote(date_base)),
        ("per_page", permalinks.per_page.get().to_string()),
        ("automatic_redirects", automatic.to_string()),
    ] {
        comment(text, SITE_SCHEMA, &format!("permalinks.{name}"));
        let _ = writeln!(text, "{prefix}{name} = {value}");
    }
}

/// Appends the `[search]` table with every setting of `site`, commented out when all are the defaults.
/// When searching is off, there is no segment to show but the default one.
fn search_table(text: &mut String, site: &SiteConfiguration) {
    let default = Permalinks::default().search;
    let search = &site.permalinks().search;
    let left_out = site.search_leaves_out();
    let prefix = if *search == default && left_out.is_empty() {
        "# "
    } else {
        ""
    };
    let base = search.as_ref().or(default.as_ref());
    let base = base.map_or_default(|base| quote(base.as_str()));
    let kinds: Vec<String> = left_out.iter().map(|kind| quote(kind.folder())).collect();
    let _ = write!(text, "\n# The search page.\n{prefix}[search]\n");
    for (name, value) in [
        ("enabled", search.is_some().to_string()),
        ("base", base),
        ("leave_out", format!("[{}]", kinds.join(", "))),
    ] {
        comment(text, SITE_SCHEMA, &format!("search.{name}"));
        let _ = writeln!(text, "{prefix}{name} = {value}");
    }
}

/// Appends the `[feeds]` table with every setting of `site`, commented out when all are the defaults.
/// When the site has no feeds, there is no segment to show but the default one.
fn feeds_table(text: &mut String, site: &SiteConfiguration) {
    let default = Permalinks::default().feeds;
    let feeds = &site.permalinks().feeds;
    let settings = site.feeds();
    let prefix = if *feeds == default && *settings == FeedSettings::default() {
        "# "
    } else {
        ""
    };
    let base = feeds.as_ref().or(default.as_ref());
    let base = base.map_or_default(|base| quote(base.as_str()));
    let _ = write!(text, "\n# The RSS and Atom feeds.\n{prefix}[feeds]\n");
    for (name, value) in [
        ("enabled", feeds.is_some().to_string()),
        ("base", base),
        ("entries", settings.entries.get().to_string()),
        ("text", quote(settings.text.as_str())),
    ] {
        comment(text, SITE_SCHEMA, &format!("feeds.{name}"));
        let _ = writeln!(text, "{prefix}{name} = {value}");
    }
}

/// Appends the `[discovery]` table with every setting of `discovery`, commented out when all are the
/// defaults, with an example of an environment when it names none.
fn discovery_table(text: &mut String, discovery: &Discovery) {
    let whole = if *discovery == Discovery::default() {
        "# "
    } else {
        ""
    };
    let (named, public) = discovery
        .public
        .as_ref()
        .map_or(("# ", "production"), |public| ("", public.as_str()));
    let _ = write!(
        text,
        "\n# What search engines may list.\n{whole}[discovery]\n"
    );
    comment(text, SITE_SCHEMA, "discovery.search_engines");
    let _ = writeln!(text, "{whole}search_engines = {}", discovery.search_engines);
    comment(text, SITE_SCHEMA, "discovery.public_environment");
    let _ = writeln!(text, "{named}public_environment = {}", quote(public));
}

/// Appends the `[sitemap]` table with every setting of `sitemap`, commented out when all are the
/// defaults.
fn sitemap_table(text: &mut String, sitemap: &SitemapSettings) {
    let prefix = if *sitemap == SitemapSettings::default() {
        "# "
    } else {
        ""
    };
    let list = |names: Vec<String>| format!("[{}]", names.join(", "));
    let types = sitemap.without_types.iter();
    let types = types.map(|kind| quote(kind.folder())).collect();
    let taxonomies = sitemap.without_taxonomies.iter();
    let taxonomies = taxonomies.map(|slug| quote(slug.as_str())).collect();
    let _ = write!(
        text,
        "\n# The addresses that search engines get.\n{prefix}[sitemap]\n"
    );
    for (name, value) in [
        ("enabled", sitemap.enabled.to_string()),
        ("without_types", list(types)),
        ("without_taxonomies", list(taxonomies)),
        ("authors", sitemap.authors.to_string()),
    ] {
        comment(text, SITE_SCHEMA, &format!("sitemap.{name}"));
        let _ = writeln!(text, "{prefix}{name} = {value}");
    }
}

/// Appends the `[robots]` table with the `rules` for all crawlers, and a table for each crawler with its own, or
/// examples, commented out.
fn robots_tables(text: &mut String, rules: &CrawlerRules) {
    let all = rules.all();
    let _ = write!(
        text,
        "\n# What crawlers may read, for robots.txt.\n{}[robots]\n",
        if rules.is_empty() { "# " } else { "" }
    );
    for (name, paths, example) in [
        ("disallow", all.disallow(), "/drafts/"),
        ("allow", all.allow(), "/drafts/open/"),
    ] {
        comment(text, SITE_SCHEMA, &format!("robots.{name}"));
        paths_line(text, name, paths, Some(example));
    }
    comment(text, SITE_SCHEMA, "robots.crawlers");
    if rules.named().is_empty() {
        text.push_str("# [robots.crawlers.GPTBot]\n# disallow = [\"/\"]\n");
    }
    for (crawler, rules) in rules.named() {
        let _ = writeln!(text, "[robots.crawlers.{crawler}]");
        paths_line(text, "disallow", rules.disallow(), None);
        paths_line(text, "allow", rules.allow(), None);
    }
}

/// Appends the list `name` of `paths`; when it is empty the `example`, commented out, if there is one.
fn paths_line(text: &mut String, name: &str, paths: &BTreeSet<CrawlerPath>, example: Option<&str>) {
    let own: Vec<_> = paths.iter().map(|path| quote(path.as_str())).collect();
    if !own.is_empty() {
        let _ = writeln!(text, "{name} = [{}]", own.join(", "));
    } else if let Some(example) = example {
        let _ = writeln!(text, "# {name} = [{}]", quote(example));
    }
}

/// Appends the `[front_page]` table of `site`, or an example, commented out, when its latest posts are at
/// the home address.
fn front_page_table(text: &mut String, site: &SiteConfiguration) {
    let front = site.permalinks().front.as_ref();
    let path = |page: ContentId| quote(page.path().as_str());
    let (prefix, page, posts) = front.map_or_else(
        || ("# ", quote("welcome"), Some(quote("news"))),
        |front| ("", path(front.page()), front.posts().map(path)),
    );
    let _ = write!(
        text,
        "\n# A page at the home address.\n{prefix}[front_page]\n"
    );
    for (name, value) in [("page", Some(page)), ("posts", posts)] {
        if let Some(value) = value {
            comment(text, SITE_SCHEMA, &format!("front_page.{name}"));
            let _ = writeln!(text, "{prefix}{name} = {value}");
        }
    }
}

/// Appends the `[menus]` and `[menu_locations]` tables with what `menus` has, or an example of both,
/// commented out, when there are none.
fn menu_tables(text: &mut String, menus: &Menus) {
    comment(text, SITE_SCHEMA, "menus");
    if menus.all().is_empty() {
        text.push_str(
            "# [menus]\n# main = [\n#   { front_page = true, label = \"Home\" },\n\
             #   { item = \"pages/about\", below = [{ term = \"categories:news\" }] },\n\
             #   { address = \"https://example.com/\", label = \"Elsewhere\" },\n# ]\n",
        );
    } else {
        text.push_str("[menus]\n");
    }
    for (name, menu) in menus.all() {
        let _ = writeln!(text, "{name} = {}", entries(menu.entries()));
    }
    comment(text, SITE_SCHEMA, "menu_locations");
    if menus.assigned().is_empty() {
        text.push_str("# [menu_locations]\n# primary = \"main\"\n");
    } else {
        text.push_str("[menu_locations]\n");
    }
    for (location, menu) in menus.assigned() {
        let _ = writeln!(text, "{location} = {}", quote(menu.as_str()));
    }
}

/// Appends the `[regions]` table with what `regions` has, or an example, as a comment, when it has nothing.
fn region_tables(text: &mut String, regions: &Regions) {
    comment(text, SITE_SCHEMA, "regions");
    if regions.all().is_empty() {
        text.push_str(
            "# [regions]\n# sidebar = [\n#   { widget = \"search\" },\n\
             #   { widget = \"recent-posts\", count = 5 },\n\
             #   { widget = \"categories\", title = \"Topics\", counts = true },\n\
             #   { widget = \"archives\" },\n# ]\n",
        );
    } else {
        text.push_str("[regions]\n");
    }
    for (region, widgets) in regions.all() {
        let widgets: Vec<String> = widgets.iter().map(widget).collect();
        let _ = writeln!(text, "{region} = [{}]", widgets.join(", "));
    }
}

/// Appends a `[library.<name>]` table for each of `sources`, and `[media]` with the one for variants, or an example of
/// each, as a comment, when there is none.
fn library_tables(text: &mut String, sources: &LibrarySources) {
    comment(text, SITE_SCHEMA, "library");
    if sources.is_empty() {
        text.push_str(
            "# [library.photos]\n# plugin = \"acme/photocloud\"\n\
             # values = { account = \"regatta\" }\n",
        );
    }
    for (name, source) in sources.iter() {
        let values = source.values.iter();
        let values = values.map(|(name, value)| format!("{name} = {}", quote(value.as_str())));
        let _ = write!(
            text,
            "[library.{name}]\nplugin = {}\nvalues = {{ {} }}\n",
            quote(&source.plugin.to_string()),
            values.collect::<Vec<_>>().join(", ")
        );
    }
    let variants = sources.variants();
    text.push_str(if variants.is_some() {
        "\n[media]"
    } else {
        "\n# [media]"
    });
    comment(text, SITE_SCHEMA, "media.variants");
    let _ = match variants {
        Some(name) => writeln!(text, "variants = {}", quote(name.as_str())),
        None => writeln!(text, "# variants = \"photos\""),
    };
}

/// A widget as a TOML table on one line, with every setting that its kind has.
fn widget(widget: &Widget) -> String {
    let title = match &widget.heading {
        Heading::Usual => None,
        Heading::None => Some(quote("")),
        Heading::Own(title) => Some(quote(title.as_str())),
    };
    let own = match &widget.kind {
        Kind::RecentPosts {
            kind,
            term,
            count,
            dates,
        } => vec![
            ("type", Some(quote(kind.folder()))),
            ("term", term.as_ref().map(|term| quote(&term.to_string()))),
            ("count", Some(count.get().to_string())),
            ("dates", Some(dates.to_string())),
        ],
        Kind::Categories {
            taxonomy,
            counts,
            nested,
        } => vec![
            ("taxonomy", Some(quote(taxonomy.as_str()))),
            ("counts", Some(counts.to_string())),
            ("nested", Some(nested.to_string())),
        ],
        Kind::TagCloud { taxonomy, count } => vec![
            ("taxonomy", Some(quote(taxonomy.as_str()))),
            ("count", Some(count.get().to_string())),
        ],
        Kind::Archives { by, count, counts } => vec![
            ("by", Some(quote(by.as_str()))),
            ("count", Some(count.get().to_string())),
            ("counts", Some(counts.to_string())),
        ],
        Kind::Html(html) => vec![("html", Some(quote(html.as_str())))],
        Kind::Menu(menu) => vec![("menu", Some(quote(menu.as_str())))],
        Kind::Search | Kind::Plugin(_) => Vec::new(),
    };
    let named = ("widget", Some(quote(&widget.kind.written())));
    let settings = [named, ("title", title)].into_iter().chain(own);
    let settings: Vec<String> = settings
        .filter_map(|(key, value)| Some(format!("{key} = {}", value?)))
        .collect();
    format!("{{ {} }}", settings.join(", "))
}

/// The entries of a menu as a TOML list, each on one line with those below it.
fn entries(entries: &[Entry]) -> String {
    let tables = entries.iter().map(|entry| {
        let label = entry.label().map(|label| ("label", quote(label.as_str())));
        let target = entry.target().map(|target| match target.written() {
            (key, value) if *target == MenuTarget::FrontPage => (key, value),
            (key, value) => (key, quote(&value)),
        });
        let below = entry.below();
        let below = (!below.is_empty()).then(|| ("below", self::entries(below)));
        let settings = [target, label, below].into_iter().flatten();
        let settings: Vec<_> = settings
            .map(|(name, value)| format!("{name} = {value}"))
            .collect();
        format!("{{ {} }}", settings.join(", "))
    });
    let tables: Vec<_> = tables.collect();
    format!("[{}]", tables.join(", "))
}

/// Appends the `[[redirects]]` table of each redirect `site` declares, or a commented-out example
/// when there are none.
fn redirect_tables(text: &mut String, site: &SiteConfiguration) {
    let base = site.base_address();
    comment(text, SITE_SCHEMA, "redirects");
    if site.redirects().declared().is_empty() {
        text.push_str("# [[redirects]]\n# from = \"/old-shop/\"\n# to = \"/shop/\"\n");
    }
    for redirect in site.redirects().declared() {
        let _ = writeln!(
            text,
            "[[redirects]]\nfrom = {}\nto = {}\npermanent = {}\nbelow = {}",
            quote(&redirect.from().written(base)),
            quote(&redirect.to().written(base)),
            redirect.permanent(),
            redirect.below(),
        );
    }
}

/// Appends the `[html]` table and its `[html.elements]` with what `html` adds to the built-in
/// list, or a commented-out example of each when it adds nothing.
fn html_table(text: &mut String, html: &PermittedHtml) {
    let added = html.additions();
    let value = |setting: &str| {
        let names = added.iter().find(|(name, _)| name == setting);
        names.map(|(_, names)| list(names.split_whitespace()))
    };
    text.push_str(
        "\n# More HTML for content. What each addition lets it do: docs/guide/configuration.md\n",
    );
    if let Some(names) = value("html.attributes") {
        text.push_str("[html]");
        setting(text, SITE_SCHEMA, "html.attributes", &names);
    } else {
        text.push_str("# [html]");
        comment(text, SITE_SCHEMA, "html.attributes");
        text.push_str("# attributes = [\"class\"]\n");
    }
    comment(text, SITE_SCHEMA, "html.elements");
    let elements: Vec<String> = added
        .iter()
        .filter_map(|(setting, names)| {
            let name = setting.strip_prefix("html.elements.")?;
            Some(format!("{name} = {}\n", list(names.split_whitespace())))
        })
        .collect();
    if elements.is_empty() {
        text.push_str(
            "# [html.elements]\n# iframe = [\"src\", \"title\", \"width\", \"height\"]\n",
        );
    } else {
        let _ = write!(text, "[html.elements]\n{}", elements.concat());
    }
}

/// Appends the `[rate_limit]` table with every setting, commented out when `limit` is the default;
/// without a limit, the numbers are.
fn rate_limit_table(text: &mut String, limit: Option<RateLimit>) {
    let shown = limit.unwrap_or_default();
    let (all, numbers) = match limit {
        Some(limit) if limit == RateLimit::default() => ("# ", "# "),
        Some(_) => ("", ""),
        None => ("", "# "),
    };
    let _ = write!(text, "\n# The limit for each visitor.\n{all}[rate_limit]\n");
    for (prefix, name, value) in [
        (all, "enabled", limit.is_some().to_string()),
        (
            numbers,
            "requests_per_minute",
            shown.requests_per_minute().to_string(),
        ),
        (numbers, "burst", shown.burst().to_string()),
    ] {
        comment(text, SITE_SCHEMA, &format!("rate_limit.{name}"));
        let _ = writeln!(text, "{prefix}{name} = {value}");
    }
}

/// Appends the `[[cors]]` table of each rule of `site`, or a commented-out example when there are
/// none.
fn cors_tables(text: &mut String, site: &SiteConfiguration) {
    comment(text, SITE_SCHEMA, "cors");
    if site.cors().is_empty() {
        text.push_str(
            "# [[cors]]\n# path = \"/media/\"\n# origins = [\"https://app.example.com\"]\n",
        );
    }
    for rule in site.cors().iter() {
        let origins = rule.origins().map_or_else(
            || list(["*"].into_iter()),
            |origins| list(origins.map(Origin::as_str)),
        );
        let _ = writeln!(
            text,
            "[[cors]]\npath = {}\norigins = {origins}",
            quote(&rule.path().written(site.base_address())),
        );
    }
}

/// Appends the `[fields.<kind>.<name>]` table declaring `field`, with only the settings it
/// gives.
fn field_table(text: &mut String, kind: &str, field: &FieldDeclaration) {
    let options = field.options();
    let rules = &options.rules;
    let _ = writeln!(
        text,
        "[fields.{kind}.{}]\ntype = {}",
        field.name(),
        quote(field.field_type().as_str())
    );
    let mut line = |name: &str, value: String| {
        let _ = writeln!(text, "{name} = {value}");
    };
    for (name, set) in [
        ("list", options.list),
        ("required", options.required),
        ("queryable", options.queryable),
        ("searchable", options.searchable),
    ] {
        if set {
            line(name, "true".to_owned());
        }
    }
    if let Some(label) = &options.label {
        line("label", quote(label.as_str()));
    }
    let counts = [
        ("min_length", rules.min_length),
        ("max_length", rules.max_length),
        ("min_count", rules.min_count),
        ("max_count", rules.max_count),
    ];
    for (name, count) in counts {
        if let Some(count) = count {
            line(name, count.to_string());
        }
    }
    for (name, value) in [
        ("min", &rules.min),
        ("max", &rules.max),
        ("default", &options.default),
    ] {
        if let Some(value) = value {
            line(name, toml_value(value));
        }
    }
    if !rules.values.is_empty() {
        line("values", list(rules.values.iter().map(String::as_str)));
    }
    if !rules.kinds.is_empty() {
        line("kinds", list(rules.kinds.iter().map(ContentKind::folder)));
    }
}

/// `value` as TOML writes it: text quoted, dates bare, lists in brackets.
fn toml_value(value: &FieldValue) -> String {
    match value {
        FieldValue::Integer(_) | FieldValue::Boolean(_) | FieldValue::Date(_) => value.to_string(),
        FieldValue::Decimal(number) => toml::Value::Float(number.get()).to_string(),
        FieldValue::List(values) => {
            let shown: Vec<String> = values.iter().map(toml_value).collect();
            format!("[{}]", shown.join(", "))
        }
        _ => quote(&value.to_string()),
    }
}

/// The local instance settings file for `settings`.
#[must_use]
pub fn render_settings(settings: &InstanceSettings) -> String {
    let mut text = String::from(
        "# WhisperCMS local instance settings for this machine. Do not commit this file.\n\
         # Reference: docs/guide/configuration.md\n",
    );
    setting(&mut text, SETTINGS_SCHEMA, "schema", "1");
    setting(
        &mut text,
        SETTINGS_SCHEMA,
        "site_directory",
        &quote(&settings.site_directory().path().to_string_lossy()),
    );
    comment(&mut text, SETTINGS_SCHEMA, "repository");
    let repository = settings.repository().map_or_else(
        || "# repository = \"https://git.example.com/site.git\"".to_owned(),
        |source| {
            let value = match source {
                RepositorySource::Local(path) => path.to_string_lossy().into_owned(),
                RepositorySource::Remote(address) => address.as_str().to_owned(),
            };
            format!("repository = {}", quote(&value))
        },
    );
    text.push_str(&repository);
    text.push('\n');
    if let Some(path) = settings.repository_certificate() {
        let path = quote(&path.to_string_lossy());
        setting(&mut text, SETTINGS_SCHEMA, "repository_certificate", &path);
    } else {
        comment(&mut text, SETTINGS_SCHEMA, "repository_certificate");
        text.push_str("# repository_certificate = \"/etc/ssl/git-authority.pem\"\n");
    }
    if let Some(commit) = settings.trusted_commit() {
        let commit = quote(&commit.to_string());
        setting(&mut text, SETTINGS_SCHEMA, "trusted_commit", &commit);
    } else {
        comment(&mut text, SETTINGS_SCHEMA, "trusted_commit");
        text.push_str("# trusted_commit = \"0123456789abcdef0123456789abcdef01234567\"\n");
    }
    text.push_str("\n[secrets]\n");
    let (key, file) = match settings.secrets() {
        KeySourceSettings::Platform => ("platform", None),
        KeySourceSettings::File(path) => ("file", Some(path)),
        KeySourceSettings::Environment => ("environment", None),
    };
    setting(&mut text, SETTINGS_SCHEMA, "secrets.key", &quote(key));
    if let Some(path) = file {
        let path = quote(&path.to_string_lossy());
        setting(&mut text, SETTINGS_SCHEMA, "secrets.key_file", &path);
    } else {
        comment(&mut text, SETTINGS_SCHEMA, "secrets.key_file");
        text.push_str("# key_file = \"/run/secrets/whisper.key\"\n");
    }
    server_table(&mut text, settings.server());
    outbound_table(&mut text, settings.outbound());
    text
}

/// Appends the `[server]` table with each setting and a comment saying what it is; the environment
/// commented out when none is named.
fn server_table(text: &mut String, server: &ServerSettings) {
    text.push_str("\n[server]\n");
    let listen = quote(&server.listen.to_string());
    setting(text, SETTINGS_SCHEMA, "server.listen", &listen);
    if let Some(environment) = &server.environment {
        let environment = quote(environment.as_str());
        setting(text, SETTINGS_SCHEMA, "server.environment", &environment);
    } else {
        comment(text, SETTINGS_SCHEMA, "server.environment");
        text.push_str("# environment = \"production\"\n");
    }
    let trusted: Vec<String> = server
        .trusted_proxies
        .networks()
        .iter()
        .map(ToString::to_string)
        .collect();
    let trusted = list(trusted.iter().map(String::as_str));
    setting(text, SETTINGS_SCHEMA, "server.trusted_proxies", &trusted);
    let behind = server.behind_proxy.to_string();
    setting(text, SETTINGS_SCHEMA, "server.behind_proxy", &behind);
    let http = match server.http_listen {
        HttpListen::Default => None,
        HttpListen::Off => Some("off".to_owned()),
        HttpListen::At(address) => Some(address.to_string()),
    };
    let http = http.map(|http| quote(&http));
    optional(text, "server.http_listen", http, "\"0.0.0.0:80\"");
    let hosts = list(server.additional_hosts.iter().map(HostName::as_str));
    setting(text, SETTINGS_SCHEMA, "server.additional_hosts", &hosts);
    heading(text, "server.notices", server.notices.is_some());
    let from = server.notices.map(|from| quote(from.as_str()));
    optional(text, "server.notices.from", from, "\"github\"");
    certificate_tables(text, server.certificate.as_ref());
}

/// Appends the tables of a certificate of one's own and of an automatic one, commented out when
/// `certificate` is none of them.
fn certificate_tables(text: &mut String, certificate: Option<&CertificateSource>) {
    let path = |path: &Path| quote(&path.to_string_lossy());
    let (chain, key, automatic) = match certificate {
        Some(CertificateSource::Own { chain, key }) => (Some(path(chain)), Some(path(key)), None),
        Some(CertificateSource::Automatic(automatic)) => (None, None, Some(automatic)),
        None => (None, None, None),
    };
    heading(text, "server.certificate", chain.is_some());
    optional(
        text,
        "server.certificate.chain",
        chain,
        "\"/etc/ssl/site.pem\"",
    );
    optional(text, "server.certificate.key", key, "\"/etc/ssl/site.key\"");
    heading(text, "server.automatic_certificate", automatic.is_some());
    let terms = automatic.map(|_| "true".to_owned());
    optional(
        text,
        "server.automatic_certificate.accept_terms",
        terms,
        "true",
    );
    let contact = automatic.and_then(|a| a.contact.as_ref());
    let contact = contact.map(|contact| quote(contact.as_str()));
    let example = "\"admin@example.com\"";
    optional(
        text,
        "server.automatic_certificate.contact",
        contact,
        example,
    );
    let authority = automatic.map(|a| quote(a.authority.as_str()));
    let example = quote(AuthorityAddress::default().as_str());
    optional(
        text,
        "server.automatic_certificate.authority",
        authority,
        &example,
    );
    let root = automatic
        .and_then(|a| a.authority_root.as_deref())
        .map(path);
    let example = "\"/etc/ssl/authority.pem\"";
    optional(
        text,
        "server.automatic_certificate.authority_root",
        root,
        example,
    );
}

/// Appends the `[outbound]` table, commented out when the usual variables decide.
fn outbound_table(text: &mut String, outbound: &OutboundSettings) {
    let (proxy, user, direct) = match outbound {
        OutboundSettings::Variables => (None, None, None),
        OutboundSettings::Direct => (Some(quote("none")), None, None),
        OutboundSettings::Proxy {
            address,
            user,
            direct,
        } => (
            Some(quote(&address.to_string())),
            user.as_ref().map(|user| quote(user.as_str())),
            Some(list(direct.iter())),
        ),
    };
    heading(text, "outbound", proxy.is_some());
    for (name, value, example) in [
        ("outbound.proxy", proxy, "\"http://proxy.example.lan:3128\""),
        ("outbound.proxy_user", user, "\"whisper\""),
        (
            "outbound.direct",
            direct,
            "[\"example.lan\", \"10.0.0.0/8\"]",
        ),
    ] {
        optional(text, name, value, example);
    }
}

/// Appends a blank line and the heading of table `name`, commented out unless it is `used`.
fn heading(text: &mut String, name: &str, used: bool) {
    let mark = if used { "" } else { "# " };
    let _ = write!(text, "\n{mark}[{name}]\n");
}

/// Appends setting `name` with `value`, or with `example` commented out when there is none.
fn optional(text: &mut String, name: &str, value: Option<String>, example: &str) {
    if let Some(value) = value {
        setting(text, SETTINGS_SCHEMA, name, &value);
    } else {
        comment(text, SETTINGS_SCHEMA, name);
        let key = name.rsplit('.').next().unwrap_or(name);
        let _ = writeln!(text, "# {key} = {example}");
    }
}

/// Appends a blank line, the comment for `name`, and `key = value`.
fn setting(text: &mut String, schema: &[Field], name: &str, value: &str) {
    comment(text, schema, name);
    let key = name.rsplit('.').next().unwrap_or(name);
    let _ = writeln!(text, "{key} = {value}");
}

/// Appends a blank line and the summary of `name` in `schema` as a comment.
fn comment(text: &mut String, schema: &[Field], name: &str) {
    let summary = schema
        .iter()
        .find(|field| field.name == name)
        .map_or("", |field| field.summary);
    let _ = write!(text, "\n# {summary}\n");
}

/// `value` as a TOML basic string.
fn quote(value: &str) -> String {
    toml::Value::String(value.to_owned()).to_string()
}

/// A policy file of `kind = "roles"` defining `roles`, each with its description as a comment.
#[must_use]
pub fn render_roles(roles: &[Role]) -> String {
    let mut text = format!(
        "# WhisperCMS roles. A role allows actions, and may include the grants of other roles.\n\
         # Only what a role grants is allowed. Reference: docs/guide/policy.md\n\
         schema = {POLICY_SCHEMA}\nkind = \"roles\"\n"
    );
    for role in roles {
        let comment = role
            .description()
            .map_or_else(String::new, |d| format!("# {}\n", d.as_str()));
        let _ = write!(text, "\n{comment}[roles.{}]\n", key(role.name().as_str()));
        if let Some(description) = role.description() {
            let _ = writeln!(text, "description = {}", quote(description.as_str()));
        }
        let _ = writeln!(
            text,
            "includes = {}",
            list(role.includes().iter().map(RoleName::as_str))
        );
        text.push_str("grants = [\n");
        for grant in role.grants() {
            let _ = writeln!(text, "  {},", grant_table(grant));
        }
        text.push_str("]\n");
    }
    text
}

/// A policy file of `kind = "identities"` holding `identities`.
#[must_use]
pub fn render_identities(identities: &Identities) -> String {
    let mut text = format!(
        "# WhisperCMS identities and the roles they hold. Every privileged action is attributed\n\
         # to one of them. Reference: docs/guide/policy.md\n\
         schema = {POLICY_SCHEMA}\nkind = \"identities\"\n\n\
         # Admins: the people who administer and write the site. `disabled = true` denies an\n\
         # admin everything. `keys` lists the SSH public keys an admin signs commits with, such as\n\
         # keys = [\"ssh-ed25519 AAAA...\"]\n"
    );
    for admin in &identities.admins {
        let _ = write!(
            text,
            "[admins.{}]\nname = {}\nroles = {}\n",
            key(admin.name().as_str()),
            quote(admin.display().as_str()),
            list(admin.roles().iter().map(RoleName::as_str))
        );
        if admin.disabled() {
            text.push_str("disabled = true\n");
        }
        if !admin.keys().is_empty() {
            text.push_str("keys = [\n");
            for key in admin.keys() {
                let _ = writeln!(text, "  {},", quote(&key.to_string()));
            }
            text.push_str("]\n");
        }
        text.push('\n');
    }
    text.push_str("# System identities: parts of WhisperCMS itself.\n");
    for (system, roles) in &identities.systems {
        let _ = write!(
            text,
            "[systems.{}]\nroles = {}\n\n",
            key(system.as_str()),
            list(roles.iter().map(RoleName::as_str))
        );
    }
    text.push_str(
        "# Extensions, by `publisher/name`, or \"*\" for every extension. Extensions may only ever\n\
         # submit change proposals.\n",
    );
    for (selector, roles) in &identities.extensions {
        let name = match selector {
            ExtensionSelector::All => "*".to_owned(),
            ExtensionSelector::One(id) => id.to_string(),
        };
        let _ = write!(
            text,
            "[extensions.{}]\nroles = {}\n\n",
            key(&name),
            list(roles.iter().map(RoleName::as_str))
        );
    }
    text.truncate(text.trim_end().len());
    text.push('\n');
    text
}

/// A policy file of `kind = "signers"` holding `rules`.
#[must_use]
pub fn render_signers(rules: &[SignerRule]) -> String {
    let mut text = format!(
        "# WhisperCMS signers: who may change which paths of this repository. Every commit must be\n\
         # signed with a key of an admin these rules allow. Reference: docs/guide/policy.md\n\
         schema = {POLICY_SCHEMA}\nkind = \"signers\"\n"
    );
    for rule in rules {
        let _ = write!(
            text,
            "\n[[rules]]\npaths = {}\nroles = {}\nadmins = {}\n",
            list(rule.paths().iter().map(PathPattern::as_str)),
            list(rule.roles().iter().map(RoleName::as_str)),
            list(rule.admins().iter().map(IdentityName::as_str))
        );
    }
    text
}

/// `grant` as an inline table, with only the limits it has.
fn grant_table(grant: &Grant) -> String {
    let condition = grant.condition();
    let mut fields = vec![format!("action = {}", quote(grant.action().as_str()))];
    if condition.own {
        fields.push("own = true".to_owned());
    }
    if !condition.kinds.is_empty() {
        fields.push(format!(
            "kinds = {}",
            list(condition.kinds.iter().map(|k| k.as_str()))
        ));
    }
    if !condition.statuses.is_empty() {
        fields.push(format!(
            "statuses = {}",
            list(condition.statuses.iter().map(|s| s.as_str()))
        ));
    }
    format!("{{ {} }}", fields.join(", "))
}

/// `values` as a TOML array of strings.
fn list<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let quoted: Vec<String> = values.map(quote).collect();
    format!("[{}]", quoted.join(", "))
}

/// `name` as a TOML key: bare when it may be, else quoted.
fn key(name: &str) -> String {
    if name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        name.to_owned()
    } else {
        quote(name)
    }
}
