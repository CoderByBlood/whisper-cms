//! Shows other posts with the same tag below each post.

use whispercms::site::Items;
use whispercms::{ContentResolved, Host, Html, Insert};

/// `text` for HTML.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

fn below(content: &ContentResolved, host: &impl Host) {
    let site = host.site();
    let Ok(Some(item)) = site.shown() else {
        return;
    };
    let Some(tag) = item.terms.get("tags").and_then(|tags| tags.first()) else {
        return;
    };
    let Ok(found) = site.items(&Items::of(&content.kind).term("tags", &tag.path).per_page(5))
    else {
        return;
    };
    let mut html = "<section><h2>More like this</h2><ul>".to_owned();
    for one in &found.items {
        if let Some(address) = one
            .address
            .as_ref()
            .filter(|address| **address != content.address)
        {
            html.push_str(&format!(
                "<li><a href=\"{}\">{}</a></li>",
                escaped(address),
                escaped(&one.title)
            ));
        }
    }
    html.push_str("</ul></section>");
    let _ = host.propose(Insert::body_end(Html::new(html)));
}

whispercms::plugin! {
    content_resolved: below,
}
