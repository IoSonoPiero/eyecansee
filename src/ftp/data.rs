//! The data connection of a transfer or a listing: opened after PASV or EPSV, in the order
//! servers follow, and closed with the server's answer.

use std::sync::atomic::{AtomicBool, Ordering};

use suppaftp::{FtpError, Status};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::{Stream, WAIT, waited};
use crate::source::Error;

/// A data connection, plain or TLS.
pub(super) trait DataIo: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> DataIo for T {}
pub(super) type Data = Box<dyn DataIo>;

/// Opens a data connection and sends `cmd` (RETR, STOR, MLSD, LIST), after "REST `offset`" if not 0.
/// suppaftp does it in an order some servers do not follow: REST before PASV (a Synology forgets
/// the REST and sends the file from the start) and the TLS of the data connection before the
/// answer (a Storage Box answers "no such file" and never starts TLS: 30 s waiting). Here PASV or
/// EPSV, data connection, REST, then the command and its TLS together, stopping at the first error.
/// `accepted`: set once the server says yes to `cmd`, whatever becomes of the connection after.
pub(super) async fn open_data(s: &mut Stream, tls: Option<&tokio_rustls::TlsConnector>, host: &str, cmd: String, offset: u64, accepted: &AtomicBool) -> Result<Data, FtpError> {
    let at = data_address(s).await?;
    let tcp = tokio::net::TcpStream::connect(at).await.map_err(FtpError::ConnectionError)?;
    if offset > 0 {
        s.custom_command(format!("REST {offset}"), &[Status::RequestFilePending]).await?;
    }
    let answer = async {
        s.custom_command(cmd, &[Status::AboutToSend, Status::AlreadyOpen]).await?;
        accepted.store(true, Ordering::Relaxed);
        Ok(())
    };
    let Some(tls) = tls else {
        answer.await?;
        return Ok(Box::new(tcp));
    };
    let name = rustls::pki_types::ServerName::try_from(crate::source::bare_host(host).to_string()).map_err(|e| FtpError::SecureError(e.to_string()))?;
    let handshake = async { tls.connect(name, tcp).await.map_err(FtpError::ConnectionError) };
    let (_, data) = tokio::try_join!(answer, handshake)?;
    Ok(Box::new(data))
}

/// Stops a transfer on its data connection `data`, ours (suppaftp's `abort` takes only its own
/// transfers): ABOR, `data` closed as soon as ABOR is out (a server answers only once it is), then
/// the server's "226", or "426" and "226".
pub(super) async fn abort(s: &mut Stream, data: Data) -> Result<(), FtpError> {
    let first = {
        let mut data = Some(data);
        let mut answer = std::pin::pin!(s.custom_command("ABOR", &[Status::ClosingDataConnection, Status::TransferAborted]));
        // The first poll sends ABOR and starts waiting for the answer.
        std::future::poll_fn(|cx| {
            let polled = answer.as_mut().poll(cx);
            drop(data.take());
            polled
        })
        .await?
    };
    if first.status == Status::TransferAborted {
        s.read_response_in(&[Status::ClosingDataConnection]).await?;
    }
    Ok(())
}

/// After ABOR some servers send one more line (a Synology: "225 ABOR command successful"), which
/// would be taken for the answer to the next command: NOOP, and every answer up to its "200" read
/// and dropped.
pub(super) async fn resync(s: &mut Stream) -> Result<(), FtpError> {
    let mut r = s.custom_command("NOOP", &[Status::CommandOk]).await;
    for _ in 0..3 {
        match r {
            Ok(_) => return Ok(()),
            Err(FtpError::UnexpectedResponse(_)) => r = s.read_response_in(&[Status::CommandOk]).await,
            Err(e) => return Err(e),
        }
    }
    Err(FtpError::BadResponse)
}

/// The chunks of a copy sent, all of them, or up to what ended them, returned: an error of theirs,
/// or Cancel (`paste_stop`), heeded at once, in the middle of a chunk and before those already read.
/// `sent`: their bytes.
pub(super) async fn send_chunks(d: &mut Data, chunks: &mut crate::source::ChunksIn, sent: &mut u64) -> Result<Option<Error>, FtpError> {
    loop {
        let chunk = tokio::select! {
            biased;
            () = crate::paste_stop::wait() => return Ok(Some(crate::paste_stop::CANCELLED)),
            chunk = chunks.recv() => chunk,
        };
        let chunk = match chunk {
            None => return Ok(None),
            Some(Err(e)) => return Ok(Some(("error-detail", e.to_string()))),
            Some(Ok(chunk)) => chunk,
        };
        tokio::select! {
            biased;
            () = crate::paste_stop::wait() => return Ok(Some(crate::paste_stop::CANCELLED)),
            gone = waited(async { d.write_all(&chunk).await.map_err(FtpError::ConnectionError) }) => gone?,
        }
        *sent += chunk.len() as u64;
        crate::place_watch::arrived(chunk.len() as u64);
    }
}

