//! Shows comments below each post, and their number with each entry of a feed. Until plugins can keep data, the
//! comments are made up from the address.

use whispercms::{ContentResolved, Element, Host, Html, Insert, RequestReceived};

/// How many comments each post has.
const COMMENTS: usize = 10;

fn below(content: &ContentResolved, host: &impl Host) {
    if content.kind != "post" {
        return;
    }
    let mut html = format!("<section><h2>{COMMENTS} comments</h2><ol>");
    for number in 1..=COMMENTS {
        html.push_str(&format!(
            "<li><p><strong>Visitor {number}</strong> on {}</p><p>I read this twice, and there is more in it than \
             I thought at first. Thank you for writing it down.</p></li>",
            content.address
        ));
    }
    html.push_str("</ol></section>");
    let _ = host.propose(Insert::body_end(Html::new(html)));
}

fn count(request: &RequestReceived, host: &impl Host) {
    if request.feed.is_some() {
        let _ = host.propose(Insert::entry(Element::subject("10 comments")));
    }
}

whispercms::plugin! {
    request_received: count,
    content_resolved: below,
}
