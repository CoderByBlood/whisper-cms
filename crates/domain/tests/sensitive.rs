//! Contract tests for `Sensitive<T>` (contracts/library-api.md; data-model.md `Sensitive.value`;
//! FR-010, SC-003).

use domain::{REDACTED, Sensitive};

#[test]
fn every_text_form_is_the_redaction_marker() {
    let secret = Sensitive::new("hunter2");
    assert_eq!(REDACTED, "[redacted]");
    assert_eq!(format!("{secret}"), REDACTED);
    assert_eq!(format!("{secret:?}"), REDACTED);
    assert_eq!(format!("{secret:#?}"), REDACTED);
    assert_eq!(format!("{secret:>20}"), REDACTED);
    assert_eq!(secret.to_string(), REDACTED);
}

#[derive(Debug)]
#[expect(dead_code, reason = "read only through Debug")]
struct Credentials {
    user: &'static str,
    password: Sensitive<String>,
}

#[test]
fn a_derived_debug_of_a_holder_redacts_it() {
    let credentials = Credentials {
        user: "ada",
        password: Sensitive::new("hunter2".to_owned()),
    };
    let text = format!("{credentials:?}");
    assert!(text.contains("ada"), "{text}");
    assert!(text.contains(REDACTED), "{text}");
    assert!(!text.contains("hunter2"), "{text}");
}

#[derive(Debug)]
struct LoginError {
    password: Sensitive<&'static str>,
}

impl std::fmt::Display for LoginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "password {} was rejected", self.password)
    }
}

impl std::error::Error for LoginError {}

#[test]
fn an_error_message_holding_one_redacts_it() {
    let error = LoginError {
        password: Sensitive::new("hunter2"),
    };
    assert_eq!(error.to_string(), "password [redacted] was rejected");
    assert!(!format!("{error:?}").contains("hunter2"));
}

#[test]
fn the_value_is_available_when_asked_for_explicitly() {
    let secret = Sensitive::new(String::from("hunter2"));
    assert_eq!(secret.expose(), "hunter2");
    let copy = secret.clone();
    assert_eq!(copy.into_exposed(), "hunter2");
    let converted: Sensitive<u32> = 42.into();
    assert_eq!(*converted.expose(), 42);
}
