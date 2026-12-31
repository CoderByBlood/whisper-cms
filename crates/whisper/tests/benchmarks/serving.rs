//! What a server does for a request: deciding the answer, giving rendered content that it kept
//! (specs/018-server-runtime research R15), and all of it with HTTP (specs/019-ingress-controller
//! research R10).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use adapter_cache::MemoryItems;
use adapter_git::{CommitFiles, GixRepositories};
use adapter_http::{IngressRules, Instance, Limits, Listening, Server};
use adapter_index::{SiteIndex, SiteSitemap};
use adapter_markup::Markdown;
use adapter_sandbox::{FairPlaces, MemoryStates, WasmSandbox};
use adapter_templates::Templates;
use application::discovery::{ServedDiscovery, write};
use application::extensions::outbound::HandlerPlace;
use application::extensions::{
    AnswerFacts, EndpointAsked, EndpointOutcome, Reading, Registered, RequestFacts, RequestPhases,
    SentFacts, TraceHeaders,
};
use application::index::{ContentIndex as _, IndexStore};
use application::menus::{Here, for_page};
use application::places::CostlyPlaces;
use application::policy::default_roles;
use application::proposals::{BeforePage, Made};
use application::regions::for_page as on_page;
use application::repository::{SiteRepositories, SiteRepository};
use application::serving::{
    AboutSite, Answer, Answers, FoundItem, ServedSite, ServedState, Settled,
};
use application::themes::{BuiltInPages, Themes};
use domain::address::RequestPath;
use domain::configuration::{EnvironmentName, Fingerprint};
use domain::content::{ContentId, ContentKind, ContentPath, TaxonomySlug};
use domain::feed::FeedFormat;
use domain::ingress::RateLimit;
use domain::menu::{Entry, LocationName, Menu, MenuName, MenuTarget, Menus};
use domain::policy::{AdminIdentity, DisplayName, IdentityName, PolicySet, RoleName};
use domain::serving_way::LoopbackAddress;
use domain::template::Value;
use domain::widget::{Count, Heading, Kind, Periods, Regions, Widget};
use jiff::Timestamp;
use testkit::fakes::FakeFilters;
use testkit::http::Connection;

use crate::extensions::{MESSAGE, WEBHOOK, webhook_phases};
use crate::sites::{ITEMS, MOMENT, MOVED, Site, Which};
use crate::{Benchmark, Discarded, expect, text, timed};

/// A place that nobody waits for.
const ONE: CostlyPlaces = CostlyPlaces {
    running: 1,
    waiting: 0,
    patience: Duration::ZERO,
};

/// The phases of requests of a site without extensions.
#[derive(Default)]
struct NoExtensions(Registered);

impl RequestPhases for NoExtensions {
    type State = ();

    fn observed(
        &self,
        _: Option<FeedFormat>,
        _: impl FnOnce() -> (RequestFacts, Option<FoundItem>),
    ) {
    }

    fn proposing(&self, (): &mut (), _: &impl Reading) -> BeforePage {
        BeforePage::default()
    }

    fn endpoints(&self) -> &Registered {
        &self.0
    }

    fn serving(
        &self,
        (): &mut (),
        _: EndpointAsked,
        _: &mut impl HandlerPlace,
        _: &impl Reading,
    ) -> EndpointOutcome {
        EndpointOutcome::Busy
    }

    fn answering(&self, (): &mut (), _: impl FnOnce() -> AnswerFacts, _: &impl Reading) {}

    fn applying(&self, (): &mut (), _: Made<'_>) -> TraceHeaders {
        TraceHeaders::new()
    }

    fn finalizes(&self) -> bool {
        false
    }

