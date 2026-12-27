//! What is wrong with the components and patterns that content uses, and what is worth knowing of them
//! (specs/036-content-components contracts/configuration.md).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use domain::component::{Component, ComponentTag, Components, Found, ValueFault, ValueProblem};
use domain::content::{ContentItem, PatternName};
use domain::policy::ExtensionId;

use super::judge::Judge;
use super::words::{allowed, one_of};
use crate::configuration::walk::{shown, suggestion};
use crate::configuration::{Position, Problem, ProblemCode};
use crate::content::{
    CheckedContent, ContentFiles, Document, MediaFolder, Named, SiteRules, Wanted, body_of, moved,
    not_there,
};
use crate::extensions::{InstalledExtensions, Notice, NoticeCode};
use crate::markup::{Bound, ContentMarkup, UseFault, UseProblem, Used};

/// The codes of what can be wrong with a use of a component or a pattern.
pub const PROBLEMS: [ProblemCode; 9] = [
    ProblemCode::UnknownComponent,
    ProblemCode::ComponentTaken,
    ProblemCode::UnknownValue,
    ProblemCode::InvalidComponentValue,
    ProblemCode::MissingValue,
    ProblemCode::MisplacedComponent,
    ProblemCode::UnknownPattern,
    ProblemCode::PatternLoop,
    ProblemCode::TooManyComponents,
];

/// How many places of a missing component are told.
const PLACES: usize = 10;

/// What is wrong with the components and patterns that `content` uses, and what is worth knowing of them. `content` is
/// that of the site in the folder `top`, read from `files`; `rules` have its components, which are those of `installed`.
/// A file that cannot be read any more has no problems here.
#[must_use]
pub fn review(
    (files, top): (&impl ContentFiles, &Path),
    markup: &impl ContentMarkup,
    rules: SiteRules<'_>,
    content: &CheckedContent,
    installed: &InstalledExtensions,
) -> (Vec<Problem>, Vec<Notice>) {
    let items: HashSet<String> = { content.set.items() }
        .map(|item| ContentItem::id(item).to_string())
        .chain(content.files.keys().map(ToString::to_string))
        .collect();
    let folder = MediaFolder::new(files, top, content.media.clone());
    let mut finder = None;
    let mut problems = Vec::new();
    for document in &content.uses {
        let own;
        let body = if let Some(name) = &document.pattern {
            content.patterns.get(name)
        } else {
            own = body_of(files, &document.file);
            own.as_ref()
        };
        let mut gone = BTreeMap::new();
        let judge = Judge {
            file: document.path.clone(),
            patterns: &content.patterns,
            items: Some(&items),
            has_media: |path: &str| folder.files().has(path),
            library: Some(rules.library),
            gone: &mut gone,
        };
        let rendered = body.and_then(|body| markup.render(body, rules.markup(), judge).ok());
        let found = rendered.map_or_default(|rendered| rendered.problems);
        let place = (document.file.as_path(), document.before);
        for problem in found {
            let medium = medium_gone(&problem, &gone, document);
            let missing = medium.map_or_default(|named| {
                not_there(
                    &folder,
                    rules.library,
                    &mut finder,
                    &document.file,
                    &[named],
                )
            });
            if missing.is_empty() {
                problems.push(told(place, problem, rules.components, &content.patterns));
            }
            problems.extend(missing);
        }
    }
    let mut notices = missing(content, rules.components, installed);
    notices.extend(unformatted(content, rules.components));
    notices.extend(unused(top, content));
    (problems, notices)
}

/// The medium of `gone` that `problem`, of a use in `document`, is about, if it is about one.
fn medium_gone(
    problem: &UseProblem,
    gone: &BTreeMap<String, Wanted>,
    document: &Document,
) -> Option<Named> {
    let UseFault::Value(ValueProblem {
        fault: ValueFault::Refused(reason),
        ..
    }) = &problem.fault
    else {
        return None;
    };
    Some(Named {
        wanted: gone.get(reason)?.clone(),
        at: moved(problem.position, document.before),
        in_front: false,
    })
}

