//! `Visitors::query`, `QueryError`, and what a query matches (specs/013-custom-content-types
//! research R8, R10; US4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{
    Condition, ContentIndex, Direction, FieldQuery, INDEX_SCHEMA_VERSION, IndexBuild, IndexStore,
    IndexedItem, MAX_CONDITIONS, QueryError, Test, order,
};
use application::visibility::Visitors;
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, Decimal, FieldName, FieldText,
    FieldValue, Fields, Post, TypeSlug, VisibleFrom, WrittenDate,
};
use domain::repository::CommitId;
use jiff::Timestamp;
use testkit::content::{SAMPLE_ZONE, sample_field_items, sample_field_types};
use testkit::fakes::{FakeIndex, FakeIndexStore};

use crate::index_snapshot::{Failing, Fails, failure};

fn recipes() -> ContentKind {
    ContentKind::Custom(TypeSlug::new("recipes").unwrap())
}

fn name(text: &str) -> FieldName {
    FieldName::new(text).unwrap()
}

fn text(value: &str) -> FieldValue {
    FieldValue::Text(FieldText::new(value).unwrap())
}

fn choice(value: &str) -> FieldValue {
    FieldValue::Choice(value.to_owned())
}

fn date(text: &str) -> FieldValue {
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    FieldValue::Date(ContentDate::new(WrittenDate::parse(text).unwrap(), &zone).unwrap())
}

