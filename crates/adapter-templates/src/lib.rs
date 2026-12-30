//! WhisperCMS template adapter: compiles and renders theme templates, escaping every value for its
//! place (specs/023-template-engine).
//!
//! A guard reads each template before `minijinja` does: it refuses what the language does not offer,
//! walks the HTML as a browser would, or the XML, and gives every output the escaper of its place. The engine
//! then compiles the rewritten templates, with its own HTML escaping on, so that an output the guard
//! did not escape would still be escaped.

mod analyse;
mod environment;
mod errors;
mod escape;
mod filters;
mod graph;
mod html;
mod lex;
mod object;
mod parse;
mod picture;
mod rewrite;
mod state;
mod xml;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

use application::configuration::ProblemCode;
use application::templates::{
    FieldRead, RenderSettings, TemplateEngine, TemplateProblem, TemplateSource,
};
use domain::template::{
    PARENT, RenderFailure, RenderReason, TemplateLanguage, TemplateLimits, TemplateName, Value,
};
use minijinja::Environment;

use crate::analyse::{Analysis, analyse, doubtful};
use crate::graph::{Edge, Links, Named, graph};
use crate::parse::{Found, Node, parse};
use crate::rewrite::{Additions, position, rewrite};
use crate::state::State;

/// Each compiled template, as others name it.
type Sources = BTreeMap<String, Source>;

/// A compiled template.
struct Source {
    name: TemplateName,
    /// Whether it is the parent theme's own, which others name with [`PARENT`] before its name.
    original: bool,
    text: String,
    /// What the guard added to the text.
    additions: Additions,
}

/// The template engine: the guard in front of `minijinja`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Templates;

/// A theme's compiled templates.
pub struct Compiled {
    environment: Environment<'static>,
    names: Vec<TemplateName>,
    /// The names of those that others include or build on.
    parts: Vec<TemplateName>,
    sources: Sources,
}

/// Shows the names of the templates.
impl std::fmt::Debug for Compiled {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Compiled")
            .field("names", &self.names)
            .finish_non_exhaustive()
    }
}

/// One template while it is checked.
struct Checked<'s> {
    name: &'s TemplateName,
    /// Whether it is the parent theme's own.
    original: bool,
    /// Its name, as others write it.
    key: String,
    file: PathBuf,
    text: &'s str,
    nodes: Vec<Node<'s>>,
    /// The offset of each call of `asset`.
    calls: Vec<usize>,
    found: Vec<Found>,
    analysis: Option<Analysis>,
}

impl TemplateEngine for Templates {
    type Templates = Compiled;

