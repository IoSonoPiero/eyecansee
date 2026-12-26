//! The phone's turn: one mtp-rs call at a time, in order of arrival (`Phone::turn`), and the log
//! line of a call that waited or ran long.

use super::*;

/// The last call answered (what, path, end): named in the log line of a slow call, to see what
/// came before it without logging every call.
static LAST: Mutex<Option<(String, String, std::time::Instant)>> = Mutex::new(None);

/// A phone answering nothing until a long call of it ends, from its start: a big file written to
/// it (the second half of a copy through this computer, `transfer::through_pc`, or from the
/// computer), or copied by the phone itself. Its serial and the file, one per phone: the status
/// bar says so while that phone is open (`menu::phone_line`), and its folders wait. One for all
/// the phones named the other phone's file, and its end dropped both (DF).
static DEAF: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// The call of the phone with this serial in `DEAF` while it lasts.
pub(super) struct Deaf(String);

impl Deaf {
    pub(super) fn start(serial: &str, path: &str) -> Self {
        let mut deaf = DEAF.lock().unwrap();
        deaf.retain(|(s, _)| s != serial);
        deaf.push((serial.to_string(), path.to_string()));
        Deaf(serial.to_string())
    }
}

impl Drop for Deaf {
    fn drop(&mut self) {
        DEAF.lock().unwrap().retain(|(s, _)| *s != self.0);
    }
}

/// The phone open at `base` answering nothing until it is done with a big file (`DEAF`): its
/// serial, the file's name (the file's own while it is written under its hidden name to replace it).
pub fn deaf(base: &str) -> Option<(String, String)> {
    let deaf = DEAF.lock().unwrap();
    let (serial, path) = deaf.iter().find(|(serial, _)| base == format!("mtp://{serial}/"))?;
    Some((serial.clone(), source::saved_image(source::shown(path)).to_string()))
}

/// The phone's turn, held (`queued_kept`).
pub(super) type Turn<'a> = tokio::sync::MutexGuard<'a, ()>;

/// How long the system is waited for to take the phone off its list after a call failed as a
/// pulled cable does (`Phone::heard`): it does so a moment after the transfer in flight fails.
const UNPLUG: std::time::Duration = std::time::Duration::from_millis(if cfg!(test) { 20 } else { 2000 });

/// The phones (serials) waited for so and still listed after it: their next failures are not
/// waited for again until a call of theirs ends without one. A folder of thumbnails each waiting
/// would hold the phone's turn for minutes.
static WAITED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// What a call of the phone ended with: its failure, if it has one (`Phone::heard`).
pub(super) trait Answer {
    fn failure(&mut self) -> Option<&mut mtp_rs::Error> {
        None
    }

    /// In the tests: the answer of a call to a phone unplugged (`unplugged`), for one that can say it.
    #[cfg(test)]
    fn failed(_: mtp_rs::Error) -> Option<Self>
    where
        Self: Sized,
    {
        None
    }
}

impl<T> Answer for Result<T, mtp_rs::Error> {
    fn failure(&mut self) -> Option<&mut mtp_rs::Error> {
        self.as_mut().err()
    }

    #[cfg(test)]
    fn failed(e: mtp_rs::Error) -> Option<Self> {
        Some(Err(e))
    }
}

impl<T> Answer for Result<T, mtp_rs::UploadError> {
    fn failure(&mut self) -> Option<&mut mtp_rs::Error> {
        self.as_mut().err().map(|e| &mut e.source)
    }
}

impl<T> Answer for Option<T> {}

impl Answer for () {}

/// The id of a phone gone, or answering no more, from mtp-rs's words for it alone: an error that
/// travelled as text (a thumbnail, a file of a job, a model exported) lost the id `error` gave it,
/// and "device disconnected" was shown as it is (`fault::recognise`).
pub(crate) fn in_words(text: &str) -> Option<&'static str> {
    use mtp_rs::Error::{Disconnected, NoAnswer, NoAnswerAfterData, Other, Timeout};
    let text = text.strip_prefix(crate::thumb_queue::NOT_TRIED).unwrap_or(text);
    let windows = text.strip_prefix("device error: ").map(|detail| Other { detail: detail.to_string() });
    let said = [Disconnected, Timeout, NoAnswer, NoAnswerAfterData].into_iter().chain(windows).find(|e| e.to_string() == text)?;
    Some(error(said).0).filter(|id| *id != "error-detail")
}

