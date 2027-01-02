//! UNICO2 (25/12): Cancel of a paste never parts, where it goes, a photo from its `.xmp`, whatever
//! the two places and the order the first one lists its files in; and it still stops at once after
//! them. Made-up names and contents.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use super::*;
use crate::source::arrived::LATE;

/// A photo with its `.xmp`, two photos that share one (TD13), one whose `.XMP` sorts before it, a
/// video, a JPEG shot with a RAW photo, whose `.xmp` it is, and an `.xmp` alone from the start.
const ALBUM: [&str; 12] = ["u-0.jpg", "u-0.jpg.xmp", "u-1.jpg", "u-1.png", "u-1.xmp", "u-2.XMP", "u-2.jpg", "u-3.mp4", "u-4.JPG", "u-4.NEF", "u-4.xmp", "u-alone.xmp"];
const PHOTOS: [&str; 6] = ["u-0.jpg", "u-1.jpg", "u-1.png", "u-2.jpg", "u-4.JPG", "u-4.NEF"];
const THEIRS: &str = "u-theirs.jpg";

/// Where files are taken from and go.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Pc,
    /// A folder under gvfs, made of one of this computer. Unix: its name has a ':'.
    Gvfs,
    Phone,
    /// The same phone, the storage the files are in and the other one.
    Inside,
    Across,
    Sftp,
    Ftp,
}
use Kind::*;

/// Where a folder of `from` can go, copied or moved, new there or merged; the servers of the tests make
/// no folder, so one takes a folder of the name it has, and lets go of none for a merge.
fn ways(from: Kind) -> Vec<((Kind, Kind), (bool, bool))> {
    let server = matches!(from, Sftp | Ftp);
    let mut all = Vec::new();
    for to in [Pc, Gvfs, Phone, Inside, Across, Sftp, Ftp] {
        let hows: &[(bool, bool)] = match to {
            Inside | Across if from != Phone => &[],
            // The phone moves a whole folder at once.
            Inside => &[(false, false), (false, true), (true, true)],
            Across => &[(false, false), (true, false), (true, true)],
            Sftp if from == Sftp => &[(false, false)],
            Sftp | Ftp if server && to != from => &[],
            // Nothing merges under gvfs; a server has the folder.
            Gvfs | Sftp | Ftp => &[(false, false), (true, false)],
            _ if server => &[(true, false), (false, true)],
            _ => &[(false, false), (true, true)],
        };
        all.extend(hows.iter().filter(|_| cfg!(unix) || ![from, to].contains(&Gvfs)).map(|how| ((from, to), *how)));
    }
    all
}

/// The folder pasted from `way.0` to `way.1`.
fn name(way: (Kind, Kind)) -> &'static str {
    match way {
        (Sftp, _) | (_, Sftp) => "up",
        (Ftp, _) | (_, Ftp) => "disk",
        _ => "album",
    }
}

/// The two places of a paste, the folder `name` of the first with files dated `DATES[0]`.
struct Two {
    _d: Places,
    from: Store,
    /// Where the files are, with a slash.
    at: String,
    to: Store,
    dir: String,
    /// The files sent to the FTP server, which does not list them.
    stored: Option<Arc<crate::ftp::tests::fake::Seen>>,
    _world: Vec<Arc<crate::sftp::tests::fake::World>>,
}

fn content(f: &str, size: usize) -> Vec<u8> {
    format!("made up, {f};").bytes().cycle().take(size).collect()
}

fn ftp_seen(dir: &Path) -> (Store, Arc<crate::ftp::tests::fake::Seen>) {
    let (target, seen) = crate::ftp::tests::fake::start();
    std::fs::create_dir_all(dir).unwrap();
    *seen.disk.lock().unwrap() = Some(dir.to_path_buf());
    seen.disk_dated.store(true, Ordering::SeqCst);
    (Store::Ftp(crate::ftp::Server::shared(target)), seen)
}

