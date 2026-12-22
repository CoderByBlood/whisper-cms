//! What a handler asks the host for (specs/025-theme-runtime contracts/host-interface.md).

use domain::address::{RequestPath, Resolution, Target};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentType, Decimal, FieldText, FieldType, FieldValue, TermId, TermPath,
    WrittenDate,
};
use domain::template::Value;
use domain::theme::{
    AssetAddresses, Lookup, LookupCondition, LookupItems, LookupLimits, LookupProblem, LookupTest,
    LookupValue, Selection, SitePath, to_json,
};

use super::facts::Listed;
use crate::extensions::{LookupRefusal, Surroundings};
use crate::index::{Condition, ContentIndex, Direction, FieldQuery, IndexError, QueryError, Test};
use crate::markup::ContentMarkup;
use crate::serving::{AnswerError, RenderedItems, SiteView};
use crate::telemetry::catalogue::THEME_LOOKUPS;
use crate::telemetry::{Label, Metrics};

/// What answers the lookups of one call, all at the same moment.
pub(super) struct Asking<'a, I, K, P, M> {
    view: &'a SiteView<'a, I, K, P, M>,
    assets: &'a AssetAddresses,
    /// What each lookup gave, if anything.
    pub(super) lookups: Vec<Option<Value>>,
    /// The last of them, as JSON.
    json: String,
    /// The bytes that all of them have, bodies included.
    spent: usize,
    /// Why the site could not be read. The answer is then of no use.
    pub(super) failed: Option<AnswerError>,
}

/// Why a lookup gives nothing.
enum Stop {
    /// It is refused.
    Refused(LookupRefusal),
    /// The site cannot be read.
    Failed(AnswerError),
}

impl From<AnswerError> for Stop {
    fn from(error: AnswerError) -> Self {
        Self::Failed(error)
    }
}

impl From<IndexError> for Stop {
    fn from(error: IndexError) -> Self {
        Self::Failed(error.into())
    }
}

/// The refusal of the conditions or the order of a lookup.
const FIELDS: Stop = Stop::Refused(LookupRefusal::Bad(LookupProblem::Field {
    field: "fields",
    expected: "conditions on fields of the type that are declared queryable, each with a value and a \
               test that the field can have",
}));

impl<I, K, P, M> Surroundings for Asking<'_, I, K, P, M>
where
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    fn find(&mut self, lookup: &[u8]) -> Result<&str, LookupRefusal> {
        let (outcome, result) = match self.look_up(lookup) {
            Ok(found) => {
                let name = format!("lookup.{}", self.lookups.len() + 1);
                self.json = found
                    .as_ref()
                    .map_or_else(|| "null".to_owned(), |value| to_json(value, &name));
                self.spent += self.json.len();
                let outcome = if found.is_some() { "found" } else { "nothing" };
                self.lookups.push(found);
                (outcome, Ok(()))
            }
            Err(Stop::Refused(refusal)) => ("refused", Err(refusal)),
            Err(Stop::Failed(error)) => {
                self.failed = Some(error);
                "null".clone_into(&mut self.json);
                ("failed", Ok(()))
            }
        };
        let labels = [Label::new("outcome", outcome)];
        self.view.metrics.add(&THEME_LOOKUPS, 1, &labels);
        result.map(|()| self.json.as_str())
    }

    fn asset(&self, name: &str) -> Option<&str> {
        self.assets.get(name)
    }
}

