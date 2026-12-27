//! A copy the phone makes itself, also inside one storage, or a move from one of its storages to
//! the other (the internal storage and the memory card): the phone copies the data inside that
//! one call, about 2 minutes for 2 GB to an SD card or one for 6 GB inside the internal storage
//! (Redmi Note 9 Pro, 25/11/2026). Through USB mtp-rs waits for its answer as long as the phone is
//! connected (0.42, `AnswerWait::WhileConnected`, the default; up to 0.41 it gave the call up at
//! 30 s); Windows (WPD) gives it up near 30 s, with the phone still copying.

use super::*;

/// How often the destination is read while the phone works.
const LOOK: std::time::Duration = std::time::Duration::from_secs(3);

/// The most a phone may take for `size` bytes between its storages: a minute, plus 1 MB/s (the
/// card of the Redmi took 16 MB/s). Long for a big file (1 h 47 min for 6 GB), and kept: a slow
/// card must not be given up while it works, and the wait ends before that when the phone is
/// unplugged (`gone`) or the user leaves it (`leave`), which it did not on Windows (#354).
pub(super) fn deadline(size: u64) -> std::time::Duration {
    std::time::Duration::from_secs(60 + size / (1 << 20))
}

/// The longest wait for what the phone goes on making (`finished_by_phone`) of `size` bytes;
/// `windows_gave_up`: Windows stopped waiting for the copy (`unseen`). Then Windows shows neither
/// the copy nor, on the Redmi, its space taken (probes of 27/11): the wait is `UNSEEN_WAIT`,
/// the time to see the free space go down on a phone where it does (audit 27/11 T.2).
fn longest(size: u64, windows_gave_up: bool) -> std::time::Duration {
    if windows_gave_up { UNSEEN_WAIT.min(deadline(size)) } else { deadline(size) }
}

/// The wait for a copy Windows stopped waiting for (`longest`).
const UNSEEN_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// How long Windows (WPD) waits for a copy before it answers: `Copy` came back after 30.4 s with
/// the phone still copying 6 GB (Redmi Note 9 Pro, prova W5, 27/11/2026). An answer before this is
/// the phone's own: a copy refused at once (#59) is an error.
const WPD_GAVE_UP: std::time::Duration = std::time::Duration::from_secs(25);

/// A copy given up while the phone is still making it, so its result is looked for in the
/// destination (`finished_by_phone`): on Windows, WPD's `Copy` back near 30 s with no new object
/// there yet (`InvalidData`, #354), only for a file of `LONG_COPY` and a call that long. `Timeout`
/// came through USB up to mtp-rs 0.41, which gave the call up at 30 s; mtp-rs 0.42 waits for the
/// phone's answer as long as it is connected, so through USB a copy ends with its answer.
pub(super) fn still_at_it(e: &mtp_rs::Error, size: u64, took: std::time::Duration) -> bool {
    match e {
        mtp_rs::Error::Timeout => true,
        mtp_rs::Error::InvalidData { .. } => size >= LONG_COPY && took >= WPD_GAVE_UP,
        _ => false,
    }
}

/// The error of a copy the phone did not make, for the window: on Windows mtp-rs says it with
/// `InvalidData` (no new object), in English, which goes to the log only.
pub(super) fn copy_error(e: mtp_rs::Error, path: &str) -> Error {
    match e {
        mtp_rs::Error::InvalidData { message } => {
            log!("copy of {path} not made: {message}");
            (NOT_MADE, path.to_string())
        }
        e => error(e),
    }
}

/// Raised by who no longer wants to wait for the phone (`wait::Pace::leave`).
static LEAVE: AtomicBool = AtomicBool::new(false);

/// The wait for a phone that goes on copying or moving a file by itself was left (`leave`).
pub(super) const LEFT: &str = "error-phone-left";

/// EyeCanSee stops waiting for the phone that goes on copying or moving a file by itself
/// (`finished_by_phone`): asked by the user, after Cancel or to close the program (#354). The wait
/// under way ends before its next look at the destination, and one that starts when the call
/// under way is given up ends at once. The phone may still finish the file: what it makes stays.
pub fn leave() {
    LEAVE.store(true, Ordering::Relaxed);
}

/// `leave` was asked, and no copy or move has started since.
pub fn leaving() -> bool {
    LEAVE.load(Ordering::Relaxed)
}

/// Raised while EyeCanSee waits for a copy Windows stopped waiting for (`unseen`).
static GAVE_UP: AtomicBool = AtomicBool::new(false);

