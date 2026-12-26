//! Shows a form with values.

use std::borrow::Cow;

use super::check::is_void;
use super::{Condition, Form, Node, Text};
use crate::component::Values;
use crate::configuration::TimeZoneName;
use crate::content::ContentDate;
use crate::template::Value;

/// A piece of HTML. It is no text that is read again, so nothing in a value can be a tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    /// A start tag with its attributes; `br`, `col`, `hr`, `img`, `input`, and `wbr` have no end tag.
    Open(&'a str, Vec<(&'a str, Cow<'a, str>)>),
    /// An end tag.
    Close(&'a str),
    /// Text, not escaped.
    Text(Cow<'a, str>),
    /// The place of what stands between the tags of the component.
    Inside,
}

impl Form {
    /// The form with `values`, which [`Component::read`](crate::component::Component::read) gives; dates are shown
    /// in `zone`. Pure and total: every element is closed in order, the inside is there once if the component has
    /// one, and values are only in texts and in the values of attributes.
    ///
    /// ```
    /// use domain::component::{Form, Piece, Values};
    /// use domain::configuration::TimeZoneName;
    ///
    /// let form = Form::parse("<div>{{ inside }}</div>", &[], true, false).unwrap();
    /// let values = Values::new();
    /// let shown = form.show(&values, &TimeZoneName::utc());
    /// assert_eq!(shown, [Piece::Open("div", vec![]), Piece::Inside, Piece::Close("div")]);
    /// ```
    #[must_use]
    pub fn show<'a>(&'a self, values: &'a Values, zone: &TimeZoneName) -> Vec<Piece<'a>> {
        let mut shown = Vec::new();
        Shower { values, zone }.nodes(&self.nodes, &mut shown);
        shown
    }
}

/// What a form is shown with.
struct Shower<'a, 'z> {
    values: &'a Values,
    zone: &'z TimeZoneName,
}

impl<'a> Shower<'a, '_> {
    fn nodes(&self, nodes: &'a [Node], shown: &mut Vec<Piece<'a>>) {
        for node in nodes {
            match node {
                Node::Text(text) => shown.push(Piece::Text(self.text(text))),
                Node::Inside => shown.push(Piece::Inside),
                Node::Choice(ways) => {
                    let holds = |condition: &Option<Condition>| {
                        condition.as_ref().is_none_or(|one| self.holds(one))
                    };
                    let way = ways.iter().find(|(condition, _)| holds(condition));
                    if let Some((_, nodes)) = way {
                        self.nodes(nodes, shown);
                    }
                }
                Node::Element {
                    name,
                    attributes,
                    within,
                } => self.element(name, attributes, within, shown),
            }
        }
    }

    /// An element. As in a body, a link that leads nowhere shows what is in it, and an image its text.
    fn element(
        &self,
        name: &'a str,
        attributes: &'a [(String, Vec<Text>)],
        within: &'a [Node],
        shown: &mut Vec<Piece<'a>>,
    ) {
        let there: Vec<_> = { attributes.iter() }
            .filter_map(|(name, value)| Some((name.as_str(), self.attribute(value)?)))
            .collect();
        let lacks = |wanted: &str| {
            attributes.iter().any(|(name, _)| name == wanted)
                && there.iter().all(|(name, _)| *name != wanted)
        };
        if name == "img" && lacks("src") {
            let alternative = there.into_iter().find(|(name, _)| *name == "alt");
            shown.extend(alternative.map(|(_, text)| Piece::Text(text)));
        } else if name == "a" && lacks("href") {
            self.nodes(within, shown);
        } else {
            shown.push(Piece::Open(name, there));
            self.nodes(within, shown);
            shown.extend((!is_void(name)).then_some(Piece::Close(name)));
        }
    }

    /// The value of an attribute; `None` if its only part is a value that is missing or `false`.
    fn attribute(&self, value: &'a [Text]) -> Option<Cow<'a, str>> {
        match value {
            [Text::Value(name, None)] => match self.values.get(name)? {
                Value::Bool(is) => is.then_some(Cow::Borrowed("")),
                other => Some(plain(other)),
            },
            [one] => Some(self.text(one)),
            parts => {
                let parts: String = parts.iter().map(|part| self.text(part)).collect();
                Some(Cow::Owned(parts))
            }
        }
    }

    /// The text of `part`; none for a value that is missing.
    fn text(&self, part: &'a Text) -> Cow<'a, str> {
        match part {
            Text::Written(text) => Cow::Borrowed(text),
            Text::Value(name, codes) => {
                let value = self.values.get(name);
                let shown = value.map(|value| match codes {
                    None => plain(value),
                    Some(codes) => Cow::Owned(self.date(value, codes)),
                });
                shown.unwrap_or_default()
            }
        }
    }

    /// The date `value` with `codes`; nothing for what is no date.
    fn date(&self, value: &Value, codes: &str) -> String {
        let date = value
            .written()
            .and_then(|text| ContentDate::parse(text).ok());
        let shown = date.and_then(|date| {
            let local = date.instant().to_zoned_datetime(self.zone.zone());
            jiff::fmt::strtime::format(codes, &local).ok()
        });
        shown.unwrap_or_default()
    }

    fn holds(&self, condition: &Condition) -> bool {
        let value = self.values.get(&condition.name);
        match &condition.compared {
            None => value.is_some_and(|value| *value != Value::Bool(false)),
            Some((text, is)) => (value.and_then(Value::written) == Some(text.as_str())) == *is,
        }
    }
}

/// `value` as text. Only a text or a number can be in a form as such.
fn plain(value: &Value) -> Cow<'_, str> {
    match value {
        Value::Text(text) => Cow::Borrowed(text),
        Value::Integer(number) => Cow::Owned(number.to_string()),
        Value::Decimal(number) => Cow::Owned(number.get().to_string()),
        _ => Cow::Borrowed(""),
    }
}
