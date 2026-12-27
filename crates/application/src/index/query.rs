//! Queries by custom fields: their conditions, how they are checked against a kind's
//! declarations, and what an item must hold to meet them (specs/013-custom-content-types
//! data-model.md, research R8, R10).
//!
//! The matching and the order defined here are the port's semantics: every index answers a
//! checked query as [`FieldQuery::matches`] and [`FieldQuery::compare`] say, over each item's
//! fields with its kind's defaults applied.

use std::cmp::Ordering;

use domain::content::{
    ContentKind, ContentType, FieldDeclaration, FieldName, FieldType, FieldValue, Fields,
};

use super::IndexError;

/// The most conditions a query may have (research R8).
pub const MAX_CONDITIONS: usize = 8;

/// A query of a kind's items by their fields: the conditions they must all meet, and the field
/// they are sorted by, if any; otherwise they come in the kind's order (data-model.md).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FieldQuery {
    /// The conditions, at most [`MAX_CONDITIONS`].
    pub conditions: Vec<Condition>,
    /// The field to sort by, and in which direction; ties stay in the kind's order.
    pub sort: Option<(FieldName, Direction)>,
}

/// A condition on one field.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Condition {
    /// The field.
    pub field: FieldName,
    /// What its value must be.
    pub test: Test,
}

/// What a field's value must be to meet a condition.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Test {
    /// Equal to this value; not for a list.
    Equals(FieldValue),
    /// A list holding this value.
    Contains(FieldValue),
    /// From `from` to `to`, both included; an end that is `None` is open. Not for a list.
    Between {
        /// The least value, if any.
        from: Option<FieldValue>,
        /// The greatest value, if any.
        to: Option<FieldValue>,
    },
}

/// The direction of a sort. Items without a value come last in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Least first.
    Ascending,
    /// Greatest first.
    Descending,
}

/// Why a query is refused before it reaches the index (research R10); each names the field.
#[derive(Debug, thiserror::Error)]
pub enum QueryError {
    /// More conditions than [`MAX_CONDITIONS`].
    #[error("a query may have at most {max} conditions")]
    TooManyConditions {
        /// The most allowed.
        max: usize,
    },
    /// A kind the site does not declare.
    #[error("`{kind}` is not a content type of this site")]
    UnknownKind {
        /// The kind's folder.
        kind: String,
    },
    /// A field the kind does not declare.
    #[error("{kind} have no field `{field}`")]
    UnknownField {
        /// The kind's folder.
        kind: String,
        /// The field.
        field: FieldName,
    },
    /// A field not declared queryable.
    #[error("the field `{field}` is not queryable: declare it with `queryable = true`")]
    NotQueryable {
        /// The field.
        field: FieldName,
    },
    /// A value its field cannot hold.
    #[error("the value given for `{field}` must be {expected}")]
    WrongValue {
        /// The field.
        field: FieldName,
        /// What it must be: its type, such as "a string", or for a choice "one of" its values.
        expected: String,
    },
    /// `contains` on a field that is not a list.
    #[error("the field `{field}` is not a list: ask for a value equal to it instead")]
    NotAList {
        /// The field.
        field: FieldName,
    },
    /// A range, an equality, or a sort on a list field.
    #[error("the field `{field}` is a list: ask for the items whose list contains a value")]
    IsAList {
        /// The field.
        field: FieldName,
    },
    /// A range on a field whose type has no order for ranges.
    #[error("the field `{field}` is of type `{}`, which has no ranges", field_type.as_str())]
    NoRange {
        /// The field.
        field: FieldName,
        /// Its type.
        field_type: FieldType,
    },
    /// The index could not answer.
    #[error(transparent)]
    Index(#[from] IndexError),
}

impl FieldQuery {
    /// Checks the query against `declared`, the kind it asks about (research R10).
    ///
    /// # Errors
    ///
    /// The first [`QueryError`] it meets: too many conditions, then each condition in order,
    /// then the sort.
    pub fn check(&self, declared: &ContentType) -> Result<(), QueryError> {
        if self.conditions.len() > MAX_CONDITIONS {
            return Err(QueryError::TooManyConditions {
                max: MAX_CONDITIONS,
            });
        }
        self.conditions
            .iter()
            .try_for_each(|condition| check_condition(declared, condition))?;
        self.sort.as_ref().map_or(Ok(()), |(name, _)| {
            queryable(declared, name).and_then(|field| not_a_list(field, name))
        })
    }