    fn compile(
        &self,
        language: TemplateLanguage,
        sources: &[TemplateSource<'_>],
        assets: &[&str],
    ) -> Result<Compiled, Vec<TemplateProblem>> {
        let TemplateLanguage::Jinja = language;
        let (originals, own): (Vec<_>, Vec<_>) = sources.iter().partition(|one| one.original);
        at_most(&own)?;
        let assets: BTreeSet<&str> = assets.iter().copied().collect();
        let mut problems = Vec::new();
        let mut checked = read_all(&own, &assets, &mut problems);
        let used = used(&checked, originals);
        at_most(&[own, used.clone()].concat())?;
        checked.extend(read_all(&used, &assets, &mut problems));
        let parts: BTreeSet<_> = checked
            .iter()
            .flat_map(|item| edges(&item.nodes))
            .map(|edge| edge.target)
            .collect();
        links(&mut checked);
        let mut environment = environment::environment();
        let mut compiled = BTreeMap::new();
        for item in &mut checked {
            let mut text_problems = std::mem::take(&mut item.found);
            text_problems.sort_by_key(|found| found.at);
            if text_problems.is_empty() {
                let escapers = item
                    .analysis
                    .as_ref()
                    .map_or_else(BTreeMap::new, |analysis| analysis.escapers.clone());
                let (rewritten, additions) =
                    rewrite(item.text, &item.nodes, &item.calls, &escapers);
                match environment.add_template_owned(item.key.clone(), rewritten) {
                    Ok(()) => {
                        let source = Source {
                            name: item.name.clone(),
                            original: item.original,
                            text: item.text.to_owned(),
                            additions,
                        };
                        compiled.insert(item.key.clone(), source);
                    }
                    Err(error) => {
                        let at = additions.original(error.range().map_or(0, |range| range.start));
                        text_problems.push(Found::new(
                            ProblemCode::TemplateSyntax,
                            at,
                            format!(
                                "the template cannot be read: {}",
                                error.detail().unwrap_or_default()
                            ),
                            parse::SYNTAX,
                        ));
                    }
                }
            }
            problems.extend(text_problems.into_iter().map(|found| problem(item, found)));
        }
        if problems.is_empty() {
            let own = || compiled.values().filter(|source| !source.original);
            let names = || own().map(|source| source.name.clone());
            Ok(Compiled {
                environment,
                parts: names()
                    .filter(|name| parts.contains(name.as_str()))
                    .collect(),
                names: names().collect(),
                sources: compiled,
            })
        } else {
            Err(problems)
        }
    }

    fn render(
        &self,
        templates: &Compiled,
        name: &TemplateName,
        context: &Value,
        settings: &RenderSettings<'_>,
        out: &mut String,
    ) -> Result<(), RenderFailure> {
        let template = templates
            .environment
            .get_template(name.as_str())
            .map_err(|_| RenderFailure {
                reason: RenderReason::NoTemplate,
                template: name.clone(),
                original: false,
                line: 0,
                column: 0,
            })?;
        let mut page = errors::Page::after(out);
        let rendered = template.render_captured_to(object::root(context, settings), &mut page);
        let over = page.over;
        io::Write::flush(&mut page).unwrap_or_default();
        page.end(out);
        rendered
            .map(drop)
            .map_err(|error| errors::failure(&templates.sources, name, &error, over))
    }

    fn names<'t>(&self, templates: &'t Compiled) -> impl Iterator<Item = &'t TemplateName> {
        templates.names.iter()
    }

    fn has(&self, templates: &Compiled, name: &TemplateName) -> bool {
        templates.sources.contains_key(name.as_str())
    }

    fn parts<'t>(&self, templates: &'t Compiled) -> impl Iterator<Item = &'t TemplateName> {
        templates.parts.iter()
    }

    fn fields_read(&self, templates: &Compiled, value: &str) -> Vec<FieldRead> {
        let sources = templates.sources.values();
        let reads = sources.flat_map(|source| {
            // It was read before, when it was compiled.
            let items = lex::lex(&source.text).unwrap_or_default();
            let fields = parse::fields(&items, value).into_iter();
            let reads = fields.map(|(at, field)| {
                let (line, column) = position(&source.text, at);
                FieldRead {
                    template: source.name.clone(),
                    original: source.original,
                    field: field.to_owned(),
                    line,
                    column,
                }
            });
            reads.collect::<Vec<_>>()
        });
        reads.collect()
    }

    fn never_named<'w>(&self, templates: &Compiled, words: &[&'w str]) -> Vec<&'w str> {
        let mut left = words.to_vec();
        for source in templates.sources.values().filter(|source| !source.original) {
            let items = lex::lex(&source.text).unwrap_or_default();
            left.retain(|word| !parse::names(&items, word));
        }
        left
    }
}

/// The problem of a theme with more `sources` than it may have.
fn at_most(sources: &[&TemplateSource<'_>]) -> Result<(), Vec<TemplateProblem>> {
    sources
        .get(TemplateLimits::TEMPLATES)
        .map_or(Ok(()), |beyond| {
            Err(vec![whole(
                ProblemCode::TemplateTooMany,
                beyond,
                format!(
                    "the theme has {} templates, more than {}",
                    sources.len(),
                    TemplateLimits::TEMPLATES
                ),
            )])
        })
}

/// Reads the `sources`, and adds the problems of those that cannot be read to `problems`.
fn read_all<'s>(
    sources: &[&TemplateSource<'s>],
    assets: &BTreeSet<&str>,
    problems: &mut Vec<TemplateProblem>,
) -> Vec<Checked<'s>> {
    let read = sources.iter().map(|source| read(source, assets));
    read.filter_map(|read| read.map_err(|problem| problems.push(problem)).ok())
        .collect()
}

