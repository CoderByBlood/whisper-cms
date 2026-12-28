//! Contract tests of proofs (specs/027-plugin-endpoints data-model.md `ProofKey`, `Pending`,
//! `Proven`, `Unproven`; research R8). The messages of `fixtures/proofs/signed.json` were signed by the
//! Python program beside it.

use base64ct::{Base64, Encoding as _};
use domain::configuration::InvalidValue;
use domain::endpoint::{Endpoint, HeaderName, WrittenEndpoint, WrittenProof};
use domain::proof::{Form, ProofKey, ProofKind, Proven, Unproven};
use domain::secrets::SecretValue;
use jiff::Timestamp;
use proptest::prelude::*;

type Headers = Vec<(String, String)>;

fn key(by: &ProofKind, secret: &str) -> Result<ProofKey, InvalidValue> {
    SecretValue::new(secret.as_bytes().to_vec()).and_then(|secret| ProofKey::new(by, &secret))
}

fn token(header: &str) -> Result<ProofKind, InvalidValue> {
    HeaderName::new(header).map(ProofKind::Token)
}

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap_or_default()
}

fn check(
    key: &ProofKey,
    headers: &[(String, String)],
    second: i64,
    message: &[u8],
) -> Result<(), Unproven> {
    let headers: Vec<(&str, &[u8])> = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_bytes()))
        .collect();
    key.begin(&headers, at(second))?.finish(message).map(|_| ())
}

fn with(headers: &[(&str, &str)]) -> Headers {
    let owned = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
    headers.iter().map(owned).collect()
}

/// A secret that every form takes.
const SECRET: &str = concat!("whsec_", "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=");
const NOW: i64 = 1_766_484_000;

fn kinds() -> Vec<ProofKind> {
    let tokens = ["authorization", "x-gitlab-token"];
    let tokens = tokens.into_iter().filter_map(|name| token(name).ok());
    Form::ALL
        .map(ProofKind::Signature)
        .into_iter()
        .chain(tokens)
        .collect()
}

#[test]
fn the_examples_of_the_services_are_right() {
    let github = key(
        &ProofKind::Signature(Form::Github),
        "It's a Secret to Everybody",
    )
    .unwrap();
    let signature = "sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";
    let headers = with(&[("X-Hub-Signature-256", signature)]);
    assert_eq!(check(&github, &headers, 0, b"Hello, World!"), Ok(()));
    assert_eq!(
        check(&github, &headers, 0, b"Hello, World"),
        Err(Unproven::Wrong)
    );

    let slack = key(
        &ProofKind::Signature(Form::Slack),
        "8f742231b10e8888abcd99yyyzzz85a5",
    )
    .unwrap();
    let message = b"token=xyzz0WbapA4vBCDEFasx0q6G&team_id=T1DC2JH3J&team_domain=testteamnow&channel_id=G8PSS9T3V&channel_name=foobar&user_id=U2CERLKJA&user_name=roadrunner&command=%2Fwebhook-collect&text=&response_url=https%3A%2F%2Fhooks.slack.com%2Fcommands%2FT1DC2JH3J%2F397700885554%2F96rGlfmibIGlgcZRskXaIFfN&trigger_id=398738663015.47445629121.803a0bc887a14d10d2c447fce8b6703c";
    let headers = with(&[
        ("X-Slack-Request-Timestamp", "1531420618"),
        (
            "X-Slack-Signature",
            "v0=a2114d57b48eac39b9ad189dd8316235a7b4a8d21a10bd27519666489c69b503",
        ),
    ]);
    assert_eq!(check(&slack, &headers, 1_531_420_618, message), Ok(()));
}