    /// Whether an item whose fields, its kind's defaults applied, are `fields` meets every
    /// condition. A field without a value meets none.
    #[must_use]
    pub fn matches(&self, fields: &Fields) -> bool {
        self.conditions.iter().all(|condition| {
            fields
                .get(&condition.field)
                .is_some_and(|value| condition.test.accepts(value))
        })
    }

    /// The order of two items by the sort field, from their fields with defaults applied:
    /// values in the sort's direction, then the items without one; `Equal` when the query has
    /// no sort, or for a tie, which the kind's order then breaks.
    #[must_use]
    pub fn compare(&self, a: &Fields, b: &Fields) -> Ordering {
        self.sort
            .as_ref()
            .map_or(Ordering::Equal, |(name, direction)| {
                match (a.get(name), b.get(name)) {
                    (Some(a), Some(b)) => match direction {
                        Direction::Ascending => order(a, b),
                        Direction::Descending => order(b, a),
                    },
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                }
            })
    }
}

impl Test {
    /// Whether `value`, an item's value of the field, meets the test. A value of another type
    /// than the test's meets none.
    #[must_use]
    pub fn accepts(&self, value: &FieldValue) -> bool {
        let at = |wanted: &FieldValue| same_type(value, wanted).then(|| order(value, wanted));
        match (self, value) {
            (Self::Contains(wanted), FieldValue::List(values)) => values
                .iter()
                .any(|held| same_type(held, wanted) && order(held, wanted).is_eq()),
            (Self::Contains(_), _) | (_, FieldValue::List(_)) => false,
            (Self::Equals(wanted), _) => at(wanted).is_some_and(Ordering::is_eq),
            (Self::Between { from, to }, _) => {
                from.as_ref()
                    .is_none_or(|from| at(from).is_some_and(Ordering::is_ge))
                    && to
                        .as_ref()
                        .is_none_or(|to| at(to).is_some_and(Ordering::is_le))
            }
        }
    }
}

/// The order of two values of one type in queries: the values' own order, except that dates
/// are compared by instant alone, as the index keys them (research R8).
#[must_use]
pub fn order(a: &FieldValue, b: &FieldValue) -> Ordering {
    match (a, b) {
        (FieldValue::Date(a), FieldValue::Date(b)) => a.instant().cmp(&b.instant()),
        _ => a.cmp(b),
    }
}

/// `value` as bytes whose order is the order of queries, for an index to key its values by
/// (research R8): for two single values of one type, `sort_bytes(a).cmp(&sort_bytes(b))` is
/// [`order`]`(a, b)`. Values of different types order by type, as values do; a list orders by
/// its values in turn, a shorter one first. No value's bytes start with another's, so bytes
/// after them never change their order.
///
/// ```
/// use application::index::sort_bytes;
/// use domain::content::FieldValue;
///
/// assert!(sort_bytes(&FieldValue::Integer(-2)) < sort_bytes(&FieldValue::Integer(1)));
/// ```
#[must_use]
pub fn sort_bytes(value: &FieldValue) -> Vec<u8> {
    let mut bytes = Vec::new();
    push_sort_bytes(&mut bytes, value);
    bytes
}

/// Appends [`sort_bytes`] of `value` to `bytes`: a tag, its type's position, then the value.
fn push_sort_bytes(bytes: &mut Vec<u8>, value: &FieldValue) {
    // Text that cannot hold a NUL, ended by one, so a shorter text orders first.
    let text = |bytes: &mut Vec<u8>, tag: u8, text: &str| {
        bytes.push(tag);
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
    };
    match value {
        FieldValue::Text(value) => text(bytes, 1, value.as_str()),
        FieldValue::LongText(value) => text(bytes, 2, value.as_str()),
        FieldValue::Integer(value) => {
            bytes.push(3);
            bytes.extend_from_slice(&(value.cast_unsigned() ^ (1 << 63)).to_be_bytes());
        }
        FieldValue::Decimal(value) => {
            // Every bit flipped for a negative number, only the sign bit otherwise: the order of
            // `f64::total_cmp`, which numbers use.
            let bits = value.get().to_bits();
            let mask = (bits.cast_signed() >> 63).cast_unsigned() | (1 << 63);
            bytes.push(4);
            bytes.extend_from_slice(&(bits ^ mask).to_be_bytes());
        }
        FieldValue::Boolean(value) => bytes.extend_from_slice(&[5, u8::from(*value)]),
        FieldValue::Date(date) => {
            let nanoseconds = date.instant().as_nanosecond().cast_unsigned() ^ (1 << 127);
            bytes.push(6);
            bytes.extend_from_slice(&nanoseconds.to_be_bytes());
        }
        FieldValue::Choice(value) => text(bytes, 7, value),
        FieldValue::Address(value) => text(bytes, 8, value),
        FieldValue::Media(media) => text(bytes, 9, &media.reference().to_string()),
        FieldValue::Reference(id) => {
            bytes.push(10);
            match id.kind() {
                ContentKind::Post => bytes.push(0),
                ContentKind::Page => bytes.push(1),
                ContentKind::Custom(slug) => text(bytes, 2, slug.as_str()),
            }
            bytes.extend_from_slice(id.path().as_str().as_bytes());
            bytes.push(0);
        }
        FieldValue::List(values) => {
            bytes.push(11);
            for value in values {
                push_sort_bytes(bytes, value);
            }
            bytes.push(0);
        }
    }
}

/// Whether `a` and `b` are single values of one type.
fn same_type(a: &FieldValue, b: &FieldValue) -> bool {
    a.field_type().is_some() && a.field_type() == b.field_type()
}

/// The queryable field `name` of `declared`.
fn queryable<'a>(
    declared: &'a ContentType,
    name: &FieldName,
) -> Result<&'a FieldDeclaration, QueryError> {
    let field = declared
        .field(name)
        .ok_or_else(|| QueryError::UnknownField {
            kind: declared.kind().folder().to_owned(),
            field: name.clone(),
        })?;
    if field.options().queryable {
        Ok(field)
    } else {
        Err(QueryError::NotQueryable {
            field: name.clone(),
        })
    }
}

