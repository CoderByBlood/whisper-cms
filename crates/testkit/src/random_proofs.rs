//! Random and altered proofs of requests to endpoints, none of which is right
//! (specs/027-plugin-endpoints SC-010).

use domain::proof::{Form, ProofKey, ProofKind};
use jiff::{SignedDuration, Timestamp};

use crate::random_answers::{below, one};
use crate::random_modules::next;

/// A request whose proof is not right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forged {
    /// Its headers.
    pub headers: Vec<(String, String)>,
    /// Its message.
    pub message: Vec<u8>,
}

/// The characters that proofs are written with.
const CHARACTERS: [&str; 20] = [
    "0", "1", "7", "9", "a", "b", "f", "A", "F", "Z", "z", "+", "/", "=", ",", " ", ".", ":", "v1",
    "sha256=",
];

/// The request number `seed`, always the same, to an endpoint that is proven to by `kind` with `right`
/// at `now`. Whoever makes it knows a right request and every detail of the form, but not the secret:
/// `other` has another.
#[must_use]
pub fn forged(
    kind: &ProofKind,
    (right, other): (&ProofKey, &ProofKey),
    now: Timestamp,
    seed: u64,
) -> Forged {
    let state = &mut { seed };
    let length = below(state, 200);
    let mut message: Vec<u8> = (0..length).map(|_| next(state).to_le_bytes()[0]).collect();
    let mut headers = right.sign(&message, "m_1", now);
    let timed = matches!(
        kind,
        ProofKind::Signature(Form::Stripe | Form::Slack | Form::StandardWebhooks)
    );
    let signed = matches!(kind, ProofKind::Signature(_));
    let at = below(state, headers.len());
    match below(state, 8) {
        0 => headers = other.sign(&message, "m_1", now),
        1 if signed => {
            let end = below(state, message.len() + 1);
            message.insert(end, b'0');
        }
        2 if signed && !message.is_empty() => {
            let bit = 1 << below(state, 8);
            let changed = below(state, message.len());
            let changed = message.iter_mut().skip(changed).take(1);
            changed.for_each(|byte| *byte ^= bit);
        }
        3 if timed => {
            let away = i64::try_from(301 + below(state, 1 << 30)).unwrap_or(301);
            let away = if below(state, 2) == 0 { away } else { -away };
            let then = now.saturating_add(SignedDuration::from_secs(away));
            headers = right.sign(&message, "m_1", then.unwrap_or(now));
        }
        4 => {
            headers.remove(at);
        }
        5 => headers.extend(headers.get(at).cloned()),
        6 => {
            let made = (0..below(state, 80)).map(|_| one(state, &CHARACTERS));
            let made = made.collect::<Vec<_>>().concat();
            let chosen = headers.iter_mut().skip(at).take(1);
            chosen.for_each(|(_, value)| value.clone_from(&made));
        }
        _ => {
            let chosen = headers.iter_mut().skip(at).take(1);
            chosen.for_each(|(_, value)| *value = altered(state, value));
        }
    }
    Forged { headers, message }
}

/// `value` with another character in the place of one of its own, or without its end.
fn altered(state: &mut u64, value: &str) -> String {
    let changed = below(state, value.len());
    if below(state, 4) == 0 {
        return value.chars().take(changed).collect();
    }
    let other = |one: char| if one == '0' { '1' } else { '0' };
    let all = value.chars().enumerate();
    all.map(|(at, one)| if at == changed { other(one) } else { one })
        .collect()
}
