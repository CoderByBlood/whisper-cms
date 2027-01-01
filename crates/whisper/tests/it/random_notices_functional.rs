//! Of ten thousand notices that nobody proves, or that are too large, none makes the server fetch
//! (specs/039-live-content-updates SC-011, FR-006). So many need a release build.

use domain::notice::NoticeSender;

use crate::live_notice::{SECRET, notify, pushed};
use crate::living::taken_up;
use crate::notices::{noticed, ten_thousand};

#[test]
fn ten_thousand_notices_without_a_proof_make_it_do_nothing() {
    let (site, remote, server) = noticed();
    let commit = pushed(&site, 0);
    let before = remote.requests();
    ten_thousand(&server);
    assert_eq!(remote.requests(), before);
    let log = server.log();
    assert!(!log.contains("the remote was fetched"), "{log}");
    let refused = log.matches("a notice of new commits was refused").count();
    assert!((4..=12).contains(&refused), "{refused}: {log}");
    // One that is right does.
    let right = notify(&server, NoticeSender::Github, SECRET, b"{}");
    assert_eq!(right.status, 202);
    taken_up(&server, &commit);
}