impl<'a, I, K, P, M> Asking<'a, I, K, P, M>
where
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    /// Nothing was asked yet.
    pub(super) const fn new(
        view: &'a SiteView<'a, I, K, P, M>,
        assets: &'a AssetAddresses,
    ) -> Self {
        Self {
            view,
            assets,
            lookups: Vec::new(),
            json: String::new(),
            spent: 0,
            failed: None,
        }
    }

    /// What `lookup` finds.
    fn look_up(&mut self, lookup: &[u8]) -> Result<Option<Value>, Stop> {
        let lookup =
            Lookup::parse(lookup).map_err(|problem| Stop::Refused(LookupRefusal::Bad(problem)))?;
        self.enough(self.lookups.len() >= LookupLimits::LOOKUPS)?;
        match lookup {
            Lookup::Item { address, body } => self.item_at(&address, body),
            Lookup::Items(items) => self.items(&items),
        }
    }

    /// Refuses more when the call has had enough, or `more` says so.
    fn enough(&self, more: bool) -> Result<(), Stop> {
        if more || self.spent > LookupLimits::BODY_BYTES {
            Err(Stop::Refused(LookupRefusal::Enough))
        } else {
            Ok(())
        }
    }

    /// The item that visitors find at `address`, also when they are redirected to it.
    fn item_at(&mut self, address: &SitePath, body: bool) -> Result<Option<Value>, Stop> {
        let Ok(request) = RequestPath::parse(address.as_str(), self.view.site.base_address())
        else {
            return Ok(None);
        };
        let target = match self.view.visitors().resolve(&request)? {
            Resolution::Found { target, .. } => Some(target),
            Resolution::Redirect { target, .. } => target,
            Resolution::NotFound => None,
        };
        let Some(Target::Item(id)) = target.map(|paged| paged.target) else {
            return Ok(None);
        };
        self.given(&[id], body)
            .map(|items| items.into_iter().next())
    }

    /// The items `ids` that visitors see, with their bodies if asked.
    fn given(
        &mut self,
        ids: &[domain::content::ContentId],
        bodies: bool,
    ) -> Result<Vec<Value>, Stop> {
        let view = self.view;
        let seen = ids
            .iter()
            .filter_map(|id| view.visitors().item(id).transpose());
        seen.map(|item| {
            let (value, size) = view.item(&item?, bodies)?;
            self.spent += size;
            self.enough(false).map(|()| value)
        })
        .collect()
    }

    /// The listing that `asked` asks for; nothing for a type or a term that visitors do not know.
    fn items(&mut self, asked: &LookupItems) -> Result<Option<Value>, Stop> {
        let build = self.view.index.build();
        let Some(declared) = build.types.get(asked.kind) else {
            return Ok(None);
        };
        let size = asked.size(build.permalinks.per_page.get());
        let kind = asked.kind;
        let target = match &asked.selection {
            Selection::All => Target::Listing(kind),
            Selection::Author(name) => Target::Author {
                kind,
                name: name.clone(),
            },
            Selection::Date(date) => Target::Date { kind, date: *date },
            Selection::Term { taxonomy, term } => {
                let path = TermPath::new(term).ok();
                let target = path.map(|path| Target::Term(TermId::new(taxonomy.clone(), path)));
                // A term that only hidden items hold is like one that there is not.
                let shown = target
                    .as_ref()
                    .map(|one| self.view.visitors().address_of(one));
                match (target, shown.transpose()?.flatten()) {
                    (Some(target), Some(_)) => target,
                    _ => return Ok(None),
                }
            }
            Selection::Fields { conditions, order } => {
                let query = query(declared, &build.zone, conditions, order.as_ref());
                let query = query.ok_or(FIELDS)?;
                let offset = asked.page.offset(size);
                let window = |offset, limit| {
                    let found = self.view.visitors().query(kind, &query, offset, limit);
                    found.map_err(|error| match error {
                        QueryError::Index(error) => error.into(),
                        _ => FIELDS,
                    })
                };
                let total = u64::try_from(window(0, u64::MAX)?.len()).unwrap_or(u64::MAX);
                let listed = Listed {
                    items: window(offset, u64::from(size))?,
                    total,
                    pages: total.div_ceil(u64::from(size.max(1))),
                };
                return self.listing(asked, &listed);
            }
        };
        let listed = self.view.listed(&target, &[kind], asked.page, size)?;
        self.listing(asked, &listed)
    }

    /// `listed` as a value.
    fn listing(&mut self, asked: &LookupItems, listed: &Listed) -> Result<Option<Value>, Stop> {
        let items = self.given(&listed.items, asked.bodies)?;
        let values = listed.values(asked.page, items);
        let there = values
            .into_iter()
            .filter_map(|(name, value)| value.map(|value| (name, value)));
        let name = asked.kind.name();
        Ok(Some(Value::fields(
            there.chain([("type", Value::text(name))]),
        )))
    }
}

/// The query for `conditions` in `order`, if each value is one that its field can have.
fn query(
    declared: &ContentType,
    zone: &TimeZoneName,
    conditions: &[LookupCondition],
    order: Option<&(domain::content::FieldName, bool)>,
) -> Option<FieldQuery> {
    let conditions = conditions
        .iter()
        .map(|condition| {
            let field = declared.field(&condition.field)?;
            let value = value(field.field_type(), &condition.value, zone)?;
            let test = match condition.test {
                LookupTest::Equal => Test::Equals(value),
                LookupTest::Contains => Test::Contains(value),
                LookupTest::AtLeast => Test::Between {
                    from: Some(value),
                    to: None,
                },
                LookupTest::AtMost => Test::Between {
                    from: None,
                    to: Some(value),
                },
            };
            Some(Condition {
                field: condition.field.clone(),
                test,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let sort = order.map(|(field, ascending)| {
        let direction = if *ascending {
            Direction::Ascending
        } else {
            Direction::Descending
        };
        (field.clone(), direction)
    });
    Some(FieldQuery { conditions, sort })
}

/// `given` as a value of a field of type `wanted`.
fn value(wanted: FieldType, given: &LookupValue, zone: &TimeZoneName) -> Option<FieldValue> {
    match (wanted, given) {
        (FieldType::Text, LookupValue::Text(text)) => {
            FieldText::new(text).ok().map(FieldValue::Text)
        }
        (FieldType::Choice, LookupValue::Text(text)) => Some(FieldValue::Choice(text.clone())),
        (FieldType::Date, LookupValue::Text(text)) => WrittenDate::parse(text)
            .and_then(|written| ContentDate::new(written, zone))
            .ok()
            .map(FieldValue::Date),
        (FieldType::Integer, LookupValue::Integer(number)) => Some(FieldValue::Integer(*number)),
        (FieldType::Decimal, LookupValue::Integer(number)) => {
            number.to_string().parse().ok().and_then(decimal)
        }
        (FieldType::Decimal, LookupValue::Decimal(number)) => decimal(number.get()),
        (FieldType::Boolean, LookupValue::Bool(truth)) => Some(FieldValue::Boolean(*truth)),
        _ => None,
    }
}

/// `number` as a value of a field.
fn decimal(number: f64) -> Option<FieldValue> {
    Decimal::new(number).ok().map(FieldValue::Decimal)
}