/// Those of the `originals` that the templates `checked` name.
fn used<'a, 's>(
    checked: &[Checked<'_>],
    originals: Vec<&'a TemplateSource<'s>>,
) -> Vec<&'a TemplateSource<'s>> {
    let edges = checked.iter().flat_map(|item| edges(&item.nodes));
    let named = edges.filter_map(|edge| edge.target.strip_prefix(PARENT).map(ToOwned::to_owned));
    let named: BTreeSet<String> = named.collect();
    let originals = originals.into_iter();
    originals
        .filter(|one| named.contains(one.name.as_str()))
        .collect()
}

/// A problem of a whole file.
fn whole(code: ProblemCode, source: &TemplateSource<'_>, message: String) -> TemplateProblem {
    TemplateProblem {
        code,
        file: source.file.to_path_buf(),
        line: 0,
        column: 0,
        help: Some(
            match code {
                ProblemCode::TemplateTooMany => {
                    "merge templates, or delete those the theme does not use"
                }
                ProblemCode::TemplateTooLarge => "move parts of the template into partials",
                _ => "save the file as UTF-8",
            }
            .to_owned(),
        ),
        message,
    }
}

fn problem(item: &Checked<'_>, found: Found) -> TemplateProblem {
    let (line, column) = position(item.text, found.at);
    TemplateProblem {
        code: found.code,
        file: item.file.clone(),
        line,
        column,
        message: found.message,
        help: found.help,
    }
}

/// Reads one template of a theme with `assets` into its tree, or the problem of its file.
fn read<'s>(
    source: &TemplateSource<'s>,
    assets: &BTreeSet<&str>,
) -> Result<Checked<'s>, TemplateProblem> {
    if source.text.len() > usize::try_from(TemplateLimits::TEMPLATE).unwrap_or(usize::MAX) {
        return Err(whole(
            ProblemCode::TemplateTooLarge,
            source,
            format!(
                "the template has {} bytes, more than {}",
                source.text.len(),
                TemplateLimits::TEMPLATE
            ),
        ));
    }
    let text = std::str::from_utf8(source.text).map_err(|_| {
        whole(
            ProblemCode::TemplateEncoding,
            source,
            "the template is not UTF-8".to_owned(),
        )
    })?;
    let (calls, (nodes, found)) = match lex::lex(text) {
        Ok(items) => {
            let named = parse::assets(&items);
            let calls = named.iter().map(|asset| asset.at).collect();
            let missing = named
                .iter()
                .filter(|asset| !assets.contains(asset.name))
                .map(parse::Asset::missing);
            let (nodes, mut found) = parse(items);
            found.extend(missing);
            (calls, (nodes, found))
        }
        Err(error) => (
            Vec::new(),
            (
                Vec::new(),
                vec![Found::new(
                    ProblemCode::TemplateSyntax,
                    error.at,
                    error.message,
                    parse::SYNTAX,
                )],
            ),
        ),
    };
    let prefix = if source.original { PARENT } else { "" };
    Ok(Checked {
        name: source.name,
        original: source.original,
        key: format!("{prefix}{}", source.name),
        file: source.file.to_path_buf(),
        text,
        nodes,
        calls,
        found,
        analysis: None,
    })
}

