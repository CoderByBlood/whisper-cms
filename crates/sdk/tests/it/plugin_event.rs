//! Events of plugins: the types that `event!` makes, what `emit` says to the host, what a handler gets,
//! and what the module's section says of them (specs/081-plugin-events contracts/sdk.md).

use whispercms::__private::{Failed, dispatch, section, section_len};
use whispercms::{EmitError, EmitRefusal, Host, Level, PluginEvent, ReadError, Recorder};

whispercms::event! {
    /// A visitor looks at a product.
    ///
    /// Sent once a page.
    #[derive(PartialOrd)]
    pub struct ProductViewed = "product.viewed" {
        /// Its address.
        pub product: String,
        pub price: f64,
        pub count: i64,
        pub sold_out: bool,
        pub tags: Vec<String>,
        pub sizes: Vec<i64>,
        pub weights: Vec<f64>,
        pub flags: Vec<bool>,
        pub note: Option<String>,
        pub rank: Option<i64>,
        pub ratio: Option<f64>,
        pub fresh: Option<bool>,
        pub also: Option<Vec<String>>,
        pub years: Option<Vec<i64>>,
        pub parts: Option<Vec<f64>>,
        pub marks: Option<Vec<bool>>,
        pub r#type: Option<String>,
    }
}

whispercms::event! {
    struct Emptied = "cart-2.emptied" {}
}

whispercms::event! {
    /** Another plugin's,
    on two lines. */
    pub(crate) struct Paid = "acme/till:paid" { amount: f64, r#type: Option<String> }
}

whispercms::event! {
    struct Refunded = "acme/till:refunded" { amount: f64 }
}

fn on_paid(paid: &Paid, host: &impl Host) {
    let _ = host.info(&format!("{} {:?}", paid.amount, paid.r#type));
    // Nothing can be emitted here; the host says so.
    let _ = host.emit(&Emptied {});
}

whispercms::plugin! {
    emits: [ProductViewed, Emptied],
    events: [Paid => on_paid, Refunded => |refunded, host| {
        let _ = host.info(&format!("-{}", refunded.amount));
    }],
}

/// A host that is told `event`, of a plugin, as a server tells of it.
struct Told<'a> {
    event: &'a str,
    recorder: Recorder,
}

impl Host for Told<'_> {
    fn write(&self, level: Level, text: &str) -> i32 {
        self.recorder.write(level, text)
    }

    fn read(&self, into: &mut [u8]) -> i32 {
        into.iter_mut()
            .zip(self.event.bytes())
            .for_each(|(slot, byte)| *slot = byte);
        i32::try_from(self.event.len()).unwrap_or(-1)
    }
}

fn handled(event: &str) -> (Result<(), Failed>, Vec<(Level, String)>) {
    let recorder = Recorder::new();
    let host = Told { event, recorder };
    let length = i32::try_from(event.len()).unwrap_or(0);
    let result = dispatch(&host, 7, length, &__whispercms_handlers::<Told<'_>>());
    (result, host.recorder.lines())
}

fn viewed() -> ProductViewed {
    ProductViewed {
        product: "/mug/".to_owned(),
        price: 12.5,
        tags: vec!["a \"b\"".to_owned(), "ü".to_owned()],
        weights: vec![0.1, 2.0],
        note: Some("new".to_owned()),
        marks: Some(vec![true]),
        ..ProductViewed::default()
    }
}

/// A host that keeps the JSON it was given, and answers with a number.
struct Answering(i32, std::cell::RefCell<Vec<String>>);

impl Host for Answering {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }

    fn write_event(&self, event: &[u8]) -> i32 {
        let event = String::from_utf8_lossy(event).into_owned();
        self.1.borrow_mut().push(event);
        self.0
    }
}

fn answering(number: i32) -> Answering {
    Answering(number, std::cell::RefCell::default())
}

#[test]
fn an_event_is_sent_with_its_name_and_the_values_that_are_there() {
    let host = answering(0);
    assert_eq!(host.emit(&viewed()), Ok(()));
    assert_eq!(host.emit(&Emptied {}), Ok(()));
    let sent: Vec<serde_json::Value> = host
        .1
        .borrow()
        .iter()
        .map(|one| serde_json::from_str(one).unwrap())
        .collect();
    assert_eq!(
        sent,
        [
            serde_json::json!({ "event": "product.viewed", "data": {
                "product": "/mug/", "price": 12.5, "count": 0, "sold_out": false,
                "tags": ["a \"b\"", "ü"], "sizes": [], "weights": [0.1, 2.0], "flags": [],
                "note": "new", "marks": [true],
            }}),
            serde_json::json!({ "event": "cart-2.emptied", "data": {} }),
        ]
    );
}

#[test]
fn the_hosts_number_says_why_an_event_was_not_taken() {
    let refused = EmitError::Refused;
    let answers = [
        (-1, EmitError::OutOfPhase, "no event can be emitted here"),
        (
            -2,
            EmitError::Denied,
            "the site does not grant `emit-events`",
        ),
        (
            1,
            refused(EmitRefusal::Malformed),
            "the event is refused: it is not written as an event is",
        ),
        (
            2,
            refused(EmitRefusal::TooMany),
            "the event is refused: the handler emitted as many as it may",
        ),
        (
            3,
            refused(EmitRefusal::TooLarge),
            "the event is refused: it, or one of its values, is too large",
        ),
        (
            4,
            refused(EmitRefusal::NotDeclared),
            "the event is refused: the plugin's manifest does not declare it",
        ),
        (
            5,
            refused(EmitRefusal::Values),
            "the event is refused: a value is not what the plugin's manifest declares",
        ),
        (
            77,
            refused(EmitRefusal::Other(77)),
            "the event is refused: the host's reason has the number 77",
        ),
    ];
    for (number, error, text) in answers {
        assert_eq!(answering(number).emit(&Emptied {}), Err(error));
        assert_eq!(error.to_string(), text);
        // A recorder that is told to refuse says the same.
        let host = Recorder::new().refusing_events(error);
        assert_eq!(host.emit(&Emptied {}), Err(error));
        assert_eq!(host.write_event(b""), number);
        assert_eq!(host.emitted::<Emptied>(), []);
    }
}

/// A host written before there were events of plugins.
struct Old;

impl Host for Old {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }
}

