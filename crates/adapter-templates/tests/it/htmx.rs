//! What HTMX makes of attributes: some run as code, others lead to an address
//! (specs/089-page-feed-repairs FR-009 to FR-011, contracts/library-api.md `HtmxUse`).

use application::configuration::ProblemCode::TemplateUnsafePlace as Unsafe;

use crate::gaps::{accepted, given};

/// A name as HTMX reads it: with and without `data-`, in small letters and in capitals.
fn written(name: &str) -> [String; 4] {
    let data = format!("data-{name}");
    [
        name.to_owned(),
        name.to_uppercase(),
        data.to_uppercase(),
        data,
    ]
}

#[test]
fn no_value_is_shown_in_what_htmx_runs() {
    for name in [
        "hx-on",
        "hx-on:click",
        "hx-on::after-request",
        "hx-on-click",
        "hx-on--load",
        "hx-vals",
        "hx-vars",
        "hx-headers",
        "hx-request",
        "hx-trigger",
        "hx-sse",
        "hx-ws",
    ]
    .iter()
    .flat_map(|name| written(name))
    {
        let page = format!("<p {name}=\"{{{{ x }}}}\">");
        let gave = given(&[("page", &page)]);
        let told = gave.as_ref().is_err_and(|found| {
            found.len() == 1
                && found.iter().all(|one| {
                    one.0 == Unsafe
                        && one.4.contains("HTMX runs")
                        && one.5.contains("`hx-include`")
                        && one.5.contains("`sse-connect`")
                })
        });
        assert!(told, "{page}: {gave:?}");
        // What the template itself says is the author's own.
        let own = format!("<p {name}=\"a\" id=\"{{{{ on }}}}\">");
        let shown = format!("<p {name}=\"a\" id=\"yes\">");
        accepted(&[(&own, &shown)]);
    }
}

#[test]
fn the_addresses_of_htmx_are_checked_as_those_of_links() {
    for name in [
        "hx-get",
        "hx-post",
        "hx-put",
        "hx-patch",
        "hx-delete",
        "hx-push-url",
        "hx-replace-url",
        "sse-connect",
        "ws-connect",
    ]
    .iter()
    .flat_map(|name| written(name))
    {
        for (value, shown) in [
            ("{{ url }}", "/a?b=1&amp;c"),
            ("{{ evil }}", "about:invalid#whisper"),
            ("/a/{{ evil }}", "/a/javascript%3Aalert%281%29"),
            ("true", "true"),
            ("", ""),
        ] {
            let page = format!("<p {name}=\"{value}\">");
            accepted(&[(&page, &format!("<p {name}=\"{shown}\">"))]);
        }
        for value in ["{{ x }}:{{ x }}", "javascript:{{ x }}"] {
            let page = format!("<p {name}=\"{value}\">");
            let gave = given(&[("page", &page)]);
            assert!(
                gave.as_ref()
                    .is_err_and(|found| found.iter().all(|one| one.0 == Unsafe)),
                "{page}: {gave:?}"
            );
        }
    }
}

/// The others hold plain text, such as `hx-target`, and names that only look like those of HTMX.
#[test]
fn the_other_attributes_of_htmx_hold_text() {
    for name in [
        "hx-target",
        "hx-swap",
        "hx-include",
        "hx-one",
        "hx-value",
        "data-get",
        "data-data-hx-vals",
    ] {
        accepted(&[(
            &format!("<p {name}=\"{{{{ evil }}}}\">"),
            &format!("<p {name}=\"javascript:alert(1)\">"),
        )]);
    }
}
