//! The widgets of `site.toml`: `[regions]`, a list of them for each region of the theme
//! (specs/035-theme-regions-widgets contracts/configuration.md).

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::content::{ContentKind, TaxonomySlug};
use domain::menu::LocationName;
use domain::widget::{
    Count, Heading, Kind, Periods, PluginWidget, Regions, Title, Widget, WidgetHtml,
};

use super::menus::{Known, inside, kind_of, menu_named, named, taxonomy, term, within};
use super::validate::nested;
use super::walk::{Leaf, Walk, suggestion, take};
use super::{Problem, ProblemCode, SourceFile, Value, WIDGET_SCHEMA};

/// The help of a problem with a widget that has none of its own.
const WIDGET_HELP: &str = "write it as in `[[regions.sidebar]]`, with `widget = \"recent-posts\"`";

/// The settings that every widget has.
const COMMON: [&str; 2] = ["widget", "title"];

/// The settings that only widgets of the kind called `name` have; none for a plugin's.
fn settings_of(name: &str) -> &'static [&'static str] {
    match name {
        "recent-posts" => &["type", "term", "count", "dates"],
        "categories" => &["taxonomy", "counts", "nested"],
        "tag-cloud" => &["taxonomy", "count"],
        "archives" => &["by", "count", "counts"],
        "html" => &["html"],
        "menu" => &["menu"],
        _ => &[],
    }
}

/// The widgets that `walk` places, whose problems go into `problems`. `menus` are the names that the site gives
/// its menus, valid or not. Whether terms and plugins are there, and what HTML is permitted, are questions to
/// more than this file.
pub(super) fn site_regions(
    walk: &Walk<'_>,
    known: &Known<'_>,
    menus: &[String],
    problems: &mut Vec<Problem>,
) -> Regions {
    let regions = walk.leaf("regions").map(|leaf| {
        let mut problems = Vec::new();
        let regions = leaf.table()?.iter().filter_map(|(key, node)| {
            let at = inside(leaf, format!("regions.{}", key.name), node);
            let widgets = take(Some(widgets(&at, known, menus)), &mut problems);
            let name = take(Some(named(&at, key, LocationName::new)), &mut problems);
            name.zip(widgets)
        });
        let regions: BTreeMap<_, _> = regions.collect();
        // The number of widgets is checked where they are read, so only that of the regions is left.
        let regions = take(Some(leaf.check(Regions::new(regions))), &mut problems);
        regions.filter(|_| problems.is_empty()).ok_or(problems)
    });
    take(regions, problems).unwrap_or_default()
}

/// The widgets of the list at `leaf`.
fn widgets(
    leaf: &Leaf<'_>,
    known: &Known<'_>,
    menus: &[String],
) -> Result<Vec<Widget>, Vec<Problem>> {
    let Value::Array(nodes) = &leaf.node.value else {
        return Err(vec![wrong(leaf, "a list of widgets", "an array of tables")]);
    };
    // Not read further, so that nobody can write a file that takes long to read.
    if nodes.len() > Regions::MAX_WIDGETS {
        let max = Regions::MAX_WIDGETS;
        return Err(vec![leaf.problem(&InvalidValue::TooMany { max })]);
    }
    let mut problems = Vec::new();
    let read = nodes.iter().enumerate().map(|(index, node)| {
        let at = inside(leaf, format!("{}[{index}]", leaf.setting), node);
        take(Some(widget(&at, known, menus)), &mut problems)
    });
    // Each widget is read, whatever is wrong with those before it.
    let read: Vec<Option<Widget>> = read.collect();
    let read = read.into_iter().collect::<Option<Vec<_>>>();
    read.ok_or(problems)
}

/// The problem that `leaf` is not `what`, which `expected` names as reports do.
fn wrong(leaf: &Leaf<'_>, what: &str, expected: &str) -> Problem {
    let found = leaf.node.value.kind();
    let message = format!("`{}` must be {what}, but is {found}", leaf.setting);
    Problem::new(ProblemCode::WrongType, leaf.file, message)
        .at(leaf.node.position)
        .setting(&leaf.setting)
        .expected(expected)
        .help(Some(WIDGET_HELP.to_owned()))
}

