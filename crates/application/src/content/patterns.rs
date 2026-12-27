//! Patterns: bodies without front matter in `content/patterns/`, which other bodies show by their names
//! (specs/036-content-components research R7).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use domain::content::PatternName;

use super::check::{Document, Identified, Placed, read_problem};
use super::links::{FileLinks, FoundInBody, body_problems};
use super::split::{SplitError, split};
use super::validate::{Body, split_problem};
use super::{ContentFiles, SiteRules};
use crate::configuration::{Position, Problem, ProblemCode};
use crate::extensions::Notice;
use crate::markup::ContentMarkup;
use crate::repository::READ_LIMIT;

/// The folder of patterns below `content/`.
pub(super) const PATTERNS_DIRECTORY: &str = "patterns";

/// What the entry at `text`, its names below `content/`, the first being `patterns`, is: a pattern, or a problem.
pub(super) fn identify_pattern(text: &[&str]) -> Identified {
    let name = match text {
        [_, name] => name.strip_suffix(".md"),
        _ => None,
    };
    let Some(name) = name else {
        return Identified::Problem(Placed::new(
            ProblemCode::UnexpectedFile,
            "only `<name>.md` files may be in `content/patterns/`",
            "give it a name such as `opening-hours.md`, directly in that folder, or move it out of `content/`",
        ));
    };
    match PatternName::new(name) {
        Ok(name) => Identified::Pattern(name),
        Err(error) => Identified::Problem(Placed::new(
            ProblemCode::InvalidValue,
            format!("the name of the pattern {error}"),
            "rename it to small letters, digits, and `-`, such as `opening-hours.md`",
        )),
    }
}

/// The patterns of a site, as far as they are read, and what is used in any of its bodies.
#[derive(Default)]
pub(super) struct Patterns {
    /// The bodies.
    pub(super) bodies: BTreeMap<PatternName, String>,
    /// Every body that uses something, items too.
    pub(super) uses: Vec<Document>,
    /// The links of each pattern to content files, with its entry.
    links: Vec<(usize, PathBuf, FileLinks)>,
    /// What is worth knowing of any file.
    pub(super) notices: Vec<Notice>,
}

impl Patterns {
    /// Keeps the notices and the uses that were `found` in the body of an item, and gives the rest.
    pub(super) fn take(&mut self, found: FoundInBody) -> (FileLinks, Vec<Problem>) {
        self.notices.extend(found.notices);
        self.uses.extend(found.uses);
        (found.links, found.problems)
    }

    /// Reads the pattern `name` in `file`, the entry `index` of the content folder, and gives what is wrong with it.
    pub(super) fn read(
        &mut self,
        (files, markup): (&impl ContentFiles, &impl ContentMarkup),
        index: usize,
        (name, file): (PatternName, PathBuf),
        rules: SiteRules<'_>,
    ) -> Vec<Problem> {
        let body = { files.read(&file, READ_LIMIT) }
            .map_err(|error| vec![read_problem(&file, error)])
            .and_then(|bytes| pattern_body(&file, bytes));
        let body = match body {
            Ok(body) => body,
            Err(problems) => return problems,
        };
        let text = Body {
            text: &body,
            before: 0,
        };
        let found = body_problems(markup, (&name.file(), &file), text, rules);
        self.uses.extend(found.uses.map(|uses| Document {
            pattern: Some(name.clone()),
            ..uses
        }));
        self.notices.extend(found.notices);
        self.links.push((index, file, found.links));
        self.bodies.insert(name, body);
        found.problems
    }

    /// The links of each pattern, with its entry and its path from the top of the repository.
    pub(super) fn named_links(&self) -> impl Iterator<Item = (usize, String, &FileLinks)> {
        let paths = self.bodies.keys().map(PatternName::file);
        let links = self.links.iter().zip(paths);
        links.map(|((entry, _, links), path)| (*entry, path, links))
    }

    /// The links of each pattern to content files, with its entry and its file.
    pub(super) fn links(&self) -> impl Iterator<Item = (usize, &PathBuf, &FileLinks)> {
        { self.links.iter() }.map(|(entry, file, links)| (*entry, file, links))
    }
}

/// The body of the pattern in `file`, which holds `bytes`.
fn pattern_body(file: &Path, bytes: Vec<u8>) -> Result<String, Vec<Problem>> {
    let with_front_matter = || {
        let message = "a pattern has no front matter: it is a part of the items that show it";
        Problem::new(ProblemCode::PatternFrontMatter, file, message)
            .at(Position::new(1, 1))
            .help(Some(
                "delete the lines from the first `---` or `+++` to the second".to_owned(),
            ))
    };
    match split(&bytes).map(drop) {
        Ok(()) | Err(SplitError::FrontMatterTooLarge { .. }) => Err(vec![with_front_matter()]),
        // A single line `---` is a rule.
        Err(SplitError::Missing | SplitError::Unclosed { .. }) => {
            Ok(String::from_utf8(bytes).unwrap_or_default())
        }
        Err(error) => Err(vec![split_problem(file, error)]),
    }
}
