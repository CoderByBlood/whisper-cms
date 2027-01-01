//! Of many random and altered proofs, none is right (specs/027-plugin-endpoints SC-010).

use domain::configuration::InvalidValue;
use domain::endpoint::HeaderName;
use domain::proof::{Form, ProofKey, ProofKind, Unproven};
use domain::secrets::SecretValue;
use jiff::Timestamp;
use testkit::random_proofs::forged;

/// How many requests with these numbers were refused for each reason, for every form.
fn refused(seeds: std::ops::Range<u64>) -> Result<[u64; 5], InvalidValue> {
    let key = |kind: &ProofKind, text: &str| {
        SecretValue::new(text.as_bytes().to_vec()).and_then(|secret| ProofKey::new(kind, &secret))
    };
    let tokens = ["authorization", "x-gitlab-token"].map(HeaderName::new);
    let tokens = tokens.into_iter().flatten().map(ProofKind::Token);
    let kinds: Vec<_> = Form::ALL.map(ProofKind::Signature).into_iter().collect();
    let kinds = kinds.into_iter().chain(tokens);
    let kinds = kinds.map(|kind| {
        let right = key(&kind, "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=")?;
        let other = key(&kind, "BBECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=")?;
        Ok((kind, right, other))
    });
    let kinds = kinds.collect::<Result<Vec<_>, InvalidValue>>()?;
    let now = Timestamp::from_second(1_766_484_000).unwrap_or_default();
    let mut found = [0; 5];
    for (seed, (kind, right, other)) in seeds.zip(kinds.iter().cycle()) {
        let request = forged(kind, (right, other), now, seed);
        let headers = request.headers.iter();
        let headers: Vec<(&str, &[u8])> = headers
            .map(|(name, value)| (name.as_str(), value.as_bytes()))
            .collect();
        let checked = right.begin(&headers, now);
        let checked = checked.and_then(|pending| pending.finish(&request.message));
        let reason = checked.err();
        assert!(reason.is_some(), "{seed}, {kind:?}: {request:?}");
        let counts = found.iter_mut().zip(Unproven::ALL);
        let counts = counts.filter(|(_, one)| reason == Some(*one));
        counts.for_each(|(count, _)| *count += 1);
    }
    Ok(found)
}

#[test]
fn of_twenty_thousand_forged_proofs_none_is_right() {
    let found = refused(0..20_000).unwrap();
    // Every reason is among them, or the test would show little.
    assert!(found.iter().all(|count| *count > 100), "{found:?}");
}

mod functional {
    use std::thread;

    #[test]
    fn of_a_million_forged_proofs_none_is_right() {
        let share: u64 = if cfg!(debug_assertions) {
            5_000
        } else {
            125_000
        };
        thread::scope(|scope| {
            for part in 0..8 {
                scope.spawn(move || {
                    let found = super::refused(part * share..(part + 1) * share).unwrap();
                    assert_eq!(found.iter().sum::<u64>(), share);
                });
            }
        });
    }
}