/// In the tests: the phones (serials) whose link fails at every chunk, read or written, as with the
/// cable pulled: mtp-rs's virtual phone has no such fault.
#[cfg(test)]
pub(super) static PULLED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// What the USB library says of a transfer cut so, for a phone in `PULLED`, or `unplugged`.
#[cfg(test)]
pub(super) fn pulled(serial: &str) -> Option<mtp_rs::Error> {
    let pulled = PULLED.lock().unwrap().iter().any(|s| s == serial);
    pulled.then(|| mtp_rs::Error::Io { message: "hardware fault or protocol violation".into() }).or_else(|| super::unplugged::cut(serial))
}

impl Phone {
    /// A call that failed for the USB link itself, not by an answer of the phone (`Io`: a transfer
    /// nusb gives up for a fault or a stall, said in English): the phone unplugged
    /// (`Disconnected`) when it is no longer among the devices, else one that answers no more
    /// (`NoAnswer`; not `Timeout`, which a copy inside the phone takes for one still being made,
    /// `still_at_it`). The cable pulled during a copy showed "I/O error: hardware fault or
    /// protocol violation" in the window (Redmi Note 9 Pro, Piero, 24/12): that text goes to the
    /// log. Not while the phone is opened, which takes no turn: there it says the phone is not
    /// ready (`not_ready`).
    pub(super) async fn heard(&self, what: &str, path: &str, e: &mut mtp_rs::Error) {
        if !matches!(e, mtp_rs::Error::Io { .. }) {
            return;
        }
        let gone = self.unplugged().await;
        log!("phone {}: {what} {path}: ERROR {e}; the phone is {}", self.serial, if gone { "no longer listed: unplugged" } else { "still listed" });
        *e = if gone { mtp_rs::Error::Disconnected } else { mtp_rs::Error::NoAnswer };
    }

    /// Whether the phone is no longer among the USB devices, asked after a call failed (`heard`).
    /// Still listed, its leaving is waited for: the system's own notice, for `UNPLUG` at most,
    /// once (`WAITED`). A list that cannot be read is not an answer: not unplugged.
    pub(super) async fn unplugged(&self) -> bool {
        use futures_util::StreamExt;
        let mine = |d: &mtp_rs::mtp::MtpDeviceInfo| d.serial_number.as_deref() == Some(self.serial.as_str());
        if !self.listed() {
            return true;
        }
        {
            let mut waited = WAITED.lock().unwrap();
            if waited.contains(&self.serial) {
                return false;
            }
            waited.push(self.serial.clone());
        }
        let Ok(mut watch) = mtp_rs::mtp::DeviceWatchBuilder::new().settle_delay(std::time::Duration::ZERO).watch() else { return false };
        let left = async {
            while let Some(event) = watch.next().await {
                if matches!(&event, mtp_rs::mtp::HotplugEvent::Left(d) if mine(d)) {
                    return;
                }
            }
        };
        tokio::time::timeout(UNPLUG, left).await.is_ok() || !self.listed()
    }

    /// Whether the phone is among the USB devices now; also when their list cannot be read.
    pub(super) fn listed(&self) -> bool {
        MtpDevice::list_devices().map_or(true, |all| all.iter().any(|d| d.serial_number.as_deref() == Some(self.serial.as_str())))
    }

