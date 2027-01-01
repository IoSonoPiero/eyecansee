//! MT62 on mtp-rs's virtual phone, made of a folder of this computer: files written in windows,
//! listings and thumbnails meanwhile, and what a write cut short, or not renamed, leaves. Every
//! name, serial and date is made up.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use futures_util::{Stream, StreamExt, stream};
use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

use super::{Phone, part, turn};
use crate::source::{Deletion, Store};

const MIB: u64 = 1 << 20;
/// A file big enough for mtp-rs to ask whether windows keep dates.
const BIG: u64 = 48 * MIB;
const DCIM: &str = "Internal storage/DCIM/";

/// 15/7/2025 10:20:30 UTC, made up and far from now.
pub(super) fn then() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_752_574_830)
}

/// A virtual phone with the folder `DCIM`, unregistered and its folder deleted when dropped.
pub(super) struct Virtual {
    root: PathBuf,
    pub(super) serial: String,
    location: u64,
    _one: MutexGuard<'static, ()>,
}

impl Virtual {
    pub(super) fn new(test: &str, config: VirtualDeviceConfig) -> Self {
        let _one = super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-mt62-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("phone/DCIM")).unwrap();
        let serial = format!("eyecansee-test-mt62-{test}-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: Duration::from_millis(50), ..config };
        let location = register_virtual_device(&config).location_id;
        Virtual { root, serial, location, _one }
    }

    /// The phone opened anew, as after it was plugged in again.
    fn open(&self) -> Arc<Phone> {
        Arc::new(Phone::new(&self.serial))
    }

    fn on_phone(&self, name: &str) -> PathBuf {
        self.root.join("phone/DCIM").join(name)
    }

