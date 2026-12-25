//! Whole addresses in HTML that is read elsewhere (specs/031-feeds research R8).

use super::text::tag;
use super::{PermittedHtml, candidates};

/// `html`, which the sanitizer has written, with its addresses whole, so that it can be read in
/// another place than its page: `/…` on the site at `origin`, and `#…` in the item at the address
/// `own`. `https:/…` and `http:/…` get the slashes that they lack, without which it depends on the page where
/// they lead. Everything else is unchanged, byte for byte.
///
/// ```
/// use domain::html::whole;
///
/// let html = "<p><a href=\"/about/\">us</a> <a href=\"#top\">top</a> <a href=\"tel:1\">1</a></p>";
/// assert_eq!(
///     whole(html, "https://example.com", "https://example.com/hello/"),
///     "<p><a href=\"https://example.com/about/\">us</a> \
///      <a href=\"https://example.com/hello/#top\">top</a> <a href=\"tel:1\">1</a></p>"
/// );
/// ```
#[must_use]
pub fn whole(html: &str, origin: &str, own: &str) -> String {
    let mut written = String::with_capacity(html.len() + html.len() / 8);
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let (text, tagged) = rest.split_at(at);
        let (opened, after) = tagged.split_at(tag(tagged));
        written.push_str(text);
        // The sanitizer writes `name="value"`, and a quote in a value as an entity.
        let mut before = "";
        for (index, part) in opened.split('"').enumerate() {
            if index > 0 {
                written.push('"');
            }
            if index % 2 == 0 {
                written.push_str(part);
                before = part;
            } else {
                value(&mut written, name(before), part, origin, own);
            }
        }
        rest = after;
    }
    written.push_str(rest);
    written
}

/// The name of the attribute that `before`, the text before the quote of its value, ends in.
fn name(before: &str) -> &str {
    let name = before.trim_end_matches('=');
    name.rsplit(' ').next().unwrap_or(name)
}

/// Writes `text`, the value of the attribute `name`.
fn value(written: &mut String, name: &str, text: &str, origin: &str, own: &str) {
    if PermittedHtml::address_use(name).is_none() {
        written.push_str(text);
    } else if name == "srcset" {
        for (index, (address, size)) in candidates(text).into_iter().enumerate() {
            written.push_str(if index > 0 { ", " } else { "" });
            lead(written, address, origin, own);
            written.push_str(if size.is_empty() { "" } else { " " });
            written.push_str(size);
        }
    } else {
        lead(written, text, origin, own);
    }
}

/// Writes `address` as a whole one.
fn lead(written: &mut String, address: &str, origin: &str, own: &str) {
    if address.starts_with('/') {
        written.push_str(origin);
    } else if address.starts_with('#') {
        written.push_str(&own.replace('&', "&amp;"));
    } else if let Some((scheme, rest)) = address.split_once(':')
        && ["http", "https"]
            .iter()
            .any(|one| scheme.eq_ignore_ascii_case(one))
        && !rest.starts_with("//")
    {
        written.push_str(scheme);
        written.push_str("://");
        written.push_str(rest.trim_start_matches('/'));
        return;
    }
    written.push_str(address);
}
