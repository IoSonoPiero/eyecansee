//! Audit 30/12: servers that go on for ever, or that repeat what they were given. Against the server
//! of `fake.rs`.

use super::fake;
use crate::ftp::Server;

/// T30b.2: a server that repeats the password (a made-up one) in its refusal: not in the error.
#[test]
fn a_password_repeated_by_the_server_is_not_in_the_error() {
    let (target, _seen) = fake::start();
    let server = Server::shared(crate::ftp::Target { password: "aloud-made-up-password".into(), ..target });
    let (id, detail) = tokio::runtime::Runtime::new().unwrap().block_on(server.size("loop/a.jpg")).unwrap_err();
    assert_eq!(id, "error-detail");
    assert!(detail.contains("no room for *** now"), "{detail}");
}
