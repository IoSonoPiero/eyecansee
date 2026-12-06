//! Audit 2.31 (17/11): the tries of `with!`, against the server of `fake.rs`. An idle connection
//! of the pool that the server closed in the meantime is replaced once by a new one; a new one
//! that fails is not tried again. Two requests at once open two connections (FT).

use std::sync::atomic::Ordering;

use super::fake;

/// The server closes an idle connection after its time: the next request, given that connection,
/// is made again on a new one and succeeds. A request whose connection breaks with no answer is
/// tried once more, on a new connection, then is an error: no endless loop, no connection kept.
#[test]
fn a_closed_idle_connection_is_replaced_once() {
    let (target, seen) = fake::start();
    let server = crate::ftp::Server::shared(target);
    let made = || seen.connections.load(Ordering::SeqCst);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        // Answered, then the server closes the connection, which goes back to the pool.
        assert_eq!(server.size("hang-up.jpg").await, Ok(10));
        assert_eq!((made(), server.idle.lock().unwrap().len()), (1, 1));
        // The idle connection is closed: a new one.
        assert_eq!(server.size("loop/a.jpg").await, Ok(10));
        assert_eq!((made(), server.idle.lock().unwrap().len()), (2, 1), "the closed connection replaced");
        // No answer: on the idle connection, then on a new one, which is not tried again.
        assert!(server.size("mute.jpg").await.is_err());
        assert_eq!((made(), server.idle.lock().unwrap().len()), (3, 0), "a new connection after the idle one, then the error");
        assert_eq!(server.size("loop/a.jpg").await, Ok(10));
        assert_eq!(made(), 4);
    });
}

/// FT (6/12): two requests at once open two connections. The server answers the SIZE of
/// `meet.jpg` only once both are open, and refuses it after a few seconds otherwise: a pool that
/// made the second request wait for the first connection fails here, it does not hang.
#[test]
fn two_requests_at_once_open_two_connections() {
    let (target, seen) = fake::start();
    let server = crate::ftp::Server::shared(target);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let both = async { tokio::join!(server.size("meet.jpg"), server.size("meet.jpg")) };
        let (a, b) = tokio::time::timeout(std::time::Duration::from_secs(20), both).await.expect("the requests hung");
        assert_eq!((a, b), (Ok(10), Ok(10)), "the second request did not open its own connection");
        assert_eq!((seen.connections.load(Ordering::SeqCst), server.idle.lock().unwrap().len()), (2, 2));
    });
}

/// Audit 6/12 T.6 (2.31): what `with!` does after an operation, as a plain function (`after`):
/// the connection kept or dropped, the operation tried again or not. Again only on a connection
/// taken from the pool that turned out broken; once more on a new one would loop.
#[test]
fn after_an_operation_the_connection_kept_or_tried_again() {
    use suppaftp::types::Response;
    use suppaftp::{FtpError, Status};
    let cut = FtpError::ConnectionError(std::io::Error::from(std::io::ErrorKind::ConnectionReset));
    let closing = FtpError::UnexpectedResponse(Response::new(Status::NotAvailable, b"421 bye".to_vec()));
    let missing = FtpError::UnexpectedResponse(Response::new(Status::FileUnavailable, b"550 no such file".to_vec()));
    for fresh in [false, true] {
        assert_eq!(crate::ftp::after(fresh, true, None), (true, false), "done, fresh {fresh}");
        assert_eq!(crate::ftp::after(fresh, true, Some(&missing)), (true, false), "an answer of the server, fresh {fresh}");
        // A connection the operation itself found wrong (a transfer cut short) is not kept.
        assert_eq!(crate::ftp::after(fresh, false, None), (false, false), "done, the connection out of step, fresh {fresh}");
    }
    for broken in [&cut, &closing, &FtpError::BadResponse] {
        assert_eq!(crate::ftp::after(false, true, Some(broken)), (false, true), "an idle connection closed: {broken:?}");
        assert_eq!(crate::ftp::after(true, true, Some(broken)), (false, false), "a new connection: the error, {broken:?}");
    }
    assert_eq!(crate::ftp::after(false, false, Some(&missing)), (false, true), "an idle connection out of step");
}