    /// The phone's turn, once it comes. With EyeCanSee closing it goes straight to who waits next,
    /// and the call never starts: the phone's session is being closed (`let_go.rs`).
    pub(super) async fn take_turn(&self) -> Turn<'_> {
        let turn = self.turn.lock().await;
        if self.closing.load(Ordering::Relaxed) {
            drop(turn);
            return std::future::pending().await;
        }
        turn
    }

    /// Runs one mtp-rs call in its turn (see `turn`). A call that waits or runs for more than
    /// 2 s goes in the log with `what` and `path`: the phone takes one call at a time, and a
    /// slow one holds every other one back.
    pub(super) async fn queued<T: Answer>(&self, what: &str, path: &str, call: impl std::future::Future<Output = T>) -> T {
        self.queued_kept(what, path, call).await.0
    }

    /// `queued`, with the turn still held when the call ends: what follows it goes next, before any
    /// call waiting meanwhile. A copy or a move given up while the phone still works (by Windows
    /// near 30 s, `still_at_it`) hands it to `finished_by_phone`: let go in between, a listing
    /// asked meanwhile went first to the phone, which answers nothing until done, and failed.
    pub(super) async fn queued_kept<T: Answer>(&self, what: &str, path: &str, call: impl std::future::Future<Output = T>) -> (T, Turn<'_>) {
        let t = std::time::Instant::now();
        let turn = self.take_turn().await;
        let waited = t.elapsed();
        let mut r = {
            let _waiting = Waiting::start(&self.serial, what, path);
            #[cfg(test)]
            let call = async {
                match super::unplugged::refused(&self.serial, what, path).and_then(T::failed) {
                    Some(failed) => failed,
                    None => call.await,
                }
            };
            call.await
        };
        let took = t.elapsed() - waited;
        match r.failure() {
            Some(e) => self.heard(what, path, e).await,
            None => WAITED.lock().unwrap().retain(|s| *s != self.serial),
        }
        let mut last = LAST.lock().unwrap();
        if waited + took > std::time::Duration::from_secs(2) {
            // The call before this one: a stall came after a delete every time so far (2026-10-28).
            let before = match &*last {
                Some((w, p, end)) => format!(", after {w} {p} ended {:.1} s before", (t + waited).saturating_duration_since(*end).as_secs_f32()),
                None => String::new(),
            };
            log!("phone {}: {what} {path} waited {:.1} s, took {:.1} s{before}", self.serial, waited.as_secs_f32(), took.as_secs_f32());
        }
        *last = Some((what.to_string(), path.to_string(), std::time::Instant::now()));
        (r, turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mtp::paced_tests::step;
    use std::sync::Mutex as StdMutex;

    /// Fable's point 4 (#354): a copy given up while the phone still works (by Windows near 30 s)
    /// hands its turn to the wait for the phone; a listing asked meanwhile comes after that wait,
    /// never between the two (it would reach the phone still copying, and fail). No phone: `Phone::new` opens nothing.
    #[test]
    fn the_turn_is_kept_from_the_copy_to_the_wait() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let phone = Arc::new(Phone::new("no-phone"));
            let order = Arc::new(StdMutex::new(Vec::new()));
            let (p, o) = (phone.clone(), order.clone());
            let (give_up, given_up) = tokio::sync::oneshot::channel::<()>();
            let mut copy = Box::pin(async move {
                let (_, turn) = p.queued_kept("copy", "a", async { drop(given_up.await) }).await;
                o.lock().unwrap().push("copy given up");
                // What `finished_by_phone` does with the turn: waits, nothing else in between. The
                // listing is polled each time.
                for _ in 0..100 {
                    tokio::task::yield_now().await;
                }
                o.lock().unwrap().push("copy done by the phone");
                drop(turn);
            });
            let (p, o) = (phone.clone(), order.clone());
            let mut listing = Box::pin(async move { p.queued("names", "b", async { o.lock().unwrap().push("listing") }).await });
            // The copy has the turn, the listing is in line behind it: then the copy is given up.
            assert!(step(&mut copy).await.is_pending() && step(&mut listing).await.is_pending());
            give_up.send(()).unwrap();
            tokio::join!(copy, listing);
            assert_eq!(*order.lock().unwrap(), ["copy given up", "copy done by the phone", "listing"]);
        });
    }

    /// P267 (Piero, 24/12): the cable pulled during a copy was said in the window with nusb's own
    /// words, "I/O error: hardware fault or protocol violation". A call in the phone's turn that
    /// fails so says a phone that answers no more while it is still listed, an unplugged one
    /// once it is not, neither with those words; while the phone is opened it still says "not
    /// ready". mtp-rs's virtual phone has no fault of the link: the failure is made here.
    #[test]
    fn a_fault_of_the_link_is_not_said_in_its_own_words() {
        let fault = || mtp_rs::Error::Io { message: "hardware fault or protocol violation".into() };
        let root = std::env::temp_dir().join(format!("eyecansee-p267-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let (location, store) = crate::mtp::tests::virtual_phone(&root, "p267");
        let crate::source::Store::Mtp(phone) = &store else { unreachable!() };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let failed = || rt.block_on(phone.queued("list", "DCIM/", async { Err::<(), _>(fault()) })).unwrap_err();
        let listed = failed();
        mtp_rs::virtual_device::unregister_virtual_device(location);
        let _ = std::fs::remove_dir_all(&root);
        let unplugged = failed();
        assert!(matches!(listed, mtp_rs::Error::NoAnswer), "still listed: {listed}");
        assert!(matches!(unplugged, mtp_rs::Error::Disconnected), "no longer listed: {unplugged}");
        let said = [error(listed), error(unplugged)];
        assert_eq!(said.each_ref().map(|e| e.0), ["error-phone-timeout", DISCONNECTED]);
        assert_eq!(not_ready(error(fault())).0, "error-not-ready", "while the phone is opened");
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            for (id, detail) in &said {
                let text = i18n.error(id, detail);
                // Neither nusb's words nor mtp-rs's ("device disconnected", "… didn't answer in time").
                assert!(!["I/O", "fault", "answer in time", "device"].iter().any(|raw| text.contains(raw)), "{lang}: {text}");
            }
        }
    }

    /// P267: the cable pulled while a file is read from the phone, or written to it: the chunk that
    /// fails with nusb's words (`PULLED`) ends the copy as "the phone was disconnected", as
    /// "answers no more" while the phone is still listed. A file that ends before its size is not
    /// the phone's fault, and is not said as one.
    #[test]
    fn a_copy_cut_by_the_cable_says_so() {
        use futures_util::stream;
        let root = std::env::temp_dir().join(format!("eyecansee-p267-copy-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.mp4"), b"made up").unwrap();
        let (location, store) = crate::mtp::tests::virtual_phone(&root, "p267-copy");
        let crate::source::Store::Mtp(phone) = &store else { unreachable!() };
        let pull = |on: bool| {
            let mut pulled = PULLED.lock().unwrap();
            pulled.retain(|s| *s != phone.serial);
            if on {
                pulled.push(phone.serial.clone());
            }
        };
        let (path, new) = ("Internal storage/a.mp4", "Internal storage/b.mp4");
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let short = phone.upload(new, 9, None, Box::pin(stream::iter([Ok("made up".into())]))).await.unwrap_err();
            assert_eq!(short.0, "error-detail", "a file cut short: {short:?}");
            let mut read = phone.download(path).await.unwrap();
            pull(true);
            let listed = [phone.next_chunk(&mut read).await.unwrap().unwrap_err(), phone.upload(new, 7, None, Box::pin(stream::iter([Ok("made up".into())]))).await.unwrap_err()];
            assert_eq!(listed.map(|e| e.0), ["error-phone-timeout"; 2], "still listed (read, written)");
            pull(false);
            drop(read);
            let mut read = phone.download(path).await.unwrap();
            // The cable goes while the file is on its way: the upload has begun.
            let data = stream::once(async {
                pull(true);
                mtp_rs::virtual_device::unregister_virtual_device(location);
                Ok("made up".into())
            });
            let gone = [phone.upload(new, 7, None, Box::pin(data)).await.unwrap_err(), phone.next_chunk(&mut read).await.unwrap().unwrap_err()];
            assert_eq!(gone.map(|e| e.0), [DISCONNECTED; 2], "unplugged (written, read)");
        });
        pull(false);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// DF: two phones writing a big file each. One `DEAF` for all the phones named the other
    /// phone's file, and the end of one write dropped the other's line too.
    #[test]
    fn two_phones_writing_keep_each_their_file() {
        let _tests = crate::mtp::busy::TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let of = |base: &str| deaf(base).map(|(_, name)| name);
        let (a, b) = ("mtp://df-test-a/", "mtp://df-test-b/");
        let first = Deaf::start("df-test-a", "DCIM/a.mp4");
        let second = Deaf::start("df-test-b", "DCIM/b.mp4");
        assert_eq!(of(a).as_deref(), Some("a.mp4"), "the first phone still writing its file");
        assert_eq!(of(b).as_deref(), Some("b.mp4"), "the second phone writing its file");
        drop(second);
        assert_eq!(of(a).as_deref(), Some("a.mp4"), "the other phone done: this one still writing");
        assert_eq!(of(b), None, "the second phone done");
        drop(first);
        assert_eq!(of(a), None, "both done");
    }
}