#[test]
fn a_host_without_the_function_grants_nothing() {
    assert_eq!(Old.emit(&Emptied {}), Err(EmitError::Denied));
}

#[test]
fn a_recorder_keeps_events_by_their_type_and_refuses_as_a_server_does() {
    let host = Recorder::new();
    assert_eq!(host.emit(&viewed()), Ok(()));
    assert_eq!(host.emit(&Emptied {}), Ok(()));
    assert_eq!(host.emitted::<ProductViewed>(), [viewed()]);
    assert_eq!(host.emitted::<Emptied>(), [Emptied {}]);

    let refused = |event: ProductViewed| host.emit(&event).unwrap_err();
    let too_large = EmitError::Refused(EmitRefusal::TooLarge);
    let values = EmitError::Refused(EmitRefusal::Values);
    // With its two quotation marks, a text of 4,094 letters has 4 KB.
    let text = |letters: usize| "x".repeat(letters);
    assert_eq!(
        refused(ProductViewed {
            product: text(4095),
            ..viewed()
        }),
        too_large
    );
    assert_eq!(
        host.emit(&ProductViewed {
            product: text(4094),
            ..viewed()
        }),
        Ok(())
    );
    let full = ProductViewed {
        product: text(4000),
        tags: vec![text(4000)],
        note: Some(text(4000)),
        also: Some(vec![text(4000)]),
        r#type: Some(text(4000)),
        ..viewed()
    };
    assert_eq!(refused(full), too_large);
    assert_eq!(
        refused(ProductViewed {
            price: f64::NAN,
            ..viewed()
        }),
        values
    );
    assert_eq!(
        refused(ProductViewed {
            weights: vec![1.0, f64::INFINITY],
            ..viewed()
        }),
        values
    );

    // Three were taken; a handler may emit 16.
    for _ in 3..16 {
        assert_eq!(host.emit(&Emptied {}), Ok(()));
    }
    assert_eq!(
        host.emit(&Emptied {}),
        Err(EmitError::Refused(EmitRefusal::TooMany))
    );
    assert_eq!(
        Recorder::new().write_event(b"{}"),
        EmitRefusal::Malformed.number()
    );
}