/// `problem` of a use in the body of `file`, which has `before` lines before it, on a site with `components` and
/// `patterns`.
pub(crate) fn told(
    (file, before): (&Path, u32),
    problem: UseProblem,
    components: &Components,
    patterns: &BTreeMap<PatternName, String>,
) -> Problem {
    let used = format!("`{}`", problem.used);
    let (code, message, help) = match problem.fault {
        UseFault::Unknown | UseFault::Taken => unknown(&problem.used, components),
        UseFault::Value(value) => wrong_value(&problem.used, value, components),
        UseFault::NoPattern => no_pattern(&problem.used, patterns),
        UseFault::Unclosed => (
            ProblemCode::MisplacedComponent,
            format!("{used} is not closed where it was begun"),
            format!(
                "end it by {} in the same paragraph, list, or element, before the end of what is around it; or write \
                 `/>` if nothing is inside",
                ending(&problem.used)
            ),
        ),
        UseFault::Unopened => (
            ProblemCode::MisplacedComponent,
            format!("{} has no beginning", ending(&problem.used)),
            "take it away, or write the beginning before it; a tag that goes over several lines must not have its `>` at \
             the start of a line, which is a quotation"
                .to_owned(),
        ),
        UseFault::Inside => (
            ProblemCode::MisplacedComponent,
            format!("nothing can stand inside {used}"),
            "end its tag by `/>`, and write the text after it".to_owned(),
        ),
        UseFault::InText => (
            ProblemCode::MisplacedComponent,
            format!("{used} cannot stand here, as it is for whole blocks"),
            "put it on lines of its own, with an empty line before and after it, outside of any sentence, heading, or \
             table"
                .to_owned(),
        ),
        UseFault::Loop(way) => {
            let way: Vec<_> = way.iter().map(ToString::to_string).collect();
            (
                ProblemCode::PatternLoop,
                format!("the pattern shows itself: {}", way.join(" → ")),
                "take one of these uses away".to_owned(),
            )
        }
        UseFault::Bound(bound) => (
            ProblemCode::TooManyComponents,
            bound.to_string(),
            match bound {
                Bound::Components | Bound::Patterns => "put fewer of them inside each other",
                Bound::Uses | Bound::Bytes => "split the text into several items",
                Bound::Body(_) => {
                    "use fewer components, or put fewer inside each other; until then only what stands inside them is \
                     shown"
                }
            }
            .to_owned(),
        ),
    };
    let position = moved(problem.position, before);
    Problem::new(code, file, message)
        .at(position)
        .help(Some(help))
}

/// The end tag of `used`.
fn ending(used: &Used) -> String {
    format!("`{}`", used.to_string().replacen('<', "</", 1))
}

/// What the site has for `used`: for a pattern, no component.
fn looked_up<'a>(used: &Used, components: &'a Components) -> Found<'a> {
    match used {
        Used::Component(tag) => components.find(tag),
        Used::Pattern(_) => Found::Missing,
    }
}

/// What is said of a component that its plugin does not have, or that several have.
fn unknown(used: &Used, components: &Components) -> (ProblemCode, String, String) {
    match looked_up(used, components) {
        Found::Taken(plugins) => {
            let plugins: Vec<_> = plugins.iter().map(|id| format!("`{id}`")).collect();
            (
                ProblemCode::ComponentTaken,
                format!(
                    "`{used}` could be of each of these plugins: {}",
                    plugins.join(", ")
                ),
                "remove all but one of them; until then only what stands inside is shown"
                    .to_owned(),
            )
        }
        Found::Unknown(plugin) => {
            let own = components.all().filter(|(_, id, _)| *id == plugin);
            let own: Vec<_> = own.map(|(tag, ..)| tag.as_str()).collect();
            let near = nearest(&used.to_string(), plugin, &own);
            let has: Vec<_> = own.iter().map(|tag| format!("`<{tag}>`")).collect();
            (
                ProblemCode::UnknownComponent,
                format!("the plugin `{plugin}` has no component `{used}`"),
                near.unwrap_or_else(|| format!("it has {}", one_of(&has))),
            )
        }
        Found::Component(..) | Found::Missing => (
            ProblemCode::UnknownComponent,
            format!("there is no component `{used}`"),
            String::new(),
        ),
    }
}