#[test]
fn what_another_program_signed_is_right_and_right_only_as_it_is() {
    let signed: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/proofs/signed.json")).unwrap();
    let signed = signed.as_array().unwrap();
    assert_eq!(signed.len(), 24);
    for one in signed {
        let form = Form::named(one["form"].as_str().unwrap()).unwrap();
        let secret: Vec<String> = serde_json::from_value(one["secret"].clone()).unwrap();
        let key = key(&ProofKind::Signature(form), &secret.concat()).unwrap();
        let headers: Headers = serde_json::from_value(one["headers"].clone()).unwrap();
        let message = Base64::decode_vec(one["message"].as_str().unwrap()).unwrap();
        let time = one["time"].as_i64().unwrap();
        assert_eq!(check(&key, &headers, time, &message), Ok(()), "{form}");
        let longer = [message.as_slice(), b"\n"].concat();
        assert_eq!(
            check(&key, &headers, time, &longer),
            Err(Unproven::Wrong),
            "{form}"
        );
    }
}

#[test]
fn a_time_may_be_five_minutes_off_in_either_direction() {
    for form in [Form::Stripe, Form::Slack, Form::StandardWebhooks] {
        let key = key(&ProofKind::Signature(form), SECRET).unwrap();
        let headers = key.sign(b"message", "m_1", at(NOW));
        for (second, expected) in [
            (NOW - 300, Ok(())),
            (NOW + 300, Ok(())),
            (NOW - 301, Err(Unproven::Time)),
            (NOW + 301, Err(Unproven::Time)),
        ] {
            assert_eq!(
                check(&key, &headers, second, b"message"),
                expected,
                "{form}"
            );
        }
    }
    for form in [Form::Github, Form::Forgejo, Form::Shopify] {
        let key = key(&ProofKind::Signature(form), SECRET).unwrap();
        let headers = key.sign(b"message", "m_1", at(NOW));
        assert_eq!(check(&key, &headers, 0, b"message"), Ok(()), "{form}");
    }
}

#[test]
fn one_right_signature_among_several_is_enough() {
    let right = |form| {
        let key = key(&ProofKind::Signature(form), SECRET).unwrap();
        let headers = key.sign(b"message", "m_1", at(NOW));
        (key, headers)
    };
    let zeros = "0".repeat(64);
    let (key, headers) = right(Form::Stripe);
    let (time, signature) = headers[0].1.split_once(',').unwrap();
    let several = with(&[(
        "stripe-signature",
        &format!("{time},v1={zeros},{signature},v0=unknown"),
    )]);
    assert_eq!(check(&key, &several, NOW, b"message"), Ok(()));

    let (key, mut headers) = right(Form::StandardWebhooks);
    let wrong = Base64::encode_string(&[0; 32]);
    headers[1].1 = format!("v1a,unknown v1,{wrong} {}", headers[1].1);
    assert_eq!(check(&key, &headers, NOW, b"message"), Ok(()));
    headers[1].1 = format!("v1,{wrong}");
    assert_eq!(check(&key, &headers, NOW, b"message"), Err(Unproven::Wrong));
}

#[test]
fn a_header_that_is_missing_repeated_or_no_text_proves_nothing() {
    for by in kinds() {
        let key = key(&by, SECRET).unwrap();
        let right = key.sign(b"message", "m_1", at(NOW));
        assert_eq!(check(&key, &right, NOW, b"message"), Ok(()), "{by:?}");
        for at in 0..right.len() {
            let mut fewer = right.clone();
            let one = fewer.remove(at);
            assert_eq!(
                check(&key, &fewer, NOW, b"message"),
                Err(Unproven::Missing),
                "{by:?}"
            );
            let mut twice = right.clone();
            twice.push((one.0.to_uppercase(), one.1));
            assert_eq!(
                check(&key, &twice, NOW, b"message"),
                Err(Unproven::Repeated),
                "{by:?}"
            );
        }
        let bytes = right.iter().map(|(name, _)| (name.as_str(), &b"\xff"[..]));
        let bytes = key.begin(&bytes.collect::<Vec<_>>(), at(NOW));
        assert_eq!(bytes.err(), Some(Unproven::Malformed), "{by:?}");
    }
}

