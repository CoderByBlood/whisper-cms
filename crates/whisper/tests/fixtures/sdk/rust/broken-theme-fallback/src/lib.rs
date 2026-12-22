//! Has no fallback.

use whispercms::theme::{Answer, Request, Site};

fn any(_: &Request, _: &impl Site) -> Answer {
    Answer::page("page")
}

whispercms::theme! {
    home: any,
}
