//! What a page tells search engines and browsers of itself (specs/038-sitemaps-discovery research R12).

use super::SiteIcon;
use crate::template::{CleanedHtml, Value};

/// What search engines may do with a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RobotsRule {
    /// List it, and show pictures of it in full size.
    LargePreviews,
    /// Not list it. Its links can be followed.
    NotListed,
    /// Neither list it nor follow its links.
    KeptOut,
}

impl RobotsRule {
    /// The rule in the words of search engines.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LargePreviews => "max-image-preview:large",
            Self::NotListed => "noindex",
            Self::KeptOut => "noindex, nofollow",
        }
    }
}

/// What a page tells of itself in its head.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageMetadata<'a> {
    /// Its one address, complete, if it has one.
    pub canonical: Option<String>,
    /// What search engines may do with it, if that is said.
    pub robots: Option<RobotsRule>,
    /// The icon of the site, if it has one.
    pub icon: Option<&'a SiteIcon>,
}

impl PageMetadata<'_> {
    /// The lines for the head of the page, empty if there is nothing to say.
    ///
    /// ```
    /// # use domain::discovery::PageMetadata;
    /// let page = PageMetadata {
    ///     canonical: Some("https://example.com/a/?b&c".to_owned()),
    ///     ..PageMetadata::default()
    /// };
    /// let head = page.head();
    /// assert_eq!(head.as_str(), "<link rel=\"canonical\" href=\"https://example.com/a/?b&amp;c\">");
    /// ```
    #[must_use]
    pub fn head(&self) -> CleanedHtml {
        let mut lines = String::new();
        let mut line = |start: &str, value: &str| {
            // Every page is made with these lines, so they are written into one text.
            if !lines.is_empty() {
                lines.push('\n');
            }
            lines.extend(["<", start, "=\""]);
            escape(value, &mut lines);
            lines.push_str("\">");
        };
        if let Some(address) = &self.canonical {
            line("link rel=\"canonical\" href", address);
        }
        if let Some(rule) = self.robots {
            line("meta name=\"robots\" content", rule.as_str());
        }
        if let Some(icon) = self.icon {
            for size in &icon.sizes {
                let own = { icon.media_type }.filter(|_| *size == icon.original);
                let kind = own.map_or_else(String::new, |own| format!(" type=\"{}\"", own.name()));
                let sizes = { size.width }
                    .map_or_else(String::new, |width| format!(" sizes=\"{width}x{width}\""));
                line(
                    &format!("link rel=\"icon\"{kind}{sizes} href"),
                    &size.address,
                );
            }
            line("link rel=\"apple-touch-icon\" href", icon.touch());
        }
        CleanedHtml::written(lines)
    }

    /// The value `discovery` of templates (contracts/host-interface.md).
    #[must_use]
    pub fn value(&self) -> Value {
        let canonical = self.canonical.as_deref();
        let robots = self.robots.map(RobotsRule::as_str);
        let texts = [("canonical", canonical), ("robots", robots)];
        let texts = { texts.into_iter() }
            .filter_map(|(name, text)| text.map(|text| (name, Value::text(text))));
        let icon = self.icon.map(|icon| ("icon", icon.value()));
        let head = ("head", Value::Html(self.head()));
        Value::fields([head].into_iter().chain(texts).chain(icon))
    }
}

/// Writes `text` to the end of `lines`, as the value of an attribute in quotation marks.
fn escape(text: &str, lines: &mut String) {
    for part in text.split_inclusive(['&', '<', '>', '"']) {
        let special = [
            ("&", "&amp;"),
            ("<", "&lt;"),
            (">", "&gt;"),
            ("\"", "&quot;"),
        ];
        let written = { special.iter() }
            .find_map(|(sign, instead)| part.strip_suffix(sign).map(|before| (before, *instead)));
        let (before, instead) = written.unwrap_or((part, ""));
        lines.extend([before, instead]);
    }
}