impl Two {
    /// `files`, with their sizes, in a folder of `from`; `theirs`, what is where it goes already.
    async fn new(what: &str, (from, to): (Kind, Kind), files: &[(&str, usize)], theirs: &[&str]) -> Two {
        let mut d = Places::new(what);
        let name = name((from, to));
        let gvfs = |end: &str| format!("gvfs/smb-share:server=made-up,share={end}/");
        let (a, b) = (d.root.join(if from == Gvfs { gvfs("a") } else { "a".into() }), d.root.join(if to == Gvfs { gvfs("b") } else { "b".into() }));
        // Each file made before those it sorts after: so a phone may list them.
        std::fs::create_dir_all(a.join(name)).unwrap();
        for (f, size) in files.iter().rev() {
            std::fs::write(a.join(name).join(f), content(f, *size)).unwrap();
            crate::source::set_modified(&a.join(name).join(f), date(DATES[0])).unwrap();
        }
        let into = if to == Inside { a.join("there") } else { b.clone() };
        std::fs::create_dir_all(&into).unwrap();
        for f in theirs {
            std::fs::create_dir_all(into.join(f).parent().unwrap()).unwrap();
            std::fs::write(into.join(f), format!("theirs, {f}")).unwrap();
        }
        let mut world = Vec::new();
        let (from_op, at) = match from {
            Pc => (local(&a), format!("{name}/")),
            Gvfs => (local(&d.root), format!("{}{name}/", gvfs("a"))),
            Phone if matches!(to, Inside | Across) => (d.phone(&[&a, &b], DATES[0]), format!("Storage 0/{name}/")),
            Phone => (d.phone(&[&a], DATES[0]), format!("Storage 0/{name}/")),
            Sftp => {
                let (server, w) = crate::sftp::tests::fake::start(&[]).await;
                let op = Store::Sftp(server);
                for own in ["up/a.jpg", "up/full-b.jpg"] {
                    op.delete(own, crate::source::Deletion::Permanent).await.unwrap();
                }
                for (f, size) in files {
                    op.write_chunks(&format!("up/{f}"), *size as u64, crate::replace::whole(content(f, *size))).await.unwrap();
                }
                world.push(w);
                (op, "up/".into())
            }
            Ftp => (ftp_seen(&a.join(name)).0, "disk/".into()),
            Inside | Across => unreachable!("only where files go"),
        };
        let mut stored = None;
        let (to_op, dir) = match to {
            Pc => (local(&b), String::new()),
            Gvfs => (local(&d.root), gvfs("b")),
            Phone => (d.phone(&[&b], DATES[0]), "Storage 0/".into()),
            Inside => (from_op.clone(), "Storage 0/there/".into()),
            Across => (from_op.clone(), "Storage 1/".into()),
            Sftp => {
                let (server, w) = crate::sftp::tests::fake::start(&[]).await;
                world.push(w);
                (Store::Sftp(server), String::new())
            }
            Ftp => {
                let (op, seen) = ftp_seen(&b.join("empty"));
                stored = Some(seen);
                (op, String::new())
            }
        };
        Two { _d: d, from: from_op, at, to: to_op, dir, stored, _world: world }
    }

    async fn paste(&self, paths: &[&str], cut: bool, choice: Choice, p: &Progress) -> (Vec<String>, Result<(), crate::source::Error>) {
        let same = matches!((&self.from, &self.to), (Store::Mtp(a), Store::Mtp(b)) if Arc::ptr_eq(a, b));
        let clip = Clip { op: self.from.clone(), base: "test-unico2-a://".into(), paths: paths.iter().map(|f| f.to_string()).collect(), cut, text: String::new() };
        let choices = clip.paths.iter().map(|f| (f.clone(), choice)).collect();
        Box::pin(run(&clip, &self.to, if same { "test-unico2-a://" } else { "test-unico2-b://" }, &self.dir, &choices, p)).await
    }

