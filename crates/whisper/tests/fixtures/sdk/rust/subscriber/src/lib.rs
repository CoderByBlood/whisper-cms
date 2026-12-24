//! Logs the values of each event that the emitter sends, with the bits of every number. The
//! `AssemblyScript` fixture of the same name does the same (specs/081-plugin-events SC-009).

use std::fmt::Display;

use whispercms::Host;

whispercms::event! {
    pub struct EverythingSent = "fixtures/emitter:everything.sent" {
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
    pub struct NumbersSent = "fixtures/emitter:numbers.sent" { pub numbers: Vec<f64> }
}

whispercms::plugin! {
    events: [EverythingSent => on_everything, NumbersSent => on_numbers],
}

fn list<T: Display>(items: impl IntoIterator<Item = T>) -> String {
    let items: Vec<String> = items.into_iter().map(|item| item.to_string()).collect();
    format!("[{}]", items.join(","))
}

fn bits(numbers: &[f64]) -> String {
    list(numbers.iter().map(|number| number.to_bits()))
}

/// What `write` makes of `value`, and `-` when it is missing.
fn maybe<T>(value: Option<&T>, write: impl Fn(&T) -> String) -> String {
    value.map_or_else(|| "-".to_owned(), write)
}

fn on_everything(event: &EverythingSent, host: &impl Host) {
    let all = [
        event.text.replace('\n', "|"),
        event.integer.to_string(),
        event.number.to_bits().to_string(),
        event.yes.to_string(),
        list(&event.texts),
        list(&event.integers),
        bits(&event.numbers),
        list(&event.answers),
        maybe(event.maybe_text.as_ref(), String::clone),
        maybe(event.maybe_integer.as_ref(), i64::to_string),
        maybe(event.maybe_number.as_ref(), |one| one.to_bits().to_string()),
        maybe(event.maybe_yes.as_ref(), bool::to_string),
        maybe(event.maybe_texts.as_ref(), |all| list(all)),
        maybe(event.maybe_integers.as_ref(), |all| list(all)),
        maybe(event.maybe_numbers.as_ref(), |all| bits(all)),
        maybe(event.maybe_answers.as_ref(), |all| list(all)),
    ];
    let _ = host.warning(&all.join(" "));
}

fn on_numbers(event: &NumbersSent, host: &impl Host) {
    let _ = host.warning(&bits(&event.numbers));
}
