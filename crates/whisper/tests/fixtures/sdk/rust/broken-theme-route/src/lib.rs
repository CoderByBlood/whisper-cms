//! Has two routes for the same addresses.

use whispercms::theme::{Answer, Request, Site};

fn any(_: &Request, _: &impl Site) -> Answer {
    Answer::page("page")
}

whispercms::theme! {
    fallback: any,
    address("/a/{one}/"): any,
    address("/a/{two}/"): any,
}
