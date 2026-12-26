//! What a theme's pages cost beside the module and the template: choosing the route, the data of a
//! listing, and the check of an answer (specs/025-theme-runtime plan, principle VIII).

use std::path::Path;
use std::time::Duration;

use application::extensions::RequestFacts;
use application::proposals::BeforePage;
use application::serving::{Answer, Answers as _};
use domain::address::RequestPath;
use domain::configuration::BaseAddress;
use domain::template::Value;
use domain::theme::{PageKind, Route, RouteTarget, Routes, ThemeAnswer};

use crate::serving::served;
use crate::sites::{MOMENT, Site, Which};
use crate::{Benchmark, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "themes/route",
        rounds: 10_000,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| route(rounds),
    },
    Benchmark {
        name: "themes/listing",
        rounds: 50,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: listing,
    },
    Benchmark {
        name: "themes/answer",
        rounds: 400,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| answer(rounds),
    },
];

/// Chooses the route of a page kind that a theme has none for, and that of an address of its own,
/// among 50 routes, of which it is the last.
fn route(rounds: u32) -> Result<Duration, String> {
    let own = (0..49).map(|index| format!("GET /own-{index}/{{name}}/"));
    let routes = std::iter::once("GET fallback".to_owned())
        .chain(own)
        .map(|route| Route::parse(&route))
        .collect::<Result<Vec<_>, _>>()
        .map_err(text)?;
    let routes = Routes::new(routes).map_err(text)?;
    let base = BaseAddress::parse("https://example.com/").map_err(text)?;
    let request = RequestPath::parse("/own-48/ana/", &base).map_err(text)?;
    timed(rounds, |_| {
        let kind = routes.choose(&PageKind::Home);
        let own = routes.address(&request).map(|(number, _, _)| number);
        let right = matches!(kind, Some((0, RouteTarget::Fallback))) && own == Some(49);
        expect(right, (kind, own))
    })
}

/// Shows the front page of a site with its built-in template, which gets what a theme's would.
fn listing(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let served = served(&Site::full(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let asked = || RequestFacts {
        method: "GET".to_owned(),
        path: "/".to_owned(),
        query: None,
        headers: Vec::new(),
    };
    timed(rounds, |_| {
        let finding = served.find("/", None, moment).map_err(text)?;
        let before = BeforePage::default();
        let answer = served
            .answer(finding, &before, asked, moment)
            .map_err(text)?;
        let right = matches!(&answer, Answer::BuiltIn(page) if page.status == 200);
        expect(right, &answer)
    })
}

/// Reads an answer with 20 values and two headers, and puts what was found in the places of the
/// values.
fn answer(rounds: u32) -> Result<Duration, String> {
    let values: Vec<String> = (0..20)
        .map(|index| match index % 2 {
            0 => format!(r#""v{index}":{{"$value":"found.items.{index}.title"}}"#),
            _ => format!(r#""v{index}":{{"text":"some text","number":{index},"list":[1,2,3]}}"#),
        })
        .collect();
    let given = format!(
        r#"{{"template":"page","status":200,"headers":[["content-language","en"],["x-robots-tag","noindex"]],"context":{{{}}}}}"#,
        values.join(",")
    );
    let items = (0..20).map(|index| {
        let title = Value::text(&format!("Title {index}"));
        Value::fields([("title", title)])
    });
    let found = Value::fields([("items", Value::list(items))]);
    let site = Value::fields([("title", Value::text("Site"))]);
    timed(rounds, |_| {
        let context = ThemeAnswer::parse(given.as_bytes())
            .and_then(|answer| answer.context(&found, &[], &site, None, Vec::new()))
            .map_err(text)?;
        let last = context.part("v18") == Some(&Value::text("Title 18"));
        expect(last, &context)
    })
}