/// EyeCanSee waits for a copy Windows stopped waiting for: Windows may never show it, and
/// unplugging the phone is then the way to see it.
pub fn windows_gave_up() -> bool {
    GAVE_UP.load(Ordering::Relaxed)
}

/// `GAVE_UP` while it lives.
struct GaveUp;

impl GaveUp {
    fn start() -> GaveUp {
        GAVE_UP.store(true, Ordering::Relaxed);
        GaveUp
    }
}

impl Drop for GaveUp {
    fn drop(&mut self) {
        GAVE_UP.store(false, Ordering::Relaxed);
    }
}

/// A new paste, copy or move: what was asked for the one before (`leave`) is not for it.
pub fn stay() {
    LEAVE.store(false, Ordering::Relaxed);
}

/// Whether `e` is of a phone left at work: the wait for it left (`LEFT`) or over. It answers
/// nothing until it is done.
fn left_at_work(e: &Error) -> bool {
    matches!(e.0, LEFT | "error-phone-timeout" | unseen::LOST)
}

/// Whether `e` is of a phone that answers nothing now: left at work, or gone. Nothing more is
/// asked of it to tidy up (each call would wait for it again, 30 s or more). Or the disk unplugged that
/// stopped a work on many files (`stick::stops`), said in the same places.
pub(crate) fn unanswering(e: &Error) -> bool {
    left_at_work(e) || e.0 == "error-phone-disconnected" || e.1 == crate::stick::GONE
}

/// Why a work on many files stops at the error `e` of one of them, read or written in `places`: a
/// phone among these is gone or answers nothing (`unanswering`), and each file left would be tried
/// for nothing and listed with that same reason (P267, 26/12). An error that travelled as text has
/// its id again (`turn::in_words`, `fault::job_failed`). One not known, as Windows may give, is a
/// phone unplugged when that phone is no longer among the devices: it is asked nothing. `None`:
/// `e` is of that file alone; always so without a phone.
pub(crate) async fn stops(places: &[&source::Store], e: &Error) -> Option<Error> {
    let phones: Vec<&Arc<Phone>> = places.iter().filter_map(|p| if let source::Store::Mtp(phone) = p { Some(phone) } else { None }).collect();
    let (id, detail) = e;
    let told = match *id {
        "error-detail" => turn::in_words(detail).map(|id| (id, detail.clone())),
        "batch-failed" => ["error-phone-disconnected", "error-phone-timeout"].into_iter().find(|id| detail.ends_with(&format!(": {id}\u{1}"))).map(|id| (id, String::new())),
        _ => Some(e.clone()),
    };
    if let Some(told) = told.filter(|told| !phones.is_empty() && unanswering(told)) {
        return Some(told);
    }
    for phone in phones {
        let gone = if may_be_leaving(e) { phone.unplugged().await } else { matches!(*id, "error-detail" | "batch-failed") && !phone.listed() };
        if gone {
            log!("phone {}: {id} {detail:?}, and it is no longer among the devices: unplugged", phone.serial);
            return Some(error(mtp_rs::Error::Disconnected));
        }
    }
    None
}

/// Whether `e` may be of a phone leaving the list of devices just now, which is worth a wait
/// (`Phone::unplugged`): no device, or a code of Windows mtp-rs has no name for ("HRESULT …"). Its
/// other words after "device error: " are a response code ("GeneralError"): the phone answered, so it
/// is there, and each file it refuses would wait for nothing.
fn may_be_leaving((id, detail): &Error) -> bool {
    *id == "error-no-device" || (*id == "error-detail" && detail.starts_with("device error: HRESULT "))
}

/// The error `e` of a wait for the phone, with the phone's events (`quiet`) left off when the
/// phone is still at work (`Quiet::stay`).
pub(super) fn kept_quiet(e: Error, quiet: Option<Quiet<'_>>) -> Error {
    if let Some(quiet) = quiet.filter(|_| left_at_work(&e)) {
        quiet.stay();
    }
    e
}

/// The biggest file a phone is left to copy by itself inside its internal storage through
/// Windows, and inside another one (a memory card): what it copies in about 10 s, a third of the
/// 30 s Windows waits, at the speeds seen on a Redmi Note 9 Pro (100 MB/s inside the internal
/// storage: 2 GB in 20 s, 4 GB in 40 s; 16 MB/s to its card, half of it assumed inside the card).
const WPD_INNER: u64 = 1 << 30;
const WPD_CARD: u64 = 128 << 20;

