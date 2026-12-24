//! What an extension declares about its settings.

use std::collections::BTreeSet;

use super::value::{Kept, One};
use super::{
    FileValues, Refusal, SettingName, SettingProblem, SettingType, SettingValue, Settings,
};
use crate::configuration::InvalidValue;
use crate::content::{
    FieldDeclaration, FieldOptions, FieldProblem, FieldRules, FieldValue, Written,
};
use crate::extension::ShownText;

/// The most entries of a group, as of a list.
const MAX_ENTRIES: usize = 1_000;

/// What a declaration says to people, and whether a site must give a value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    /// A short name for people: at most 200 characters.
    pub label: Option<ShownText>,
    /// What the setting does: at most 500 characters.
    pub description: Option<ShownText>,
    /// Whether a site must give a value.
    pub required: bool,
}

/// A setting with a single value, or a list of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Single {
    of: SettingType,
    /// The declaration of a custom field that has the same rules.
    rules: Box<FieldDeclaration>,
    default: Option<SettingValue>,
}

impl Single {
    /// The declaration of a value of `of`, or of a list of them, under `rules`.
    fn new(
        name: &SettingName,
        required: bool,
        (of, list): (SettingType, bool),
        rules: FieldRules,
        default: Option<&Written<'_>>,
    ) -> Result<Self, InvalidValue> {
        let options = FieldOptions {
            list,
            rules,
            ..FieldOptions::default()
        };
        let rules =
            FieldDeclaration::new(name.clone(), of.field_type(), options).map_err(|error| {
                match error {
                    // Colours are judged by the rules of addresses.
                    InvalidValue::RuleNotAllowed { rule, field_type }
                        if field_type == of.field_type().as_str() =>
                    {
                        InvalidValue::RuleNotAllowed {
                            rule,
                            field_type: of.as_str(),
                        }
                    }
                    other => other,
                }
            })?;
        let single = Self {
            of,
            rules: Box::new(rules),
            default: None,
        };
        let default = default_of(required, default, |written| {
            single.check(name.as_str(), written)
        })?;
        Ok(Self { default, ..single })
    }

    /// Its type.
    #[must_use]
    pub const fn setting_type(&self) -> SettingType {
        self.of
    }

    /// Whether it is a list.
    #[must_use]
    pub fn is_list(&self) -> bool {
        self.rules.options().list
    }

    /// The rules of its values.
    #[must_use]
    pub fn rules(&self) -> &FieldRules {
        &self.rules.options().rules
    }

    /// The value it has when a site gives none.
    #[must_use]
    pub const fn default(&self) -> Option<&SettingValue> {
        self.default.as_ref()
    }

    /// Checks a value for the setting called `name`.
    fn check(
        &self,
        name: &str,
        written: &Written<'_>,
    ) -> Result<Option<SettingValue>, Vec<SettingProblem>> {
        let problem = |refusal| SettingProblem::of(name, refusal);
        let kept = match (self.is_list(), written) {
            (true, Written::List(items)) if items.is_empty() => return Ok(None),
            (true, Written::List(items)) => {
                let read = items.iter().map(|item| One::read(self.of, item));
                let (good, bad): (Vec<_>, Vec<_>) =
                    read.enumerate().partition(|(_, read)| read.is_ok());
                if !bad.is_empty() {
                    let bad = bad
                        .into_iter()
                        .filter_map(|(at, read)| read.err().map(|refusal| (at, refusal)));
                    return Err(bad
                        .map(|(at, refusal)| SettingProblem {
                            entry: Some(at),
                            ..problem(refusal)
                        })
                        .collect());
                }
                let good = good.into_iter().filter_map(|(_, read)| read.ok());
                let (list, judged): (_, Vec<_>) = good.unzip();
                let judge = |value| self.rules.check_one(value).err();
                let broken = judged.iter().map(judge).enumerate();
                let broken = broken.filter_map(|(at, broken)| broken.map(|broken| (at, broken)));
                let broken: Vec<_> = broken
                    .map(|(at, broken)| SettingProblem {
                        entry: Some(at),
                        ..problem(Refusal::Rule(broken))
                    })
                    .collect();
                if !broken.is_empty() {
                    return Err(broken);
                }
                (Kept::List(list), FieldValue::List(judged))
            }
            (true, other) => {
                return Err(vec![problem(Refusal::WrongType {
                    expected: format!("an array of {}", self.of.expected()),
                    found: other.kind(),
                })]);
            }
            (false, one) => One::read(self.of, one)
                .map(|(one, judged)| (Kept::One(one), judged))
                .map_err(|refusal| vec![problem(refusal)])?,
        };
        let (kept, judged) = kept;
        self.rules
            .check(&judged)
            .map(|()| Some(SettingValue(kept)))
            .map_err(|broken| vec![problem(Refusal::Rule(broken))])
    }
}