/// The widget at `at`.
fn widget(at: &Leaf<'_>, known: &Known<'_>, menus: &[String]) -> Result<Widget, Vec<Problem>> {
    if !matches!(at.node.value, Value::Table(_)) {
        return Err(vec![wrong(at, "a table", "a table")]);
    }
    let file = SourceFile {
        path: at.file.to_path_buf(),
        root: at.node.clone(),
    };
    let walk = Walk::new(&file, WIDGET_SCHEMA, at.layer, &[]);
    let own = walk.problems.iter();
    let mut problems: Vec<Problem> = own
        .map(|one| nested(one, &at.setting, at.node.position, WIDGET_HELP))
        .collect();
    let mut reading = Reading {
        at,
        walk: &walk,
        known,
        menus,
        problems: &mut problems,
    };
    let title = reading.value("title", |leaf| match leaf.string()? {
        "" => Ok(Heading::None),
        text => leaf.check(Title::new(text)).map(Heading::Own),
    });
    let kind = reading.kind();
    let widget = kind.map(|kind| Widget {
        heading: title.unwrap_or_default(),
        kind,
    });
    widget.filter(|_| problems.is_empty()).ok_or(problems)
}

/// Reads one widget.
struct Reading<'r, 'a> {
    at: &'r Leaf<'a>,
    walk: &'r Walk<'a>,
    known: &'r Known<'r>,
    menus: &'r [String],
    problems: &'r mut Vec<Problem>,
}

impl<'a> Reading<'_, 'a> {
    /// The setting `name`, as `read` reads it, if it is there and right.
    fn value<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(&Leaf<'a>) -> Result<T, Vec<Problem>>,
    ) -> Option<T> {
        let leaf = within(self.walk, self.at, name);
        take(leaf.map(|leaf| read(&leaf)), self.problems)
    }

    /// As [`Self::value`], of a setting that the widget must have.
    fn needed<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(&Leaf<'a>) -> Result<T, Vec<Problem>>,
    ) -> Option<T> {
        if self.walk.leaf(name).is_none() {
            let message = format!("`{}` has no `{name}`, which it needs", self.at.setting);
            let problem = Problem::new(ProblemCode::InvalidValue, self.at.file, message)
                .at(self.at.node.position)
                .setting(&self.at.setting);
            self.problems
                .push(problem.help(Some(WIDGET_HELP.to_owned())));
        }
        self.value(name, read)
    }

    /// The setting `name`, which is `true`, `false`, or not there.
    fn flag(&mut self, name: &str, default: bool) -> bool {
        self.value(name, Leaf::boolean).unwrap_or(default)
    }

    /// The setting `count`; `None` if it is not there.
    fn count<const MAX: u8>(&mut self) -> Option<Count<MAX>> {
        self.value("count", |leaf| leaf.check(Count::new(leaf.integer()?)))
    }

    /// The setting `taxonomy`, or the usual one.
    fn taxonomy(&mut self, usual: TaxonomySlug, levels: bool) -> TaxonomySlug {
        let known = self.known;
        let read = self.value("taxonomy", |leaf| {
            let found = taxonomy(leaf, leaf.string()?, known)?;
            let right = found.hierarchical() || !levels;
            let reason = "must be a taxonomy with levels; the widget `tag-cloud` shows others";
            let slug = right.then(|| found.slug().clone());
            leaf.check(slug.ok_or(InvalidValue::Malformed { reason }))
        });
        read.unwrap_or(usual)
    }

    /// What the widget shows. Settings with a problem are as if they were not there.
    fn kind(&mut self) -> Option<Kind> {
        let name = self.needed("widget", |leaf| leaf.string().map(str::to_owned))?;
        if !Kind::CORE.contains(&name.as_str()) {
            let plugin = self.value("widget", |leaf| plugin(leaf, &name));
            self.only(&name);
            return plugin.map(Kind::Plugin);
        }
        self.only(&name);
        let (known, menus) = (self.known, self.menus);
        Some(match name.as_str() {
            "recent-posts" => Kind::RecentPosts {
                kind: self
                    .value("type", |leaf| dated(leaf, known))
                    .unwrap_or(ContentKind::Post),
                term: self.value("term", |leaf| term(leaf, known)),
                count: self.count().unwrap_or_default(),
                dates: self.flag("dates", false),
            },
            "categories" => Kind::Categories {
                taxonomy: self.taxonomy(TaxonomySlug::categories(), true),
                counts: self.flag("counts", false),
                nested: self.flag("nested", true),
            },
            "tag-cloud" => Kind::TagCloud {
                taxonomy: self.taxonomy(TaxonomySlug::tags(), false),
                count: self.count().unwrap_or_default(),
            },
            "archives" => Kind::Archives {
                by: self.value("by", periods).unwrap_or_default(),
                count: self.count().unwrap_or_default(),
                counts: self.flag("counts", false),
            },
            "html" => {
                Kind::Html(self.needed("html", |leaf| leaf.check(WidgetHtml::new(leaf.string()?)))?)
            }
            "menu" => Kind::Menu(self.needed("menu", |leaf| menu_named(leaf, menus))?),
            _ => Kind::Search,
        })
    }

    /// Tells each setting that widgets of the kind called `name` do not have.
    fn only(&mut self, name: &str) {
        let has = || COMMON.iter().chain(settings_of(name));
        for leaf in &self.walk.leaves {
            if has().any(|one| *one == leaf.setting) {
                continue;
            }
            let setting = format!("{}.{}", self.at.setting, leaf.setting);
            let message = format!("the widget `{name}` has no setting `{}`", leaf.setting);
            let all: Vec<String> = has().map(|one| format!("`{one}`")).collect();
            let problem = Problem::new(ProblemCode::UnknownSetting, self.at.file, message)
                .at(leaf.node.position)
                .setting(setting)
                .expected(format!("one of {}", all.join(", ")));
            self.problems.push(problem);
        }
    }
}