/// The biggest file a phone is left to copy by itself inside one storage; `None`: any size.
/// `wpd`: through Windows (WPD); `first`: inside its first storage, taken for the internal one
/// (Android lists it first: not checked on other phones). Windows stops waiting for the phone's
/// copy after about 30 s, and from then on shows nothing of what the phone made until the phone
/// is plugged in again (#354, prova W5, 27/11: 6 GB whole on the phone, in no listing, File
/// Explorer's neither, the listing read in 0.0 s). Why, as far as it can be told from outside:
/// the Windows driver answers the listings from what it knows (Microsoft's WPD blog, 2007:
/// calls "handled by the MTP driver" that "do not require the driver to talk to the device") and
/// learns of a new object from the answer it no longer waits for, or from an event, which
/// Android does not send for a copy it was asked for (AOSP, `MtpStorageManager`: the object is
/// frozen in `beginCopyObject`, and `generalEndAddObject` notifies nothing when it worked). So
/// nothing can be done with the copy, not even seeing it. A bigger file goes through the
/// computer (`transfer::through_pc`). Through USB (Linux) mtp-rs waits for the phone's answer as
/// long as it is connected (0.42), and the listing is the phone's own: any size.
pub(crate) fn alone_limit(wpd: bool, first: bool) -> Option<u64> {
    wpd.then_some(if first { WPD_INNER } else { WPD_CARD })
}

/// Whether the item looked for is where the phone puts it: `name` with `size` bytes among `found`.
fn arrived(found: &[(String, u64, ObjectHandle)], name: &str, size: u64) -> Option<ObjectHandle> {
    found.iter().find(|(n, s, _)| n == name && *s == size).map(|(_, _, h)| *h)
}

/// The phone's events stopped while it copies or moves between its storages, started again when
/// dropped: with them waited for, mtp-rs did not get the session back after giving up the call at
/// 30 s, and every next call stayed waiting for ever, Cancel too; without them the destination
/// answers again once the phone is done (Redmi Note 9 Pro, 2 GB to the SD card, 25/11/2026).
pub(super) struct Quiet<'a>(&'a Phone);

impl Quiet<'_> {
    /// The events stay off: the phone was left at work (the wait for it left, or over), and with
    /// them waited for the calls that come next would never get the session back (see `Quiet`).
    /// They start again when the phone is opened anew.
    pub(super) fn stay(self) {
        log!("phone {}: left at work, its events stay off", self.0.serial);
        // What the phone made in the silence is in no folder read whole; from now on a folder
        // holds only for a short while (`whole.rs`, #422).
        self.0.complete.lock().unwrap().clear();
        std::mem::forget(self);
    }
}

impl Drop for Quiet<'_> {
    fn drop(&mut self) {
        let phone = self.0;
        // Nothing was told in the silence: what the phone made then is in no folder read whole,
        // each is read again at its next use (#422).
        phone.complete.lock().unwrap().clear();
        if let Some((device, _)) = phone.open.get() {
            let watch = events::Watch { serial: phone.serial.clone(), device: device.clone(), handles: phone.handles.clone(), complete: phone.complete.clone(), own: phone.own.clone(), added: phone.added.clone() };
            *phone._events.lock().unwrap() = Some(events::start(watch));
        }
    }
}

impl Phone {
    /// `alone_limit` for the storage of `path` of this phone.
    pub fn alone_limit(&self, path: &str) -> Option<u64> {
        let first = self.open.get().and_then(|(_, storages)| storages.first()).is_some_and(|(name, _)| path.split('/').next() == Some(name));
        alone_limit(cfg!(windows), first)
    }

