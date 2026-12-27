//! Contract tests of the host's values as a theme reads them (specs/025-theme-runtime research R5).

use domain::template::Value;
use domain::theme::to_json;

#[test]
fn every_text_is_one_that_json_can_hold_and_reads_back_as_it_was() {
    let controls = (0..=0x7f_u8).map(|byte| format!("a{}b", char::from(byte)));
    let others = ["", "plain", "\\\"", "é\u{2028}\u{10ffff}"].map(str::to_owned);
    for text in controls.chain(others) {
        let written = to_json(&Value::text(&text), "found");
        // The same bytes as any other writer of JSON.
        assert_eq!(written, serde_json::Value::from(text.as_str()).to_string());
    }
}
