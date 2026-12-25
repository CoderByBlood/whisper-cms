//! Whether the site's theme offers the templates that its items ask for (specs/032-default-theme
//! contracts/configuration.md).

use std::path::Path;

use domain::content::ContentItem;
use domain::policy::ExtensionId;
use domain::template::TemplateName;

use super::CheckedContent;
use crate::extensions::{CheckedPackage, InstalledExtensions, Notice, NoticeCode};

/// What is worth knowing of the items of `content`, of the repository at `top`, that ask for a template which `theme`, one of the
/// packages `installed`, does not offer for them. Without a theme that can show the site there is nothing.
#[must_use]
pub fn review_templates(
    top: &Path,
    theme: Option<&ExtensionId>,
    installed: &InstalledExtensions,
    content: &CheckedContent,
) -> Vec<Notice> {
    let mut manifests = installed.loaded.iter().map(CheckedPackage::manifest);
    let theme = theme.and_then(|theme| manifests.find(|manifest| manifest.id() == theme));
    let offers = theme.map(|theme| &theme.templates.offers);
    let unoffered = |item: &ContentItem| {
        let template = item.details().template.as_ref()?;
        let offers = offers.filter(|offers| !offers.has(template, item.kind()))?;
        let those: Vec<_> = offers.for_kind(item.kind()).collect();
        Some(notice(top, item, template, &those))
    };
    content.set.items().filter_map(unoffered).collect()
}

/// What is said of `item` of the repository at `top`, which asks for `template`, where the theme offers `those`.
fn notice(
    top: &Path,
    item: &ContentItem,
    template: &TemplateName,
    those: &[&TemplateName],
) -> Notice {
    let help = if those.is_empty() {
        "delete `template`; the theme offers none for this kind of item".to_owned()
    } else {
        let those: Vec<_> = those.iter().map(|name| format!("`{name}`")).collect();
        format!(
            "delete `template`, or name one of these: {}",
            those.join(", ")
        )
    };
    Notice {
        code: NoticeCode::TemplateNotOffered,
        file: item
            .id()
            .to_string()
            .split('/')
            .fold(top.to_owned(), |path, part| path.join(part)),
        message: format!(
            "`template` is `{template}`, which the site's theme does not offer for this kind of item, so \
             the item is shown without it"
        ),
        help,
    }
}