    /// Stops the phone's events until the guard is dropped (`Quiet`).
    pub(super) fn quiet(&self) -> Quiet<'_> {
        if let Some(stop) = self._events.lock().unwrap().take() {
            let _ = stop.send(());
        }
        Quiet(self)
    }

    /// The size of `handle` (on `from`) when it goes to the other storage `to`: what is waited for
    /// if the phone takes longer than mtp-rs waits (`finished_by_phone`). `None` on one storage.
    pub(super) async fn size_across(&self, path: &str, (from, handle): (&Storage, ObjectHandle), to: &Storage) -> Result<Option<u64>, Error> {
        if from.id() == to.id() {
            return Ok(None);
        }
        Ok(Some(self.size_of(path, (from, handle)).await?))
    }

    /// The free bytes of the storage of `path`, asked to the phone now (the ones read when it was
    /// opened are old): a big file through the computer checks there is room before it is read.
    /// Windows (WPD, mtp-rs `read_storage_info`) gives a reading that failed as 0 bytes free of a
    /// capacity of 0, and a phone unplugged during a copy was said full (Redmi Note 9 Pro, 26/12):
    /// from a storage that had a capacity it is a call the phone did not answer (`heard`).
    pub async fn free_space(&self, path: &str) -> Result<u64, Error> {
        let (storage, _) = storages::find(self.storages().await?, path).ok_or((NOT_FOUND, path.to_string()))?;
        let (device, _) = self.open.get().ok_or((NOT_FOUND, path.to_string()))?;
        let asked = async {
            let now = device.storage(storage.id()).await?;
            let (free, capacity) = (now.info().free_space, now.info().total_capacity);
            #[cfg(test)]
            let (free, capacity) = if turn::pulled(&self.serial).is_some() { (0, 0) } else { (free, capacity) };
            if capacity == 0 && storage.info().total_capacity > 0 {
                return Err(mtp_rs::Error::Io { message: "the storage was not read".into() });
            }
            Ok(free)
        };
        self.queued("storage_info", path, asked).await.map_err(error)
    }

    /// The size of `handle` (on `from`), asked to the phone.
    pub(super) async fn size_of(&self, path: &str, (from, handle): (&Storage, ObjectHandle)) -> Result<u64, Error> {
        Ok(self.queued("info", path, from.get_object_info(handle)).await.map_err(error)?.size)
    }

    /// After a copy or a move of `path` (begun at `began`) into `folder` of the storage `to`, given up
    /// while the phone is still at it (`still_at_it`: by Windows near 30 s; through USB mtp-rs 0.42
    /// waits for the answer). Its turn, held since the call (`queued_kept`), is kept, so nothing
    /// else is asked meanwhile but the destination, read every few seconds (`wait::until_arrived`;
    /// a reading while the phone works is given up at 30 s too, and mtp-rs goes on), until `name`
    /// is there with `size` bytes and, for a move, the item `moved` is no longer on its storage. The handle of what arrived. `free`, after Windows gave
    /// the copy up: the free bytes of `to` before it; Windows may never show the item, and the
    /// wait ends once that space is taken (`unseen`).
    pub(super) async fn finished_by_phone(&self, (what, began, _turn): (&str, std::time::Instant, turn::Turn<'_>), path: &str, (to, folder): (&Storage, ObjectHandle), (name, size, free): (&str, u64, Option<u64>), moved: Option<(&Storage, ObjectHandle)>) -> Result<ObjectHandle, Error> {
        let start = std::time::Instant::now();
        let (_waiting, _deaf) = (Waiting::start_at(&self.serial, what, path, began), turn::Deaf::start(&self.serial, path));
        let _gave_up = free.is_some().then(GaveUp::start);
        log!("phone {}: {what} {path}: the phone is still at it ({size} bytes), its result looked for", self.serial);
        let parent = (folder != ObjectHandle::ROOT).then_some(folder);
        let pace = wait::Pace { look: LOOK, most: longest(size, free.is_some()), leave: &LEAVE };
        let look = |at: std::time::Duration| async move {
            let t = std::time::Instant::now();
            let found = match to.list_objects(parent).await {
                Ok(objects) => objects.into_iter().map(|o| (o.filename, o.size, o.handle)).collect::<Vec<_>>(),
                // The phone is still copying: this reading was given up too. Or it was unplugged.
                Err(mut e) => {
                    self.heard(what, path, &mut e).await;
                    log!("phone {}: {what} {path}: destination not read ({e}) in {:.1} s, at {:.0} s", self.serial, t.elapsed().as_secs_f32(), at.as_secs_f32());
                    return Err(e);
                }
            };
            let there = found.iter().find(|(n, _, _)| n == name).map(|(_, s, _)| *s);
            log!("phone {}: {what} {path}: destination read in {:.1} s, at {:.0} s: {there:?} of {size} bytes", self.serial, t.elapsed().as_secs_f32(), at.as_secs_f32());
            let Some(h) = arrived(&found, name, size) else {
                return Ok(match free {
                    Some(before) if self.made_unseen(path, to, (before, size)).await => Some(unseen::Found::Unseen),
                    _ => None,
                });
            };
            if let Some((from, old)) = moved
                && from.get_object_info(old).await.is_ok_and(|i| i.storage_id == from.id())
            {
                return Ok(None);
            }
            Ok(Some(unseen::Found::There(h)))
        };
        match wait::until_arrived(pace, look).await {
            wait::End::Arrived(unseen::Found::There(h)) => {
                log!("phone {}: {what} {path}: done by the phone in {:.0} s", self.serial, start.elapsed().as_secs_f32());
                Ok(h)
            }
            wait::End::Arrived(unseen::Found::Unseen) => {
                log!("phone {}: {what} {path}: made by the phone in {:.0} s (its space is taken), in no listing", self.serial, start.elapsed().as_secs_f32());
                Err((unseen::UNSEEN, path.to_string()))
            }
            wait::End::Gone(e) => Err(error(e)),
            wait::End::Left => {
                log!("phone {}: {what} {path}: the wait left after {:.0} s, the phone may still be at it", self.serial, start.elapsed().as_secs_f32());
                Err((LEFT, path.to_string()))
            }
            wait::End::Late => {
                log!("phone {}: {what} {path}: not done by the phone in {:.0} s", self.serial, start.elapsed().as_secs_f32());
                Err((if free.is_some() { unseen::LOST } else { "error-phone-timeout" }, path.to_string()))
            }
        }
    }

    /// `CopyObject` of `path` into the folder `dir`. A handle equal to the original's means a copy
    /// not made (see `copy_inside`): it is never renamed or moved.
    /// `cancel`: Cancel of the paste; a copy left to the phone after it is written down (`left`).
    pub(super) async fn copy_object(&self, path: &str, dir: &str, cancel: &AtomicBool) -> Result<ObjectHandle, Error> {
        let (storage, handle) = self.locate(path).await?;
        let handle = handle.ok_or((NOT_FOUND, path.to_string()))?;
        // Into the storage of `dir`, which may not be the one of `path` (audit 2.7).
        let (to, folder) = match self.locate(dir).await? {
            (to, Some(h)) => (to, h),
            (to, None) => (to, ObjectHandle::ROOT),
        };
        // A copy is made by the phone also inside one storage: a big one takes longer than Windows
        // waits there too (6 GB, about a minute). The events stop for a file that may (`Quiet`).
        let (size, date) = self.size_and_date(path, (&storage, handle)).await?;
        let free = self.free_before(path, &to, size).await;
        let (quiet, _deaf) = (size >= LONG_COPY).then(|| (self.quiet(), turn::Deaf::start(&self.serial, path))).unzip();
        stay();
        // Inside one storage, where Cancel removes the copy: written down if left to the phone.
        let flight = (to.id() == storage.id()).then(|| left::Flight::start(left::Left::new(&self.serial, format!("{dir}{}", source::name(path)), (path, size, date))));
        let began = std::time::Instant::now();
        let made = async {
            match self.queued_kept("copy", path, self.marked(left::held(storage.copy_object(handle, folder, Some(to.id()))))).await {
                // Given up while the phone is still copying it (`still_at_it`).
                (Err(e), turn) if still_at_it(&e, size, began.elapsed()) => {
                    // Given up by Windows: it may never show the copy (`unseen`).
                    let free = free.filter(|_| matches!(e, mtp_rs::Error::InvalidData { .. }));
                    let h = self.finished_by_phone(("copy", began, turn), path, (&to, folder), (source::name(path), size, free), None).await.map_err(|e| kept_quiet(e, quiet))?;
                    self.own.mark(h);
                    Ok(h)
                }
                (r, _) => r.map_err(|e| copy_error(e, path)),
            }
        };
        let h = match self.landed(made.await, flight, cancel.load(Ordering::Relaxed)) {
            Ok(h) => h,
            // Asked for its reason once its turn is let go (`queued_kept`).
            Err(e) => return Err(self.unexplained(dir, e).await),
        };
        log!("phone {}: copy {path} into {dir}: handle {} -> {}", self.serial, handle.0, h.0);
        if h == handle {
            return Err((NOT_MADE, path.to_string()));
        }
        Ok(h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What WPD answers on Windows when the phone copies a big file inside a storage: `Copy` back
    /// after about 30 s, no new object in the destination yet, and mtp-rs gives `InvalidData` (6 GB,
    /// Redmi Note 9 Pro, prova W5, 27/11/2026). The phone finished the copy all the same.
    fn wpd_no_new_object() -> mtp_rs::Error {
        mtp_rs::Error::invalid_data("the device reported a copy it didn't make: no new object appeared in the destination")
    }

    /// #354 on Windows: a long copy WPD gave up is still being made by the phone; the same answer
    /// at once, or for a small file, is a copy the phone refused (#59) and stays an error.
    #[test]
    fn a_copy_wpd_gave_up_is_still_being_made() {
        let s = std::time::Duration::from_secs;
        assert!(still_at_it(&mtp_rs::Error::Timeout, 1, s(30)), "USB up to mtp-rs 0.41: its 30 s");
        assert!(still_at_it(&wpd_no_new_object(), 6 << 30, s(30)), "WPD: 6 GB, back after 30 s");
        assert!(!still_at_it(&wpd_no_new_object(), 6 << 30, s(1)), "WPD: refused at once");
        assert!(!still_at_it(&wpd_no_new_object(), 1 << 20, s(30)), "WPD: a small file");
        assert!(!still_at_it(&mtp_rs::Error::Disconnected, 6 << 30, s(30)), "unplugged");
    }

    /// #354 on Windows: a copy the phone did not make says so in the user's language, with the file;
    /// mtp-rs's English text only in the log.
    #[test]
    fn a_copy_not_made_says_so_in_the_users_language() {
        assert_eq!(copy_error(wpd_no_new_object(), "Download/a.mp4"), (NOT_MADE, "Download/a.mp4".to_string()));
        assert_eq!(copy_error(mtp_rs::Error::Disconnected, "Download/a.mp4").0, "error-phone-disconnected");
    }

    #[test]
    fn what_arrived_and_how_long() {
        let found = vec![("a.mp4".to_string(), 10, ObjectHandle(1)), ("b.mp4".to_string(), 5, ObjectHandle(2))];
        assert_eq!(arrived(&found, "a.mp4", 10), Some(ObjectHandle(1)));
        // Still being written: not there yet.
        assert_eq!(arrived(&found, "b.mp4", 20), None);
        assert_eq!(arrived(&found, "c.mp4", 10), None);
        assert_eq!(deadline(0).as_secs(), 60);
        assert_eq!(deadline(2 << 30).as_secs(), 60 + 2048);
    }

    /// #354: a phone left at work (the wait for it left by the user, or over) or gone answers
    /// nothing: nothing more is asked of it to tidy up, and its events stay off only while it may
    /// still be at work. A copy it refused, or cancelled, is of a phone that answers.
    #[test]
    fn a_phone_that_answers_nothing_is_not_asked_more() {
        let e = |id: &'static str| (id, "Download/a.mp4".to_string());
        assert!(unanswering(&e(LEFT)) && left_at_work(&e(LEFT)));
        assert!(unanswering(&e("error-phone-timeout")) && left_at_work(&e("error-phone-timeout")));
        assert!(unanswering(&e("error-phone-disconnected")) && !left_at_work(&e("error-phone-disconnected")));
        // Windows never showed the copy: the phone may still be at it. Its space taken: it is done.
        assert!(unanswering(&e(unseen::LOST)) && left_at_work(&e(unseen::LOST)));
        assert!(!unanswering(&e(unseen::UNSEEN)), "the phone is done: the hidden folder of the copy is removed");
        assert!(!unanswering(&e(NOT_MADE)) && !unanswering(&e("error-cancelled")));
        assert_eq!(kept_quiet(e(NOT_MADE), None), e(NOT_MADE));
    }

    /// P267: only an error that may be a cable just pulled waits for the phone to leave the list; a
    /// file the phone refuses with a code of its own does not (made-up text of the code of Windows).
    #[test]
    fn a_file_refused_by_the_phone_is_not_waited_for() {
        let said = |detail: &str| error(mtp_rs::Error::Other { detail: detail.into() });
        assert!(may_be_leaving(&said("HRESULT 0x80004005: made up")) && may_be_leaving(&error(mtp_rs::Error::NoDevice)));
        for code in ["GeneralError", "IncompleteTransfer", "Unknown(41217)"] {
            assert!(!may_be_leaving(&said(code)), "{code}");
        }
    }

    /// Audit T.2 (27/11, Windows): once Windows stopped waiting for a copy inside the phone (at
    /// 30 s), the wait went on up to 18 minutes for 1 GB (a minute plus a second a MB), for a
    /// file Windows never shows: it always ended with `error-phone-copy-lost`. Then the wait is
    /// short, the time to see the free space go down where it does; for a call mtp-rs gave up
    /// (USB) it is as long as before.
    #[test]
    fn a_short_wait_once_windows_gave_up() {
        let (gb, s) = (1 << 30, std::time::Duration::from_secs);
        assert!(longest(gb, true) <= s(90), "Windows gave up: {:?}", longest(gb, true));
        assert_eq!(longest(gb, false), deadline(gb), "mtp-rs gave up");
    }

}