/// The widget of a plugin that `leaf` names with `text`, which names none of WhisperCMS.
fn plugin(leaf: &Leaf<'_>, text: &str) -> Result<PluginWidget, Vec<Problem>> {
    if text.contains(['/', ':']) {
        return leaf.check(PluginWidget::parse(text));
    }
    let reason = "must be a widget of WhisperCMS, or `publisher/name:widget` for one of a plugin";
    let problem = leaf.problem(&InvalidValue::Malformed { reason });
    let close = suggestion(text, Kind::CORE.into_iter());
    let help = close.map_or_else(
        || {
            let all: Vec<String> = { Kind::CORE.iter() }
                .map(|name| format!("`{name}`"))
                .collect();
            format!("WhisperCMS has {}", all.join(", "))
        },
        |close| format!("did you mean `{close}`?"),
    );
    Err(vec![problem.help(Some(help))])
}

/// The type of content that `leaf` names, whose items have dates.
fn dated(leaf: &Leaf<'_>, known: &Known<'_>) -> Result<ContentKind, Vec<Problem>> {
    let kind = kind_of(leaf, leaf.string()?, known)?;
    let types = known.types.and_then(|types| types.is_hierarchical(kind));
    let reason = "must be `posts`, or a declared type whose items have dates";
    let dated = (types == Some(false)).then_some(kind);
    leaf.check(dated.ok_or(InvalidValue::Malformed { reason }))
}

/// The periods that `leaf` names.
fn periods(leaf: &Leaf<'_>) -> Result<Periods, Vec<Problem>> {
    let text = leaf.string()?;
    let found = { [Periods::Month, Periods::Year] }
        .into_iter()
        .find(|periods| periods.as_str() == text);
    let reason = "must be `month` or `year`";
    leaf.check(found.ok_or(InvalidValue::Malformed { reason }))
}