/// The question whether the one of `tags`, those of `plugin`, whose own part is most like that of `used` was meant.
fn nearest(used: &str, plugin: &ExtensionId, tags: &[&str]) -> Option<String> {
    // The name of the plugin is in each of them, and says nothing of how alike they are.
    let of_plugin = plugin.to_string().len() + 1;
    let own = |tag: &&str| tag.get(of_plugin..).unwrap_or_default().to_owned();
    let names: Vec<_> = tags.iter().map(own).collect();
    let written = used.trim_matches(['<', '>']);
    let near = suggestion(&own(&written), names.iter().map(String::as_str))?;
    let near = names.iter().position(|name| name == near);
    let tag = near.and_then(|at| tags.get(at));
    tag.map(|tag| format!("did you mean `<{tag}>`?"))
}

/// What is said of a value that does not fit.
fn wrong_value(
    used: &Used,
    problem: ValueProblem,
    components: &Components,
) -> (ProblemCode, String, String) {
    let component = match looked_up(used, components) {
        Found::Component(_, component) => Some(component),
        _ => None,
    };
    let values = component.map_or_default(Component::values);
    let value = values
        .iter()
        .find(|value| value.name().as_str() == problem.name);
    let can_be = value.map(|value| format!("it can be: {}", allowed(value)));
    let name = shown(&problem.name);
    match problem.fault {
        ValueFault::Unknown => {
            let names: Vec<_> = match component {
                Some(_) => values.iter().map(|value| value.name().as_str()).collect(),
                None => vec!["name"],
            };
            let near = suggestion(&problem.name.to_lowercase(), names.iter().copied());
            let has: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
            let help = near.map_or_else(
                || match has.as_slice() {
                    [] => "take it away: this component has no values".to_owned(),
                    has => format!("take it away, or write {}", one_of(has)),
                },
                |near| format!("did you mean `{near}`?"),
            );
            (
                ProblemCode::UnknownValue,
                format!("`{used}` has no value `{name}`"),
                help,
            )
        }
        fault @ ValueFault::Twice => (
            ProblemCode::UnknownValue,
            format!("`{name}` of `{used}` {fault}"),
            "take one of them away".to_owned(),
        ),
        fault @ ValueFault::Missing => (
            ProblemCode::MissingValue,
            format!("`{name}` of `{used}` {fault}"),
            can_be.unwrap_or_default(),
        ),
        fault @ ValueFault::Refused(_) => (
            ProblemCode::InvalidComponentValue,
            format!("`{name}` of `{used}` {fault}"),
            can_be.unwrap_or_default(),
        ),
    }
}

/// What is said of a pattern that is not among `patterns`.
fn no_pattern(
    used: &Used,
    patterns: &BTreeMap<PatternName, String>,
) -> (ProblemCode, String, String) {
    let code = ProblemCode::UnknownPattern;
    let Used::Pattern(Some(name)) = used else {
        let help = "write the name of a file in `content/patterns/`, without `.md`: `<use-pattern name=\"…\" />`";
        let message = format!("`{used}` does not have the name of a pattern");
        return (code, message, help.to_owned());
    };
    let near = suggestion(name.as_str(), patterns.keys().map(PatternName::as_str));
    let help = near.map_or_else(
        || format!("add the file `{}`, or take the tag away", name.file()),
        |near| format!("did you mean `{near}`?"),
    );
    (code, format!("there is no pattern `{name}`"), help)
}

/// A place as reports write it, in the repository at `top`.
pub(super) fn place(document: &Document, position: Position) -> String {
    let position = moved(position, document.before);
    format!("{}:{}:{}", document.path, position.line, position.column)
}