/// The checked default that `written` gives.
fn default_of(
    required: bool,
    written: Option<&Written<'_>>,
    check: impl FnOnce(&Written<'_>) -> Result<Option<SettingValue>, Vec<SettingProblem>>,
) -> Result<Option<SettingValue>, InvalidValue> {
    match written {
        None => Ok(None),
        Some(_) if required => Err(InvalidValue::RequiredWithDefault),
        Some(written) => check(written).map_err(|problems| InvalidValue::DefaultRefused {
            reason: problems
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; "),
        }),
    }
}

/// A field of a group: as a setting, but never a group itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupField {
    name: SettingName,
    about: About,
    single: Single,
}

impl GroupField {
    /// The field `name` of the type `of`, or a list of them, with `rules` and a default.
    ///
    /// # Errors
    ///
    /// As [`SettingDeclaration::single`].
    pub fn new(
        name: SettingName,
        about: About,
        of: (SettingType, bool),
        rules: FieldRules,
        default: Option<&Written<'_>>,
    ) -> Result<Self, InvalidValue> {
        Single::new(&name, about.required, of, rules, default).map(|single| Self {
            name,
            about,
            single,
        })
    }

    /// Its name.
    #[must_use]
    pub const fn name(&self) -> &SettingName {
        &self.name
    }

    /// What it says to people, and whether an entry must give it.
    #[must_use]
    pub const fn about(&self) -> &About {
        &self.about
    }

    /// Its type, rules, and default.
    #[must_use]
    pub const fn single(&self) -> &Single {
        &self.single
    }

    /// Checks a value, as [`SettingDeclaration::check`].
    ///
    /// # Errors
    ///
    /// Every rule that is broken, each at its place.
    pub fn check(
        &self,
        written: &Written<'_>,
    ) -> Result<Option<SettingValue>, Vec<SettingProblem>> {
        self.single.check(self.name.as_str(), written)
    }
}

impl From<GroupField> for SettingDeclaration {
    /// The setting that is declared as a field is.
    fn from(field: GroupField) -> Self {
        Self {
            name: field.name,
            about: field.about,
            shape: Shape::Single(field.single),
        }
    }
}

/// A setting whose value is a list of entries with the same fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    fields: Vec<GroupField>,
    counts: (Option<usize>, Option<usize>),
    default: Option<SettingValue>,
}

impl Group {
    /// The fields, in the order of the declaration.
    #[must_use]
    pub fn fields(&self) -> &[GroupField] {
        &self.fields
    }

    /// The fewest and the most entries, where the declaration says so.
    #[must_use]
    pub const fn counts(&self) -> (Option<usize>, Option<usize>) {
        self.counts
    }

    /// The entries it has when a site gives none.
    #[must_use]
    pub const fn default(&self) -> Option<&SettingValue> {
        self.default.as_ref()
    }

    /// Checks entries for the setting called `name`.
    fn check(
        &self,
        name: &str,
        written: &Written<'_>,
    ) -> Result<Option<SettingValue>, Vec<SettingProblem>> {
        let whole = |refusal| Err(vec![SettingProblem::of(name, refusal)]);
        let entries = match written {
            Written::List(entries) => entries,
            other => {
                return whole(Refusal::WrongType {
                    expected: "an array of tables".to_owned(),
                    found: other.kind(),
                });
            }
        };
        let (min, max) = (
            self.counts.0.unwrap_or(1),
            self.counts.1.unwrap_or(MAX_ENTRIES),
        );
        if entries.is_empty() {
            return Ok(None);
        } else if entries.len() < min {
            return whole(Refusal::Rule(FieldProblem::TooFewEntries { min }));
        } else if entries.len() > max {
            return whole(Refusal::Rule(FieldProblem::TooManyEntries { max }));
        }
        let mut problems = Vec::new();
        let mut kept = Vec::new();
        for (at, entry) in entries.iter().enumerate() {
            match self.entry(name, entry) {
                Ok(fields) => kept.push(fields),
                Err(found) => problems.extend(found.into_iter().map(|problem| SettingProblem {
                    setting: name.to_owned(),
                    entry: Some(at),
                    ..problem
                })),
            }
        }
        if problems.is_empty() {
            Ok(Some(SettingValue(Kept::Entries(kept))))
        } else {
            Err(problems)
        }
    }

