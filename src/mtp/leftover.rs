//! What a program closed or killed while it read from a phone leaves in the phone's USB pipe. The
//! phone still waits for the rest of that file to be read and takes no command: every opening
//! after it ended in a timeout of 30 s (Redmi Note 9 Pro, 6 times out of 6 with the ✕, SIGTERM and
//! SIGKILL, 2026-12-25). Read and dropped before the session is opened: mtp-rs does it only when
//! OpenSession gets an odd answer, not when it gets none. Not on Windows, where the WPD driver
//! holds the pipe.

use std::time::{Duration, Instant};

use mtp_rs::transport::{NusbTransport, Transport};

/// How long the pipe is listened to: what every opening of a phone in order costs.
const LISTEN: Duration = Duration::from_millis(100);
/// Silence that ends the leftover, once there is one.
const QUIET: Duration = Duration::from_millis(300);
/// The most spent on it, as mtp-rs's own limit.
const LIMIT: Duration = Duration::from_secs(30);

/// Reads and drops what is left in the pipe of the phone with this serial; the bytes read. Nothing
/// is sent to the phone. An error (busy, gone, no permission) is left to the opening that follows.
pub(super) async fn empty(serial: &str) -> usize {
    let Some(info) = NusbTransport::list_mtp_devices().ok().and_then(|l| l.into_iter().find(|d| d.serial_number.as_deref() == Some(serial))) else { return 0 };
    let Ok(device) = info.open() else { return 0 };
    let Ok(usb) = NusbTransport::open(device).await else { return 0 };
    let start = Instant::now();
    let mut bytes = usb.drain_bulk_in(LISTEN, LIMIT).await.unwrap_or(0);
    if bytes > 0 {
        bytes += usb.drain_bulk_in(QUIET, LIMIT.saturating_sub(start.elapsed())).await.unwrap_or(0);
    }
    log!("phone: {bytes} bytes left by a closed program read and dropped in {:.2} s", start.elapsed().as_secs_f32());
    bytes
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Command, Stdio};

    use super::*;
    use crate::audit_family_1::{own_folder_with, phase};
    use crate::mtp::Phone;
    use crate::source;

    /// A phone with nothing in its pipe opens as before: on mtp-rs's virtual phone, which has no
    /// USB pipe at all.
    #[test]
    fn a_phone_in_order_opens_as_before() {
        let _one = crate::mtp::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-leftover-{}", std::process::id()));
        std::fs::create_dir_all(root.join("DCIM")).unwrap();
        std::fs::write(root.join("DCIM/made-up.jpg"), "made up for the tests").unwrap();
        let (device, op) = crate::mtp::tests::virtual_phone(&root, "leftover");
        let source::Store::Mtp(phone) = &op else { unreachable!() };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let bytes = rt.block_on(empty(phone.serial()));
        let read = rt.block_on(phone.read("Internal storage/DCIM/made-up.jpg"));
        drop((op, rt));
        mtp_rs::virtual_device::unregister_virtual_device(device);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!((bytes, read), (0, Ok(b"made up for the tests".to_vec())));
    }

    const LIVE: &str = "mtp::leftover::tests::mute_after_a_cut_read_live";
    /// Times the read is woken by the phone's data before the process dies: well inside the file.
    const WOKEN: u32 = 40;

    /// On a real phone: a process reads the whole of `EYECANSEE_MTP_BIG`, as a thumbnail does, and
    /// dies by SIGKILL half way (`WOKEN`); this one then opens the phone, which must list the
    /// file's folder within 20 s. Three times, each with the seconds and the bytes left in the pipe
    /// (the log, printed at the end). Nothing is written on the phone.
    /// `EYECANSEE_MTP=<serial> EYECANSEE_MTP_BIG="<storage>/<folder>/<file>" cargo test mute_after_a_cut_read_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG"]
    fn mute_after_a_cut_read_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let big = std::env::var("EYECANSEE_MTP_BIG").expect("EYECANSEE_MTP_BIG not set");
        let log = std::env::temp_dir().join(format!("eyecansee-leftover-{}.log", std::process::id()));
        // Set only here: the two processes below find it in their environment.
        if std::env::var_os("AUDIT_ENV").is_none() {
            let run = std::panic::catch_unwind(|| own_folder_with(LIVE, &[("EYECANSEE_LOG", log.as_os_str())]));
            print!("{}", std::fs::read_to_string(&log).unwrap_or_default().replace(&serial, "<serial>"));
            let _ = std::fs::remove_file(&log);
            run.unwrap_or_else(|e| std::panic::resume_unwind(e));
            return;
        }
        let rt = tokio::runtime::Runtime::new().unwrap();
        let folder = source::parent(&big);
        if phase() == "read" {
            let phone = Phone::new(&serial);
            let whole = rt.block_on(async {
                phone.list(&folder).await.expect("the folder not listed before the read");
                let mut read = std::pin::pin!(phone.read(&big));
                let mut woken = 0;
                std::future::poll_fn(|cx| {
                    woken += 1;
                    if woken == WOKEN {
                        // SAFETY: a signal to this same process.
                        unsafe { libc::raise(libc::SIGKILL) };
                    }
                    read.as_mut().poll(cx).map(|r| r.map(|b| b.len()))
                })
                .await
            });
            panic!("the read ended before the cut, a bigger file is needed: {whole:?}");
        }
        for round in 1..=3 {
            let args = ["--exact", LIVE, "--include-ignored", "--nocapture", "--test-threads=1"];
            let cut = Command::new(std::env::current_exe().unwrap()).args(args).env("AUDIT_PHASE", "read").stdin(Stdio::null()).output().unwrap();
            assert_eq!(cut.status.signal(), Some(libc::SIGKILL), "round {round}: the read was not cut: {}", String::from_utf8_lossy(&cut.stderr));
            let start = Instant::now();
            let listed = rt.block_on(async { tokio::time::timeout(Duration::from_secs(20), Phone::new(&serial).list(&folder)).await });
            let there = matches!(&listed, Ok(Ok(l)) if l.files.iter().any(|f| f.path == big));
            log!("round {round}: the folder listed {there} after {:.2} s", start.elapsed().as_secs_f32());
            assert!(there, "round {round}: the phone does not list after a read cut half way");
        }
        let log = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
        let emptied = log.lines().filter(|l| l.contains(" bytes left by a closed program") && !l.contains("phone: 0 bytes")).count();
        assert_eq!(emptied, 3, "openings that found something in the pipe");
    }
}