/// Headers that are not written as the forms say.
fn malformed() -> Vec<(Form, Vec<(&'static str, String)>)> {
    let hex = "0".repeat(64);
    let base64 = Base64::encode_string(&[0; 32]);
    let short = Base64::encode_string(&[0; 31]);
    let now = NOW.to_string();
    vec![
        (Form::Github, vec![("x-hub-signature-256", hex.clone())]),
        (
            Form::Github,
            vec![("x-hub-signature-256", format!("sha256={}", &hex[1..]))],
        ),
        (
            Form::Github,
            vec![("x-hub-signature-256", format!("sha256=+{}", &hex[1..]))],
        ),
        (
            Form::Forgejo,
            vec![("x-forgejo-signature", format!("sha256={hex}"))],
        ),
        (
            Form::Forgejo,
            vec![("x-forgejo-signature", hex[1..].to_owned())],
        ),
        (Form::Shopify, vec![("shopify-hmac-sha256", hex.clone())]),
        (Form::Shopify, vec![("shopify-hmac-sha256", short)]),
        (Form::Shopify, vec![("shopify-hmac-sha256", "?".to_owned())]),
        (
            Form::Stripe,
            vec![("stripe-signature", format!("v1={hex}"))],
        ),
        (Form::Stripe, vec![("stripe-signature", format!("t={now}"))]),
        (
            Form::Stripe,
            vec![("stripe-signature", format!("t={now},v1"))],
        ),
        (
            Form::Stripe,
            vec![("stripe-signature", format!("t={now},v1=1"))],
        ),
        (
            Form::Stripe,
            vec![("stripe-signature", format!("t={now},t={now},v1={hex}"))],
        ),
        (
            Form::Stripe,
            vec![("stripe-signature", format!("t=+{now},v1={hex}"))],
        ),
        (
            Form::Stripe,
            vec![("stripe-signature", format!("t=,v1={hex}"))],
        ),
        (
            Form::Slack,
            vec![
                ("x-slack-signature", hex.clone()),
                ("x-slack-request-timestamp", now.clone()),
            ],
        ),
        (
            Form::Slack,
            vec![
                ("x-slack-signature", format!("v0={hex}")),
                ("x-slack-request-timestamp", "soon".to_owned()),
            ],
        ),
        (
            Form::StandardWebhooks,
            vec![
                ("webhook-id", String::new()),
                ("webhook-timestamp", now.clone()),
                ("webhook-signature", format!("v1,{base64}")),
            ],
        ),
        (
            Form::StandardWebhooks,
            vec![
                ("webhook-id", "m_1".to_owned()),
                ("webhook-timestamp", now.clone()),
                ("webhook-signature", format!("v2,{base64}")),
            ],
        ),
        (
            Form::StandardWebhooks,
            vec![
                ("webhook-id", "m_1".to_owned()),
                ("webhook-timestamp", now),
                ("webhook-signature", "v1,?".to_owned()),
            ],
        ),
    ]
}

#[test]
fn a_signature_that_is_badly_written_proves_nothing() {
    for (form, headers) in malformed() {
        let key = key(&ProofKind::Signature(form), SECRET).unwrap();
        let headers: Headers = headers
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect();
        let found = check(&key, &headers, NOW, b"message");
        assert_eq!(found, Err(Unproven::Malformed), "{form} {headers:?}");
    }
}

#[test]
fn a_token_is_the_secret_itself() {
    let gitlab = key(&token("X-Gitlab-Token").unwrap(), "made-up").unwrap();
    for (given, expected) in [
        ("made-up", Ok(())),
        ("made-u", Err(Unproven::Wrong)),
        ("made-up ", Err(Unproven::Wrong)),
        ("", Err(Unproven::Wrong)),
    ] {
        let headers = with(&[("X-Gitlab-Token", given)]);
        assert_eq!(check(&gitlab, &headers, NOW, b"any"), expected, "{given}");
    }
    let bearer = key(&token("Authorization").unwrap(), "made-up").unwrap();
    for (given, expected) in [
        ("Bearer made-up", Ok(())),
        ("bearer  made-up", Ok(())),
        ("Bearer made-up2", Err(Unproven::Wrong)),
        ("Basic made-up", Err(Unproven::Malformed)),
        ("made-up", Err(Unproven::Malformed)),
    ] {
        let headers = with(&[("authorization", given)]);
        assert_eq!(check(&bearer, &headers, NOW, b"any"), expected, "{given}");
    }
}

#[test]
fn a_secret_that_cannot_be_one_is_refused_without_showing_it() {
    let standard = ProofKind::Signature(Form::StandardWebhooks);
    let of = |bytes: usize| format!("whsec_{}", Base64::encode_string(&vec![7; bytes]));
    for bytes in [24, 64] {
        assert!(key(&standard, &of(bytes)).is_ok(), "{bytes}");
        assert!(key(&standard, of(bytes).trim_start_matches("whsec_")).is_ok());
    }
    let token = token("x-key").unwrap();
    for (by, secret) in [
        (&standard, of(23)),
        (&standard, of(65)),
        (&standard, "whsec_not base64".to_owned()),
        (&token, "two words".to_owned()),
        (&token, "line\n".to_owned()),
        (&token, "é".to_owned()),
    ] {
        let error = key(by, &secret).unwrap_err();
        assert!(matches!(error, InvalidValue::Malformed { .. }));
        assert!(!error.to_string().contains(&secret), "{error}");
    }
    let bytes = SecretValue::new(vec![0xff; 40]).unwrap();
    assert!(ProofKey::new(&standard, &bytes).is_err());
    // Any other secret can sign, however long it is.
    let long = "a".repeat(100);
    let github = key(&ProofKind::Signature(Form::Github), &long).unwrap();
    let headers = github.sign(b"m", "", at(0));
    // printf m | openssl dgst -sha256 -hmac "$(printf 'a%.0s' {1..100})"
    assert_eq!(
        headers[0].1,
        format!(
            "sha256={}",
            include_str!("../fixtures/proofs/long.txt").trim()
        )
    );
}

#[test]
fn no_text_form_shows_a_secret() {
    for by in kinds() {
        let key = key(&by, SECRET).unwrap();
        let headers = key.sign(b"message", "m_1", at(NOW));
        let headers: Vec<_> = headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_bytes()))
            .collect();
        let pending = key.begin(&headers, at(NOW)).unwrap();
        assert_eq!(format!("{key:?}"), "[redacted]");
        assert_eq!(format!("{pending:?}"), "Pending([redacted])");
    }
}

