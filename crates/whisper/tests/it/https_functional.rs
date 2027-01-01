//! Renewals of a certificate go unnoticed (specs/019-ingress-controller SC-011). They take a minute.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use jiff::SignedDuration;
use testkit::acme::AcmeServer;

use crate::encrypted::HOST;
use crate::serve_automatic::Scene;
use crate::serve_https::visit;

#[test]
fn three_renewals_go_unnoticed() {
    let scene = Scene::new();
    // A third before its end is after 20 seconds.
    scene.authority.give(SignedDuration::from_secs(30));
    let server = scene.start();
    let (stopping, whole) = (AtomicBool::new(false), AtomicUsize::new(0));
    let started = Instant::now();
    thread::scope(|scope| {
        for _ in 0..10 {
            scope.spawn(|| {
                while !stopping.load(Ordering::SeqCst) {
                    let issuer = scene.authority.issuer();
                    let reply = visit(scene.listen, issuer, HOST, "/nothing/");
                    assert_eq!(reply.unwrap().status, 404);
                    whole.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
        while given(&scene.authority) < 4 && started.elapsed() < Duration::from_secs(180) {
            thread::sleep(Duration::from_millis(100));
        }
        thread::sleep(Duration::from_secs(2));
        stopping.store(true, Ordering::SeqCst);
    });
    let elapsed = started.elapsed();
    println!(
        "{} requests during three renewals in {elapsed:?}",
        whole.into_inner()
    );
    assert!(given(&scene.authority) >= 4, "{elapsed:?}");
    server.kill();
}

/// How many certificates were ordered.
fn given(authority: &AcmeServer) -> usize {
    authority.ordered().len()
}