fn instant(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// A recipe at `path`, visible from `visible`, with `fields`.
fn recipe(path: &str, visible: VisibleFrom, fields: Vec<(&str, FieldValue)>) -> IndexedItem {
    let template = sample_field_items()
        .into_iter()
        .find(|item| item.kind() == recipes())
        .unwrap();
    let post = Post::new(
        recipes(),
        ContentPath::new(path).unwrap(),
        template.details().clone(),
        false,
    )
    .unwrap();
    let fields: Fields = fields
        .into_iter()
        .map(|(field, value)| (name(field), value))
        .collect();
    IndexedItem {
        visible_from: visible,
        ..IndexedItem::new(ContentItem::Post(post).with_fields(fields), String::new())
    }
}

fn build() -> IndexBuild {
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([9; 20]),
        zone: TimeZoneName::parse(SAMPLE_ZONE).unwrap(),
        posts: 0,
        pages: 0,
        taxonomies: testkit::content::sample_taxonomies(),
        types: sample_field_types(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    }
}

fn index(items: &[IndexedItem]) -> FakeIndex {
    FakeIndexStore::default()
        .with_index(build(), items)
        .open()
        .unwrap()
}

/// Five recipes: `thai` with 2 servings and rice; one without a cuisine, so `thai` by default,
/// with 4; a hidden `french` with 2; a `french` visible only later; and a `french` with 8.
fn kitchen() -> Vec<IndexedItem> {
    let from = |at: &str| VisibleFrom::From(instant(at));
    let rice = FieldValue::List(vec![text("rice"), text("salt")]);
    vec![
        recipe(
            "curry",
            from("2026-03-01T00:00:00Z"),
            vec![
                ("cuisine", choice("thai")),
                ("servings", FieldValue::Integer(2)),
                ("ingredients", rice),
                ("cooked_on", date("2026-02-01")),
            ],
        ),
        recipe(
            "noodles",
            from("2026-02-01T00:00:00Z"),
            vec![("servings", FieldValue::Integer(4))],
        ),
        recipe(
            "secret",
            VisibleFrom::Never,
            vec![
                ("cuisine", choice("french")),
                ("servings", FieldValue::Integer(2)),
            ],
        ),
        recipe(
            "later",
            from("2027-01-01T00:00:00Z"),
            vec![("cuisine", choice("french"))],
        ),
        recipe(
            "stew",
            from("2026-01-01T00:00:00Z"),
            vec![
                ("cuisine", choice("french")),
                ("servings", FieldValue::Integer(8)),
                ("vegan", FieldValue::Boolean(false)),
            ],
        ),
    ]
}

fn moment() -> Timestamp {
    instant("2026-06-01T00:00:00Z")
}

fn paths(ids: &[ContentId]) -> Vec<&str> {
    ids.iter().map(|id| id.path().as_str()).collect()
}

fn on(field: &str, test: Test) -> Condition {
    Condition {
        field: name(field),
        test,
    }
}

fn filter(conditions: Vec<Condition>) -> FieldQuery {
    FieldQuery {
        conditions,
        sort: None,
    }
}

fn sorted(field: &str, direction: Direction) -> FieldQuery {
    FieldQuery {
        conditions: Vec::new(),
        sort: Some((name(field), direction)),
    }
}

#[test]
fn a_checked_query_gives_the_visible_items_that_meet_it_in_the_kind_s_order() {
    let index = index(&kitchen());
    let visitors = Visitors::new(&index, moment());
    let ask = |query: &FieldQuery| visitors.query(recipes(), query, 0, u64::MAX).unwrap();
    // A default counts as the item's value; hidden and later items are never answered.
    let thai = filter(vec![on("cuisine", Test::Equals(choice("thai")))]);
    assert_eq!(paths(&ask(&thai)), ["curry", "noodles"]);
    let french = filter(vec![on("cuisine", Test::Equals(choice("french")))]);
    assert_eq!(paths(&ask(&french)), ["stew"]);
    let rice = filter(vec![on("ingredients", Test::Contains(text("rice")))]);
    assert_eq!(paths(&ask(&rice)), ["curry"]);
    let between = |from: Option<i64>, to: Option<i64>| {
        filter(vec![on(
            "servings",
            Test::Between {
                from: from.map(FieldValue::Integer),
                to: to.map(FieldValue::Integer),
            },
        )])
    };
    assert_eq!(
        paths(&ask(&between(Some(2), Some(4)))),
        ["curry", "noodles"]
    );
    assert_eq!(paths(&ask(&between(Some(3), None))), ["noodles", "stew"]);
    assert_eq!(paths(&ask(&between(None, Some(2)))), ["curry"]);
    // Every condition at once.
    let both = filter(vec![
        on("cuisine", Test::Equals(choice("thai"))),
        on("servings", Test::Equals(FieldValue::Integer(4))),
    ]);
    assert_eq!(paths(&ask(&both)), ["noodles"]);
    // Sorted both ways, the item without a value last either way.
    let up = sorted("servings", Direction::Ascending);
    assert_eq!(paths(&ask(&up)), ["curry", "noodles", "stew"]);
    let down = sorted("servings", Direction::Descending);
    assert_eq!(paths(&ask(&down)), ["stew", "noodles", "curry"]);
    let by_vegan = sorted("vegan", Direction::Descending);
    assert_eq!(paths(&ask(&by_vegan)), ["stew", "curry", "noodles"]);
    // Later, the later recipe is answered too.
    let later = Visitors::new(&index, instant("2027-06-01T00:00:00Z"));
    assert_eq!(
        paths(&later.query(recipes(), &french, 0, u64::MAX).unwrap()),
        ["later", "stew"]
    );
    // Exactly the index's answer, window by window.
    for query in [thai, french, up, down, FieldQuery::default()] {
        for (offset, limit) in [(0, 1), (1, 1), (1, 2), (3, 5), (0, 0)] {
            assert_eq!(
                visitors.query(recipes(), &query, offset, limit).unwrap(),
                index
                    .query(moment(), recipes(), &query, offset, limit)
                    .unwrap()
            );
        }
    }
}

/// The refusal of `query` of `kind` by an index that would fail any query it is asked.
fn refused(kind: ContentKind, query: &FieldQuery) -> QueryError {
    let failing = Failing {
        index: index(&kitchen()),
        fails: Fails::Query,
    };
    Visitors::new(&failing, moment())
        .query(kind, query, 0, 20)
        .unwrap_err()
}

/// Refused queries, each of its kind, with the message of its refusal, which names the field.
fn refusals() -> Vec<(ContentKind, FieldQuery, &'static str)> {
    vec![
        (
            recipes(),
            filter(vec![on("minutes", Test::Equals(FieldValue::Integer(1)))]),
            "recipes have no field `minutes`",
        ),
        (
            ContentKind::Post,
            filter(vec![on("subtitle", Test::Equals(text("Hi")))]),
            "the field `subtitle` is not queryable: declare it with `queryable = true`",
        ),
        (
            recipes(),
            sorted("notes", Direction::Ascending),
            "the field `notes` is not queryable: declare it with `queryable = true`",
        ),
        (
            recipes(),
            filter(vec![on("servings", Test::Equals(text("four")))]),
            "the value given for `servings` must be an integer",
        ),
        (
            recipes(),
            filter(vec![on("cuisine", Test::Equals(choice("mexican")))]),
            "the value given for `cuisine` must be one of `thai`, `french`",
        ),
        (
            recipes(),
            filter(vec![on("cuisine", Test::Equals(text("thai")))]),
            "the value given for `cuisine` must be one of `thai`, `french`",
        ),
        (
            recipes(),
            filter(vec![on(
                "ingredients",
                Test::Contains(FieldValue::Integer(1)),
            )]),
            "the value given for `ingredients` must be a string",
        ),
        (
            recipes(),
            filter(vec![on(
                "rating",
                Test::Between {
                    from: None,
                    to: Some(FieldValue::Integer(3)),
                },
            )]),
            "the value given for `rating` must be a number",
        ),
        (
            recipes(),
            filter(vec![on("servings", Test::Contains(FieldValue::Integer(1)))]),
            "the field `servings` is not a list: ask for a value equal to it instead",
        ),
        (
            recipes(),
            filter(vec![on("ingredients", Test::Equals(text("rice")))]),
            "the field `ingredients` is a list: ask for the items whose list contains a value",
        ),
        (
            recipes(),
            filter(vec![on(
                "ingredients",
                Test::Between {
                    from: None,
                    to: None,
                },
            )]),
            "the field `ingredients` is a list: ask for the items whose list contains a value",
        ),
        (
            recipes(),
            sorted("related", Direction::Descending),
            "the field `related` is a list: ask for the items whose list contains a value",
        ),
        (
            recipes(),
            filter(vec![on(
                "cuisine",
                Test::Between {
                    from: Some(choice("thai")),
                    to: None,
                },
            )]),
            "the field `cuisine` is of type `choice`, which has no ranges",
        ),
        (
            recipes(),
            filter(vec![on(
                "vegan",
                Test::Between {
                    from: None,
                    to: None,
                },
            )]),
            "the field `vegan` is of type `boolean`, which has no ranges",
        ),
    ]
}

#[test]
fn every_refused_query_names_its_field_and_never_reaches_the_index() {
    let many = filter(
        (0..=MAX_CONDITIONS)
            .map(|_| on("servings", Test::Equals(FieldValue::Integer(1))))
            .collect(),
    );
    let refusal = refused(recipes(), &many);
    assert!(matches!(refusal, QueryError::TooManyConditions { max: 8 }));
    assert_eq!(refusal.to_string(), "a query may have at most 8 conditions");
    let unknown_kind = ContentKind::Custom(TypeSlug::new("events").unwrap());
    let refusal = refused(unknown_kind, &FieldQuery::default());
    assert_eq!(
        refusal.to_string(),
        "`events` is not a content type of this site"
    );
    for (kind, query, message) in refusals() {
        assert_eq!(refused(kind, &query).to_string(), message);
    }
}

#[test]
fn a_query_it_accepts_reaches_the_index() {
    // A query it accepts reaches the index, whose failure it reports: at most 8 conditions, a
    // range of dates sorted by a choice, and a range of one-line text.
    let eight = filter(
        (0..MAX_CONDITIONS)
            .map(|_| on("servings", Test::Equals(FieldValue::Integer(1))))
            .collect(),
    );
    let text_range = FieldQuery {
        conditions: vec![on(
            "cooked_on",
            Test::Between {
                from: Some(date("2026-01-01")),
                to: None,
            },
        )],
        sort: Some((name("cuisine"), Direction::Ascending)),
    };
    for query in [eight, text_range] {
        let refusal = refused(recipes(), &query);
        assert!(matches!(&refusal, QueryError::Index(found) if *found == failure()));
        assert_eq!(refusal.to_string(), failure().to_string());
    }
    let subtitle = domain::content::FieldDeclaration::new(
        name("subtitle"),
        domain::content::FieldType::Text,
        domain::content::FieldOptions {
            queryable: true,
            ..domain::content::FieldOptions::default()
        },
    )
    .unwrap();
    let types = sample_field_types()
        .with_fields(ContentKind::Post, vec![subtitle])
        .unwrap();
    let failing = Failing {
        index: FakeIndexStore::default()
            .with_index(IndexBuild { types, ..build() }, &[])
            .open()
            .unwrap(),
        fails: Fails::Query,
    };
    let titles = filter(vec![on(
        "subtitle",
        Test::Between {
            from: Some(text("A")),
            to: Some(text("M")),
        },
    )]);
    assert!(matches!(
        Visitors::new(&failing, moment()).query(ContentKind::Post, &titles, 0, 20),
        Err(QueryError::Index(_))
    ));
}

#[test]
fn a_test_accepts_only_values_of_its_own_type_and_dates_by_instant() {
    let integer = FieldValue::Integer(4);
    let decimal = FieldValue::Decimal(Decimal::new(4.0).unwrap());
    assert!(Test::Equals(integer.clone()).accepts(&integer));
    assert!(!Test::Equals(integer.clone()).accepts(&decimal));
    let open = Test::Between {
        from: None,
        to: None,
    };
    assert!(open.accepts(&decimal));
    assert!(
        !Test::Between {
            from: Some(integer.clone()),
            to: None
        }
        .accepts(&decimal)
    );
    assert!(
        !Test::Between {
            from: None,
            to: Some(integer.clone())
        }
        .accepts(&decimal)
    );
    // A list meets only `contains`, of a value of its elements' type.
    let list = FieldValue::List(vec![integer.clone()]);
    assert!(Test::Contains(integer.clone()).accepts(&list));
    assert!(!Test::Contains(decimal.clone()).accepts(&list));
    assert!(!Test::Contains(integer.clone()).accepts(&integer));
    assert!(!Test::Equals(list.clone()).accepts(&list));
    assert!(!open.accepts(&list));
    // One instant read from two forms is one value: a date is an instant.
    let utc = date("2026-12-17T08:30:00+00:00");
    let paris = date("2026-12-17T09:30:00+01:00");
    assert_eq!(utc, paris);
    assert!(order(&utc, &paris).is_eq());
    assert!(Test::Equals(utc.clone()).accepts(&paris));
    assert!(
        Test::Between {
            from: Some(paris.clone()),
            to: Some(paris)
        }
        .accepts(&utc)
    );
    assert!(order(&text("a"), &text("b")).is_lt());
    // Without a sort, every two items tie.
    let fields: Fields = [(name("servings"), integer)].into_iter().collect();
    assert!(
        FieldQuery::default()
            .compare(&fields, &Fields::default())
            .is_eq()
    );
    let up = sorted("servings", Direction::Ascending);
    assert!(up.compare(&Fields::default(), &Fields::default()).is_eq());
}

#[test]
fn sort_bytes_order_values_as_queries_do() {
    let id = |kind: ContentKind, path: &str| {
        FieldValue::Reference(ContentId::new(kind, ContentPath::new(path).unwrap()))
    };
    let custom = |slug: &str| ContentKind::Custom(TypeSlug::new(slug).unwrap());
    let decimal = |value: f64| FieldValue::Decimal(Decimal::new(value).unwrap());
    let long = |value: &str| FieldValue::LongText(FieldText::new(value).unwrap());
    let media = |value: &str| FieldValue::Media(testkit::content::medium(value, "x").unwrap());
    let address = |value: &str| FieldValue::address(value).unwrap();
    let list = |values: &[i64]| {
        FieldValue::List(values.iter().copied().map(FieldValue::Integer).collect())
    };
    // Increasing: within each type, and from type to type.
    let values = [
        text("a"),
        text("ab"),
        text("b"),
        long("x\ny"),
        long("y"),
        FieldValue::Integer(-5),
        FieldValue::Integer(0),
        FieldValue::Integer(7),
        decimal(-2.5),
        decimal(-0.5),
        decimal(0.0),
        decimal(3.0),
        FieldValue::Boolean(false),
        FieldValue::Boolean(true),
        date("2019-12-31"),
        date("2026-12-17T09:30:00+01:00"),
        choice("french"),
        choice("thai"),
        address("https://a.example/"),
        address("https://b.example/"),
        media("a.jpg"),
        media("b.jpg"),
        id(ContentKind::Post, "b"),
        id(ContentKind::Page, "a"),
        id(custom("docs"), "z"),
        id(custom("recipes"), "a"),
        id(custom("recipes"), "a/b"),
        list(&[1]),
        list(&[1, 2]),
        list(&[2]),
    ];
    for (at, a) in values.iter().enumerate() {
        for b in &values[at..] {
            assert_eq!(
                application::index::sort_bytes(a).cmp(&application::index::sort_bytes(b)),
                a.cmp(b),
                "{a:?} {b:?}"
            );
        }
    }
    // One instant read from two forms has one key.
    assert_eq!(
        application::index::sort_bytes(&date("2026-12-17T08:30:00+00:00")),
        application::index::sort_bytes(&date("2026-12-17T09:30:00+01:00"))
    );
}