    /// The names in DCIM as they are on the phone, hidden ones too.
    pub(super) fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(self.root.join("phone/DCIM")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Virtual {
    fn drop(&mut self) {
        unregister_virtual_device(self.location);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A phone that keeps dates in windows too, as the Redmi Note 9 Pro.
pub(super) fn redmi() -> VirtualDeviceConfig {
    VirtualDeviceConfig { windowed_uploads_keep_dates: true, ..Default::default() }
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

/// `size` bytes of 7, 1 MiB at a time, a moment between two; how many were asked for in `asked`.
fn sevens(size: u64, asked: Arc<AtomicUsize>) -> impl Stream<Item = std::io::Result<Bytes>> + Unpin + Send {
    let chunk = Bytes::from(vec![7u8; MIB as usize]);
    Box::pin(stream::iter(0..size.div_ceil(MIB)).then(move |i| {
        asked.fetch_add(1, Ordering::Relaxed);
        let chunk = chunk.slice(..(size - i * MIB).min(MIB) as usize);
        async move {
            tokio::time::sleep(Duration::from_millis(2)).await;
            Ok(chunk)
        }
    }))
}

/// `phone.upload` of `size` bytes as `name`, stopped dead half way, as when the cable is
/// unplugged or EyeCanSee closed by force: nothing more is said to the phone.
fn cut_short(rt: &tokio::runtime::Runtime, phone: &Phone, name: &str, size: u64, date: Option<SystemTime>) {
    // Asked for more than the half, it has given all of that to the phone.
    let taken = tokio::sync::Notify::new();
    let no_more = stream::poll_fn(|_| {
        taken.notify_one();
        std::task::Poll::Pending
    });
    let half = sevens(size, Arc::default()).take((size / MIB / 2) as usize).chain(no_more);
    let path = format!("{DCIM}{name}");
    let r = rt.block_on(async {
        tokio::select! {
            r = phone.upload(&path, size, date, Box::pin(half)) => Some(r),
            () = taken.notified() => None,
            () = tokio::time::sleep(crate::test_wait::limit(60)) => panic!("{name}: half of it never taken"),
        }
    });
    assert!(r.is_none(), "{name}: not cut short: {r:?}");
}

/// Waits until a file of `v` under a hidden name has `least` bytes.
async fn hidden_with(v: &Virtual, least: u64) {
    let wait = crate::test_wait::Wait::within(60);
    while !v.names().iter().any(|n| n.starts_with(".EyeCanSee-part-") && std::fs::metadata(v.on_phone(n)).is_ok_and(|m| m.len() >= least)) {
        wait.check(|| format!("a file under its hidden name: {:?}", v.names()));
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// One step of `f`: what it came to, if it is over.
pub(super) async fn step<F: Future + Unpin>(f: &mut F) -> std::task::Poll<F::Output> {
    std::future::poll_fn(|cx| std::task::Poll::Ready(std::pin::Pin::new(&mut *f).poll(cx))).await
}

/// While it lives, a listing of `DCIM` answered on this thread is looked at only once `go` says
/// so, as when its task runs late (`part::answered`); a minute after the first one anyway, so that
/// no test hangs.
struct Late;

impl Late {
    fn until(go: impl Fn() -> bool + 'static) -> Self {
        let began = std::cell::OnceCell::new();
        let held = move |dir: &str| dir == DCIM && !go() && began.get_or_init(std::time::Instant::now).elapsed() < crate::test_wait::limit(60);
        part::HELD.with(|h| *h.borrow_mut() = Some(Box::new(held)));
        Late
    }
}

impl Drop for Late {
    fn drop(&mut self) {
        part::HELD.with(|held| *held.borrow_mut() = None);
    }
}

/// A file of `BIG` bytes named `name` in the folder `pc` of `v`, dated `then`, and that folder as
/// the source of a paste.
fn on_pc(v: &Virtual, names: &[&str]) -> (PathBuf, Store) {
    let pc = v.root.join("pc");
    std::fs::create_dir_all(&pc).unwrap();
    for name in names {
        std::fs::write(pc.join(name), vec![7u8; BIG as usize]).unwrap();
        std::fs::File::options().write(true).open(pc.join(name)).unwrap().set_modified(then()).unwrap();
    }
    let from = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(pc.to_str().unwrap())).unwrap());
    (pc, from)
}

/// MT62: while a big file with a date is written to a phone that keeps dates in windows, and while
/// one is read from it, a listing and a thumbnail are answered before its end (up to mtp-rs 0.42
/// they waited for all of a file written); the status bar does not say the phone answers nothing;
/// the file has its name only once whole, with its date, and nothing else is left.
#[test]
fn mt62_listings_and_thumbnails_while_a_big_file_goes() {
    let v = Virtual::new("during", redmi());
    std::fs::write(v.on_phone("a.jpg"), b"made-up picture").unwrap();
    let (phone, rt) = (v.open(), rt());
    let (asked, base, big) = (Arc::<AtomicUsize>::default(), format!("mtp://{}/", v.serial), format!("{DCIM}big.mp4"));
    let (sent, seen) = rt.block_on(async {
        let meanwhile = async {
            let wait = crate::test_wait::Wait::new();
            while asked.load(Ordering::Relaxed) < 2 {
                wait.check(|| "two pieces of the file asked for".into());
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            let picture = format!("{DCIM}a.jpg");
            let (listed, picture) = tokio::join!(phone.list(DCIM), phone.read(&picture));
            let (listed, picture) = (listed.unwrap(), picture.unwrap());
            let names: Vec<_> = listed.files.into_iter().map(|f| f.path).collect();
            (asked.load(Ordering::Relaxed), names, picture, turn::deaf(&base), v.on_phone("big.mp4").exists())
        };
        tokio::join!(phone.upload(&big, BIG, Some(then()), sevens(BIG, asked.clone())), meanwhile)
    });
    sent.unwrap();
    let (at, names, picture, deaf, early) = seen;
    assert!(at < (BIG / MIB) as usize, "answered only once the file was written ({at} of {} MiB)", BIG / MIB);
    assert_eq!((names, &picture[..], deaf, early), (vec![format!("{DCIM}a.jpg")], &b"made-up picture"[..], None, false));
    let there = std::fs::metadata(v.on_phone("big.mp4")).unwrap();
    assert_eq!((there.len(), there.modified().unwrap()), (BIG, then()), "whole, with its original's date");
    // A small one after it, in windows too: the same.
    rt.block_on(phone.upload(&format!("{DCIM}small.jpg"), 3 * MIB, Some(then()), sevens(3 * MIB, Arc::default()))).unwrap();
    assert_eq!(std::fs::metadata(v.on_phone("small.jpg")).unwrap().modified().unwrap(), then());
    assert_eq!(v.names(), ["a.jpg", "big.mp4", "small.jpg"], "nothing hidden left");
    // Read from the phone.
    let (read, at) = rt.block_on(async {
        let read = AtomicUsize::new(0);
        let copy = async {
            let mut d = phone.download(&big).await.unwrap();
            while let Some(c) = phone.next_chunk(&mut d).await {
                read.fetch_add(c.unwrap().len(), Ordering::Relaxed);
                tokio::task::yield_now().await;
            }
        };
        let meanwhile = async {
            let wait = crate::test_wait::Wait::new();
            while read.load(Ordering::Relaxed) < MIB as usize {
                wait.check(|| "the first MiB read from the phone".into());
                tokio::task::yield_now().await;
            }
            phone.list(DCIM).await.unwrap();
            phone.read(&format!("{DCIM}a.jpg")).await.unwrap();
            read.load(Ordering::Relaxed)
        };
        let ((), at) = tokio::join!(copy, meanwhile);
        (read.load(Ordering::Relaxed), at)
    });
    assert!(read == BIG as usize && at < read, "answered after {at} of {read} bytes read");
}

/// A write in windows cut short leaves nothing under the file's name, whatever sends it in
/// windows: a phone that keeps dates so, one that drops them, a file without a date. What it left
/// goes at the next listing; the first file of the session and a later one alike.
#[test]
fn mt62_a_write_cut_short_never_looks_whole() {
    let drops = || VirtualDeviceConfig { keeps_upload_dates: false, ..Default::default() };
    for (what, config, date, before) in [("redmi", redmi(), Some(then()), 0), ("redmi-later", redmi(), Some(then()), 1), ("drops", drops(), Some(then()), 1), ("undated", redmi(), None, 0)] {
        let v = Virtual::new(what, config);
        let (phone, rt) = (v.open(), rt());
        for _ in 0..before {
            rt.block_on(phone.upload(&format!("{DCIM}before.mp4"), BIG, date, sevens(BIG, Arc::default()))).unwrap();
        }
        cut_short(&rt, &phone, "cut.mp4", BIG, date);
        drop((phone, rt));
        let left = v.names();
        assert!(!left.contains(&"cut.mp4".to_string()), "{what}: half a file under its own name: {left:?}");
        assert!(left.iter().any(|n| n.starts_with('.')), "{what}: not written in windows: {left:?}");
        let (phone, rt) = (v.open(), self::rt());
        rt.block_on(phone.list(DCIM)).unwrap();
        assert_eq!(v.names(), vec!["before.mp4"; before], "{what}: once listed");
    }
}

/// A hidden file that another EyeCanSee may be writing (a process of this computer has the number
/// in its name), one as big as its name tells, whole maybe, one whose name tells no size and one
/// only named alike are left alone by a listing. Five minutes later the first, still as it was,
/// goes as the rest of a write cut short; the one that may be whole never goes by itself (D312),
/// nor does one that tells no size.
#[test]
fn mt62_what_may_be_someone_elses_stays() {
    let v = Virtual::new("others", redmi());
    // 7 bytes each: the first of 99, the second of 7; no process has the number of the second.
    let cut = format!(".EyeCanSee-part-1-{}-3-99", std::process::id());
    let mut others = [cut.clone(), format!(".EyeCanSee-part-1-{}-3-7", u32::MAX), ".EyeCanSee-part-1-2-3".to_string(), ".EyeCanSee-part-notes.txt".to_string()];
    others.sort();
    others.iter().for_each(|n| std::fs::write(v.on_phone(n), b"made up").unwrap());
    let (phone, rt) = (v.open(), rt());
    for _ in 0..2 {
        assert!(rt.block_on(phone.list(DCIM)).unwrap().files.is_empty());
    }
    assert_eq!(v.names(), others);
    part::LATER.set(Duration::from_secs(5 * 60 + 1));
    rt.block_on(phone.list(DCIM)).unwrap();
    part::LATER.set(Duration::ZERO);
    assert_eq!(v.names(), others.into_iter().filter(|n| *n != cut).collect::<Vec<_>>(), "five minutes later");
}

/// Defect 4: what an EyeCanSee closed by force left of a file, smaller than the whole file its
/// hidden name tells, goes at the first listing of its folder in the next session, when nobody
/// can be writing it: no process has the number in its name (where that can be asked: Linux).
/// It waited for two listings five minutes apart. One as big as its name tells, whole maybe, stays.
#[test]
fn mt62_what_a_session_closed_by_force_left_goes_at_the_first_listing() {
    let v = Virtual::new("forced", redmi());
    let (cut, whole) = (format!(".EyeCanSee-part-1-{}-0-{BIG}", u32::MAX), format!(".EyeCanSee-part-1-{}-1-7", u32::MAX));
    std::fs::write(v.on_phone(&cut), vec![7u8; MIB as usize]).unwrap();
    std::fs::write(v.on_phone(&whole), b"made up").unwrap();
    std::fs::write(v.on_phone("a.jpg"), b"made-up picture").unwrap();
    let (phone, rt) = (v.open(), rt());
    let listed = rt.block_on(phone.list(DCIM)).unwrap();
    assert_eq!(listed.files.len(), 1);
    let left = if cfg!(target_os = "linux") { vec![whole, "a.jpg".to_string()] } else { vec![cut, whole, "a.jpg".to_string()] };
    assert_eq!(v.names(), left);
}

/// Defect 1: the listing of a folder answered between the last window of a file and its end,
/// and looked at once the file has its name, saw the hidden name of a write that is over by then:
/// taken for a rest, the whole file was deleted, and in a move its original went too. A file moved
/// to the phone is there whole, with its date, whenever a listing of before is looked at.
#[test]
fn mt62_a_listing_looked_at_late_never_takes_a_whole_file_for_a_rest() {
    use crate::transfer::{Clip, Progress, run};
    let v = Virtual::new("late", redmi());
    let (pc, from) = on_pc(&v, &["a.mp4"]);
    let (phone, rt) = (v.open(), rt());
    let to = Store::Mtp(phone.clone());
    let (there, over) = (v.on_phone("a.mp4"), Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let (named, ended) = (there.clone(), over.clone());
    let _late = Late::until(move || named.exists() || ended.load(Ordering::Relaxed));
    let (moved, unseen) = rt.block_on(async {
        let listing = async {
            // Asked once the phone has taken some of the file, under its hidden name.
            hidden_with(&v, 1).await;
            phone.list(DCIM).await.unwrap().unseen
        };
        let moving = async {
            let clip = Clip { op: from.clone(), base: "/".into(), paths: vec!["a.mp4".to_string()], cut: true, text: String::new() };
            let moved = run(&clip, &to, &format!("mtp://{}/", v.serial), DCIM, &std::collections::HashMap::new(), &Progress::default()).await.1;
            over.store(true, Ordering::Relaxed);
            moved
        };
        tokio::join!(moving, listing)
    });
    assert!(unseen.iter().any(|n| n.starts_with(".EyeCanSee-part-")), "the listing was not answered while the file was hidden: {unseen:?}");
    assert_eq!(moved, Ok(()));
    let whole = std::fs::metadata(&there).map(|m| (m.len(), m.modified().unwrap())).ok();
    assert_eq!(whole, Some((BIG, then())), "the file moved is not on the phone; its original still there: {}", pc.join("a.mp4").exists());
    assert_eq!(v.names(), ["a.mp4"], "nothing hidden left");
}

/// Defect 2: the first file of a session that goes in windows is tried on the phone before it is
/// sent (does the phone rename?). It was tried under its own name: a folder listed just then
/// showed the file, empty, and remembered the name, so the file, arrived whole, was thrown away as
/// "already exists". The listing here is answered right after the first call of the upload.
#[test]
fn mt62_a_listing_while_the_first_file_is_tried_never_sees_its_name() {
    let v = Virtual::new("first", redmi());
    let (phone, rt) = (v.open(), rt());
    let path = format!("{DCIM}a.mp4");
    let (listed, sent) = rt.block_on(async {
        // The folder read whole, as a paste leaves it: the name is looked for in what is remembered.
        phone.names(DCIM).await.unwrap();
        // The phone's turn held: the upload waits at its first call, the listing behind it.
        let (open, opened) = tokio::sync::oneshot::channel::<()>();
        let mut gate = Box::pin(phone.queued("test", "", async { opened.await.ok() }));
        let mut upload = Box::pin(phone.upload(&path, BIG, Some(then()), sevens(BIG, Arc::default())));
        let mut listing = Box::pin(phone.list(DCIM));
        assert!(step(&mut gate).await.is_pending() && step(&mut upload).await.is_pending() && step(&mut listing).await.is_pending());
        open.send(()).unwrap();
        assert!(step(&mut gate).await.is_ready());
        assert!(step(&mut upload).await.is_pending(), "the upload over at its first call");
        let listed = listing.await.unwrap();
        (listed, upload.await)
    });
    assert!(!listed.files.iter().any(|f| f.path == path), "the file under its own name before it is whole");
    assert_eq!(sent, Ok(()));
    assert!(listed.unseen.iter().any(|n| n.starts_with(".EyeCanSee-part-")), "the listing was not answered while the file was tried: {:?}", listed.unseen);
    let there = std::fs::metadata(v.on_phone("a.mp4")).unwrap();
    assert_eq!((there.len(), there.modified().unwrap(), v.names()), (BIG, then(), vec!["a.mp4".to_string()]));
}

/// A name the folder is only remembered to have does not throw away a file that arrived whole:
/// the phone is asked again first (defect 2, however the name got there).
#[test]
fn mt62_a_name_only_remembered_as_taken_is_asked_again() {
    let v = Virtual::new("remembered", redmi());
    let (phone, rt) = (v.open(), rt());
    let path = format!("{DCIM}a.mp4");
    // Once the file goes, the name is put among those remembered, with a made-up object: as a
    // listing looked at late does with a file that is no longer there.
    // Without a date: mtp-rs tries nothing of its own on the phone, whose news would have the folder read again.
    let data = sevens(BIG, Arc::default()).inspect(|_| _ = phone.handles.lock().unwrap().insert(path.clone(), mtp_rs::mtp::ObjectHandle(u64::from(u32::MAX - 7))));
    assert_eq!(rt.block_on(phone.upload(&path, BIG, None, data)), Ok(()));
    assert_eq!((std::fs::metadata(v.on_phone("a.mp4")).unwrap().len(), v.names()), (BIG, vec!["a.mp4".to_string()]));
}

/// A listing answered before this app changes a folder, and looked at after, does not bring the
/// old names back among those remembered. A save writes the new file whole under a hidden name,
/// then puts it in place of the image; with that hidden name remembered again for the image
/// itself, the next save found it taken, deleted "it", the image just saved, and then failed:
/// nothing was left.
#[test]
fn mt62_a_listing_looked_at_late_does_not_bring_old_names_back() {
    let v = Virtual::new("old-names", redmi());
    std::fs::write(v.on_phone("a.jpg"), b"original").unwrap();
    let (phone, rt) = (v.open(), rt());
    let path = format!("{DCIM}a.jpg");
    let new = crate::source::save_names(&path).0;
    let one = |text: &'static [u8]| stream::iter([Ok(Bytes::from_static(text))]);
    let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let placed = over.clone();
    let _late = Late::until(move || placed.load(Ordering::Relaxed));
    rt.block_on(async {
        phone.upload(&new, 5, None, one(b"first")).await.unwrap();
        // The folder listed while the new file is whole and not yet in place.
        let (open, opened) = tokio::sync::oneshot::channel::<()>();
        let mut gate = Box::pin(phone.queued("test", "", async { opened.await.ok() }));
        let mut listing = Box::pin(phone.list(DCIM));
        let mut place = Box::pin(phone.put_in_place(&new, &path));
        assert!(step(&mut gate).await.is_pending() && step(&mut listing).await.is_pending() && step(&mut place).await.is_pending());
        open.send(()).unwrap();
        assert!(step(&mut gate).await.is_ready());
        assert!(step(&mut listing).await.is_pending(), "the listing looked at at once");
        place.await.unwrap();
        over.store(true, Ordering::Relaxed);
        listing.await.unwrap();
        // Saved again.
        phone.upload(&new, 6, None, one(b"second")).await.unwrap();
        phone.put_in_place(&new, &path).await.unwrap();
    });
    assert_eq!((std::fs::read(v.on_phone("a.jpg")).ok().as_deref(), v.names()), (Some(&b"second"[..]), vec!["a.jpg".to_string()]));
}

/// The walk of a folder (what a copy of it reads first) answered before this app deletes a file
/// there, and looked at after, does not bring the file's name back among those remembered. Its
/// names were put there as the answer was looked at, after the phone's turn was let go and, for
/// those after a folder, after everything below it was walked: a file deleted or renamed
/// meanwhile was "there" again for the next call about it.
#[test]
fn a_walk_looked_at_late_does_not_bring_old_names_back() {
    let v = Virtual::new("walk-late", redmi());
    std::fs::write(v.on_phone("a.jpg"), b"made up").unwrap();
    let (phone, rt) = (v.open(), rt());
    let path = format!("{DCIM}a.jpg");
    let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ended = over.clone();
    let _late = Late::until(move || ended.load(Ordering::Relaxed));
    let p = crate::transfer::Progress::default();
    let (walked, deleted) = rt.block_on(async {
        let deleting = async {
            // Once the walk has the folder's answer (or has failed).
            while p.found.load(Ordering::Relaxed) == 0 && !over.load(Ordering::Relaxed) {
                tokio::task::yield_now().await;
            }
            let deleted = phone.delete(&path).await;
            over.store(true, Ordering::Relaxed);
            deleted
        };
        let walking = async {
            let walked = phone.walk(DCIM, &p).await;
            over.store(true, Ordering::Relaxed);
            walked
        };
        tokio::join!(walking, deleting)
    });
    assert_eq!((walked.map(|found| found.len()), deleted), (Ok(1), Ok(())), "(walked, deleted meanwhile)");
    assert!(!phone.known(&path), "the name of the file deleted is remembered again");
    assert_eq!(v.names(), [""; 0]);
}

/// TELUPL: a file of someone else that takes the name right after a paste saw it free, told by the
/// phone as it comes: it stays as it is, with an upload that ends well, and with one that fails; the
/// paste says "already exists", or why it failed, and nothing of it is left. It was deleted as the
/// file to replace.
#[test]
fn telupl_a_file_come_meanwhile_is_not_deleted() {
    for fails in [false, true] {
        let v = Virtual::new(&format!("telupl-{fails}"), redmi());
        let (phone, rt) = (v.open(), rt());
        let path = format!("{DCIM}a.mp4");
        let (theirs, teller, at) = (v.on_phone("a.mp4"), phone.clone(), path.clone());
        let came = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = came.clone();
        part::HELD.with(|held| {
            *held.borrow_mut() = Some(Box::new(move |asked| {
                if asked == at {
                    count.set(count.get() + 1);
                    std::fs::write(&theirs, b"theirs").unwrap();
                    // As its event does: no folder stays read whole.
                    super::cache::added(&mut teller.complete.lock().unwrap());
                }
                false
            }))
        });
        let (tx, rx) = tokio::sync::mpsc::channel(BIG as usize / MIB as usize);
        for i in 0..BIG / MIB {
            let cut = fails && i == 3;
            tx.try_send(if cut { Err(std::io::Error::other("the reader stopped")) } else { Ok(Bytes::from(vec![7u8; MIB as usize])) }).unwrap();
            if cut {
                break;
            }
        }
        drop(tx);
        let sent = rt.block_on(Store::Mtp(phone).write_chunks_as(&path, BIG, rx, true, None));
        part::HELD.with(|held| *held.borrow_mut() = None);
        assert_eq!(came.get(), 1, "the file did not come in between");
        assert_eq!(std::fs::read(v.on_phone("a.mp4")).ok().as_deref(), Some(&b"theirs"[..]), "fails {fails}: {sent:?}");
        assert_eq!(v.names(), ["a.mp4"], "fails {fails}");
        let e = sent.unwrap_err();
        assert_eq!(e.0 == "error-exists", !fails, "{e:?}");
    }
}

/// A copy the phone makes inside itself, under a name a paste saw free (TELCOP): a file that takes
/// the name before the copy stays, and nothing else is left. In another folder with the same name
/// and with another one, and in the same folder.
#[test]
fn telcop_a_file_come_before_the_copy_is_not_replaced() {
    come_at(1, &["Pictures/a.jpg", "Pictures/b.jpg", "DCIM/b.jpg"]);
}

/// The same with a file that takes the name while the phone copies.
#[test]
fn telcop_a_file_come_while_the_phone_copies_is_not_replaced() {
    come_at(2, &["Pictures/b.jpg", "DCIM/b.jpg"]);
}

/// `DCIM/a.jpg` copied as each of `dests`, taken by another file at the look `moment` of the copy.
fn come_at(moment: usize, dests: &[&str]) {
    for (n, dest) in dests.iter().enumerate() {
        let what = format!("{dest}, come at look {moment}");
        let v = Virtual::new(&format!("telcop-{moment}-{n}"), redmi());
        std::fs::create_dir(v.root.join("phone/Pictures")).unwrap();
        std::fs::write(v.on_phone("a.jpg"), b"ours").unwrap();
        let (phone, rt) = (v.open(), rt());
        let path = format!("Internal storage/{dest}");
        let (theirs, teller, at) = (v.root.join("phone").join(dest), phone.clone(), path.clone());
        let looks = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = looks.clone();
        part::HELD.with(|held| {
            *held.borrow_mut() = Some(Box::new(move |asked| {
                if asked == at {
                    count.set(count.get() + 1);
                    if count.get() == moment {
                        std::fs::write(&theirs, b"theirs").unwrap();
                        // As its event does: no folder stays read whole.
                        super::cache::added(&mut teller.complete.lock().unwrap());
                    }
                }
                false
            }))
        });
        let copied = rt.block_on(phone.copy_inside_new(&format!("{DCIM}a.jpg"), &path, &std::sync::atomic::AtomicBool::new(false)));
        part::HELD.with(|held| *held.borrow_mut() = None);
        assert!(looks.get() >= moment, "{what}: the file did not come");
        assert_eq!(std::fs::read(v.root.join("phone").join(dest)).ok().as_deref(), Some(&b"theirs"[..]), "{what}: {copied:?}");
        assert_eq!(copied, Err(("error-exists", crate::source::name(&path).to_string())), "{what}");
        assert_eq!(std::fs::read(v.on_phone("a.jpg")).unwrap(), b"ours", "{what}: the original");
        let mut all = v.names();
        all.extend(std::fs::read_dir(v.root.join("phone/Pictures")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()));
        assert_eq!(all, ["a.jpg", crate::source::name(&path)], "{what}: left");
    }
}

/// CARFAN: a folder too far down for the phone's disk, its name a good one, is not asked for: a phone
/// lists it for good, though it did not make it (`not_made` has each one asked for and refused). It
/// is said not made, as before; one still within what the disk takes is made, and the empty file
/// that asked is gone. The disk is that of this computer, whose paths end at 4096 bytes too.
#[cfg(target_os = "linux")]
#[test]
fn carfan_a_folder_too_far_down_is_not_asked_for() {
    let v = Virtual::new("carfan", redmi());
    let (phone, rt) = (v.open(), rt());
    let mut far = DCIM.to_string();
    let on_disk = |path: &str| v.on_phone(path.strip_prefix(DCIM).unwrap());
    // Room below it for a name of 20 bytes, not for one of 200.
    while let left @ 1.. = (4096 - 100_usize).saturating_sub(on_disk(&far).as_os_str().len()) {
        far += &format!("{}/", "d".repeat((left - 1).clamp(1, 200)));
        rt.block_on(phone.create_dir(&far)).unwrap();
    }
    assert!(part::asked_first(&far), "{} bytes: a shorter folder for the tests is needed", far.len());
    let (made, refused) = (format!("{far}{}/", "m".repeat(20)), format!("{far}{}/", "r".repeat(200)));
    assert_eq!(rt.block_on(phone.create_dir(&made)), Ok(()));
    assert_eq!(rt.block_on(phone.create_dir(&refused)), Err((super::UNEXPLAINED, "r".repeat(200))));
    assert!(phone.not_made.lock().unwrap().is_empty(), "the phone was asked for a folder it cannot make");
    // A file: refused before any of its bytes, and one that fits arrives whole.
    let asked = Arc::<AtomicUsize>::default();
    let sent = rt.block_on(phone.upload_new(&format!("{far}{}", "f".repeat(200)), BIG, None, sevens(BIG, asked.clone())));
    assert_eq!((sent, asked.load(Ordering::Relaxed)), (Err((super::UNEXPLAINED, "f".repeat(200))), 0), "(outcome, chunks read)");
    let fits = format!("{far}{}", "g".repeat(20));
    assert_eq!(rt.block_on(phone.upload_new(&fits, 3 * MIB, None, sevens(3 * MIB, Arc::default()))), Ok(()));
    assert_eq!(std::fs::metadata(on_disk(&fits)).unwrap().len(), 3 * MIB);
    std::fs::remove_file(on_disk(&fits)).unwrap();
    let there: Vec<_> = std::fs::read_dir(on_disk(&far)).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().into_string().unwrap(), e.path().is_dir())).collect();
    assert_eq!(there, [("m".repeat(20), true)]);
}

/// A phone that does not rename gets the file in one piece, under its own name.
#[test]
fn mt62_a_phone_that_does_not_rename_gets_one_piece() {
    let v = Virtual::new("no-rename", VirtualDeviceConfig { supports_rename: false, ..redmi() });
    let (phone, rt) = (v.open(), rt());
    for (name, date) in [("dated.mp4", Some(then())), ("undated.mp4", None)] {
        rt.block_on(phone.upload(&format!("{DCIM}{name}"), BIG, date, sevens(BIG, Arc::default()))).unwrap();
        assert_eq!(std::fs::metadata(v.on_phone(name)).unwrap().len(), BIG, "{name}");
    }
    assert_eq!(v.names(), ["dated.mp4", "undated.mp4"]);
}

/// Whether a file of `BIG` bytes written as `name` goes under a hidden name, and what comes of it.
fn hidden_while_sent(v: &Virtual, rt: &tokio::runtime::Runtime, phone: &Phone, name: &str) -> (bool, usize, Result<(), crate::source::Error>) {
    let (asked, hidden) = (Arc::<AtomicUsize>::default(), std::sync::atomic::AtomicBool::new(false));
    let data = sevens(BIG, asked.clone()).inspect(|_| _ = hidden.fetch_or(v.names().iter().any(|n| n.starts_with(".EyeCanSee-part-")), Ordering::Relaxed));
    let r = rt.block_on(phone.upload(&format!("{DCIM}{name}"), BIG, Some(then()), data));
    (hidden.load(Ordering::Relaxed), asked.load(Ordering::Relaxed), r)
}

/// Moved to a phone that refuses the last rename (here a folder takes the name on the phone's
/// disk) and does not say why: the file is left out, named, the original stays, nothing hidden is left. Defect 3: the
/// phone still renames, which is asked at once with another hidden name, so the next files go in
/// windows as before, and only then their originals go; one name refused left every file after it
/// in one piece.
#[test]
fn mt62_a_move_not_renamed_keeps_the_original() {
    use crate::transfer::{Clip, Progress, run};
    let v = Virtual::new("refused", redmi());
    let (pc, from) = on_pc(&v, &["a.mp4", "b.mp4"]);
    let (phone, rt) = (v.open(), rt());
    let to = Store::Mtp(phone.clone());
    let moved = async |name: &str| {
        let clip = Clip { op: from.clone(), base: "/".into(), paths: vec![name.to_string()], cut: true, text: String::new() };
        let p = Progress::default();
        let r = run(&clip, &to, &format!("mtp://{}/", v.serial), DCIM, &std::collections::HashMap::new(), &p).await.1;
        r.map(|()| p.failed.into_inner().unwrap())
    };
    // The folder takes the name while the file waits half way under its hidden name.
    let a = rt.block_on(async {
        let go = Arc::new(tokio::sync::Semaphore::new(0));
        let taking = async {
            hidden_with(&v, 0).await;
            std::fs::create_dir(v.on_phone("a.mp4")).unwrap();
            std::fs::write(v.on_phone("a.mp4/in-it"), b"").unwrap();
            go.close();
        };
        tokio::join!(crate::source::HALF_WAY.scope(go.clone(), moved("a.mp4")), taking).0
    });
    let name = || "a.mp4".to_string();
    assert_eq!(a, Ok(vec![(name(), (super::UNEXPLAINED, name()))]), "left out, named");
    assert_eq!((pc.join("a.mp4").exists(), v.names()), (true, vec!["a.mp4".to_string()]), "the original stays, nothing hidden");
    assert_eq!(rt.block_on(moved("b.mp4")), Ok(Vec::new()));
    assert_eq!(std::fs::metadata(v.on_phone("b.mp4")).unwrap().len(), BIG);
    assert_eq!((pc.join("b.mp4").exists(), v.names()), (false, vec!["a.mp4".to_string(), "b.mp4".to_string()]));
    let (hidden, _, sent) = hidden_while_sent(&v, &rt, &phone, "c.mp4");
    assert_eq!((hidden, sent), (true, Ok(())), "(in windows under a hidden name, sent) after one name refused");
    assert_eq!(std::fs::metadata(v.on_phone("c.mp4")).unwrap().modified().unwrap(), then());
}

/// Defect 3: a name the phone may refuse is not found out once the whole file was sent under a
/// hidden name it then cannot leave. It goes in one piece under its own name, as before the hidden
/// names: taken, the file is there whole with its date; refused, it is before its first bytes.
/// Two names: one of more bytes than the disks of Linux take, one with a character those of
/// Windows do not take (the virtual phone is a folder of this computer). The files after them
/// still go in windows.
#[test]
fn mt62_a_name_the_phone_may_refuse_is_not_sent_first() {
    let v = Virtual::new("names", redmi());
    let (phone, rt) = (v.open(), rt());
    for name in [format!("{}.mp4", "\u{e8}".repeat(126)), "what?.mp4".to_string()] {
        let (hidden, asked, sent) = hidden_while_sent(&v, &rt, &phone, &name);
        assert!(!hidden, "{name}: sent under a hidden name");
        match sent {
            Ok(()) => {
                let there = std::fs::metadata(v.on_phone(&name)).unwrap();
                assert_eq!((there.len(), there.modified().unwrap()), (BIG, then()), "{name}");
            }
            Err(e) => assert!(asked <= 2, "{name}: refused ({e:?}) only after {asked} MiB"),
        }
        assert!(!v.names().iter().any(|n| n.starts_with('.')), "{name}: something hidden left: {:?}", v.names());
    }
    let (hidden, _, sent) = hidden_while_sent(&v, &rt, &phone, "a.mp4");
    assert_eq!((hidden, sent), (true, Ok(())), "(in windows under a hidden name, sent) an ordinary name after them");
}

/// A folder's name the phone may refuse is asked before the folder is (24/12): refused, it is said
/// as a file's name, and nothing is there; taken, the folder is made, nothing left of the asking.
/// The names of `mt62_a_name_the_phone_may_refuse_is_not_sent_first`, each refused by one system.
/// One that ends with a dot is refused, whatever else is there (D322).
#[test]
fn a_folder_name_the_phone_may_refuse_is_asked_first() {
    let v = Virtual::new("folder-names", redmi());
    let (phone, rt) = (v.open(), rt());
    let (long, what) = ("\u{e8}".repeat(200), "what?".to_string());
    let (refused, taken) = if cfg!(windows) { (what, long) } else { (long, what) };
    let made = |name: &str| rt.block_on(phone.create_dir(&format!("{DCIM}{name}/")));
    assert_eq!(made(&refused), Err((super::NAME_REFUSED, refused.clone())));
    assert_eq!(v.names(), [""; 0], "left by a name refused");
    assert_eq!(made(&taken), Ok(()));
    assert!(v.on_phone(&taken).is_dir());
    assert_eq!(v.names(), std::slice::from_ref(&taken));
    if cfg!(not(windows)) {
        assert_eq!((made("album"), made("album.")), (Ok(()), Err((super::NAME_REFUSED, "album.".to_string()))));
        assert_eq!(v.names(), ["album".to_string(), taken]);
    }
}

/// A name taken on the phone while the file is written: "already exists", the file there as it
/// was, nothing hidden left.
#[test]
fn mt62_a_name_taken_meanwhile_is_not_replaced() {
    let v = Virtual::new("taken", redmi());
    let (phone, rt) = (v.open(), rt());
    let there = v.on_phone("a.mp4");
    let data = sevens(BIG, Arc::default()).inspect(|_| {
        if !there.exists() && !phone.complete.lock().unwrap().is_empty() {
            std::fs::write(&there, b"made meanwhile").unwrap();
            // As the phone's event of it does (`events::settle`).
            phone.complete.lock().unwrap().clear();
        }
    });
    let r = rt.block_on(phone.upload(&format!("{DCIM}a.mp4"), BIG, Some(then()), data));
    assert_eq!(r, Err(("error-exists", "a.mp4".to_string())));
    assert_eq!((v.names(), std::fs::read(&there).unwrap()), (vec!["a.mp4".to_string()], b"made meanwhile".to_vec()));
}

/// Replace of a paste and "Save", which write the new file under its own hidden name first: cut
/// short, the original stays as it was, also when a listing finds the original gone since (the
/// half file never takes its name); whole, the new one takes its place and nothing hidden is left.
#[test]
fn mt62_replace_and_save_never_lose_the_original() {
    let v = Virtual::new("replace", redmi());
    let path = format!("{DCIM}a.mp4");
    std::fs::write(v.on_phone("a.mp4"), b"original").unwrap();
    let taken = Arc::new(tokio::sync::Notify::new());
    let receive = |size: u64, stops: bool| {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let taken = taken.clone();
        tokio::spawn(async move {
            let mut data = sevens(size, Arc::default()).take(if stops { (size / MIB / 2) as usize } else { usize::MAX });
            while let Some(c) = data.next().await {
                let _ = tx.send(c).await;
            }
            if stops {
                // The half given all taken by the write: it waits for more.
                let _all = tx.reserve_many(tx.max_capacity()).await;
                taken.notify_one();
                std::future::pending::<()>().await;
            }
        });
        rx
    };
    let (op, rt) = (Store::Mtp(v.open()), rt());
    let cut = rt.block_on(async {
        let write = crate::replace::write_replacing(&op, &path, BIG, receive(BIG, true), Some(true), None, Some(then()));
        let half = async {
            taken.notified().await;
            hidden_with(&v, 1).await;
        };
        tokio::select! {
            _ = write => false,
            () = half => true,
        }
    });
    drop((op, rt));
    assert!(cut, "the write not cut short");
    assert_eq!(std::fs::read(v.on_phone("a.mp4")).unwrap(), b"original");
    assert!(!v.names().contains(&".a.mp4.eyecansee-new".to_string()), "half a file as a whole new version: {:?}", v.names());
    std::fs::rename(v.on_phone("a.mp4"), v.root.join("away")).unwrap();
    let (op, rt) = (Store::Mtp(v.open()), self::rt());
    assert!(rt.block_on(op.list(DCIM)).unwrap().files.is_empty() && v.names().is_empty(), "half a file took the name: {:?}", v.names());
    std::fs::rename(v.root.join("away"), v.on_phone("a.mp4")).unwrap();
    rt.block_on(op.list(DCIM)).unwrap();

    rt.block_on(async { crate::replace::write_replacing(&op, &path, BIG, receive(BIG, false), Some(true), None, Some(then())).await }).unwrap();
    let there = std::fs::metadata(v.on_phone("a.mp4")).unwrap();
    assert_eq!((there.len(), there.modified().unwrap(), v.names()), (BIG, then(), vec!["a.mp4".to_string()]));
    rt.block_on(crate::replace::replace(&op, &path, b"saved".to_vec(), Deletion::TrashFolder)).unwrap();
    assert_eq!(std::fs::read(v.on_phone("a.mp4")).unwrap(), b"saved");
    assert_eq!(std::fs::metadata(v.on_phone(crate::source::TRASH_DIR).join("a.mp4")).unwrap().len(), BIG, "the original in the trash");
    assert_eq!(v.names(), [crate::source::TRASH_DIR, "a.mp4"]);
}

/// MTPINT: EyeCanSee closed between the last byte of a file and its name: the hidden name tells its
/// own, and at the next listing the file, whole, has it; that of a file replaced, whose original is
/// still there, goes beside it. A name too long to be told whole is not told, and the file stays
/// hidden, as before. Cut short it goes, as before.
#[test]
fn mtpint_a_whole_file_left_hidden_gets_its_name() {
    let long = format!("{}.mp4", "l".repeat(150));
    for (n, (written, whole, after)) in [("a.mp4", true, Some(vec!["a.mp4"])), ("a.mp4", false, Some(vec![])), (".b.mp4.eyecansee-new", true, Some(vec!["b (2).mp4", "b.mp4"])), (&long, true, None)].into_iter().enumerate() {
        let v = Virtual::new(&format!("named-{n}"), redmi());
        if after.as_ref().is_some_and(|names| names.contains(&"b.mp4")) {
            std::fs::write(v.on_phone("b.mp4"), b"original").unwrap();
        }
        let (phone, rt) = (v.open(), rt());
        cut_short(&rt, &phone, written, BIG, Some(then()));
        drop((phone, rt));
        let hidden = v.names().into_iter().find(|n| n.starts_with(".EyeCanSee-part-")).unwrap();
        if whole {
            std::fs::File::options().write(true).open(v.on_phone(&hidden)).unwrap().set_len(BIG).unwrap();
        }
        let (phone, rt) = (v.open(), self::rt());
        let listed: Vec<_> = rt.block_on(phone.list(DCIM)).unwrap().files.into_iter().map(|f| f.path[DCIM.len()..].to_string()).collect();
        match after {
            Some(names) => {
                assert_eq!((v.names(), listed.len()), (names.iter().map(|n| n.to_string()).collect(), names.len()), "{written}, whole {whole}: {hidden}");
                assert!(names.iter().all(|n| listed.iter().any(|l| l == n)), "{listed:?}");
            }
            None => assert_eq!(v.names(), [hidden]),
        }
        if n == 2 {
            assert_eq!(std::fs::read(v.on_phone("b.mp4")).unwrap(), b"original");
            assert_eq!(std::fs::metadata(v.on_phone("b (2).mp4")).unwrap().len(), BIG);
        }
    }
}

/// What may not be given a name: a file that may still be written by another EyeCanSee, until it has
/// stayed as it is for five minutes; one longer than its name tells; one whose name tells nothing, or
/// what is not the name of a file. Taken with other capitals, a name is taken.
#[test]
fn mtpint_what_is_not_surely_whole_stays_hidden() {
    let v = Virtual::new("named-others", redmi());
    let (me, nobody) = (std::process::id(), u32::MAX);
    // Of 7 bytes each.
    let writing = format!(".EyeCanSee-part-1-{me}-3-7-w.jpg~");
    let mut stay = vec![format!(".EyeCanSee-part-1-{nobody}-4-5-long.jpg~"), format!(".EyeCanSee-part-1-{nobody}-5-7"), format!(".EyeCanSee-part-1-{nobody}-6-7-open.jpg"), format!(".EyeCanSee-part-1-{nobody}-7-7-~"), format!(".EyeCanSee-part-1-{nobody}-8-7-..~"), format!(".EyeCanSee-part-1-{nobody}-9-7-.EyeCanSee-trash~")];
    let taken = format!(".EyeCanSee-part-1-{nobody}-10-7-TAKEN.JPG~");
    stay.iter().chain([&writing, &taken]).for_each(|n| std::fs::write(v.on_phone(n), b"made up").unwrap());
    std::fs::write(v.on_phone("taken.jpg"), b"there").unwrap();
    let (phone, rt) = (v.open(), rt());
    rt.block_on(phone.list(DCIM)).unwrap();
    assert!(v.names().contains(&writing), "it may still be written: {:?}", v.names());
    part::LATER.set(Duration::from_secs(5 * 60 + 1));
    rt.block_on(phone.list(DCIM)).unwrap();
    part::LATER.set(Duration::ZERO);
    stay.extend(["TAKEN (2).JPG", "taken.jpg", "w.jpg"].map(String::from));
    stay.sort();
    assert_eq!(v.names(), stay);
    assert_eq!(std::fs::read(v.on_phone("taken.jpg")).unwrap(), b"there");
}
