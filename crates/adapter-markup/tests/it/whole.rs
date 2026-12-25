//! Whole addresses in cleaned HTML, compared with what the tokenizer of a browser reads
//! (specs/031-feeds research R8).

use domain::html::{PermittedHtml, whole};
use proptest::prelude::*;

use crate::attacks::{additions, body, render};
use crate::reader::{Piece, pieces};

const SITE: &str = "https://example.com";
const OWN: &str = "https://example.com/hello/";

/// The whole address of `address`.
fn lead(address: &str) -> String {
    match address.chars().next() {
        Some('/') => format!("{SITE}{address}"),
        Some('#') => format!("{OWN}{address}"),
        _ => address.to_owned(),
    }
}

/// What a browser should read in place of `piece`.
fn expected(piece: Piece) -> Piece {
    let Piece::Open(element, attributes) = piece else {
        return piece;
    };
    let attributes = attributes.into_iter().map(|(name, value)| {
        let value = match PermittedHtml::address_use(&name) {
            None => value,
            Some(_) if name == "srcset" => {
                let all: Vec<_> = value.split(", ").map(lead).collect();
                all.join(", ")
            }
            Some(_) => lead(&value),
        };
        (name, value)
    });
    Piece::Open(element, attributes.collect())
}

proptest! {
    /// A browser reads the same tags and text, and every address of the site as a whole one.
    #[test]
    fn a_browser_finds_the_same_with_whole_addresses(body in body(), permitted in additions()) {
        let html = render(&body, &permitted).html;
        let wanted: Vec<_> = pieces(&html).into_iter().map(expected).collect();
        prop_assert_eq!(pieces(&whole(&html, SITE, OWN)), wanted, "{}", html);
    }
}
