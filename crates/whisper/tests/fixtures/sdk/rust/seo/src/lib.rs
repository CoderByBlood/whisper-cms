//! Describes pages for search engines and previews, and keeps out of the sitemap what nobody should find.

use whispercms::site::{FieldValue, Item};
use whispercms::sitemap::{Entry, Kind};
use whispercms::{ContentResolved, Host, Insert, Meta, setting};

setting! {
    /// The address of the site, such as `https://example.com`, for previews, which need whole addresses.
    pub Origin = "origin": address
}

/// Whether the author marked the item as one that search engines leave out.
fn unlisted(item: &Item) -> bool {
    item.fields.get("unlisted") == Some(&FieldValue::Bool(true))
}

/// The excerpt, or else the first 150 characters of the text.
fn description(item: &Item) -> Option<String> {
    let text = item.excerpt.as_ref().or(item.text.as_ref())?;
    Some(text.chars().take(150).collect())
}

fn describe(_: &ContentResolved, host: &impl Host) {
    let Ok(Some(item)) = host.site().shown_text() else {
        return;
    };
    let mut all = vec![Meta::property("og:title", &item.title)];
    if let Some(description) = description(&item) {
        all.push(Meta::name("description", &description));
        all.push(Meta::property("og:description", &description));
    }
    if let Ok(Some(origin)) = host.setting(&Origin) {
        let whole = |address: &String| format!("{origin}{address}");
        if let Some(address) = &item.address {
            all.push(Meta::property("og:url", &whole(address)));
        }
        if let Some(image) = &item.image {
            all.push(Meta::property("og:image", &whole(image)));
        }
    }
    if unlisted(&item) {
        all.push(Meta::name("robots", "noindex"));
    }
    for meta in all {
        // A refusal is in the log of a site that tries the plugin out.
        let _ = host.propose(Insert::head_end(meta));
    }
}

fn keep(entry: &Entry, host: &impl Host) -> bool {
    match &entry.kind {
        // An archive of a single post says nothing that the post does not.
        Kind::Term(taxonomy) if taxonomy == "tags" => entry.items != Some(1),
        Kind::Item(kind) => {
            // Only posts are left out when they are empty, so that nothing else is read with its text.
            let post = kind == "post";
            let site = host.site();
            let found = if post {
                site.entry_text(entry)
            } else {
                site.entry_item(entry)
            };
            let Ok(Some(item)) = found else {
                return true;
            };
            let empty = post && item.text.as_deref().is_none_or(str::is_empty);
            !unlisted(&item) && !empty
        }
        _ => true,
    }
}

whispercms::plugin! {
    content_resolved: describe,
    sitemap: keep,
    settings: [Origin],
}