    fn finalizing(&self, (): (), _: SentFacts) {}
}

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "serving/answer",
        rounds: 1_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: answer,
    },
    Benchmark {
        name: "serving/reuse",
        rounds: 60_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: reuse,
    },
    Benchmark {
        name: "serving/request",
        rounds: 1_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: request,
    },
    Benchmark {
        name: "serving/feed",
        rounds: 200,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: feed,
    },
    Benchmark {
        name: "serving/sitemap",
        rounds: 20,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: sitemap,
    },
    Benchmark {
        name: "serving/menus",
        rounds: 2_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: menus,
    },
    Benchmark {
        name: "serving/regions",
        rounds: 2_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: regions,
    },
    Benchmark {
        name: "serving/endpoint",
        rounds: 1000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: endpoint,
    },
];

pub type Served = ServedSite<
    <SiteIndex as IndexStore>::Index,
    CommitFiles,
    MemoryItems,
    Markdown,
    &'static Discarded,
    WasmSandbox,
    MemoryStates,
    Templates,
    SiteSitemap,
    FairPlaces,
>;

/// The most memory for rendered content: the same as `RENDERED_BYTES` of `src/serve.rs`, which a
/// test cannot use, as `whisper` is a program. Change both together.
const RENDERED_BYTES: usize = 4 * 1024 * 1024;

/// The built-in pages, as `whisper serve` has them.
const PAGES: [(&str, &str); 7] = [
    ("layout", include_str!("../../pages/layout.html")),
    ("item", include_str!("../../pages/item.html")),
    ("listing", include_str!("../../pages/listing.html")),
    ("search", include_str!("../../pages/search.html")),
    ("not-found", include_str!("../../pages/not-found.html")),
    ("feed.rss.xml", include_str!("../../pages/feed.rss.xml")),
    ("feed.atom.xml", include_str!("../../pages/feed.atom.xml")),
];

/// A policy with nothing but an administrator.
fn administered() -> Result<PolicySet, String> {
    let role = RoleName::new("administrator").map_err(text)?;
    let admin = AdminIdentity::new(
        IdentityName::new("ana").map_err(text)?,
        DisplayName::new("Ana").map_err(text)?,
        [role].into(),
        false,
    );
    let (systems, extensions) = (BTreeMap::new(), BTreeMap::new());
    PolicySet::new(
        default_roles(),
        vec![admin],
        systems,
        extensions,
        Vec::new(),
    )
    .map_err(|error| format!("{error:?}"))
}

/// The site as `whisper serve` serves it.
pub fn served(site: &Site, folder: &Path) -> Result<Served, String> {
    let path = site.repository();
    let repository = GixRepositories::default()
        .open(&path)
        .map_err(text)?
        .ok_or("there is no repository")?;
    let commit = repository
        .checked_out()
        .map_err(text)?
        .ok_or("nothing is checked out")?
        .commit;
    let configuration = site.configuration()?;
    let index = site.index().open().map_err(text)?;
    let environment = EnvironmentName::new("production").map_err(text)?;
    let of = Fingerprint::of(b"a site");
    let settled = Settled {
        configuration: of,
        policy: administered()?.fingerprint(&[]),
        extensions: of,
    };
    let content = index.build().digest;
    let discovery = ServedDiscovery::new(
        SiteSitemap::new(&site.index()),
        Fingerprint::of(b"a site"),
        (&configuration, &[]),
        &environment,
    );
    // Several of these programs run at the same time on one folder, and each empties this one when it begins.
    let media = folder.join(format!("media-{}", std::process::id()));
    Ok(ServedSite {
        discovery,
        index,
        site: configuration,
        components: domain::component::Components::default(),
        library: domain::media::Library::default(),
        about: AboutSite::default(),
        files: CommitFiles::open(&path, &commit, &media).map_err(text)?,
        rendered: MemoryItems::new(RENDERED_BYTES),
        markup: Markdown,
        metrics: &Discarded,
        places: Arc::new(FairPlaces::new(ONE)),
        themes: Arc::new(Themes {
            sandbox: WasmSandbox::default(),
            states: MemoryStates::default(),
            engine: Templates,
            active: None,
            built_in: BuiltInPages::compile(&Templates, &PAGES),
            began: Instant::now(),
        }),
        state: ServedState::new(environment, settled, (commit, &content)),
        since: Timestamp::UNIX_EPOCH,
    })
}