    /// Checks one entry. Problems name its fields; their entry is not set.
    fn entry(
        &self,
        name: &str,
        written: &Written<'_>,
    ) -> Result<Vec<(SettingName, SettingValue)>, Vec<SettingProblem>> {
        let Written::Table(given) = written else {
            return Err(vec![SettingProblem::of(
                name,
                Refusal::WrongType {
                    expected: "a table".to_owned(),
                    found: written.kind(),
                },
            )]);
        };
        let in_field = |field: &str, problem: SettingProblem| SettingProblem {
            field: Some(field.to_owned()),
            item: problem.entry,
            entry: None,
            ..problem
        };
        let known = |name: &str| self.fields.iter().any(|field| field.name.as_str() == name);
        let mut problems: Vec<_> = given
            .iter()
            .filter(|(field, _)| !known(field))
            .map(|(field, _)| in_field(field, SettingProblem::of(name, Refusal::UnknownField)))
            .collect();
        let mut kept = Vec::new();
        for field in &self.fields {
            let of = field.name.as_str();
            let value = given.iter().find(|(name, _)| *name == of);
            let value = value.map_or(Ok(None), |(_, value)| field.single.check(name, value));
            match value.map(|value| value.or_else(|| field.single.default.clone())) {
                Ok(Some(value)) => kept.push((field.name.clone(), value)),
                Ok(None) if field.about.required => {
                    let missing = Refusal::Rule(FieldProblem::Missing);
                    problems.push(in_field(of, SettingProblem::of(name, missing)));
                }
                Ok(None) => {}
                Err(found) => problems.extend(found.into_iter().map(|one| in_field(of, one))),
            }
        }
        if problems.is_empty() {
            Ok(kept)
        } else {
            Err(problems)
        }
    }
}

/// How a setting differs from that of the version before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettingChange {
    /// There was none of that name.
    Added,
    /// It has other rules or another default, or needs a value where it did not, or the reverse.
    Changed,
    /// There is none of that name any more.
    Removed,
}

impl SettingChange {
    /// The name in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
            Self::Removed => "removed",
        }
    }
}

/// What the value of a setting looks like. A group in a group cannot be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A value, or a list of them.
    Single(Single),
    /// Entries with the same fields.
    Group(Group),
}

/// What an extension declares about one setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingDeclaration {
    name: SettingName,
    about: About,
    shape: Shape,
}

impl SettingDeclaration {
    /// The setting `name` of the type `of`, or a list of them if the second part of it is true, with
    /// `rules` and a default.
    ///
    /// ```
    /// use domain::content::{FieldRules, Written};
    /// use domain::setting::{About, SettingDeclaration, SettingName, SettingType};
    ///
    /// let days = SettingDeclaration::single(
    ///     SettingName::new("days")?,
    ///     About::default(),
    ///     (SettingType::Integer, false),
    ///     FieldRules::default(),
    ///     Some(&Written::Integer(14)),
    /// )?;
    /// assert!(days.check(&Written::Integer(30)).is_ok());
    /// let problems = days.check(&Written::Text("thirty")).unwrap_err();
    /// assert_eq!(problems[0].to_string(), "`days` must be an integer, but is a string");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Those of [`FieldDeclaration::new`] for the rules, [`InvalidValue::RequiredWithDefault`], and
    /// [`InvalidValue::DefaultRefused`] for a default that breaks the declaration's own rules.
    pub fn single(
        name: SettingName,
        about: About,
        of: (SettingType, bool),
        rules: FieldRules,
        default: Option<&Written<'_>>,
    ) -> Result<Self, InvalidValue> {
        GroupField::new(name, about, of, rules, default).map(Self::from)
    }

    /// The group `name` with `fields`, the fewest and the most entries, and a default.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`] without a field, [`InvalidValue::Duplicate`] for two of the same name,
    /// [`InvalidValue::OutOfRange`] and [`InvalidValue::MinAboveMax`] for the counts, and for the default
    /// those of [`Self::single`].
    pub fn group(
        name: SettingName,
        about: About,
        fields: Vec<GroupField>,
        counts: (Option<usize>, Option<usize>),
        default: Option<&Written<'_>>,
    ) -> Result<Self, InvalidValue> {
        let names: BTreeSet<_> = fields.iter().map(GroupField::name).collect();
        let within = |count: Option<usize>| count.is_none_or(|n| (1..=MAX_ENTRIES).contains(&n));
        if fields.is_empty() {
            return Err(InvalidValue::TooFew { min: 1 });
        } else if names.len() < fields.len() {
            return Err(InvalidValue::Duplicate);
        } else if !within(counts.0) || !within(counts.1) {
            return Err(InvalidValue::OutOfRange {
                min: 1,
                max: MAX_ENTRIES as u64,
            });
        } else if counts.0.zip(counts.1).is_some_and(|(min, max)| min > max) {
            return Err(InvalidValue::MinAboveMax);
        }
        let group = Group {
            fields,
            counts,
            default: None,
        };
        let default = default_of(about.required, default, |written| {
            group.check(name.as_str(), written)
        })?;
        Ok(Self {
            name,
            about,
            shape: Shape::Group(Group { default, ..group }),
        })
    }