/// The first of `places`, and how many more there are.
pub(crate) fn first_places(places: &[String]) -> String {
    let first: Vec<_> = places.iter().take(PLACES).cloned().collect();
    let more = places.len() - first.len();
    let more = if more > 0 {
        format!(", and {more} more")
    } else {
        String::new()
    };
    first.join(", ") + &more
}

/// A notice for each component that `content` uses and none of `components` is, with where it is used, and why if a
/// plugin of `installed` was refused that may have it.
fn missing(
    content: &CheckedContent,
    components: &Components,
    installed: &InstalledExtensions,
) -> Vec<Notice> {
    let mut gone: BTreeMap<&ComponentTag, (BTreeSet<&str>, Vec<String>, PathBuf)> = BTreeMap::new();
    for (document, one) in content.used() {
        if let Used::Component(tag) = &one.used
            && components.find(tag) == Found::Missing
        {
            let (files, places, _) = gone
                .entry(tag)
                .or_insert_with(|| (BTreeSet::new(), Vec::new(), document.file.clone()));
            files.insert(&document.path);
            places.push(place(document, one.position));
        }
    }
    let notice = |(tag, (files, places, file)): (
        &ComponentTag,
        (BTreeSet<&str>, Vec<String>, _),
    )| {
        let refused = installed.refused.iter().find(|one| {
            let id = one.place.rsplitn(3, '/').take(2).collect::<Vec<_>>();
            let id = id.iter().rev().copied().collect::<Vec<_>>().join("/");
            ExtensionId::parse(&id).is_ok_and(|id| tag.is_of(&id))
        });
        let why = refused.map_or_else(
            || "no plugin of the site has it".to_owned(),
            |one| format!("the plugin in `{}` cannot be loaded", one.place),
        );
        let first = first_places(&places);
        let number = files.len();
        let files = if number == 1 {
            "file uses"
        } else {
            "files use"
        };
        let near = suggestion(tag.as_str(), components.tags().map(ComponentTag::as_str));
        let near = near.map_or_default(|near| format!("did you mean `<{near}>`? "));
        let what = if refused.is_some() {
            "solve the problems of the plugin"
        } else {
            "install the plugin"
        };
        Notice {
            code: NoticeCode::MissingComponent,
            file,
            message: format!("{number} {files} the component `<{tag}>`, and {why}: {first}"),
            help: format!(
                "{near}{what}, or take the tags away; until then only what stands inside them is shown"
            ),
        }
    };
    gone.into_iter().map(notice).collect()
}

/// A notice for each component of `content` whose inside has text that is not read as Markdown.
fn unformatted(content: &CheckedContent, components: &Components) -> Vec<Notice> {
    let has_inside = |used: &Used| matches!(looked_up(used, components), Found::Component(_, one) if one.has_inside());
    let uses = content
        .used()
        .filter(|(_, one)| one.unformatted && has_inside(&one.used));
    let notice = |(document, one): (&Document, &crate::markup::FoundUse)| Notice {
        code: NoticeCode::InsideNotFormatted,
        file: document.file.clone(),
        message: format!(
            "the text inside `{}` at {} is shown as it is written, and not read as Markdown",
            one.used,
            place(document, one.position)
        ),
        help: "leave an empty line after the tag, and one before its end".to_owned(),
    };
    uses.map(notice).collect()
}

/// A notice for each pattern of `content`, of the repository at `top`, that nothing shows.
fn unused(top: &Path, content: &CheckedContent) -> Vec<Notice> {
    let shown: BTreeSet<_> = { content.used() }
        .filter_map(|(_, one)| match &one.used {
            Used::Pattern(name) => name.as_ref(),
            Used::Component(_) => None,
        })
        .collect();
    let unused = content.patterns.keys().filter(|name| !shown.contains(name));
    let notice = |name: &PatternName| Notice {
        code: NoticeCode::UnusedPattern,
        file: top.join(name.file().split('/').collect::<PathBuf>()),
        message: format!("nothing shows the pattern `{name}`"),
        help: format!("write `<use-pattern name=\"{name}\" />` where it belongs, or delete it"),
    };
    unused.map(notice).collect()
}
