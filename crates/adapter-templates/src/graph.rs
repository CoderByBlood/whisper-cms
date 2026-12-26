//! The partials and layouts that templates name: each is there, none names itself through others,
//! and chains are at most [`TemplateLimits::DEPTH`] long (research R6).

use std::collections::BTreeMap;

use application::configuration::ProblemCode;
use domain::template::{PARENT, TemplateLimits};

use crate::parse::Found;

/// A template as others name it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Named<'a> {
    /// Its name, with [`PARENT`] before it if it is an original.
    pub(crate) key: &'a str,
    pub(crate) is_xml: bool,
}

/// A template's `include` or `extends`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Edge {
    pub(crate) at: usize,
    pub(crate) target: String,
    pub(crate) extends: bool,
}

/// What the names of one template lead to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Links {
    /// The layout it builds on, if that can be analysed.
    pub(crate) layout: Option<usize>,
    /// Whether it builds on a layout that is missing or in a circle.
    pub(crate) broken: bool,
    /// Whether another template includes it.
    pub(crate) included: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    New,
    Open,
    Done,
}

/// One template in the search.
struct Vertex<'a> {
    /// Its edges, with the index of their target, and whether each closes a circle.
    edges: Vec<(&'a Edge, Option<usize>, bool)>,
    visit: Visit,
    /// Whether another template names it.
    named: bool,
    /// The longest chain from it, and the offset of its first edge.
    longest: Option<(usize, usize)>,
}

struct Search<'a> {
    names: &'a [Named<'a>],
    vertices: Vec<Vertex<'a>>,
    path: Vec<usize>,
    found: Vec<(usize, Found)>,
}