#[test]
fn a_plugins_event_reaches_only_the_handler_of_its_name() {
    let info = |text: &str| vec![(Level::Info, text.to_owned())];
    let paid = r#"{"event":"acme/till:paid","data":{"amount":12.5,"type":"card"}}"#;
    assert_eq!(handled(paid), (Ok(()), info("12.5 Some(\"card\")")));
    let whole = r#"{"event":"acme/till:paid","data":{"amount":3.0}}"#;
    assert_eq!(handled(whole), (Ok(()), info("3 None")));
    let refunded = r#"{"event":"acme/till:refunded","data":{"amount":0.1}}"#;
    assert_eq!(handled(refunded), (Ok(()), info("-0.1")));
    let other = r#"{"event":"acme/till:opened","data":{}}"#;
    assert_eq!(handled(other), (Ok(()), vec![]));
}

#[test]
fn an_event_that_cannot_be_read_fails_and_says_why() {
    let error = |text: &str| (Err(Failed), vec![(Level::Error, text.to_owned())]);
    let missing =
        "`acme/till:paid` could not be handled: the event's data is malformed: amount is missing";
    assert_eq!(
        handled(r#"{"event":"acme/till:paid","data":{}}"#),
        error(missing)
    );
    let missing = missing.replace("paid", "refunded");
    assert_eq!(
        handled(r#"{"event":"acme/till:refunded","data":{}}"#),
        error(&missing)
    );
    let untold = "`an event of a plugin` could not be handled: the event's data is malformed: it does not tell of an event of a plugin";
    for malformed in [
        "{}",
        "nothing",
        r#"{"event":7,"data":{}}"#,
        r#"{"event":"a/b:c"}"#,
    ] {
        assert_eq!(handled(malformed), error(untold));
    }
    // Without an event to read, and without handlers.
    let host = Recorder::new();
    assert_eq!(
        dispatch(&host, 7, 4, &__whispercms_handlers::<Recorder>()),
        Err(Failed)
    );
    assert_eq!(dispatch(&host, 7, 4, &whispercms::Handlers::NONE), Ok(()));
}

#[test]
fn values_are_read_from_json_in_tests() {
    let read = ProductViewed::from_json(
        r#"{"product":"/mug/","price":12.5,"count":0,"sold_out":false,"tags":["a \"b\"","ü"],"sizes":[],
            "weights":[0.1,2],"flags":[],"note":"new","marks":[true],"unknown":1}"#
            .as_bytes(),
    );
    assert_eq!(read, Ok(viewed()));
    let wrong = |json: &str| match Paid::from_json(json.as_bytes()) {
        Err(ReadError::Malformed { reason }) => reason,
        other => format!("{other:?}"),
    };
    assert_eq!(wrong("[]"), "it is not a JSON object");
    assert_eq!(
        wrong(r#"{"amount":"1"}"#),
        "amount is not of the type `number`"
    );
    assert_eq!(
        wrong(r#"{"amount":1,"type":2}"#),
        "type is not of the type `text`"
    );
    assert_eq!(wrong("{}"), "amount is missing");
    assert_eq!(ProductViewed::NAME, "product.viewed");
    assert_eq!(Paid::NAME, "acme/till:paid");
}

#[test]
fn the_section_says_what_is_emitted_and_listened_to() {
    const EVENTS: &[whispercms::__private::Declared] =
        &[ProductViewed::DECLARED, Emptied::DECLARED, Paid::DECLARED];
    const HANDLED: &[&str] = &["plugin_events", "start", "content_resolved"];
    const LENGTH: usize = section_len(HANDLED, EVENTS, &[], &[], &[]);
    let written = section::<LENGTH>(HANDLED, EVENTS, &[], &[], &[]);
    assert_eq!(
        section_len(
            std::hint::black_box(HANDLED),
            std::hint::black_box(EVENTS),
            &[],
            &[],
            &[]
        ),
        LENGTH
    );
    assert_eq!(
        section::<LENGTH>(
            std::hint::black_box(HANDLED),
            std::hint::black_box(EVENTS),
            &[],
            &[],
            &[]
        ),
        written
    );
    let text = String::from_utf8_lossy(&written).into_owned();
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    assert_eq!(
        lines,
        [
            "host-interface=^0.3",
            "content.resolved",
            "emits product.viewed",
            "about  A visitor looks at a product.",
            "about",
            "about  Sent once a page.",
            "value product text",
            "value price number",
            "value count integer",
            "value sold_out boolean",
            "value tags text[]",
            "value sizes integer[]",
            "value weights number[]",
            "value flags boolean[]",
            "value note text?",
            "value rank integer?",
            "value ratio number?",
            "value fresh boolean?",
            "value also text[]?",
            "value years integer[]?",
            "value parts number[]?",
            "value marks boolean[]?",
            "value type text?",
            "emits cart-2.emptied",
            "listens acme/till:paid",
            "about  Another plugin's,     on two lines.",
            "value amount number",
            "value type text?",
        ]
    );
    assert_eq!(
        &section::<30>(&[], &[Paid::DECLARED], &[], &[], &[]),
        b"host-interface=^0.3\nlistens ac"
    );
}

/// The type of a value that is a text.
const TEXT: [&str; 3] = ["text", "", ""];
/// A name of one letter more than that of an event may have.
const LONG: &str = letters(&[b'a'; 201]);
/// The longest name of a value, and one letter more.
const FIFTY: &str = letters(&[b'a'; 50]);
const FIFTY_ONE: &str = letters(&[b'a'; 51]);
/// One value more than an event may have.
static MANY: [(&str, [&str; 3]); 51] = [("a", TEXT); 51];

const fn letters(bytes: &[u8]) -> &str {
    match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => "",
    }
}

#[test]
fn names_that_no_event_or_value_can_have_are_refused() {
    let stops = |name: &'static str, values: &'static [(&'static str, [&'static str; 3])]| {
        let about = &[];
        let declared = whispercms::__private::Declared {
            name,
            about,
            values,
        };
        std::panic::catch_unwind(|| whispercms::__private::check(&declared)).is_err()
    };
    for name in ["a", "a.b-c.d9", "acme/shop:a", "a-1/b-2:x.y"] {
        assert!(!stops(name, &[]), "{name}");
    }
    let bad = [
        "", ".", "a.", ".a", "a..b", "A", "9a", "a_b", "a b", "ä", "acme:a", "a/b/c:d", "A/b:c",
        "a/b:", "a/b:c:d",
    ];
    for name in bad {
        assert!(stops(name, &[]), "{name}");
    }
    assert!(!stops(&LONG[..200], &[]));
    assert!(stops(LONG, &[]));
    assert!(!stops("a", &[("unit_price2", TEXT)]));
    assert!(!stops("a", &[(FIFTY, TEXT)]));
    let bad: [&[_]; 6] = [
        &[("", TEXT)],
        &[("Price", TEXT)],
        &[("_a", TEXT)],
        &[("a-b", TEXT)],
        &[("a.b", TEXT)],
        &[(FIFTY_ONE, TEXT)],
    ];
    for values in bad {
        assert!(stops("a", values), "{values:?}");
    }
    assert!(!stops("a", &MANY[..50]));
    assert!(stops("a", &MANY));
}
