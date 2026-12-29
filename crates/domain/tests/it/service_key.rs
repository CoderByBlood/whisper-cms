//! Contract tests of the key of a service (specs/028-outbound-network data-model.md `ServiceKey`,
//! research R9).

#![expect(clippy::expect_used, reason = "test helpers: a failure fails the test")]

use base64ct::{Base64, Base64UrlUnpadded, Encoding as _};
use domain::configuration::InvalidValue;
use domain::endpoint::HeaderName;
use domain::secrets::SecretValue;
use domain::service::{KeyKind, ServiceAnswer, ServiceKey};

/// Has characters that both kinds of base64 write in different ways, and that addresses escape.
const SECRET: &str = "k?~>k/key+7";

fn kinds() -> [KeyKind; 3] {
    [
        KeyKind::Bearer,
        KeyKind::Header(HeaderName::new("X-Api-Key").expect("a right name")),
        KeyKind::User("api".to_owned()),
    ]
}

fn key(by: &KeyKind, secret: &[u8]) -> Result<ServiceKey, InvalidValue> {
    let secret = SecretValue::new(secret.to_vec()).expect("a right secret");
    ServiceKey::new(by, &secret)
}

fn answer(headers: &[(&str, &str)], content: &[u8]) -> ServiceAnswer {
    let headers = headers.iter();
    let headers = headers.map(|(name, value)| ((*name).to_owned(), value.as_bytes().to_vec()));
    ServiceAnswer::new(200, headers.collect(), content.to_vec()).expect("a right answer")
}

#[test]
fn a_key_is_sent_as_the_manifest_says() {
    let sent = kinds().map(|by| {
        let key = key(&by, b"open sesame").expect("a right key");
        (key.header().to_owned(), key.value().to_owned())
    });
    let expected = [
        ("authorization", "Bearer open sesame"),
        ("x-api-key", "open sesame"),
        ("authorization", "Basic YXBpOm9wZW4gc2VzYW1l"),
    ];
    assert_eq!(
        sent,
        expected.map(|(name, value)| (name.to_owned(), value.to_owned()))
    );
}

#[test]
fn a_secret_that_cannot_be_a_key_is_refused_without_showing_it() {
    for by in kinds() {
        assert!(key(&by, b"8 bytes!").is_ok());
        for secret in [
            b"7 bytes".as_slice(),
            b"a-long-secret\n",
            b"a-long-secret\r\nX-Other: 1",
            b" a-long-secret",
            b"a-long-\tsecret",
            "a-löng-secret".as_bytes(),
            b"a-long-secret\xff",
        ] {
            let error = key(&by, secret).err().map(|error| error.to_string());
            let error = error.unwrap_or_default();
            assert!(error.starts_with("must have"), "{error}");
            assert!(!error.contains("long-"), "{error}");
        }
    }
}

#[test]
fn no_text_form_shows_a_key() {
    let key = key(&KeyKind::Bearer, SECRET.as_bytes()).expect("a right key");
    assert_eq!(format!("{key:?}"), "[redacted]");
}

/// Every way in which a service may give a secret back that is looked for.
#[test]
fn a_key_is_found_in_every_form() {
    let percent = SECRET.replace('?', "%3F").replace('/', "%2f");
    let mut forms = vec![SECRET.to_owned(), percent];
    for before in ["", "a", "ab", "abc", "user:"] {
        for after in ["", "z", "zz"] {
            let text = format!("{before}{SECRET}{after}");
            let base64 = Base64::encode_string(text.as_bytes());
            forms.push(base64.replace('+', "%2B").replace('/', "%2F"));
            forms.push(base64);
            forms.push(Base64UrlUnpadded::encode_string(text.as_bytes()));
        }
    }
    for by in kinds() {
        let key = key(&by, SECRET.as_bytes()).expect("a right key");
        forms.push(key.value().to_owned());
        for form in &forms {
            let content = format!("{{\"you\": \"100% {form}\"}}");
            assert!(key.is_in(&answer(&[], content.as_bytes())), "{form}");
            assert!(key.is_in(&answer(&[("x-echo", form)], b"")), "{form}");
            let mut binary = vec![0xff; 70_000];
            binary.extend_from_slice(form.as_bytes());
            assert!(key.is_in(&answer(&[], &binary)), "{form}");
        }
    }
}

#[test]
fn what_is_not_the_key_is_not_found() {
    let key = key(&KeyKind::User("api".to_owned()), SECRET.as_bytes()).expect("a right key");
    let part = SECRET.get(1..).unwrap_or_default();
    // Some characters of a form are not enough: another text could have them too.
    let base64 = Base64::encode_string(SECRET.as_bytes());
    // Those that have only bits of the key: a character has 6 bits.
    let own = SECRET.len() * 8 / 6;
    let (start, end) = (&base64[..own - 1], &base64[4..]);
    for content in [
        start,
        end,
        "",
        "api",
        "%",
        "%4",
        "%zz k?~>",
        part,
        "Basic YXBpOg==",
    ] {
        let given = answer(&[("x-user", "api")], content.as_bytes());
        assert!(!key.is_in(&given), "{content}");
    }
}
