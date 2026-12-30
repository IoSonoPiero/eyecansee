//! Audit 30/12: servers that go on for ever, or that repeat what they were given. Against the server
//! of `fake.rs`.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::fake;
use crate::ftp::Server;
use crate::source::Store;
use crate::transfer::Progress;

/// The folder `dir` of `op`, whose listing comes a piece at a time (`steps`), looked through as for a
/// copy, and Cancel pressed while its first piece is waited for: over, with no piece given.
pub(crate) async fn cancelled_while_listed(op: Store, dir: &'static str, steps: &crate::test_wait::Steps) {
    let p = Arc::new(Progress::default());
    let of_walk = p.clone();
    let walking = tokio::spawn(async move { op.walk(dir, &of_walk).await });
    let wait = crate::test_wait::Wait::new();
    while !steps.held() {
        wait.check(|| "the first piece of the listing asked".into());
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    p.cancel.store(true, Ordering::Relaxed);
    let r = tokio::time::timeout(crate::test_wait::limit(60), walking).await.expect("Cancel not heeded while a folder is listed");
    assert_eq!(r.unwrap().map_err(|e| e.0), Err("error-cancelled"));
}

/// T30c.1: Cancel of a copy while a folder of the server is being listed.
#[test]
fn cancel_stops_a_folder_being_listed() {
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(cancelled_while_listed(Store::Ftp(Server::shared(target)), "slow-list/", &seen.steps));
    seen.steps.open();
}

/// T30b.2: a server that repeats the password (a made-up one) in its refusal: not in the error.
#[test]
fn a_password_repeated_by_the_server_is_not_in_the_error() {
    let (target, _seen) = fake::start();
    let server = Server::shared(crate::ftp::Target { password: "aloud-made-up-password".into(), ..target });
    let (id, detail) = tokio::runtime::Runtime::new().unwrap().block_on(server.size("loop/a.jpg")).unwrap_err();
    assert_eq!(id, "error-detail");
    assert!(detail.contains("no room for *** now"), "{detail}");
}
