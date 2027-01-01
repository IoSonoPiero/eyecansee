//! The hidden name a file has on a phone while it is written there in windows (`paced`, MT62): an
//! upload in windows cut short (the cable unplugged, EyeCanSee closed by force) leaves on the phone
//! what it had taken [Inference: Android's sources, not seen on a phone], where one in one piece
//! leaves nothing. Under its own name it read as the whole file, and under the hidden name of a
//! replaced file (`trash::save_names`) as a whole new version (`Store::recover`). So a file takes
//! its name only once whole (`Phone::send_whole`), and what a write cut short left goes at a
//! later listing of its folder, only when it is surely nobody's any more (`left_behind`): when in
//! doubt it stays, a rest being better than a file lost. One that was whole, EyeCanSee closed just
//! before it was named, is given its name then (MTPINT, `left_whole`).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use crate::source::File;
use crate::trash::settled;

/// How the hidden names begin; then the moment, the process, a number, so that no two writes
/// share one, and the size of the whole file; then, where it fits (`HIDDEN_BYTES`), the file's own
/// name, ended by `END`. 0.80.0 takes one that tells a name for no rest of its own, and leaves it alone.
const PART: &str = ".EyeCanSee-part-";

/// After the own name in a hidden one: without it, the phone cut the name.
const END: char = '~';

/// The longest hidden name that tells an own one, in bytes: what an encrypted folder or memory card
/// takes (eCryptfs) [Inference]; a longer one could have a file refused that goes today.
const HIDDEN_BYTES: usize = 143;

/// The longest name MTP takes, in UTF-16 units: mtp-rs refuses a longer one before anything is sent.
const NAME_UNITS: usize = 254;

/// The longest name the disks of Android take, in bytes (ext4, f2fs).
const NAME_BYTES: usize = 255;

/// The characters a memory card (FAT, exFAT) takes in no name.
const NOT_ON_CARDS: &str = "\"*:<>?\\|";

/// The hidden names of this process: each with the count of its writes that had ended when its own
/// did (`Ours::ended`), `None` while it is written.
struct Ours {
    ended: u64,
    names: BTreeMap<String, Option<u64>>,
}

static OURS: Mutex<Ours> = Mutex::new(Ours { ended: 0, names: BTreeMap::new() });

/// Those of others seen by the listings (`left_behind`): phone and path, size and date, and since when.
static SEEN: Mutex<BTreeMap<String, (u64, String, Instant)>> = Mutex::new(BTreeMap::new());

/// Says of a folder whether a listing of it just answered waits (`HELD`).
#[cfg(test)]
pub(super) type Held = Box<dyn Fn(&str) -> bool>;

#[cfg(test)]
thread_local! {
    /// How much later than now the listings of this thread look at the hidden files (`now`).
    pub(super) static LATER: std::cell::Cell<std::time::Duration> = const { std::cell::Cell::new(std::time::Duration::ZERO) };
    /// While it says so of a folder, a listing of it answered on this thread is not looked at yet (`answered`).
    pub(super) static HELD: std::cell::RefCell<Option<Held>> = const { std::cell::RefCell::new(None) };
}

/// In the tests, the listing of `dir` just answered waits here while `HELD` says so: what it saw
/// grows old, as when its task runs late (`Phone::list`).
#[cfg(test)]
pub(super) async fn answered(dir: &str) {
    while HELD.with(|held| held.borrow().as_ref().is_some_and(|held| held(dir))) {
        tokio::task::yield_now().await;
    }
}

/// A hidden name being written while it lives.
pub(super) struct Part(String);

impl Part {
    /// The hidden name of a file of `size` bytes, which it tells (`cut`).
    pub(super) fn new(size: u64) -> Self {
        Part::of("", size)
    }

    /// `new` for the file to be named `own`, which it tells too, never cut: not at all when it is too
    /// long. Of the new version of a file there (`trash::NEW`), the name of that file.
    pub(super) fn of(own: &str, size: u64) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let mut name = format!("{PART}{at}-{}-{}-{size}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let own = own.strip_prefix('.').and_then(|n| n.strip_suffix(crate::trash::NEW)).unwrap_or(own);
        if may_be_given(own) && name.len() + 1 + own.len() + END.len_utf8() <= HIDDEN_BYTES {
            name = format!("{name}-{own}{END}");
        }
        OURS.lock().unwrap().names.insert(name.clone(), None);
        Part(name)
    }

    pub(super) fn name(&self) -> &str {
        &self.0
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let mut ours = OURS.lock().unwrap();
        ours.ended += 1;
        let ended = ours.ended;
        ours.names.insert(self.0.clone(), Some(ended));
    }
}