/// The address of the post `index`.
fn post(index: usize) -> String {
    let (month, day) = (1 + index % 12, 1 + index % 28);
    format!("/2026/{month:02}/{day:02}/p{index}/")
}

/// The post that is asked for at `place`, one that has not moved.
fn unmoved(place: usize) -> String {
    post((MOVED + 2 * place) % ITEMS)
}

/// Gives each of the first `count` posts that are asked for once, so that its body is rendered and kept:
/// rendering is what the benchmarks `rendering/...` measure.
fn warm(served: &Served, moment: Timestamp, count: u32) -> Result<(), String> {
    (0..count).try_for_each(|place| {
        let path = unmoved(usize::try_from(place).map_err(text)?);
        let finding = served.find(&path, None, moment).map_err(text)?;
        let answer = served
            .answer(finding, &BeforePage::default(), || asked(&path), moment)
            .map_err(text)?;
        expect(matches!(answer, Answer::BuiltIn(_)), (path, answer))
    })
}

/// A request for `path`.
fn asked(path: &str) -> RequestFacts {
    RequestFacts {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: None,
        headers: Vec::new(),
    }
}

/// Answers in turn for a post that was rendered before, one that has moved, a file that is not there,
/// and an address that names nothing.
fn answer(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let served = served(&Site::full(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let half = u32::try_from(MOVED / 2).map_err(text)?;
    warm(&served, moment, half)?;
    timed(rounds, |round| {
        let place = usize::try_from(round / 4 % half).map_err(text)?;
        let (request, right): (String, fn(&Answer) -> bool) = match round % 4 {
            0 => (
                unmoved(place),
                |answer| matches!(answer, Answer::BuiltIn(page) if page.status == 200),
            ),
            1 => (post(2 * place), |answer| {
                matches!(answer, Answer::Redirect { .. })
            }),
            rest => (
                if rest == 2 {
                    format!("/media/{place}.jpg")
                } else {
                    format!("/nothing-{place}/")
                },
                |answer| matches!(answer, Answer::BuiltIn(page) if page.status == 404),
            ),
        };
        let finding = served.find(&request, None, moment).map_err(text)?;
        let answer = served
            .answer(finding, &BeforePage::default(), || asked(&request), moment)
            .map_err(text)?;
        expect(right(&answer), (request, &answer))
    })
}

/// Makes the feed of the site in both formats in turn (specs/031-feeds SC-001).
fn feed(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let served = served(&Site::full(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    timed(rounds, |round| {
        let path = if round % 2 == 0 {
            "/feed/"
        } else {
            "/feed/atom/"
        };
        let finding = served.find(path, None, moment).map_err(text)?;
        let answer = served
            .answer(finding, &BeforePage::default(), || asked(path), moment)
            .map_err(text)?;
        let right = matches!(&answer, Answer::Page(page) if page.html.contains("urn:uuid:"));
        expect(right, (path, answer))
    })
}

/// Writes the sitemap of the site, which takes the place of the one before, and gives it a hundred times
/// (specs/038-sitemaps-discovery SC-002, SC-003).
fn sitemap(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let site = Site::full(folder);
    let mut served = served(&site, folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    // Other benchmarks read the index of the site meanwhile.
    let index = site.copied_index("sitemap")?;
    let (store, key) = (SiteSitemap::new(&index), Fingerprint::of(b"a site"));
    let environment = EnvironmentName::new("production").map_err(text)?;
    let sent = SiteSitemap::new(&index);
    served.discovery = ServedDiscovery::new(sent, key, (&served.site, &[]), &environment);
    timed(rounds, |_| {
        let written = write(
            (&served.index, &served.site),
            &FakeFilters::default(),
            &store,
            key,
            moment,
            &|| true,
        )
        .map_err(text)?;
        let enough = u64::try_from(ITEMS)
            .is_ok_and(|items| { written.iter() }.any(|written| written.made.entries > items));
        expect(enough, &written)?;
        (0..100).try_for_each(|_| {
            let finding = served.find("/sitemap.xml", None, moment).map_err(text)?;
            let answer = served
                .answer(
                    finding,
                    &BeforePage::default(),
                    || asked("/sitemap.xml"),
                    moment,
                )
                .map_err(text)?;
            expect(matches!(&answer, Answer::Text(_)), &answer)
        })
    })
}

/// Gives two locations a menu of a hundred entries on pages that one of them leads to, kept from the first
/// time (specs/034-navigation-menus SC-007).
fn menus(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let mut served = served(&Site::full(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let entries = (0..100).map(|place| {
        let path = format!("{}/p{}", (MOVED + 2 * place) % 10, MOVED + 2 * place);
        let path = ContentPath::new(&path).map_err(text)?;
        let target = MenuTarget::Item(ContentId::new(ContentKind::Post, path));
        Entry::new(None, Some(target), Vec::new()).map_err(text)
    });
    let menu = Menu::new(entries.collect::<Result<_, _>>()?).map_err(text)?;
    let name = MenuName::new("main").map_err(text)?;
    let locations = ["primary", "footer"].map(LocationName::new);
    let locations = locations.into_iter().collect::<Result<Vec<_>, _>>();
    let locations = locations.map_err(text)?;
    let assigned = locations
        .iter()
        .map(|location| (location.clone(), name.clone()));
    let menus = Menus::new([(name.clone(), menu)].into(), assigned.collect()).map_err(text)?;
    served.site = served.site.with_menus(menus);
    timed(rounds, |round| {
        let place = usize::try_from(round % 100).map_err(text)?;
        let request = RequestPath::parse(&unmoved(place), served.site.base_address());
        let page = request.map_err(text)?.key();
        let here = Here {
            page: &page,
            query: None,
        };
        let prepared = served.view(moment).prepared().map_err(text)?;
        let shown = for_page(&prepared.menus, &locations, Some(here)).value();
        let entries = shown.part("footer").and_then(|menu| menu.part("entries"));
        let marked = entries.and_then(|entries| entries.entries().nth(place));
        let current = marked.and_then(|entry| entry.part("current"));
        expect(current == Some(&Value::Bool(true)), marked)
    })
}

/// Gives a region the longest lists of posts, terms, tags, and months, on pages that one of them leads to, kept from
/// the first time (specs/035-theme-regions-widgets SC-006).
fn regions(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let mut served = served(&Site::full(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let kinds = [
        Kind::RecentPosts {
            kind: ContentKind::Post,
            term: None,
            count: Count::new(20).map_err(text)?,
            dates: true,
        },
        Kind::Categories {
            taxonomy: TaxonomySlug::categories(),
            counts: true,
            nested: true,
        },
        Kind::TagCloud {
            taxonomy: TaxonomySlug::tags(),
            count: Count::new(100).map_err(text)?,
        },
        Kind::Archives {
            by: Periods::Month,
            count: Count::new(120).map_err(text)?,
            counts: true,
        },
    ];
    let widgets = kinds.into_iter().map(|kind| Widget {
        heading: Heading::Usual,
        kind,
    });
    let region = LocationName::new("sidebar").map_err(text)?;
    let regions = [(region.clone(), widgets.collect())].into();
    served.site = served
        .site
        .with_regions(Regions::new(regions).map_err(text)?);
    timed(rounds, |_| {
        let request = RequestPath::parse("/category/c1/", served.site.base_address());
        let page = request.map_err(text)?.key();
        let here = Here {
            page: &page,
            query: None,
        };
        let prepared = served.view(moment).prepared().map_err(text)?;
        let shown = on_page(&prepared.regions, [&region], &[], Some(here)).value();
        let widgets = shown
            .part("sidebar")
            .and_then(|region| region.part("widgets"));
        let html = widgets
            .and_then(|widgets| widgets.entries().nth(1))
            .and_then(|widget| widget.part("html"))
            .and_then(Value::written);
        expect(
            html.is_some_and(|html| html.contains("aria-current")),
            &shown,
        )
    })
}

/// Gives an ordinary post again and again, rendered once.
fn reuse(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let served = served(&Site::plain(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let path = ContentPath::new("special/ordinary").map_err(text)?;
    let id = ContentId::new(ContentKind::Post, path);
    let first = served.view(moment).rendered(&id).map_err(text)?;
    let first = first.ok_or("the post is missing")?;
    timed(rounds, |_| {
        let again = served.view(moment).rendered(&id).map_err(text)?;
        let same = again.is_some_and(|again| Arc::ptr_eq(&first, &again));
        expect(same, same)
    })
}

/// Sends requests as a browser does over one connection to a server in this process, for a post
/// that was rendered before, a post that has moved, and an address that names nothing.
fn request(folder: &Path, rounds: u32) -> Result<Duration, String> {
    requests(folder, rounds, NoExtensions::default())
}

/// The same with `phases`.
pub fn requests(
    folder: &Path,
    rounds: u32,
    phases: impl RequestPhases,
) -> Result<Duration, String> {
    let site = served(&Site::full(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let half = u32::try_from(MOVED / 2).map_err(text)?;
    warm(&site, moment, half)?;
    sending(site, moment, phases, rounds, |round| {
        let place = usize::try_from(round / 3 % half).map_err(text)?;
        let (path, status) = match round % 3 {
            0 => (unmoved(place), 200),
            1 => (post(2 * place), 301),
            _ => ("/nothing/".to_owned(), 404),
        };
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: example.com\r\nUser-Agent: Mozilla/5.0\r\n\
             Accept: text/html,application/xhtml+xml\r\nAccept-Language: en\r\n\
             Accept-Encoding: gzip, deflate, br\r\nConnection: keep-alive\r\n\
             X-Forwarded-For: 203.0.113.9\r\n\r\n"
        );
        Ok((request, status))
    })
}

/// Sends messages as a service does over one connection to a server in this process, to an endpoint of a
/// plugin that reads and answers them (specs/027-plugin-endpoints SC-002).
fn endpoint(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let site = served(&Site::plain(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let request = format!(
        "POST {WEBHOOK} HTTP/1.1\r\nHost: example.com\r\nUser-Agent: Service/1.0\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nWebhook-Id: msg_1\r\n\
         Connection: keep-alive\r\nX-Forwarded-For: 203.0.113.9\r\n\r\n{}",
        MESSAGE.len(),
        String::from_utf8_lossy(MESSAGE)
    );
    sending(site, moment, webhook_phases()?, rounds, |_| {
        Ok((request.clone(), 200))
    })
}

/// Sends what `ask` gives for each round, with the status that it must get, to a server of `site` with
/// `phases`.
fn sending(
    site: Served,
    moment: Timestamp,
    phases: impl RequestPhases,
    rounds: u32,
    ask: impl Fn(u32) -> Result<(String, u16), String>,
) -> Result<Duration, String> {
    let site = Arc::new(site);
    let listen = "127.0.0.1:0".parse().map_err(text)?;
    let listen = LoopbackAddress::new(listen).ok_or("no loopback address")?;
    let server = Server::bind(Listening::SameMachine(listen)).map_err(text)?;
    let (address, stopper) = (server.address(), server.stopper());
    let rules = IngressRules {
        rate_limit: Some(RateLimit::new(1_000_000, Some(1_000_000)).map_err(text)?),
        cors: site.site.cors().clone(),
        base_address: site.site.base_address().clone(),
        additional_hosts: Vec::new(),
        kept_out: false,
    };
    let running = thread::spawn(move || {
        server.run(
            Limits::default(),
            Arc::new(Instance::new(site, Arc::new(phases), rules)),
            move || moment,
            &Discarded,
        )
    });
    let connection = RefCell::new(Connection::open(address).map_err(text)?);
    let measured = timed(rounds, |round| {
        let (request, status) = ask(round)?;
        let mut connection = connection.borrow_mut();
        let reply = connection
            .send(&request)
            .and_then(|()| connection.answer())
            .map_err(text)?;
        expect(reply.status == status, (request, reply.status))
    });
    drop(connection);
    stopper.stop();
    running.join().map_err(text)?;
    measured
}
