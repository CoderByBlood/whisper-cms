//! Contract tests of notices (specs/039-live-content-updates data-model.md `NoticeSender`, `NoticeSecret`; research
//! R12). Of the three, only GitHub publishes a whole example, which is in `proof.rs`; those here were signed by a
//! Python program, as the documentation of each says.

use base64ct::{Base64, Encoding as _};
use domain::configuration::InvalidValue;
use domain::notice::{NoticeSecret, NoticeSender};
use domain::proof::{ProofKey, Unproven};
use domain::secrets::SecretValue;
use jiff::Timestamp;
use proptest::prelude::*;

const NOW: i64 = 1_766_484_000;

/// A secret of 32 characters, and a signing token of GitLab.
const SECRET: &str = "0123456789abcdef0123456789ABCDEF";
const TOKEN: &str = concat!("whsec_", "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=");

fn secret(text: &str) -> Result<NoticeSecret, InvalidValue> {
    SecretValue::new(text.as_bytes().to_vec()).and_then(NoticeSecret::new)
}

fn key(sender: NoticeSender, text: &str) -> Result<ProofKey, InvalidValue> {
    secret(text)?.key(sender)
}

/// Checks a message that comes in `pieces` with these `headers`, `later` seconds after [`NOW`].
fn check(
    key: &ProofKey,
    headers: &[(String, String)],
    later: i64,
    pieces: &[&[u8]],
) -> Result<(), Unproven> {
    let headers: Vec<(&str, &[u8])> = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_bytes()))
        .collect();
    let moment = Timestamp::from_second(NOW + later).unwrap_or_default();
    let mut pending = key.begin(&headers, moment)?;
    for piece in pieces {
        pending.read(piece);
    }
    pending.end()
}