/// How many writes of this process under a hidden name have ended: taken before a folder is
/// asked for its objects, it tells `left_behind` which of them were over by then.
pub(super) fn ended() -> u64 {
    OURS.lock().unwrap().ended
}

/// Whether a file named `name` of `size` bytes keeps its own name while it is written: an empty
/// one never goes in windows; one with a name too long is refused at once, not after it is sent.
pub(super) fn keeps_name(name: &str, size: u64) -> bool {
    size == 0 || name.encode_utf16().count() > NAME_UNITS
}

/// Whether a phone may refuse `name`, or write it as another: a character its memory card does
/// not take, a dot or a blank at its end, more bytes than its own disks take. The phone is asked
/// first, with an empty file of that name (`Phone::takes_name`): refused, it is before the first
/// byte of the file, not once all of it was sent under a hidden name it then could not leave, nor
/// with its bytes on their way, which leaves Android answering nothing. Taken, the file goes in
/// one piece under its own name, as before the hidden names.
pub(super) fn may_be_refused(name: &str) -> bool {
    name.len() > NAME_BYTES || name.ends_with(['.', ' ']) || name.chars().any(|c| c.is_control() || NOT_ON_CARDS.contains(c))
}

/// The longest path a phone is asked for an item at without a look first (`too_far`), in bytes: the
/// disks of Android take 4096, with what the phone puts before ours ("/storage/emulated/0/").
const PATH_BYTES: usize = 3800;

/// Whether the phone is asked for `path`, a file or a folder, with an empty file first.
pub(super) fn asked_first(path: &str) -> bool {
    may_be_refused(crate::source::name(path)) || too_far(path)
}

/// Whether the item `path` may be too far down for the disks of a phone, whatever its name. Asked
/// for one it cannot make, a phone goes on listing it, empty, until its file transfer starts again
/// (Redmi Note 9 Pro, 25/12; that the length of the path is why is [Inference]): so it too is asked
/// first with an empty file, which leaves nothing (`Phone::create_dir`). A file too: written under a
/// hidden name, shorter, all of it was sent before its own was refused.
fn too_far(path: &str) -> bool {
    path.len() > PATH_BYTES
}

/// Whether `own`, read in a hidden name, may be given to its file: a phone can hold any text there.
/// One item of a path, which a phone takes, and none of our hidden names.
fn may_be_given(own: &str) -> bool {
    crate::source::safe_name(own) && !may_be_refused(own) && !own.to_lowercase().contains(".eyecansee-")
}

/// What a hidden name tells of its file: the process that writes it, its whole size, its own name.
struct Told<'a> {
    pid: u32,
    size: u64,
    own: Option<&'a str>,
}

/// What the hidden name `name` tells, if it is exactly one that `Part::of` makes.
fn told(name: &str) -> Option<Told<'_>> {
    let rest: Vec<&str> = name.strip_prefix(PART)?.splitn(5, '-').collect();
    let number = |n: &&str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    let (numbers, own) = rest.split_at_checked(4)?;
    let own = match own {
        [own] => Some(own.strip_suffix(END).filter(|own| may_be_given(own))?),
        _ => None,
    };
    numbers.iter().all(number).then_some(())?;
    Some(Told { pid: numbers[1].parse().ok()?, size: numbers[3].parse().ok()?, own })
}

/// Is `name` exactly one that `Part::of` makes?
pub(super) fn is_part(name: &str) -> bool {
    told(name).is_some()
}

/// Whether a process `pid` runs on this computer: it may be the EyeCanSee still writing a hidden
/// file that tells its number. Where that cannot be asked, it may.
fn alive(pid: u32) -> bool {
    !cfg!(target_os = "linux") || std::path::Path::new(&format!("/proc/{pid}")).exists()
}

/// Whether a hidden file named `name` (`is_part`), of `size` bytes on the phone, is smaller than
/// the whole file its name tells: surely cut short. One as big may be whole, and is never deleted
/// by itself, whoever wrote it and however long ago (D312): a rest is better than a file lost.
pub(super) fn cut(name: &str, size: u64) -> bool {
    size != UNKNOWN && told(name).is_some_and(|told| size < told.size)
}

/// Whether it is exactly as big as its name, made before its first byte, tells.
pub(super) fn whole(name: &str, size: u64) -> bool {
    size != UNKNOWN && told(name).is_some_and(|told| size == told.size)
}

/// The size of a file of 4 GB or more on a phone that cannot tell it.
const UNKNOWN: u64 = u32::MAX as u64;