    /// The names in the folder `dir` where the files went, the hidden ones too, in their order.
    async fn there(&self, dir: &str) -> Vec<String> {
        let mut names: Vec<String> = match &self.stored {
            Some(seen) => seen.stored.lock().unwrap().keys().filter_map(|f| f.strip_prefix(&format!("/{dir}"))).map(String::from).collect(),
            None => self.to.names(dir).await.unwrap_or_default().into_iter().collect(),
        };
        names.sort();
        names
    }
}

/// When Cancel is pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    /// The file whole and told, before the next one.
    Arrived,
    /// The file being written to a phone, which gets it whole all the same.
    Written,
}

/// Cancel pressed at the file `at` of those `files` (their path there and name); the files that had
/// arrived then, once it is pressed. `LATE` is of all the tests: the others there go when dropped.
struct Pressed {
    keys: Vec<std::path::PathBuf>,
    then: Arc<std::sync::Mutex<Option<usize>>>,
}

impl Pressed {
    fn at(dir: &str, files: &[&str], at: (&str, When), p: &Progress) -> Self {
        let (count, then) = (Arc::new(AtomicUsize::new(0)), Arc::new(std::sync::Mutex::new(None)));
        let mut keys = Vec::new();
        for f in files {
            let whole = Path::new(&format!("{dir}{f}")).join("arrived");
            for (key, when) in [(whole.parent().unwrap().to_path_buf(), When::Written), (whole.clone(), When::Arrived)] {
                let (cancel, count, then, pressed) = (p.cancel.clone(), count.clone(), then.clone(), (*f, when) == at);
                let late = move || {
                    let n = count.fetch_add(usize::from(when == When::Arrived), Ordering::Relaxed);
                    if pressed {
                        // Of the files whole, this one too.
                        *then.lock().unwrap() = Some(n + 1);
                        cancel.store(true, Ordering::Relaxed);
                    }
                };
                LATE.lock().unwrap().push((key.clone(), Box::new(late)));
                keys.push(key);
            }
        }
        Pressed { keys, then }
    }
}

impl Drop for Pressed {
    fn drop(&mut self) {
        if let Ok(mut late) = LATE.lock() {
            late.retain(|(file, _)| !self.keys.contains(file));
        }
    }
}

/// No photo of `ALBUM` in `names` without its `.xmp`, and no `.xmp` without its photo: that of a RAW
/// photo is not of the JPEG beside it, which may be there alone.
fn two_by_two(names: &[String]) -> bool {
    let has = |f: &str| names.iter().any(|n| n == f);
    let shared = (has("u-1.jpg") || has("u-1.png")) == has("u-1.xmp");
    shared && [("u-0.jpg", "u-0.jpg.xmp"), ("u-2.jpg", "u-2.XMP"), ("u-4.NEF", "u-4.xmp")].iter().all(|(photo, side)| has(photo) == has(side))
}

