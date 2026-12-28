//! Process tests of the icon of a site (specs/038-sitemaps-discovery US5, FR-019, FR-024 to FR-026).

use domain::extension::Need;
use testkit::conformance::picture_reader::png;

use crate::components::add;
use crate::library::{grant, naming, provider};
use crate::process::text;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

const CLOUD: &str = "acme/photocloud";

const HOST: &str = "regatta.photocloud.example";

/// `toml` with the icon `name`.
fn with_icon(toml: &str, name: &str) -> String {
    toml.replacen("[site]\n", &format!("[site]\nicon = \"{name}\"\n"), 1)
}

/// A site of `toml` whose icon is the picture `name` of `width` by 512 pixels.
fn site(toml: &str, name: &str, width: u32) -> Site {
    let site = Site::new(ONE);
    let (toml, picture) = (with_icon(toml, name), png(width, 512));
    let path = format!("media/{name}");
    site.commit("main", &[("site.toml", toml.as_bytes()), (&path, &picture)]);
    site
}

/// The lines about an icon in the page at `path`.
fn lines(server: &Serving, path: &str) -> Vec<String> {
    let page = server.get(path).text();
    let lines = page
        .lines()
        .map(str::trim)
        .filter(|line| line.contains("icon"));
    lines.map(str::to_owned).collect()
}

const OWN: &str =
    "<link rel=\"icon\" type=\"image/png\" sizes=\"512x512\" href=\"/media/brand/icon.png\">";

#[test]
fn a_site_shows_its_icon_on_each_page_and_at_the_usual_address() {
    let site = site(&site_toml(ONE), "brand/icon.png", 512);
    let touch = "<link rel=\"apple-touch-icon\" href=\"/media/brand/icon.png\">";
    // Once with a new index, and once with the one that is there.
    for _ in 0..2 {
        let server = Serving::start(&site, &[]);
        for page in ["/", "/nothing/"] {
            assert_eq!(lines(&server, page), [OWN, touch], "{page}");
        }
        let usual = server.get("/favicon.ico");
        assert_eq!(usual.status, 302);
        let to = usual.header("location").unwrap();
        assert_eq!(to, "/media/brand/icon.png");
        let picture = server.get(to);
        assert_eq!(picture.status, 200);
        assert_eq!(picture.header("content-type"), Some("image/png"));
    }
    let resolved = site.whisper(&["address", "resolve", "/favicon.ico"], &[], None);
    assert_status(&resolved, 0);
    let address = "http://localhost:8080/media/brand/icon.png";
    assert_eq!(text(&resolved.stdout), format!("found  icon  {address}\n"));
}

#[test]
fn a_site_without_an_icon_says_nothing_of_one() {
    let server = Serving::start(&Site::new(ONE), &[]);
    assert_eq!(lines(&server, "/"), [] as [&str; 0]);
    assert_eq!(server.get("/favicon.ico").status, 404);
}

#[test]
fn an_icon_at_another_host_is_where_it_says() {
    let address = "https://example.org/icon.png";
    let site = Site::new(ONE);
    let toml = with_icon(&site_toml(ONE), address);
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let resolved = site.whisper(&["address", "resolve", "/favicon.ico"], &[], None);
    assert_status(&resolved, 0);
    assert_eq!(text(&resolved.stdout), format!("found  icon  {address}\n"));
}

#[test]
fn a_site_below_a_path_has_an_icon_and_no_usual_address() {
    let toml = site_toml(ONE).replace("http://localhost:8080/", "http://localhost:8080/blog/");
    let server = Serving::start(&site(&toml, "icon.png", 512), &[]);
    let found = lines(&server, "/blog/");
    assert!(
        found[0].contains("href=\"/blog/media/icon.png\""),
        "{found:?}"
    );
    for path in ["/favicon.ico", "/blog/favicon.ico"] {
        assert_eq!(server.get(path).status, 404, "{path}");
    }
}

#[test]
fn a_wrong_icon_is_told_by_the_check_and_at_start() {
    let site = site(&site_toml(ONE), "icon.png", 500);
    assert_status(&site.pull(&[]), 0);
    let wrong = "`site.icon` must be square, and `icon.png` has 500 by 512 pixels";
    let checked = site.whisper(&["validate"], &[], None);
    assert_status(&checked, 78);
    let told = text(&checked.stderr) + &text(&checked.stdout);
    for part in [wrong, "name a square PNG in `media/`"] {
        assert!(told.contains(part), "`{part}` in {told}");
    }
    let started = site.whisper(&["serve"], &[], None);
    assert!(!started.status.success());
    let told = text(&started.stderr) + &text(&started.stdout);
    assert!(told.contains(wrong), "{told}");
}

/// A service that makes variants of the site's pictures makes the smaller sizes of the icon, and one can have the icon.
#[test]
fn a_service_makes_the_smaller_sizes() {
    let sources = naming(
        &[("photos", CLOUD, "regatta")],
        "\n[media]\nvariants = \"photos\"\n",
    );
    let site = site(&sources, "icon.png", 512);
    let plugin = provider(CLOUD, "1.0.0", "photocloud.example", Need::Optional);
    add(&site, CLOUD, plugin);
    grant(&site, &[(CLOUD, &[HOST])]);
    let server = Serving::start(&site, &[]);
    let own = "http%3A%2F%2Flocalhost%3A8080%2Fmedia%2Ficon.png";
    let small = format!("https://{HOST}/of/w320/{own}");
    let expected = [
        format!("<link rel=\"icon\" sizes=\"320x320\" href=\"{small}\">"),
        OWN.replace("brand/", ""),
        format!("<link rel=\"apple-touch-icon\" href=\"{small}\">"),
    ];
    assert_eq!(lines(&server, "/"), expected);
    drop(server);

    let toml = with_icon(&sources, "library:photos/brand/icon.png");
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    let server = Serving::pulled(&site, &[]);
    let usual = server.get("/favicon.ico");
    let address = format!("https://{HOST}/brand/icon.png");
    assert_eq!(usual.header("location"), Some(address.as_str()));
    assert!(
        lines(&server, "/")
            .iter()
            .any(|line| line.contains(&address))
    );
    let resolved = site.whisper(&["address", "resolve", "/favicon.ico"], &[], None);
    let reference = "found  icon  library:photos/brand/icon.png\n";
    assert_eq!(text(&resolved.stdout), reference);
}