/// Now, as `left_behind` is told it; the tests move it on (`LATER`).
pub(super) fn now() -> Instant {
    #[cfg(test)]
    return Instant::now() + LATER.get();
    #[cfg(not(test))]
    Instant::now()
}

/// Whether the hidden file `file` (`is_part`) of the phone `serial`, seen `now` by a listing, is
/// surely the rest of a write cut short: never one that may be whole (`cut`), nor one whose write
/// may go on (`over`).
pub(super) fn left_behind(serial: &str, file: &File, listed: (u64, bool), now: Instant) -> bool {
    cut(crate::source::name(&file.path), file.size) && over(serial, file, listed, now)
}

/// The own name of the hidden file `file`, as `left_behind` is told it, when it is `whole` and its
/// write is over, its name not given.
pub(super) fn left_whole<'a>(serial: &str, file: &'a File, listed: (u64, bool), now: Instant) -> Option<&'a str> {
    let name = crate::source::name(&file.path);
    told(name)?.own.filter(|_| whole(name, file.size) && over(serial, file, listed, now))
}

/// The hidden file `name` has its own name now. Seen again under this one, on a phone that said so
/// and did not do it, it is left alone: it would be named at each listing, without an end.
pub(super) fn named(name: &str) {
    OURS.lock().unwrap().names.insert(name.to_string(), None);
}

