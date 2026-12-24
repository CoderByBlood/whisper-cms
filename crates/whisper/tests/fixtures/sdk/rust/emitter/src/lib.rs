//! Emits events with every type of value, and logs what the host says to each as `name=number`: 0 when it
//! was taken. The `AssemblyScript` fixture of the same name does the same
//! (specs/081-plugin-events SC-009).

use whispercms::{EmitError, Emits, Host, SystemStarted};

whispercms::event! {
    /// Has every type of value.
    ///
    /// A manifest has only the first paragraph.
    pub struct EverythingSent = "everything.sent" {
        pub text: String,
        pub integer: i64,
        pub number: f64,
        pub yes: bool,
        pub texts: Vec<String>,
        pub integers: Vec<i64>,
        pub numbers: Vec<f64>,
        pub answers: Vec<bool>,
        pub maybe_text: Option<String>,
        pub maybe_integer: Option<i64>,
        pub maybe_number: Option<f64>,
        pub maybe_yes: Option<bool>,
        pub maybe_texts: Option<Vec<String>>,
        pub maybe_integers: Option<Vec<i64>>,
        pub maybe_numbers: Option<Vec<f64>>,
        pub maybe_answers: Option<Vec<bool>>,
    }
}

whispercms::event! {
    /// Has only numbers.
    pub struct NumbersSent = "numbers.sent" {
        pub numbers: Vec<f64>,
    }
}

whispercms::event! {
    pub struct NothingSent = "nothing.sent" {}
}

whispercms::plugin! {
    start: on_start,
    system_started: on_started,
    emits: [EverythingSent, NumbersSent, NothingSent],
}

/// Emits `event`, and logs what the host says to it.
fn tell(host: &impl Host, name: &str, event: &impl Emits) {
    let number = match host.emit(event) {
        Ok(()) => 0,
        Err(EmitError::OutOfPhase) => -1,
        Err(EmitError::Denied) => -2,
        Err(EmitError::Refused(refusal)) => refusal.number(),
    };
    let _ = host.warning(&format!("{name}={number}"));
}

fn on_start(host: &impl Host) {
    tell(host, "start", &NothingSent {});
}

fn everything() -> EverythingSent {
    EverythingSent {
        text: "Ü \"q\" \\ 😀\n.".to_owned(),
        integer: i64::MIN,
        number: 0.1,
        yes: true,
        texts: vec!["a".to_owned(), String::new(), "ß".to_owned()],
        integers: vec![i64::MAX, 0, -1],
        numbers: vec![12.5, -3.0],
        answers: vec![true, false],
        ..EverythingSent::default()
    }
}

fn on_started(_: &SystemStarted, host: &impl Host) {
    tell(
        host,
        "everything",
        &EverythingSent {
            maybe_text: Some("there".to_owned()),
            maybe_integer: Some(7),
            maybe_number: Some(0.0),
            maybe_yes: Some(false),
            maybe_texts: Some(vec!["b".to_owned()]),
            maybe_integers: Some(Vec::new()),
            maybe_numbers: Some(vec![1e21]),
            maybe_answers: Some(vec![false]),
            ..everything()
        },
    );
    tell(host, "less", &everything());
    let hard = vec![
        5e-324,
        f64::MAX,
        2.225_073_858_507_201_4e-308,
        2.225_073_858_507_201e-308,
        -0.0,
        1e-7,
        123_456_789_012_345_680.0,
        9_007_199_254_740_993.0,
        1e23,
        8.988_465_674_311_58e307,
    ];
    tell(host, "hard", &NumbersSent { numbers: hard });
    tell(host, "random", &NumbersSent { numbers: random(81, 40) });
    tell(host, "random", &NumbersSent { numbers: random(3, 40) });
    tell(host, "values", &NumbersSent { numbers: vec![1.0, f64::NAN] });
    let long = |length: usize| "x".repeat(length);
    let text = long(4095);
    tell(host, "too large", &EverythingSent { text, ..everything() });
    let whole = EverythingSent {
        text: long(4000),
        texts: vec![long(4000)],
        maybe_text: Some(long(4000)),
        maybe_texts: Some(vec![long(4000)]),
        maybe_integers: Some(vec![i64::MIN; 100]),
        ..everything()
    };
    tell(host, "too large", &whole);
    // Those that were refused do not count.
    for _ in 6..=16 {
        tell(host, "nothing", &NothingSent {});
    }
    tell(host, "too many", &NothingSent {});
}

/// Numbers whose bits are as good as random, `count` of them, from `seed`, which must not be 0.
fn random(mut seed: u64, count: usize) -> Vec<f64> {
    (0..count)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            // Between about 2^-64 and 2^64.
            let exponent = 959 + ((seed >> 52) & 127);
            f64::from_bits((seed & 0x800f_ffff_ffff_ffff) | (exponent << 52))
        })
        .collect()
}
