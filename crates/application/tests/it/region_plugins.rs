//! Widgets of plugins at the places where the owner has them (specs/035-theme-regions-widgets US5, research
//! R8, data-model.md *Rules of showing*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::proposals::{Mode, Proposing};
use domain::template::Value;
use testkit::fakes::{FakeSandbox, proposing};

use crate::menu_page::page_with;
use crate::proposal_events::{Bus, bus_of, making};
use crate::region_page::{PAGE, REGIONS, content, through};
use crate::region_prepare::{placing, text, widgets_of};
use crate::served::Served;
use crate::themed::says;

/// Widgets of two plugins and of the core. `acme/a:note` and `acme/b:offers` are in the sidebar twice, once each
/// with a title of the owner's, and no theme here has the region `lost`.
const PLACED: &str = "[regions]\nsidebar = [\
     { widget = \"acme/a:offers\" }, { widget = \"search\" }, \
     { widget = \"acme/b:offers\", title = \"Mine\" }, { widget = \"acme/a:note\", title = \"\" }, \
     { widget = \"acme/b:offers\" }, { widget = \"acme/c:offers\" }]\n\
     lost = [{ widget = \"acme/b:note\" }]\n";

/// The widget `name` with `html` and `title`, on the pages that `when` says.
fn widget(name: &str, html: &str, title: &str, when: &str) -> String {
    format!(r#"{{"widget":"{name}","html":"{html}","title":"{title}","when":{{{when}}}}}"#)
}

/// What `acme/a` and `acme/b` give.
fn given() -> [Vec<String>; 2] {
    [
        vec![
            widget("offers", "A", "a & b", ""),
            widget("note", "N", "n", r#""path":"/about/""#),
            widget("note", "home", "n", r#""kinds":["home"]"#),
        ],
        vec![
            widget("offers", "B", "b", ""),
            widget("offers", "again", "b", ""),
            widget("note", "lost", "b", ""),
        ],
    ]
}

/// A bus whose plugins `acme/a` and `acme/b` give `widgets` to the theme of `served`.
fn giving(served: &Served, widgets: &[Vec<String>; 2]) -> Bus {
    let theme = served.themes.active.as_ref().unwrap();
    let [a, b] = widgets
        .each_ref()
        .map(|all| all.iter().map(String::as_str).collect::<Vec<_>>());
    let sandbox = making(FakeSandbox::default(), "acme/a", &a);
    let sandbox = making(sandbox, "acme/b", &b);
    let judging = Proposing {
        placed: served
            .site
            .regions()
            .of_plugins(&theme.templates_said().regions),
        mode: Mode::Development { dry_run: false },
        ..proposing("https://example.com/", Some(theme.accepts().clone())).unwrap()
    };
    let events = &["request.received"][..];
    bus_of(&[("acme/a", events), ("acme/b", events)], sandbox, judging)
}

/// The widgets in the sidebar, each with what it is, its HTML if it is a plugin's, and its title.
fn shown(regions: &Value) -> Vec<String> {
    let widgets = widgets_of(regions, "sidebar");
    let widgets = widgets.iter().map(|widget| {
        let title = widget.part("title").and_then(Value::written);
        let title = title.unwrap_or("-");
        match text(widget, "kind").as_str() {
            "plugin" => format!(
                "{}:{} {} {title}",
                text(widget, "plugin"),
                text(widget, "name"),
                text(widget, "html")
            ),
            kind => format!("{kind} {title}"),
        }
    });
    widgets.collect()
}

#[test]
fn each_widget_is_at_every_place_that_the_owner_gave_it() {
    let served = through(placing(content(), PLACED), REGIONS, &[says(PAGE)]);
    let bus = giving(&served, &given());
    let page = |path| page_with(&served, &bus, path, "regions");
    let (regions, told) = page("/about/");
    let offers = ["acme/a:offers A a & b", "search Search"];
    let others = ["acme/b:offers B Mine", "acme/b:offers B b"];
    assert_eq!(
        shown(&regions),
        [
            offers[0],
            offers[1],
            others[0],
            "acme/a:note N -",
            others[1]
        ]
    );
    assert_eq!(widgets_of(&regions, "footer"), []);
    assert_eq!(
        told,
        "acme/a widget offers applied, acme/a widget note applied, acme/a widget note not-here, \
         acme/b widget offers applied, acme/b widget offers conflict, acme/b widget note no-place"
    );
    let (regions, _) = page("/");
    assert!(shown(&regions).contains(&"acme/a:note home -".to_owned()));
    // An address of the theme's own has no kind.
    let (regions, _) = page("/own/");
    assert_eq!(
        shown(&regions),
        [offers[0], offers[1], others[0], others[1]]
    );
}

/// FR-032, SC-009: nothing of a widget that is empty, refused, or not given, and all others in their order.
#[test]
fn a_place_without_anything_to_show_is_left_out() {
    let accepting = REGIONS;
    let refusing = format!("{REGIONS}[accepts]\nwidgets = false\n");
    let empty = || vec![widget("offers", "", "b", ""), widget("note", " ", "b", "")];
    for (manifest, widgets, expected) in [
        (accepting, [empty(), Vec::new()], &["search Search"][..]),
        (accepting, [Vec::new(), Vec::new()], &["search Search"]),
        (refusing.as_str(), given(), &["search Search"]),
        (
            accepting,
            [empty(), vec![widget("offers", "B", "b", "")]],
            &["search Search", "acme/b:offers B Mine", "acme/b:offers B b"],
        ),
    ] {
        // One more proposal, so that there always is something to tell.
        let mut widgets = widgets;
        widgets[1].push(widget("note", "x", "x", ""));
        let served = through(placing(content(), PLACED), manifest, &[says(PAGE)]);
        let bus = giving(&served, &widgets);
        let (regions, told) = page_with(&served, &bus, "/about/", "regions");
        assert_eq!(shown(&regions), expected);
        let refused = manifest != REGIONS;
        assert_eq!(told.contains("discarded"), refused, "{told}");
        assert!(!refused || !told.contains("applied"), "{told}");
    }
}
