//! What a test of a plugin's components gives, and how what visitors get is compared
//! (specs/036-content-components contracts/sdk.md).

use super::Difference;
use crate::media::Library;

/// Markdown that uses components, and what must come of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComponentUse {
    /// The Markdown, as in the body of an item.
    pub body: String,
    /// The library that the site has, if it has one (specs/037-media-references contracts/sdk.md).
    pub library: Option<Library>,
    /// The HTML that visitors must get, if the test says so.
    pub html: Option<String>,
    /// The codes of the mistakes that must be found in it, in order.
    pub problems: Vec<String>,
}

impl ComponentUse {
    /// How `html`, and the `problems` that were found, each its code and what it says, differ from what must come.
    /// White space with a line break between two tags does not count.
    ///
    /// ```
    /// use domain::extension::trial::ComponentUse;
    ///
    /// let test = ComponentUse {
    ///     html: Some("<div>\n  <p>Tin</p>\n</div>".to_owned()),
    ///     ..ComponentUse::default()
    /// };
    /// assert!(test.compare("<div>\n<p>Tin</p>\n\n</div>\n", &[]).is_empty());
    /// let differences = test.compare("<div><p>Can</p></div>", &[]);
    /// assert_eq!(differences.len(), 1);
    /// ```
    #[must_use]
    pub fn compare(&self, html: &str, problems: &[(&str, String)]) -> Vec<Difference> {
        let mut differences = Vec::new();
        if !{ problems.iter() }
            .map(|(code, _)| *code)
            .eq(&self.problems)
        {
            let found: Vec<_> = { problems.iter() }
                .map(|(code, message)| format!("{code} ({message})"))
                .collect();
            let expected = listed(&self.problems);
            differences.push(Difference::new("problems", &expected, &listed(&found)));
        }
        let expected = self.html.as_deref().map(joined);
        differences.extend(expected.and_then(|expected| {
            let found = joined(html);
            (expected != found).then(|| Difference::new("html", &expected, &found))
        }));
        differences
    }
}

/// `parts` in words.
fn listed(parts: &[String]) -> String {
    if parts.is_empty() {
        return "none".to_owned();
    }
    parts.join(", ")
}

/// `html` without white space at its ends, and without any that has a line break between two tags.
fn joined(html: &str) -> String {
    let mut joined = String::with_capacity(html.len());
    let mut rest = html.trim();
    while let Some((before, after)) = rest.split_once('>') {
        joined.push_str(before);
        joined.push('>');
        let next = after.trim_start();
        let between = after.get(..after.len() - next.len()).unwrap_or_default();
        rest = if next.starts_with('<') && between.contains('\n') {
            next
        } else {
            after
        };
    }
    joined.push_str(rest);
    joined
}