/// Refuses `field`, named `name`, if it is a list.
fn not_a_list(field: &FieldDeclaration, name: &FieldName) -> Result<(), QueryError> {
    if field.options().list {
        Err(QueryError::IsAList {
            field: name.clone(),
        })
    } else {
        Ok(())
    }
}

/// Checks one condition against `declared`.
fn check_condition(declared: &ContentType, condition: &Condition) -> Result<(), QueryError> {
    let name = &condition.field;
    let field = queryable(declared, name)?;
    match &condition.test {
        Test::Contains(value) if field.options().list => fits(field, value),
        Test::Contains(_) => Err(QueryError::NotAList {
            field: name.clone(),
        }),
        Test::Equals(value) => not_a_list(field, name).and_then(|()| fits(field, value)),
        Test::Between { from, to } => {
            not_a_list(field, name)?;
            let field_type = field.field_type();
            if !(field_type.has_range() || field_type == FieldType::Text) {
                return Err(QueryError::NoRange {
                    field: name.clone(),
                    field_type,
                });
            }
            from.iter()
                .chain(to)
                .try_for_each(|value| fits(field, value))
        }
    }
}

/// Refuses `value` unless it is a single value `field` could hold: of its type, and for a
/// choice one of its values.
fn fits(field: &FieldDeclaration, value: &FieldValue) -> Result<(), QueryError> {
    let field_type = field.field_type();
    let values = &field.options().rules.values;
    let fits = match value {
        FieldValue::Choice(text) => values.contains(text),
        _ => value.field_type() == Some(field_type),
    };
    if fits {
        Ok(())
    } else {
        let expected = match field_type {
            FieldType::Choice => {
                let quoted: Vec<String> = values.iter().map(|v| format!("`{v}`")).collect();
                format!("one of {}", quoted.join(", "))
            }
            _ => field_type.expected().to_owned(),
        };
        Err(QueryError::WrongValue {
            field: field.name().clone(),
            expected,
        })
    }
}