/// A folder pasted from `way.0` to `way.1`, Cancel pressed at `at`: what arrived is two by two and
/// whole, nothing more came than the `.xmp` waited for, every original is there, and the counts say
/// files only copied. What is wrong, if anything.
async fn cancelled(way: (Kind, Kind), (cut, merges): (bool, bool), at: (&str, When)) -> Result<(), String> {
    let what = format!("{way:?}, cut {cut}, merges {merges}, Cancel at {at:?}");
    let files = ALBUM.map(|f| (f, 300));
    let theirs = format!("{}/{THEIRS}", name(way));
    let theirs = [theirs.as_str()];
    let two = Two::new(&format!("unico2-{way:?}").replace(['(', ')', ',', ' '], ""), way, &files, &theirs[..usize::from(merges)]).await;
    let dir = format!("{}{}/", two.dir, crate::source::name(&two.at));
    let before = two.there(&dir).await;
    let p = Progress::default();
    let pressed = Pressed::at(&dir, &ALBUM, at, &p);
    let (gone, r) = two.paste(&[&two.at], cut, Choice::Replace, &p).await;
    let Some(then) = *pressed.then.lock().unwrap() else { return Err(format!("{what}: never pressed: {r:?}")) };
    let mut went = two.there(&dir).await;
    assert!(before.iter().all(|f| went.contains(f)), "{what}: {before:?}, then {went:?}");
    went.retain(|f| !before.contains(f));
    let all = went == ALBUM;
    let wrong = |why: &str| Err(format!("{what}: {why}; there {went:?}, {r:?}"));
    if !went.iter().all(|f| ALBUM.contains(&f.as_str())) {
        return wrong("something else there");
    }
    if !two_by_two(&went) {
        return wrong("a photo and its .xmp parted");
    }
    if !went.iter().any(|f| f == at.0) {
        return wrong("the file under way not there");
    }
    for f in &went {
        if two.to.read(&format!("{dir}{f}")).await.unwrap() != content(f, 300) {
            return wrong("a file not whole");
        }
    }
    // In a merge inside one storage the phone moves the files, and two photos go with the `.xmp` they share.
    let moved = way == (Phone, Inside) && cut && merges;
    if went.len() > then + if moved { 2 } else { 1 } {
        return wrong(&format!("{then} files there at Cancel"));
    }
    if r.as_ref().map_err(|e| e.0) != Err("error-cancelled") && !all {
        return wrong("not said cancelled");
    }
    if r.is_err() {
        let mut here: Vec<String> = two.from.names(&two.at).await.unwrap().into_iter().collect();
        here.sort();
        let stay: Vec<&str> = ALBUM.into_iter().filter(|f| !moved || !went.iter().any(|w| w == f)).collect();
        let counts = (p.files.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed));
        if here != stay || !gone.is_empty() || counts != (went.len(), if cut && !moved { went.len() } else { 0 }) {
            return wrong(&format!("originals {here:?}, gone {gone:?}, counted and only copied {counts:?}"));
        }
    }
    Ok(())
}

