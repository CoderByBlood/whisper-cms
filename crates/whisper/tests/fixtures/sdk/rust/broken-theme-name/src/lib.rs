//! Names a route that there is not.

use whispercms::theme::{Answer, Request, Site};

fn any(_: &Request, _: &impl Site) -> Answer {
    Answer::page("page")
}

whispercms::theme! {
    fallback: any,
    front_page: any,
}