/// Each sender, with each secret that says how it proves itself.
fn all() -> [(NoticeSender, &'static str); 4] {
    [
        (NoticeSender::Github, SECRET),
        (NoticeSender::Gitlab, SECRET),
        (NoticeSender::Gitlab, TOKEN),
        (NoticeSender::Forgejo, SECRET),
    ]
}

#[test]
fn each_sender_has_a_name_of_its_own() {
    let names = NoticeSender::ALL.map(|sender| sender.to_string());
    assert_eq!(names, ["github", "gitlab", "forgejo"]);
    for sender in NoticeSender::ALL {
        assert_eq!(NoticeSender::named(sender.as_str()), Some(sender));
    }
    for other in ["", "GitHub", "gitea", "github "] {
        assert_eq!(NoticeSender::named(other), None, "{other}");
    }
}

#[test]
fn a_secret_that_could_be_guessed_is_refused_without_being_shown() {
    let ten = "0123456789".repeat(4);
    for right in [
        SECRET,
        TOKEN,
        ten.as_str(),
        "whsecure-0123456789-0123456789-0123",
    ] {
        assert!(secret(right).is_ok(), "{right}");
    }
    let nine = "012345678".repeat(40);
    let not_ascii = format!("{SECRET}ä");
    let short_key = format!(
        "whsec_{}",
        Base64::encode_string(b"twenty-three bytes: 23.")
    );
    for (wrong, rule) in [
        (&SECRET[..31], "at least 32 characters"),
        (nine.as_str(), "at least 10 different"),
        ("0123456789abcdef 0123456789ABCDEF", "visible ASCII"),
        ("0123456789abcdef0123456789ABCDEF\n", "without a line end"),
        (not_ascii.as_str(), "visible ASCII"),
        (
            "whsec_0123456789-0123456789-0123456789",
            "base64 of 24 to 64 bytes",
        ),
        (short_key.as_str(), "base64 of 24 to 64 bytes"),
    ] {
        let error = secret(wrong).err().map(|error| error.to_string());
        let error = error.unwrap_or_default();
        assert!(error.contains(rule), "{wrong}: {error}");
        assert!(!error.contains(wrong), "{error}");
    }
    let printed = secret(SECRET).map(|secret| format!("{secret:?}"));
    assert_eq!(printed.as_deref(), Ok("[redacted]"));
}

#[test]
fn what_another_program_signed_is_right() {
    let signed: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/proofs/notices.json")).unwrap();
    let signed = signed.as_array().unwrap();
    assert_eq!(signed.len(), 12);
    for one in signed {
        let sender = NoticeSender::named(one["from"].as_str().unwrap()).unwrap();
        let parts: Vec<String> = serde_json::from_value(one["secret"].clone()).unwrap();
        let key = key(sender, &parts.concat()).unwrap();
        let headers: Vec<(String, String)> =
            serde_json::from_value(one["headers"].clone()).unwrap();
        let message = Base64::decode_vec(one["message"].as_str().unwrap()).unwrap();
        assert_eq!(check(&key, &headers, 0, &[&message]), Ok(()), "{one}");
        let longer = check(&key, &headers, 0, &[&message, b"\n"]);
        let has_token = headers.iter().any(|(name, _)| name == "X-Gitlab-Token");
        // A token says nothing about the message, in which nothing matters.
        let expected = if has_token {
            Ok(())
        } else {
            Err(Unproven::Wrong)
        };
        assert_eq!(longer, expected, "{one}");
    }
}

#[test]
fn each_header_is_needed_once_and_as_it_should_be() {
    for (sender, text) in all() {
        let key = key(sender, text).unwrap();
        let headers = key.sign(b"message", "m_1", Timestamp::from_second(NOW).unwrap());
        assert_eq!(check(&key, &headers, 0, &[b"message"]), Ok(()), "{sender}");
        for at in 0..headers.len() {
            let mut without = headers.clone();
            let removed = without.remove(at);
            let missing = check(&key, &without, 0, &[b"message"]);
            assert_eq!(missing, Err(Unproven::Missing), "{sender}: {}", removed.0);
            let mut twice = headers.clone();
            twice.push(removed);
            let twice = check(&key, &twice, 0, &[b"message"]);
            assert_eq!(twice, Err(Unproven::Repeated), "{sender}");
            let mut other = headers.clone();
            other[at].1 = "?".to_owned();
            let other = check(&key, &other, 0, &[b"message"]);
            assert!(
                matches!(other, Err(Unproven::Malformed | Unproven::Wrong)),
                "{sender}: {other:?}"
            );
        }
        // Only the signing token of GitLab says when.
        let late = check(&key, &headers, 301, &[b"message"]);
        let expected = if text == TOKEN {
            Err(Unproven::Time)
        } else {
            Ok(())
        };
        assert_eq!(late, expected, "{sender}");
    }
}

/// The proof of one sender is none of another, whoever has the secret.
#[test]
fn a_sender_does_not_stand_in_for_another() {
    for (one, other) in [
        (NoticeSender::Github, NoticeSender::Gitlab),
        (NoticeSender::Gitlab, NoticeSender::Forgejo),
        (NoticeSender::Forgejo, NoticeSender::Github),
    ] {
        let headers = key(one, SECRET)
            .unwrap()
            .sign(b"", "", Timestamp::UNIX_EPOCH);
        let checked = check(&key(other, SECRET).unwrap(), &headers, 0, &[]);
        assert_eq!(checked, Err(Unproven::Missing), "{one} for {other}");
    }
}

proptest! {
    /// However a message comes, it is the same message, and every other one is another.
    #[test]
    fn a_message_in_pieces_is_the_message(
        message in prop::collection::vec(any::<u8>(), 0..400),
        ends in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
        changed in any::<prop::sample::Index>(),
    ) {
        let mut ends: Vec<usize> = ends.iter().map(|end| end.index(message.len() + 1)).collect();
        ends.sort_unstable();
        let mut pieces = Vec::new();
        let mut from = 0;
        for end in ends.into_iter().chain([message.len()]) {
            pieces.push(&message[from..end]);
            from = end;
        }
        for (sender, text) in all() {
            let key = key(sender, text).unwrap();
            let moment = Timestamp::from_second(NOW).unwrap();
            let headers = key.sign(&message, "m_1", moment);
            prop_assert_eq!(check(&key, &headers, 0, &pieces), Ok(()));
            let is_token = (sender, text) == (NoticeSender::Gitlab, SECRET);
            if !message.is_empty() && !is_token {
                let mut other = message.clone();
                other[changed.index(message.len())] ^= 1;
                prop_assert_eq!(check(&key, &headers, 0, &[&other]), Err(Unproven::Wrong));
            }
        }
    }
}
