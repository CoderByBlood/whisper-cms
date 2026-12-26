//! The components that a plugin declares.

use std::collections::BTreeSet;

use super::form::{Form, FormProblem};
use super::name::{ComponentName, ComponentTag};
use super::value::{ComponentValue, ValueFault, ValueProblem, Values};
use crate::configuration::InvalidValue;
use crate::extension::ShownText;
use crate::extension::starter::quoted;

/// Why a component cannot be declared so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// Its values are too many, or two have one name.
    Invalid(InvalidValue),
    /// Everything that is wrong with its form.
    Form(Vec<FormProblem>),
}

/// A component as a plugin declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Component {
    name: ComponentName,
    description: ShownText,
    values: Vec<ComponentValue>,
    inside: bool,
    inline: bool,
    form: Form,
}

impl Component {
    /// The most values that a component can have.
    pub const MAX_VALUES: usize = 32;

    /// The component `name`, which has an `inside` or not, and stands in a sentence or not. `form` is its plain
    /// form as written.
    ///
    /// ```
    /// use domain::component::{Component, ComponentName, ComponentTag, Unfit};
    /// use domain::extension::ShownText;
    ///
    /// # let fits = |error| format!("{error}");
    /// let name = ComponentName::new("key").map_err(fits)?;
    /// let about = ShownText::new("A key", ShownText::DESCRIPTION).map_err(fits)?;
    /// let key = Component::new(name, about, Vec::new(), (true, true), "<kbd>{{ inside }}</kbd>");
    /// let key = key.map_err(|unfit| format!("{unfit:?}"))?;
    /// let tag = ComponentTag::parse("acme-shop-key").ok_or("no tag")?;
    /// assert_eq!(key.example(&tag), "<acme-shop-key>text</acme-shop-key>");
    /// # Ok::<(), String>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] and [`InvalidValue::Duplicate`] for the values, and the problems of
    /// [`Form::parse`].
    pub fn new(
        name: ComponentName,
        description: ShownText,
        values: Vec<ComponentValue>,
        (inside, inline): (bool, bool),
        form: &str,
    ) -> Result<Self, Unfit> {
        let names: BTreeSet<_> = values.iter().map(ComponentValue::name).collect();
        if values.len() > Self::MAX_VALUES {
            let max = Self::MAX_VALUES;
            return Err(Unfit::Invalid(InvalidValue::TooMany { max }));
        } else if names.len() < values.len() {
            return Err(Unfit::Invalid(InvalidValue::Duplicate));
        }
        let form = Form::parse(form, &values, inside, inline).map_err(Unfit::Form)?;
        Ok(Self {
            name,
            description,
            values,
            inside,
            inline,
            form,
        })
    }

    /// Its name in its plugin.
    #[must_use]
    pub const fn name(&self) -> &ComponentName {
        &self.name
    }

    /// What it is, for authors.
    #[must_use]
    pub const fn description(&self) -> &ShownText {
        &self.description
    }

    /// Its values, in the order of the declaration.
    #[must_use]
    pub fn values(&self) -> &[ComponentValue] {
        &self.values
    }

    /// Whether something stands between its tags.
    #[must_use]
    pub const fn has_inside(&self) -> bool {
        self.inside
    }

    /// Whether it stands in a sentence. Any other stands on its own.
    #[must_use]
    pub const fn is_inline(&self) -> bool {
        self.inline
    }

    /// How it is shown where no theme shows it in another way.
    #[must_use]
    pub const fn form(&self) -> &Form {
        &self.form
    }

    /// The values that `attributes` give, each a name in any case and its text, with the defaults of those that
    /// are not there. Whether an address leads somewhere is not checked here. Pure.
    ///
    /// # Errors
    ///
    /// Every [`ValueProblem`]: those of unknown names first, then by the order of the declaration.
    pub fn read(&self, attributes: &[(String, String)]) -> Result<Values, Vec<ValueProblem>> {
        let is =
            |value: &ComponentValue, name: &str| name.eq_ignore_ascii_case(value.name().as_str());
        let known = |name: &str| self.values.iter().any(|value| is(value, name));
        let unknown = attributes.iter().filter(|(name, _)| !known(name));
        let mut problems: Vec<_> = unknown
            .map(|(name, _)| ValueProblem {
                name: name.clone(),
                fault: ValueFault::Unknown,
            })
            .collect();
        let mut values = Values::new();
        for value in &self.values {
            let name = value.name().as_str();
            let mut given = attributes.iter().filter(|(written, _)| is(value, written));
            let read = match (given.next(), given.next()) {
                (Some(_), Some(_)) => Err(ValueFault::Twice),
                (Some((_, text)), None) => value.read(text).map(Some),
                (None, _) if value.about().required => Err(ValueFault::Missing),
                (None, _) => Ok(value.default()),
            };
            match read {
                Ok(read) => values.extend(read.map(|read| (name.to_owned(), read))),
                Err(fault) => problems.push(ValueProblem {
                    name: name.to_owned(),
                    fault,
                }),
            }
        }
        if problems.is_empty() {
            Ok(values)
        } else {
            Err(problems)
        }
    }

    /// A use of it by `tag` that fits the declaration, with the values that it needs.
    #[must_use]
    pub fn example(&self, tag: &ComponentTag) -> String {
        let needed = self.values.iter().filter(|value| value.about().required);
        let needed: String = needed
            .flat_map(|value| [" ".to_owned(), value.example()])
            .collect();
        match (self.inside, self.inline) {
            (false, _) => format!("<{tag}{needed} />"),
            (true, false) => format!("<{tag}{needed}>\n\nText\n\n</{tag}>"),
            (true, true) => format!("<{tag}{needed}>text</{tag}>"),
        }
    }

    /// The tables of the declaration, in the TOML of a manifest. Reading them gives the same component.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let path = format!("components.{}", self.name);
        let flag = |name: &str, is: bool| is.then(|| format!("{name} = true\n"));
        let flags = [flag("inside", self.inside), flag("inline", self.inline)];
        let description = quoted(self.description.as_str());
        let head = format!("\n[{path}]\ndescription = {description}\n");
        let form = format!("form = {}\n", lines(self.form.as_str()));
        let values = self.values.iter().map(|value| value.to_toml(&path));
        std::iter::once(head)
            .chain(flags.into_iter().flatten())
            .chain([form])
            .chain(values)
            .collect()
    }
}

/// `text`, which may have several lines, in TOML: as it is written where that can be, for people read it.
fn lines(text: &str) -> String {
    let as_written = !text.contains("'''") && !text.contains('\r') && !text.ends_with('\'');
    if text.contains('\n') && as_written {
        format!("'''\n{text}'''")
    } else {
        quoted(text)
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    }
}

/// The components that a plugin declares, in the order of their names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfferedComponents(Vec<Component>);

impl OfferedComponents {
    /// The most components that a plugin can have.
    pub const MAX: usize = 32;

    /// The components `all`, in any order.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`], and [`InvalidValue::Duplicate`] for two of one name.
    pub fn new(mut all: Vec<Component>) -> Result<Self, InvalidValue> {
        all.sort_by(|one, other| one.name.cmp(&other.name));
        let names: BTreeSet<_> = all.iter().map(Component::name).collect();
        if all.len() > Self::MAX {
            Err(InvalidValue::TooMany { max: Self::MAX })
        } else if names.len() < all.len() {
            Err(InvalidValue::Duplicate)
        } else {
            Ok(Self(all))
        }
    }

    /// Every component.
    #[must_use]
    pub fn all(&self) -> &[Component] {
        &self.0
    }

    /// Whether there is none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
