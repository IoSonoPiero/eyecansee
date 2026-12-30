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
/// `meet.jpg` only once both are open, and refuses it after a long wait otherwise: a pool that
/// made the second request wait for the first connection fails here, it does not hang.
#[test]
fn two_requests_at_once_open_two_connections() {
    let (target, seen) = fake::start();
    let server = crate::ftp::Server::shared(target);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let both = async { tokio::join!(server.size("meet.jpg"), server.size("meet.jpg")) };
        let (a, b) = tokio::time::timeout(crate::test_wait::limit(120), both).await.expect("the requests hung");
        assert_eq!((a, b), (Ok(10), Ok(10)), "the second request did not open its own connection");
        assert_eq!((seen.connections.load(Ordering::SeqCst), server.idle.lock().unwrap().len()), (2, 2));
    });
}

/// DUEVIE: a server connected to by its name is known by its number too, to hold back a second save of
/// a file (`save_dialogs::saving`).
#[test]
fn a_server_by_its_name_and_by_its_number() {
    let (target, _seen) = fake::start();
    let server = crate::ftp::Server::shared(crate::ftp::Target { host: "localhost".into(), ..target });
    assert_eq!(tokio::runtime::Runtime::new().unwrap().block_on(server.size("loop/a.jpg")), Ok(10));
    let mut saving = crate::save_dialogs::saving::Saving::default();
    saving.begin("ftp://tester@localhost/", "loop/a.jpg");
    assert!(saving.holds("ftp://tester@127.0.0.1/", "loop/a.jpg"));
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

/// Audit 30/12 N48.2: a request that breaks with no answer is made at most twice, on an idle
/// connection and on a new one, however many idle ones the pool has: it went through them all.
#[test]
fn a_request_goes_on_two_connections_at_most() {
    let (target, seen) = fake::start();
    let server = crate::ftp::Server::shared(target);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let _ = tokio::join!(server.size("meet.jpg"), server.size("meet.jpg"), server.size("meet.jpg"));
        assert_eq!((seen.connections.load(Ordering::SeqCst), server.idle.lock().unwrap().len()), (3, 3), "three idle connections");
        assert!(server.size("mute.jpg").await.is_err());
        let asked = seen.asked.lock().unwrap().iter().filter(|a| *a == "SIZE /mute.jpg").count();
        assert_eq!((asked, seen.connections.load(Ordering::SeqCst)), (2, 4));
    });
}

/// Audit 30/12 N48.1: the folder the server starts in is the one of a new connection, also once a
/// connection of the pool has gone into another one (CWD): "~" opened the last folder looked at.
#[test]
fn the_starting_folder_stays_after_another_is_asked() {
    let (target, _seen) = fake::start();
    let server = crate::ftp::Server::shared(target);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(server.check_dir("loop/").await, Ok(()));
        assert_eq!(server.home().await, Ok(String::new()));
    });
}
