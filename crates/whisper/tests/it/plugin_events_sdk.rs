//! An emitter and a subscriber with every type of value, each in both languages: both give the same
//! manifest, and all four pairs the same values, which are written here
//! (specs/081-plugin-events SC-009).

use std::thread;

use testkit::packages::Package;

use crate::sdk_serve::{built, said_by, site_with};
use crate::serving::{OUT_OF_TIME, Serving, USED_UP};

const EMITTER: &str = "fixtures/emitter";
const SUBSCRIBER: &str = "fixtures/subscriber";

/// What the build writes for the emitter.
const EMITS: &str = "schema = 1
id = \"fixtures/emitter\"
version = \"0.1.0\"
kind = \"plugin\"
host_interface = \"^0.3.3\"
name = \"Emitter\"
description = \"Emits events with every type of value, and logs what the host says to each.\"
license = \"Apache-2.0\"
events = [\"system.started\"]

[capabilities.emit-events]
need = \"required\"

[capabilities.log]
need = \"optional\"

[emits.\"everything.sent\"]
description = \"Has every type of value.\"
values = { answers = \"boolean[]\", integer = \"integer\", integers = \"integer[]\", \
    maybe_answers = \"boolean[]?\", maybe_integer = \"integer?\", maybe_integers = \"integer[]?\", \
    maybe_number = \"number?\", maybe_numbers = \"number[]?\", maybe_text = \"text?\", \
    maybe_texts = \"text[]?\", maybe_yes = \"boolean?\", number = \"number\", numbers = \"number[]\", \
    text = \"text\", texts = \"text[]\", yes = \"boolean\" }

[emits.\"nothing.sent\"]

[emits.\"numbers.sent\"]
description = \"Has only numbers.\"
values = { numbers = \"number[]\" }
";

/// What it writes for the subscriber, up to the values of the first event.
const LISTENS: &str = "schema = 1
id = \"fixtures/subscriber\"
version = \"0.1.0\"
kind = \"plugin\"
host_interface = \"^0.3.3\"
name = \"Subscriber\"
description = \"Logs the values of each event that the emitter sends.\"
license = \"Apache-2.0\"

[capabilities.log]
need = \"optional\"

[capabilities.observe-requests]
need = \"optional\"

[listens.\"fixtures/emitter:everything.sent\"]
need = \"required\"
values = { ";

/// Its end.
const LISTENS_TOO: &str = "
[listens.\"fixtures/emitter:numbers.sent\"]
need = \"optional\"
values = { numbers = \"number[]\" }
";

/// What the emitter logs.
const EMITTED: [&str; 21] = [
    "start=-1",
    "everything=0",
    "less=0",
    "hard=0",
    "random=0",
    "random=0",
    "values=5",
    "too large=3",
    "too large=3",
    "nothing=0",
    "nothing=0",
    "nothing=0",
    "nothing=0",
    "nothing=0",
    "nothing=0",
    "nothing=0",
    "nothing=0",
    "nothing=0",
    "nothing=0",
    "nothing=0",
    "too many=2",
];

/// The bits of each of `numbers`, as the subscriber logs them.
fn bits(numbers: &[f64]) -> String {
    let numbers: Vec<_> = numbers
        .iter()
        .map(|one| one.to_bits().to_string())
        .collect();
    format!("[{}]", numbers.join(","))
}

/// The numbers that the emitter makes of `seed`, whose bits are as good as random.
fn random(mut seed: u64) -> String {
    let numbers = (0..40).map(|_| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let exponent = 959 + ((seed >> 52) & 127);
        f64::from_bits((seed & 0x800f_ffff_ffff_ffff) | (exponent << 52))
    });
    bits(&numbers.collect::<Vec<_>>())
}

/// What the subscriber logs.
fn heard() -> [String; 5] {
    let required = format!(
        "Ü \"q\" \\ 😀|. -9223372036854775808 {} true [a,,ß] [9223372036854775807,0,-1] {} [true,false]",
        0.1_f64.to_bits(),
        bits(&[12.5, -3.0]),
    );
    let hard = [
        5e-324,
        f64::MAX,
        2.225_073_858_507_201_4e-308,
        2.225_073_858_507_201e-308,
        -0.0,
        1e-7,
        123_456_789_012_345_680.0,
        9_007_199_254_740_992.0,
        1e23,
        8.988_465_674_311_58e307,
    ];
    [
        format!(
            "{required} there 7 0 false [b] [] {} [false]",
            bits(&[1e21])
        ),
        format!("{required} - - - - - - - -"),
        bits(&hard),
        random(81),
        random(3),
    ]
}

/// What the plugins of a server with these packages logged when it started. On a busy machine a handler may
/// be over its time without any fault of its own: only if the log says so, this starts another, twice at
/// most.
fn logged(packages: &[(String, Package)]) -> [Vec<String>; 2] {
    let grants = [
        (EMITTER.to_owned(), &["log", "emit-events"][..]),
        (SUBSCRIBER.to_owned(), &["log"][..]),
    ];
    let site = site_with(packages, &grants);
    let late = |log: &str| log.contains(OUT_OF_TIME) || log.contains(USED_UP);
    // The subscriber is told after the emitter is done, so its last line is the end.
    let last = random(3);
    let start = || {
        let server = Serving::start(&site, &[]);
        server.log_when(|log| log.contains(&last) || late(log))
    };
    let mut log = start();
    for _ in 0..2 {
        if !late(&log) {
            break;
        }
        log = start();
    }
    // It is shown only if the test fails.
    println!("{log}");
    [EMITTER, SUBSCRIBER].map(|id| said_by(&log, id))
}

#[test]
fn both_languages_declare_send_and_get_the_same() {
    let names = [
        ("rust", "emitter"),
        ("assemblyscript", "emitter"),
        ("rust", "subscriber"),
        ("assemblyscript", "subscriber"),
    ];
    // Each build takes a while, and none needs another.
    let packages = thread::scope(|scope| {
        let builds = names.map(|(language, name)| scope.spawn(move || built(language, name)));
        builds.map(|build| build.join().unwrap())
    });
    let [
        rust_emitter,
        script_emitter,
        rust_subscriber,
        script_subscriber,
    ] = packages;
    let emitters = [("rust", rust_emitter), ("assemblyscript", script_emitter)];
    let subscribers = [
        ("rust", rust_subscriber),
        ("assemblyscript", script_subscriber),
    ];
    let values = EMITS.split("values = { ").nth(1).unwrap();
    let values = values.split("\n\n").next().unwrap();
    for (language, emitter) in &emitters {
        assert_eq!(emitter.text("extension.toml"), EMITS, "{language}");
    }
    for (language, subscriber) in &subscribers {
        let expected = format!("{LISTENS}{values}\n{LISTENS_TOO}");
        assert_eq!(subscriber.text("extension.toml"), expected, "{language}");
    }
    let expected = [EMITTED.map(str::to_owned).to_vec(), heard().to_vec()];
    for (from, emitter) in &emitters {
        for (to, subscriber) in &subscribers {
            let packages = [
                (EMITTER.to_owned(), emitter.clone()),
                (SUBSCRIBER.to_owned(), subscriber.clone()),
            ];
            assert_eq!(logged(&packages), expected, "from {from} to {to}");
        }
    }
}