/// Whether the write of the hidden file `file` is surely over, by what a listing saw.
/// - One of this process: only if its write had ended before the listing was asked (`ended`, the
///   count taken then). Judged by how things are when the answer is looked at, a file that got its
///   name in between, whole, was taken for a rest and deleted, and in a move its original was
///   gone too.
/// - One of another EyeCanSee (closed by force, say): at once, when nobody can be writing it.
///   `alone`: this phone is held as phones written in windows are, which one program at a time
///   can do; and no process of this computer has the number in its name.
/// - Any other, which may still be written: only once it has stayed as it is for five minutes
///   under our eyes (`trash::settled`); a window lasts about 2 s.
fn over(serial: &str, file: &File, (ended, alone): (u64, bool), now: Instant) -> bool {
    let name = crate::source::name(&file.path);
    if let Some(over) = OURS.lock().unwrap().names.get(name) {
        return over.is_some_and(|at| at <= ended);
    }
    let nobody = told(name).is_some_and(|told| !alive(told.pid));
    (alone && nobody) || settled(&mut SEEN.lock().unwrap(), &format!("{serial} {}", file.path), file, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// The rests of writes cut short go only when surely nobody's and surely over; made-up names,
    /// one made-up phone for each case.
    #[test]
    fn mt62_only_a_write_surely_over_is_tidied_up() {
        let file = |name: &str, size| File { path: format!("Internal storage/DCIM/{name}"), size, modified: "2026-01-01T00:00:00".into() };
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        let part = Part::new(9);
        let name = part.name().to_string();
        assert!(is_part(&name));
        assert!(!left_behind("made-up", &file(&name, 5), (ended(), true), at(9999)), "being written by this process");
        // Seen by a listing asked while it was written, looked at once the write is over: by then
        // the file may have its name, whole.
        let asked = ended();
        drop(part);
        assert!(!left_behind("made-up", &file(&name, 5), (asked, true), at(9999)), "of this process, over only since the listing was asked");
        assert!(left_behind("made-up", &file(&name, 5), (ended(), true), at(0)), "of this process, over before the listing was asked");
        assert!(!left_behind("made-up", &file(&name, 9), (ended(), true), at(9999)), "of this process, over, as big as the whole file");
        // Of an EyeCanSee that is no more: no process has this number, above any Linux gives.
        let gone = u32::MAX;
        let other = |pid: u32, size| file(&format!(".EyeCanSee-part-1-{pid}-3-9"), size);
        if cfg!(target_os = "linux") {
            assert!(left_behind("made-up-a", &other(gone, 5), (0, true), at(0)), "cut short, nobody writing it: at once");
        }
        assert!(!left_behind("made-up-b", &other(gone, 5), (0, false), at(0)), "a phone that others may be writing to");
        assert!(!left_behind("made-up-c", &other(std::process::id(), 5), (0, true), at(0)), "a process has its number");
        // As big as its name tells, or bigger, whole maybe: never, however long it stays as it is (D312).
        for (size, s) in [(9, 0), (9, 300), (9, 99_999), (12, 0), (12, 99_999)] {
            assert!(!left_behind("made-up-d", &other(gone, size), (0, true), at(s)), "whole maybe, {size} bytes at {s} s");
            assert!(!cut(crate::source::name(&other(gone, size).path), size));
        }
        // Of a process that may be writing it: growing, then still, then still for five minutes.
        for (size, s, goes) in [(5, 0, false), (7, 400, false), (7, 600, false), (7, 701, true)] {
            assert_eq!(left_behind("made-up-e", &other(std::process::id(), size), (0, true), at(s)), goes, "{size} bytes at {s} s");
        }
        for not_ours in ["EyeCanSee-part-1-2-3-4", ".EyeCanSee-part-", ".EyeCanSee-part-1-2-3", ".EyeCanSee-part-1-2-3-4.jpg", ".EyeCanSee-part-a-2-3-4", ".EyeCanSee-part-1-2-3-4-5", ".EyeCanSee-part-1--3-4", ".mtp-rs-date-probe-1.tmp"] {
            assert!(!is_part(not_ours), "{not_ours}");
        }
        assert!(keeps_name("a.jpg", 0) && keeps_name(&"a".repeat(255), 1) && !keeps_name(&"a".repeat(254), 1));
    }

    /// MTPINT: the hidden name tells the file's own, whole or not at all, and never one of ours; only
    /// a file as big as the name tells has it, once its write is over. Made-up names and phones.
    #[test]
    fn mtpint_a_hidden_name_tells_its_own() {
        for (own, tells) in [("a.jpg", Some("a.jpg")), ("a-b - c~.mp4", Some("a-b - c~.mp4")), ("caff\u{e8} \u{1f600}.jpg", Some("caff\u{e8} \u{1f600}.jpg")), (".v.mp4.eyecansee-new", Some("v.mp4")), (".v.mp4.eyecansee-old", None), ("", None), ("..", None), ("a\\b", None), (&"\u{e8}".repeat(70), None)] {
            let part = Part::of(own, 9);
            assert!(is_part(part.name()) && part.name().len() <= HIDDEN_BYTES, "{own:?}: {}", part.name());
            assert_eq!(told(part.name()).unwrap().own, tells, "{own:?}");
        }
        for not_ours in ["a/b~", "a\\b~", "..~", "~", "a\tb~", ".EyeCanSee-part-1-2-3-4~", ".a.jpg.eyecansee-aside~", "a.jpg"] {
            assert!(!is_part(&format!(".EyeCanSee-part-1-2-3-9-{not_ours}")), "{not_ours}");
        }
        let file = |name: &str, size| File { path: format!("Internal storage/DCIM/{name}"), size, modified: "2026-01-01T00:00:00".into() };
        let now = Instant::now();
        // Written by this process: not while the write goes on, nor by a listing asked before its end.
        let part = Part::of("a.jpg", 9);
        let written = file(part.name(), 9);
        let asked = ended();
        assert_eq!(left_whole("made-up-w", &written, (asked, true), now), None);
        drop(part);
        assert_eq!(left_whole("made-up-w", &written, (asked, true), now), None);
        assert_eq!(left_whole("made-up-w", &written, (ended(), true), now), Some("a.jpg"));
        named(crate::source::name(&written.path));
        assert_eq!(left_whole("made-up-w", &written, (ended(), true), now), None, "once");
        // A size that is not the one told, or that the phone cannot tell: neither named nor deleted,
        // but for a smaller one. After five minutes too, when it may no longer be written.
        for (told, size, deleted) in [(9, 5, true), (9, 12, false), (1 << 33, UNKNOWN, false), (UNKNOWN, UNKNOWN, false)] {
            let left = file(&format!(".EyeCanSee-part-1-{}-3-{told}-a.jpg~", u32::MAX), size);
            for s in [0, 301] {
                let now = now + Duration::from_secs(s);
                assert_eq!(left_whole("made-up-s", &left, (0, false), now), None, "{told}, {size}");
                assert_eq!(left_behind("made-up-s", &left, (0, false), now), deleted && s > 0, "{told}, {size}");
            }
        }
    }

    /// The names a phone may refuse, or write as another: they go under their own name (defect 3).
    #[test]
    fn mt62_names_a_phone_may_refuse() {
        for name in ["what?.mp4", "10:20:30.jpg", "a*.jpg", "a|b.jpg", "a<b>.jpg", "say \"a\".jpg", "a\\b.jpg", "a.jpg.", "a.jpg ", "a\tb.jpg", &"\u{e8}".repeat(128)] {
            assert!(may_be_refused(name), "{name:?}");
        }
        for name in ["a.jpg", ".a.jpg.eyecansee-new", "a b (2).jpg", "caff\u{e8} \u{1f600}.jpg", &"a".repeat(254), Part::new(1).name()] {
            assert!(!may_be_refused(name), "{name:?}");
        }
    }
}