#[test]
fn only_an_endpoint_that_needs_no_proof_does_without() {
    let written = WrittenEndpoint {
        method: Some("POST"),
        path: Some("paid"),
        ..WrittenEndpoint::default()
    };
    let open = Endpoint::read(&written).unwrap();
    let proven = Proven::needless(&open, b"message".to_vec()).unwrap();
    assert_eq!(proven.message(), b"message");
    assert_eq!(proven.into_message(), b"message");
    let proof = WrittenProof {
        signature: Some("github"),
        secret: Some("signing"),
        ..WrittenProof::default()
    };
    let closed = WrittenEndpoint {
        proof: Some(proof),
        ..written
    };
    assert_eq!(
        Proven::needless(&Endpoint::read(&closed).unwrap(), ()),
        None
    );
}

#[test]
fn every_reason_has_a_name_and_a_sentence() {
    let names = Unproven::ALL.map(Unproven::as_str);
    assert_eq!(names, ["missing", "malformed", "repeated", "time", "wrong"]);
    assert!(Unproven::ALL.iter().all(|one| !one.to_string().is_empty()));
}

proptest! {
    #[test]
    fn what_is_signed_is_right_and_any_changed_bit_is_wrong(
        which in 0_usize..7,
        message in prop::collection::vec(any::<u8>(), 1..200),
        bit in any::<prop::sample::Index>(),
    ) {
        let by = &kinds()[which];
        let key = key(by, SECRET).unwrap();
        let headers = key.sign(&message, "m_1", at(NOW));
        prop_assert_eq!(check(&key, &headers, NOW, &message), Ok(()));
        let mut changed = message.clone();
        let bit = bit.index(message.len() * 8);
        changed[bit / 8] ^= 1 << (bit % 8);
        let expected = match by {
            ProofKind::Signature(_) => Err(Unproven::Wrong),
            // A token says nothing about the message.
            ProofKind::Token(_) => Ok(()),
        };
        prop_assert_eq!(check(&key, &headers, NOW, &changed), expected);
    }
}