/// The end of a transfer: the data connection closed (`writing`: flushed and shut first), then
/// the server's "transfer complete".
pub(super) async fn close_data(s: &mut Stream, mut data: Data, writing: bool) -> Result<(), FtpError> {
    const DONE: &[Status] = &[Status::ClosingDataConnection, Status::RequestedFileActionOk];
    if writing {
        data.flush().await.map_err(FtpError::ConnectionError)?;
        data.shutdown().await.map_err(FtpError::ConnectionError)?;
        // Until the server closes its side too: a socket closed while the server's own TLS
        // close is still arriving is reset, and a Synology then dropped the end of the file
        // (10 MB arrived as 9.3-9.5 MB over FTPS). Or until it says that it has the file: one that left its
        // side open was waited for as long as its answer, and taken for silent (audit 30/12 T30c.3).
        let (mut end, mut answer) = (Vec::new(), std::pin::pin!(s.read_response_in(DONE)));
        tokio::select! {
            done = &mut answer => return done.map(drop),
            _ = data.read_to_end(&mut end) => {}
            // One that waits for this side to close whole before both.
            _ = tokio::time::sleep(WAIT / 3) => {}
        }
        drop(data);
        return answer.await.map(drop);
    }
    drop(data);
    s.read_response_in(DONE).await.map(drop)
}

/// The file `path`, just sent with `sent` bytes and said received, as its server has it now: an error when it has
/// not all of them (audit 30/12 T30b.1: a move then deleted the original). `None` too when the server does
/// not say how large it is.
pub(super) async fn not_whole(s: &mut Stream, path: &str, sent: u64) -> Result<Option<Error>, FtpError> {
    let there = match waited(s.size(super::abs(path))).await {
        Ok(there) => there as u64,
        Err(FtpError::UnexpectedResponse(_) | FtpError::BadResponse) => return Ok(None),
        Err(e) => return Err(e),
    };
    if there != sent {
        log!("ftp: write {path:?}: {sent} bytes sent and said received, there: {there}");
    }
    Ok((there != sent).then(|| (crate::source::arrived::NOT_WHOLE, crate::source::name(path).to_string())))
}

/// Where to open a data connection: the port from EPSV (IPv6) or PASV (IPv4), at the address of
/// the control connection, not the one in the answer (see the top of ftp.rs).
async fn data_address(s: &mut Stream) -> Result<std::net::SocketAddr, FtpError> {
    let peer = s.get_ref().await.peer_addr().map_err(FtpError::ConnectionError)?;
    let port = if peer.is_ipv6() {
        let r = s.custom_command("EPSV", &[Status::ExtendedPassiveMode]).await?;
        epsv_port(&String::from_utf8_lossy(&r.body))
    } else {
        let r = s.custom_command("PASV", &[Status::PassiveMode]).await?;
        pasv_port(&String::from_utf8_lossy(&r.body))
    };
    Ok(std::net::SocketAddr::new(peer.ip(), port.ok_or(FtpError::BadResponse)?))
}

/// The port of an EPSV answer: "229 Entering Extended Passive Mode (|||55677|)" → 55677.
pub(super) fn epsv_port(answer: &str) -> Option<u16> {
    answer.split_once("|||")?.1.split_once('|')?.0.trim().parse().ok()
}

/// The port of a PASV answer: "227 Entering Passive Mode (127,0,0,1,217,125)" → 55677. The six
/// numbers are bytes: one beyond 255 is a bad answer (audit 2.19).
pub(super) fn pasv_port(answer: &str) -> Option<u16> {
    let inside = answer.split_once('(')?.1.split_once(')')?.0;
    let n: Vec<u8> = inside.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
    (n.len() == 6).then(|| u16::from_be_bytes([n[4], n[5]]))
}

/// Cancel ends an upload in the middle of a chunk the server does not take, and the chunks already
/// read do not go (ANNSRV).
#[cfg(test)]
#[tokio::test]
async fn annsrv_no_chunk_goes_after_cancel() {
    let (here, mut server) = tokio::io::duplex(64 << 10);
    let mut d: Data = Box::new(here);
    let (tx, mut chunks) = tokio::sync::mpsc::channel(4);
    for _ in 0..4 {
        tx.try_send(Ok(vec![7; 1 << 20].into())).unwrap();
    }
    drop(tx);
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let mut counted = 0;
    let sending = crate::paste_stop::heeded(&cancel, send_chunks(&mut d, &mut chunks, &mut counted));
    let press = async {
        // Taken by the server: the first chunk is under way, and stops there.
        server.read_exact(&mut [0; 1 << 10]).await.unwrap();
        cancel.store(true, Ordering::Relaxed);
    };
    let (sent, ()) = tokio::join!(sending, press);
    assert_eq!(sent.unwrap(), Some(crate::paste_stop::CANCELLED));
    drop(d);
    let mut rest = Vec::new();
    server.read_to_end(&mut rest).await.unwrap();
    assert!(rest.len() <= 64 << 10, "{} bytes more", rest.len());
    assert_eq!(chunks.len(), 3, "chunks not sent");
}