/// Checks the partials and layouts that the templates name, then walks each template's HTML or XML, each
/// layout before the templates that build on it.
fn links(checked: &mut [Checked<'_>]) {
    let names: Vec<_> = checked
        .iter()
        .map(|item| Named {
            key: &item.key,
            is_xml: item.name.is_xml(),
        })
        .collect();
    let edges: Vec<Vec<Edge>> = checked.iter().map(|item| edges(&item.nodes)).collect();
    let (found, links) = graph(&names, &edges);
    for (index, found) in found {
        checked
            .get_mut(index)
            .into_iter()
            .zip([found])
            .for_each(|(item, found)| item.found.push(found));
    }
    for index in 0..checked.len() {
        walk(checked, &links, index);
    }
    for (item, link) in checked.iter_mut().zip(&links) {
        let end = item
            .analysis
            .as_ref()
            .and_then(|analysis| analysis.end.as_ref())
            .filter(|end| link.included && !end.is_text());
        let doubt = end.and_then(State::doubt).map(doubtful);
        if let Some((message, help)) = doubt {
            let at = item.text.len();
            let found = Found::new(ProblemCode::TemplateUnsafePlace, at, message, help);
            item.found.push(found);
        } else if end.is_some() {
            item.found.push(Found::new(
                ProblemCode::TemplateBranches,
                item.text.len(),
                ends(item.name),
                "close every tag and element that the partial opens",
            ));
        }
    }
    let mut known = BTreeMap::new();
    for index in 0..checked.len() {
        let included = checked.get(index).and_then(|item| item.analysis.as_ref());
        let included = included.map_or_else(BTreeMap::new, |analysis| analysis.both.clone());
        for (at, name) in included {
            if !agrees(checked, &name, &mut known) {
                let found = Found::new(
                    ProblemCode::TemplateUnsafePlace,
                    at,
                    BOTH.to_owned(),
                    "move the include out of the `<select>`, or after an `<svg>` or `<math>` whose elements are closed in their order",
                );
                checked
                    .get_mut(index)
                    .into_iter()
                    .zip([found])
                    .for_each(|(item, found)| item.found.push(found));
            }
        }
    }
}

/// Why a partial is not included where browsers may read some things in different ways.
const BOTH: &str = "browsers may read what this partial holds in different ways here, inside a `<select>` or after \
    an `<svg>` or `<math>` that is not closed for sure";

/// Whether the partial `name` is the same in every reading of the place where it is included; `known` has the
/// answers for those that were looked at before.
fn agrees(checked: &[Checked<'_>], name: &str, known: &mut BTreeMap<String, bool>) -> bool {
    if let Some(agrees) = known.get(name) {
        return *agrees;
    }
    // One that leads back to itself is a problem in any case.
    known.insert(name.to_owned(), false);
    // A missing one is a problem of its own.
    let agrees = checked
        .iter()
        .find(|item| item.key == name)
        .is_none_or(|item| {
            let mut found = Vec::new();
            let source = analyse::Source {
                name,
                text: item.text,
            };
            let analysis = analyse(source, &item.nodes, State::both(), None, &mut found);
            let builds = edges(&item.nodes).iter().any(|edge| edge.extends);
            !builds
                && found.is_empty()
                && analysis.end.is_some_and(|end| State::both().covers(&end))
                && analysis
                    .both
                    .values()
                    .all(|name| agrees(checked, name, known))
        });
    known.insert(name.to_owned(), agrees);
    agrees
}

/// What is wrong with the partial `name`, which does not end in text.
fn ends(name: &TemplateName) -> String {
    let format = if name.is_xml() { "XML" } else { "HTML" };
    format!("the partial ends inside a tag or an element, and is included where {format} text is")
}

/// Walks the HTML or XML of template `index`, after its layout's.
fn walk(checked: &mut [Checked<'_>], links: &[Links], index: usize) {
    let link = links.get(index).cloned().unwrap_or_default();
    let done = checked
        .get(index)
        .is_none_or(|item| item.analysis.is_some());
    if done || link.broken {
        return;
    }
    let layout = link.layout.and_then(|layout| {
        walk(checked, links, layout);
        checked
            .get(layout)
            .and_then(|item| item.analysis.as_ref())
            .map(|analysis| analysis.blocks.clone())
    });
    checked.get_mut(index).into_iter().for_each(|item| {
        let source = analyse::Source {
            name: &item.key,
            text: item.text,
        };
        let analysis = analyse(
            source,
            &item.nodes,
            State::text(item.name.is_xml()),
            layout.as_ref(),
            &mut item.found,
        );
        item.analysis = Some(analysis);
    });
}

/// The partials and layout that `nodes` name.
fn edges(nodes: &[Node<'_>]) -> Vec<Edge> {
    let mut found = Vec::new();
    for node in nodes {
        match node {
            Node::Include { at, name } | Node::Extends { at, name } => found.push(Edge {
                at: *at,
                target: name.clone(),
                extends: matches!(node, Node::Extends { .. }),
            }),
            Node::If { branches, .. } => branches
                .iter()
                .for_each(|branch| found.extend(edges(branch))),
            Node::For {
                body, otherwise, ..
            } => {
                found.extend(edges(body));
                found.extend(edges(otherwise.as_deref().unwrap_or_default()));
            }
            Node::With { body, .. } | Node::Block { body, .. } => found.extend(edges(body)),
            Node::Text { .. } | Node::Output { .. } => {}
        }
    }
    found
}
