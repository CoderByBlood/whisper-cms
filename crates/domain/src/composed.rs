//! Text in composed form (NFC), so that the same text always has the same bytes.

use unicode_normalization::UnicodeNormalization;

/// `text` in composed form. ASCII always is, and a server composes several texts for each request.
#[must_use]
pub fn composed(text: &str) -> String {
    if text.is_ascii() {
        text.to_owned()
    } else {
        text.nfc().collect()
    }
}

/// `text` in lowercase and composed form.
#[must_use]
pub fn lowercase(text: &str) -> String {
    if text.is_ascii() {
        text.to_ascii_lowercase()
    } else {
        text.chars().flat_map(char::to_lowercase).nfc().collect()
    }
}
