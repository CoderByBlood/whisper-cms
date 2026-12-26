//! A widget as an owner places it.

use super::{PluginWidget, Title};
use crate::configuration::InvalidValue;
use crate::content::{ContentKind, TaxonomySlug, TermId};
use crate::menu::MenuName;

/// How many of something a widget shows: from 1 to `MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Count<const MAX: u8>(u8);

impl<const MAX: u8> Count<MAX> {
    /// Checks a number.
    ///
    /// ```
    /// # use domain::widget::Count;
    /// assert_eq!(Count::<20>::new(5)?.get(), 5);
    /// assert!(Count::<20>::new(21).is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::OutOfRange`].
    pub fn new(number: i64) -> Result<Self, InvalidValue> {
        let number = u8::try_from(number).ok();
        let number = number.filter(|number| (1..=MAX).contains(number));
        number.map(Self).ok_or(InvalidValue::OutOfRange {
            min: 1,
            max: u64::from(MAX),
        })
    }

    /// The number.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// How many of the newest items a widget shows, if its owner does not say it.
impl Default for Count<20> {
    fn default() -> Self {
        Self(5)
    }
}

/// How many tags a widget shows, if its owner does not say it.
impl Default for Count<100> {
    fn default() -> Self {
        Self(45)
    }
}

/// How many months or years a widget shows, if its owner does not say it.
impl Default for Count<120> {
    fn default() -> Self {
        Self(12)
    }
}

/// HTML as an owner writes it into the configuration: at most 16 KiB. Whether the site permits all of
/// it is found out when it is shown.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WidgetHtml(String);

impl WidgetHtml {
    /// The most bytes.
    pub const MAX: usize = 16 * 1_024;

    /// Checks the length of `html`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`].
    pub fn new(html: &str) -> Result<Self, InvalidValue> {
        if html.len() > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: html.len(),
            })
        } else {
            Ok(Self(html.to_owned()))
        }
    }

    /// The HTML, as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What is above a widget.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Heading {
    /// The usual title of its kind, if that has one; for a widget of a plugin, the one that the plugin
    /// gives.
    #[default]
    Usual,
    /// Nothing.
    None,
    /// A title that the owner wrote.
    Own(Title),
}

/// The length of the periods in a list of archives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Periods {
    /// Months.
    #[default]
    Month,
    /// Years.
    Year,
}

impl Periods {
    /// As `site.toml` names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Year => "year",
        }
    }
}

/// What a widget shows, with the settings of its kind.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The newest items.
    RecentPosts {
        /// Their type, whose items have dates.
        kind: ContentKind,
        /// Only those that have this term or one below it.
        term: Option<TermId>,
        /// How many.
        count: Count<20>,
        /// Whether each has its date.
        dates: bool,
    },
    /// The terms of a taxonomy that has levels.
    Categories {
        /// The taxonomy.
        taxonomy: TaxonomySlug,
        /// Whether each has the number of its items.
        counts: bool,
        /// Whether terms are below their parents, and not in one list.
        nested: bool,
    },
    /// The most used terms of a taxonomy.
    TagCloud {
        /// The taxonomy.
        taxonomy: TaxonomySlug,
        /// How many.
        count: Count<100>,
    },
    /// A form for the search of the site.
    Search,
    /// The months or years that have posts.
    Archives {
        /// Which of the two.
        by: Periods,
        /// How many.
        count: Count<120>,
        /// Whether each has the number of its posts.
        counts: bool,
    },
    /// HTML of the owner.
    Html(WidgetHtml),
    /// A menu of the site.
    Menu(MenuName),
    /// What a plugin gives for the page.
    Plugin(PluginWidget),
}

impl Kind {
    /// The names of the kinds that WhisperCMS has, as `site.toml` writes them.
    pub const CORE: [&'static str; 7] = [
        "recent-posts",
        "categories",
        "tag-cloud",
        "search",
        "archives",
        "html",
        "menu",
    ];

    /// Its name for templates: one of [`Self::CORE`], or `plugin`.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::RecentPosts { .. } => "recent-posts",
            Self::Categories { .. } => "categories",
            Self::TagCloud { .. } => "tag-cloud",
            Self::Search => "search",
            Self::Archives { .. } => "archives",
            Self::Html(_) => "html",
            Self::Menu(_) => "menu",
            Self::Plugin(_) => "plugin",
        }
    }

    /// As the setting `widget` names it: as [`Self::name`], but for a plugin's with the plugin and the
    /// widget.
    ///
    /// ```
    /// # use domain::widget::{Kind, PluginWidget};
    /// assert_eq!(Kind::Search.written(), "search");
    /// let offers = Kind::Plugin(PluginWidget::parse("acme/shop:offers")?);
    /// assert_eq!(offers.written(), "acme/shop:offers");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn written(&self) -> String {
        match self {
            Self::Plugin(widget) => widget.to_string(),
            core => core.name().to_owned(),
        }
    }

    /// Its settings for the fingerprint. What can be any text is last.
    fn line(&self) -> String {
        let settings = match self {
            Self::RecentPosts {
                kind,
                term,
                count,
                dates,
            } => {
                let term = term.as_ref().map_or_else(String::new, ToString::to_string);
                format!("{};{term};{};{dates}", kind.folder(), count.get())
            }
            Self::Categories {
                taxonomy,
                counts,
                nested,
            } => format!("{taxonomy};{counts};{nested}"),
            Self::TagCloud { taxonomy, count } => format!("{taxonomy};{}", count.get()),
            Self::Archives { by, count, counts } => {
                format!("{};{};{counts}", by.as_str(), count.get())
            }
            Self::Html(html) => html.as_str().to_owned(),
            Self::Menu(menu) => menu.to_string(),
            Self::Search | Self::Plugin(_) => String::new(),
        };
        format!("{};{settings}", self.written())
    }
}

/// One widget: what is above it, and what it shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Widget {
    /// What is above it.
    pub heading: Heading,
    /// What it shows.
    pub kind: Kind,
}

impl Widget {
    /// Its line in the fingerprint of the configuration.
    pub(super) fn line(&self) -> String {
        // The length tells where a title ends.
        let heading = match &self.heading {
            Heading::Usual => "usual".to_owned(),
            Heading::None => "none".to_owned(),
            Heading::Own(title) => format!("{}:{}", title.as_str().len(), title.as_str()),
        };
        format!("{heading};{}", self.kind.line())
    }
}
