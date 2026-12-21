//! The million random requests of specs/022-event-bus-phases SC-005, in the timing tests: they take
//! a minute in a build with coverage, so the ordinary tests check ten thousand.

use crate::random_requests::none_passes_a_cookie_a_credential_or_an_address;

#[test]
fn of_a_million_random_requests_none_passes_a_cookie_a_credential_or_an_address() {
    none_passes_a_cookie_a_credential_or_an_address(1_000_000);
}