/// A folder of `from` pasted in every place, and cancelled as each of its photos arrives, or an `.xmp`
/// a phone lists before them, or as a phone gets one.
fn cancelled_everywhere(from: Kind) {
    let mut wrong = Vec::new();
    for (way, how) in ways(from) {
        let mut at = PHOTOS.map(|photo| (photo, When::Arrived)).to_vec();
        if from == Phone {
            at.extend(["u-0.jpg.xmp", "u-1.xmp", "u-4.xmp"].map(|side| (side, When::Arrived)));
        }
        if way.1 == Phone {
            at.extend([("u-2.jpg", When::Written), ("u-1.xmp", When::Written)]);
        }
        for at in at {
            wrong.extend(rt().block_on(cancelled(way, how, at)).err());
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn unico2_cancel_never_parts_a_photo_from_its_xmp_from_the_computer() {
    cancelled_everywhere(Pc);
}

#[cfg(unix)]
#[test]
fn unico2_cancel_never_parts_a_photo_from_its_xmp_from_gvfs() {
    cancelled_everywhere(Gvfs);
}

#[test]
fn unico2_cancel_never_parts_a_photo_from_its_xmp_from_a_phone() {
    cancelled_everywhere(Phone);
}

#[test]
fn unico2_cancel_never_parts_a_photo_from_its_xmp_from_sftp() {
    cancelled_everywhere(Sftp);
}

#[test]
fn unico2_cancel_never_parts_a_photo_from_its_xmp_from_ftp() {
    cancelled_everywhere(Ftp);
}

/// UNICO3: a folder merged into one of the same storage, one photo of two kept by the phone. The `.xmp` of a
/// RAW photo goes or stays with it, whatever the JPEG beside does; one shared by two photos (TD13) stays with the one
/// that stays. What is left is told.
#[cfg(unix)]
#[test]
fn unico3_the_xmp_goes_with_its_raw_when_the_phone_keeps_the_jpeg() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    let mut wrong = Vec::new();
    for (files, kept, went) in [
        (["u-p.JPG", "u-p.NEF", "u-p.xmp"], "u-p.JPG", &["u-p.NEF", "u-p.xmp"][..]),
        (["u-p.JPG", "u-p.NEF", "u-p.xmp"], "u-p.NEF", &["u-p.JPG"]),
        (["u-q.jpg", "u-q.png", "u-q.xmp"], "u-q.jpg", &["u-q.png"]),
    ] {
        rt().block_on(async {
            let two = Two::new("unico3", (Phone, Inside), &files.map(|f| (f, 300)), &[&format!("album/{THEIRS}")]).await;
            // The phone does not move it, nor can it be read to be copied.
            std::fs::set_permissions(two._d.root.join("a/album").join(kept), std::fs::Permissions::from_mode(0o000)).unwrap();
            crate::mtp::NOT_MOVED.set(Some(kept));
            let p = Progress::default();
            let (_, r) = two.paste(&[&two.at], true, Choice::Replace, &p).await;
            crate::mtp::NOT_MOVED.set(None);
            let mut there = two.there("Storage 0/there/album/").await;
            there.retain(|f| f != THEIRS);
            let mut here: Vec<String> = two.from.names(&two.at).await.unwrap().into_iter().collect();
            here.sort();
            let told = p.failed.lock().unwrap().len();
            let stay: Vec<&str> = files.into_iter().filter(|f| !went.contains(f)).collect();
            if there != went || here != stay || told != stay.len() {
                wrong.push(format!("{kept} kept: there {there:?}, here {here:?}, {told} told, {r:?}"));
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A photo of 33 MB, which goes through this computer to the other storage: Cancel while it is read
/// leaves nothing of it there, and while it is written its `.xmp` goes after it; the photo after them
/// stays. A folder, new there and merged.
#[test]
fn unico2_a_big_photo_cancelled_across_is_there_with_its_xmp_or_not_at_all() {
    use crate::transfer::through_pc::{BIG, Staging};
    let big = BIG as usize + (1 << 20);
    for (cut, merges, writing) in [(false, false, true), (true, true, true), (true, false, false), (false, true, false)] {
        let what = format!("cut {cut}, merges {merges}, while written {writing}");
        rt().block_on(async {
            let theirs = format!("album/{THEIRS}");
            let theirs = [theirs.as_str()];
            // Alone, so the first the phone lists.
            let two = Two::new("unico2-big", (Phone, Across), &[("u-b.dng", big), ("u-b.dng.xmp", 300)], &theirs[..usize::from(merges)]).await;
            let p = Progress::default();
            let pressed = writing.then(|| Pressed::at("Storage 1/album/", &["u-b.dng"], ("u-b.dng", When::Written), &p));
            let paths = [two.at.as_str()];
            let mut pasting = std::pin::pin!(two.paste(&paths, cut, Choice::Replace, &p));
            let reading = async {
                while writing || !matches!(*p.staging.lock().unwrap(), Some(Staging::Reading)) {
                    tokio::task::yield_now().await;
                }
            };
            let (gone, r) = tokio::select! {
                biased;
                () = reading => {
                    p.cancel.store(true, Ordering::Relaxed);
                    pasting.await
                }
                done = &mut pasting => done,
            };
            assert!(pressed.is_none_or(|pressed| pressed.then.lock().unwrap().is_some()), "{what}: never pressed");
            assert_eq!((r.map_err(|e| e.0), gone.len()), (Err("error-cancelled"), 0), "{what}");
            let mut there = two.there("Storage 1/album/").await;
            there.retain(|f| f != THEIRS);
            assert_eq!(there, if writing { &["u-b.dng", "u-b.dng.xmp"][..] } else { &[] }, "{what}");
            for (f, size) in [("u-b.dng", big), ("u-b.dng.xmp", 300)] {
                assert!(two.from.read(&format!("{}{f}", two.at)).await.unwrap() == content(f, size), "{what}: the original {f}");
                if writing {
                    assert!(two.to.read(&format!("Storage 1/album/{f}")).await.unwrap() == content(f, size), "{what}: {f}");
                }
            }
            let went = if writing { 2 } else { 0 };
            assert_eq!((p.files.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed)), (went, if cut { went } else { 0 }), "{what}");
        });
    }
}

/// Photos chosen one by one, kept beside one there without an `.xmp`, Cancel as the first arrives, or as
/// a phone gets it; then asked again, answered the same. The photo there never gets an `.xmp`, and each
/// one that arrived has its own.
#[test]
fn unico2_keep_both_cancelled_and_done_again_never_gives_the_xmp_to_the_photo_there() {
    let servers = [(Sftp, Pc), (Ftp, Phone), (Phone, Sftp)];
    let pairs = [(Pc, Pc), (Pc, Phone), (Phone, Pc), (Phone, Phone), (Phone, Inside), (Phone, Across)].into_iter().chain(servers);
    for (way, cut) in pairs.flat_map(|way| [(way, false), (way, true)]) {
        let when = if way.1 == Phone { When::Written } else { When::Arrived };
        let what = format!("{way:?}, cut {cut}");
        rt().block_on(async {
            // The server of the tests has a photo there with a name of its own.
            let own = if way.1 == Sftp { "a.jpg" } else { "u-0.jpg" };
            let [first, second] = [own.replace(".jpg", " (2).jpg"), own.replace(".jpg", " (3).jpg")];
            let side = format!("{own}.xmp");
            let files = [(own, 300), (side.as_str(), 40), ("u-9.jpg", 300)];
            let theirs = [own];
            let mut two = Two::new("unico2-both", way, &files, &theirs[..usize::from(way.1 != Sftp)]).await;
            if way.1 == Sftp {
                two.dir = "up/".into();
            }
            let there = two.to.read(&format!("{}{own}", two.dir)).await.unwrap();
            let p = Progress::default();
            let pressed = Pressed::at(&two.dir, &[&first], (&first, when), &p);
            let paths = [own, "u-9.jpg"].map(|f| format!("{}{f}", two.at));
            let paths = [paths[0].as_str(), paths[1].as_str()];
            let (_, r) = two.paste(&paths, cut, Choice::KeepBoth, &p).await;
            // The phone moves a photo inside one storage at once, its `.xmp` with it: nothing to press.
            let renamed = way == (Phone, Inside) && cut;
            assert_eq!(pressed.then.lock().unwrap().is_none(), renamed, "{what}");
            assert_eq!(r.map_err(|e| e.0), if renamed { Ok(()) } else { Err("error-cancelled") }, "{what}");
            let mut expected = vec![own.to_string(), first.clone(), format!("{first}.xmp")];
            let check = async |expected: &[String], when: &str| {
                let mut names = two.there(&two.dir).await;
                names.retain(|f| f.starts_with(own.trim_end_matches(".jpg")));
                let mut expected = expected.to_vec();
                expected.sort();
                assert_eq!(names, expected, "{what}, {when}");
                assert!(two.to.read(&format!("{}{own}", two.dir)).await.unwrap() == there, "{what}, {when}: the photo there");
                assert!(two.to.read(&format!("{}{first}.xmp", two.dir)).await.unwrap() == content(&side, 40), "{what}, {when}");
            };
            check(&expected, "cancelled").await;
            // What a move has not moved yet.
            let mut again = Vec::new();
            for f in paths {
                if two.from.exists(f).await {
                    again.push(f);
                }
            }
            if again.iter().any(|f| f.ends_with(own)) {
                expected.extend([second.clone(), format!("{second}.xmp")]);
            }
            let (_, r) = two.paste(&again, cut, Choice::KeepBoth, &Progress::default()).await;
            assert_eq!(r, Ok(()), "{what}, again");
            check(&expected, "done again").await;
            if cut {
                assert!(!two.from.exists(&format!("{}{side}", two.at)).await, "{what}: an .xmp left without its photo");
            }
        });
    }
}