    /// Its name.
    #[must_use]
    pub const fn name(&self) -> &SettingName {
        &self.name
    }

    /// What it says to people, and whether a site must give a value.
    #[must_use]
    pub const fn about(&self) -> &About {
        &self.about
    }

    /// What its value looks like.
    #[must_use]
    pub const fn shape(&self) -> &Shape {
        &self.shape
    }

    /// The value it has when a site gives none.
    #[must_use]
    pub const fn default(&self) -> Option<&SettingValue> {
        match &self.shape {
            Shape::Single(single) => single.default(),
            Shape::Group(group) => group.default(),
        }
    }

    /// Checks a value: `None` for an empty list and a group without entries, which are no value.
    ///
    /// # Errors
    ///
    /// Every rule that is broken, each at its place.
    pub fn check(
        &self,
        written: &Written<'_>,
    ) -> Result<Option<SettingValue>, Vec<SettingProblem>> {
        match &self.shape {
            Shape::Single(single) => single.check(self.name.as_str(), written),
            Shape::Group(group) => group.check(self.name.as_str(), written),
        }
    }
}

/// The settings that an extension declares, in the order of its manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingDeclarations(Vec<SettingDeclaration>);

impl SettingDeclarations {
    /// The most settings, the fields of groups counted too.
    pub const MAX: usize = 100;

    /// The declarations, in this order.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] for more than [`Self::MAX`], [`InvalidValue::Duplicate`] for two of the same
    /// name, and [`InvalidValue::Malformed`] if the defaults alone take more than [`Settings::MAX`].
    pub fn new(all: Vec<SettingDeclaration>) -> Result<Self, InvalidValue> {
        let count = |one: &SettingDeclaration| match &one.shape {
            Shape::Single(_) => 1,
            Shape::Group(group) => 1 + group.fields.len(),
        };
        let names: BTreeSet<_> = all.iter().map(SettingDeclaration::name).collect();
        if all.iter().map(count).sum::<usize>() > Self::MAX {
            Err(InvalidValue::TooMany { max: Self::MAX })
        } else if names.len() < all.len() {
            Err(InvalidValue::Duplicate)
        } else if Settings::defaults_are_too_large(&all) {
            Err(InvalidValue::Malformed {
                reason: "have defaults that take more than 64 KiB together",
            })
        } else {
            Ok(Self(all))
        }
    }

    /// Every declaration, in order.
    #[must_use]
    pub fn all(&self) -> &[SettingDeclaration] {
        &self.0
    }

    /// Whether there is none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How these differ from those of the version `before`, in the order of their names. What a setting
    /// says to people makes no difference.
    #[must_use]
    pub fn changes(&self, before: &Self) -> Vec<(SettingName, SettingChange)> {
        let one = |of: &Self, name: &SettingName| {
            let found = of.0.iter().find(|one| one.name == *name);
            found.map(|one| (one.about.required, one.shape.clone()))
        };
        let names: BTreeSet<_> = before
            .0
            .iter()
            .chain(&self.0)
            .map(|one| &one.name)
            .collect();
        let change = |name: &SettingName| match (one(before, name), one(self, name)) {
            (None, _) => Some(SettingChange::Added),
            (_, None) => Some(SettingChange::Removed),
            (old, new) => (old != new).then_some(SettingChange::Changed),
        };
        let names = names.into_iter();
        names
            .filter_map(|name| Some((name.clone(), change(name)?)))
            .collect()
    }

    /// The name of every setting, in order.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.0.iter().map(|one| one.name.as_str()).collect()
    }

    /// The name of every field of the group `name`, in order; none if it is no group.
    #[must_use]
    pub fn fields_of(&self, name: &str) -> Vec<&str> {
        let found = self.0.iter().find(|one| one.name.as_str() == name);
        match found.map(SettingDeclaration::shape) {
            Some(Shape::Group(group)) => {
                let fields = group.fields.iter();
                fields.map(|field| field.name.as_str()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The values that a file gives, and what is wrong with the others.
    #[must_use]
    pub fn read(&self, given: &[(&str, Written<'_>)]) -> (FileValues, Vec<SettingProblem>) {
        let mut problems = Vec::new();
        let mut values = FileValues::default();
        for (name, written) in given {
            match self.0.iter().find(|one| one.name.as_str() == *name) {
                None => problems.push(SettingProblem::of(name, Refusal::UnknownSetting)),
                Some(declaration) => match declaration.check(written) {
                    Ok(Some(value)) => values.keep(declaration.name.clone(), value),
                    Ok(None) => {}
                    Err(found) => problems.extend(found),
                },
            }
        }
        (values, problems)
    }
}