/// Checks the edges of the templates `names`: every problem, by the index of its template, and the
/// links of each.
pub(crate) fn graph(names: &[Named<'_>], edges: &[Vec<Edge>]) -> (Vec<(usize, Found)>, Vec<Links>) {
    let index: BTreeMap<&str, usize> = names
        .iter()
        .enumerate()
        .map(|(at, name)| (name.key, at))
        .collect();
    let is_xml = |at: usize| names.get(at).is_some_and(|name| name.is_xml);
    let mut found = Vec::new();
    let mut vertices: Vec<Vertex<'_>> = edges
        .iter()
        .enumerate()
        .map(|(from, edges)| Vertex {
            edges: edges
                .iter()
                .map(|edge| {
                    let there = index.get(edge.target.as_str()).copied();
                    let target = there.filter(|there| is_xml(*there) == is_xml(from));
                    if target.is_none() {
                        let problem = there.map_or_else(|| missing(edge), |_| mixed(edge));
                        found.push((from, problem));
                    }
                    (edge, target, false)
                })
                .collect(),
            visit: Visit::New,
            named: false,
            longest: None,
        })
        .collect();
    let targets: Vec<usize> = vertices
        .iter()
        .flat_map(|vertex| vertex.edges.iter().filter_map(|(_, target, _)| *target))
        .collect();
    for target in targets {
        vertices
            .get_mut(target)
            .into_iter()
            .for_each(|vertex| vertex.named = true);
    }
    let mut search = Search {
        names,
        vertices,
        path: Vec::new(),
        found,
    };
    for from in 0..names.len() {
        search.visit(from);
    }
    for from in 0..names.len() {
        search.deep(from);
    }
    let links = search.links();
    (search.found, links)
}

fn missing(edge: &Edge) -> Found {
    let help = if edge.target.starts_with(PARENT) {
        "`parent:` names the own template of the parent of a child theme: check that the theme has a parent, \
         and that the parent has the template"
    } else {
        "check the name: it is the path below `templates/` without `.html`, or with `.xml`"
    };
    Found::new(
        ProblemCode::TemplateMissing,
        edge.at,
        format!("the theme has no template `{}`", edge.target),
        help,
    )
}

/// The problem of an XML template that names one of HTML, or the other way round.
fn mixed(edge: &Edge) -> Found {
    Found::new(
        ProblemCode::TemplateMissing,
        edge.at,
        format!(
            "`{}` is not of the same format: XML templates and HTML ones do not mix",
            edge.target
        ),
        "name a template whose file ends as this one does, in `.xml` or in `.html`",
    )
}

impl Search<'_> {
    fn edges(&self, from: usize) -> Vec<(usize, Edge, Option<usize>, bool)> {
        self.vertices.get(from).map_or_else(Vec::new, |vertex| {
            vertex
                .edges
                .iter()
                .enumerate()
                .map(|(position, (edge, target, circle))| {
                    (position, (*edge).clone(), *target, *circle)
                })
                .collect()
        })
    }

    fn visit_of(&self, at: usize) -> Visit {
        self.vertices
            .get(at)
            .map_or(Visit::Done, |vertex| vertex.visit)
    }

    fn set_visit(&mut self, at: usize, visit: Visit) {
        self.vertices
            .get_mut(at)
            .into_iter()
            .for_each(|vertex| vertex.visit = visit);
    }

    fn visit(&mut self, from: usize) {
        if self.visit_of(from) != Visit::New {
            return;
        }
        self.set_visit(from, Visit::Open);
        self.path.push(from);
        for (position, edge, target, _) in self.edges(from) {
            let Some(target) = target else {
                continue;
            };
            match self.visit_of(target) {
                Visit::New => self.visit(target),
                Visit::Open => self.circle(from, position, &edge, target),
                Visit::Done => {}
            }
        }
        self.path.pop();
        self.set_visit(from, Visit::Done);
    }

    fn circle(&mut self, from: usize, position: usize, edge: &Edge, target: usize) {
        self.vertices
            .get_mut(from)
            .and_then(|vertex| vertex.edges.get_mut(position))
            .into_iter()
            .for_each(|closing| closing.2 = true);
        let begin = self
            .path
            .iter()
            .position(|step| *step == target)
            .unwrap_or_default();
        let chain: Vec<String> = self
            .path
            .iter()
            .skip(begin)
            .chain([&target])
            .map(|step| {
                self.names
                    .get(*step)
                    .map_or_else(String::new, |name| format!("`{}`", name.key))
            })
            .collect();
        self.found.push((
            from,
            Found::new(
                ProblemCode::TemplateCircle,
                edge.at,
                format!(
                    "templates include or build on each other in a circle: {}",
                    chain.join(" → ")
                ),
                "break the circle: a partial or layout must not lead back to itself",
            ),
        ));
    }

    /// Reports a template that no other names whose longest chain is too long.
    fn deep(&mut self, from: usize) {
        let (depth, at) = self.longest(from);
        let named = self.vertices.get(from).is_some_and(|vertex| vertex.named);
        if !named && depth > TemplateLimits::DEPTH {
            self.found.push((
                from,
                Found::new(
                    ProblemCode::TemplateTooDeep,
                    at,
                    format!(
                        "partials and layouts are nested {depth} deep from here, more than {}",
                        TemplateLimits::DEPTH
                    ),
                    "include fewer partials inside each other",
                ),
            ));
        }
    }

    /// The length of the longest chain from `from` without the edges of circles, and the offset of
    /// its first edge.
    fn longest(&mut self, from: usize) -> (usize, usize) {
        if let Some(known) = self.vertices.get(from).and_then(|vertex| vertex.longest) {
            return known;
        }
        let mut best = (0, 0);
        for (_, edge, target, circle) in self.edges(from) {
            if let (Some(target), false) = (target, circle) {
                let (depth, _) = self.longest(target);
                if depth + 1 > best.0 {
                    best = (depth + 1, edge.at);
                }
            }
        }
        self.vertices
            .get_mut(from)
            .into_iter()
            .for_each(|vertex| vertex.longest = Some(best));
        best
    }

    /// The links of every template.
    fn links(&self) -> Vec<Links> {
        let mut links: Vec<Links> = self.vertices.iter().map(|_| Links::default()).collect();
        for (from, vertex) in self.vertices.iter().enumerate() {
            for (edge, target, circle) in &vertex.edges {
                match (edge.extends, *target, *circle) {
                    (true, Some(layout), false) => {
                        set(&mut links, from, |link| link.layout = Some(layout));
                    }
                    (true, _, _) => set(&mut links, from, |link| link.broken = true),
                    (false, Some(target), _) => {
                        set(&mut links, target, |link| link.included = true);
                    }
                    (false, None, _) => {}
                }
            }
        }
        for from in 0..links.len() {
            let mut at = links.get(from).and_then(|link| link.layout);
            while let Some(layout) = at {
                let next = links.get(layout).cloned().unwrap_or_default();
                if next.broken {
                    set(&mut links, from, |link| link.broken = true);
                }
                at = next.layout;
            }
        }
        links
    }
}

fn set(links: &mut [Links], at: usize, change: impl FnMut(&mut Links)) {
    links.get_mut(at).into_iter().for_each(change);
}
