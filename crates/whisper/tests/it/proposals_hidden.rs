//! Process test of SC-005 of specs/026-plugin-response-proposals: no proposal shows, or lets a visitor
//! guess, what the site hides.

use crate::proposals::{RequestReceived, ResponseAnswering, insert, page_theme, plugin};
use crate::serving::Serving;
use crate::themes::{THEME, shown};

/// What is hidden, where a visitor would look for it, and why it is.
const HIDDEN: [(&str, &str, &str); 3] = [
    ("content/pages/plan.md", "/plan/", "status: draft"),
    ("content/pages/own.md", "/own/", "status: private"),
    (
        "content/pages/later.md",
        "/later/",
        "status: scheduled\ndate: 2999-01-01T00:00:00Z",
    ),
];

#[test]
fn a_hidden_item_is_no_different_from_nothing_whatever_is_proposed() {
    let notice = insert(
        "body-end",
        r#""html":"<p>Notice</p>","when":{"kinds":["not-found"]}"#,
    );
    let page = insert(
        "body-end",
        r#""html":"<p>A page</p>","when":{"kinds":["page"]}"#,
    );
    let meta = insert("head-end", r#""meta":{"name":"description","content":"D"}"#);
    let kinds: [&[(_, &str)]; 5] = [
        &[(RequestReceived, r#"{"status":410}"#)],
        &[(RequestReceived, r#"{"status":200}"#)],
        &[(RequestReceived, r#"{"redirect":"/about/"}"#)],
        &[(
            ResponseAnswering,
            r#"{"header":["x-robots-tag","noindex"]}"#,
        )],
        &[
            (RequestReceived, &notice),
            (ResponseAnswering, &page),
            (ResponseAnswering, &meta),
        ],
    ];
    let theme = page_theme("");
    let files = HIDDEN.map(|(path, _, status)| {
        let text = format!("---\ntitle: Hush\nauthor: ana\n{status}\n---\nHush\n");
        (path, text)
    });
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (*path, text.as_bytes()))
        .collect();
    for proposals in kinds {
        let plugin = plugin("acme/adds", proposals);
        let packages = [(THEME, &theme), ("acme/adds", &plugin)];
        let sites = [(); 2].map(|()| shown(Some(THEME), &packages));
        let [with, without] = &sites;
        with.commit("main", &files);
        let [with, without] = [with, without].map(|site| Serving::start(site, &[]));
        for (_, address, _) in HIDDEN {
            let (hidden, nothing) = (with.get(address), without.get(address));
            assert_eq!(hidden.status, nothing.status, "{address}: {proposals:?}");
            assert_eq!(hidden.text(), nothing.text(), "{address}: {proposals:?}");
            assert!(!hidden.text().contains("Hush"), "{address}");
            assert!(!hidden.text().contains("<p>A page</p>"), "{address}");
            let named = |headers: Vec<(String, String)>| {
                let headers = headers.into_iter().filter(|(name, _)| name != "date");
                headers.collect::<Vec<_>>()
            };
            assert_eq!(named(hidden.headers), named(nothing.headers), "{address}");
        }
        // The published one beside them is there.
        assert_ne!(with.get("/about/").status, 404);
    }
}
