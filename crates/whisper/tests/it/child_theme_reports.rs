//! Whose each part is, for those who run a site, and for nobody else (specs/033-child-themes US5, FR-028).

use crate::child::{CHILD, child, show};
use crate::default_theme::{DEFAULT, shown_by_default, test_site};
use crate::serving::Serving;

#[test]
fn a_failure_is_told_with_its_theme_and_visitors_see_none_of_it() {
    let site = shown_by_default(&test_site());
    let own = child("")
        .with("templates/page.html", b"{{ range(-1, 2, 0) }}")
        // In the parent's own, which loops over them.
        .with(
            "templates/category-boats.html",
            b"{% with listings = 3 %}{% include \"parent:parts/footer\" %}{% endwith %}",
        )
        .with("templates/404.html", b"{% extends \"parent:404\" %}")
        .with("assets/new.css", b"body { color: teal }\n");
    show(&site, own);
    let server = Serving::start(&site, &[]);
    let addresses = [
        "/",
        "/about/team/",
        "/category/boats/",
        "/nothing/",
        "/assets/new.css",
        "/assets/site.css",
        "/feed/",
    ];
    for address in addresses {
        let reply = server.get(address);
        let status = if address == "/nothing/" { 404 } else { 200 };
        assert_eq!(reply.status, status, "{address}");
        let all = format!("{:?} {}", reply.headers, reply.text());
        for name in [CHILD, DEFAULT, "acme", "whispercms"] {
            assert!(!all.contains(name), "{address}: {name}: {all}");
        }
    }
    let failed = format!("in a template of `{CHILD}`");
    let log = server.log_with(&[&failed]);
    let failed = format!("a template failed to render theme={CHILD} template=page line=1");
    assert!(log.contains(&failed), "{log}");
    let failed = format!("a template failed to render theme={DEFAULT} template=parts/footer line=");
    assert!(log.contains(&failed), "{log}");
    assert!(
        log.contains(&format!("in a template of `{DEFAULT}`")),
        "{log}"
    );
}
