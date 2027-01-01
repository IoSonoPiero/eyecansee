//! The originals are destroyed only after an encryption and a check that went well. The password
//! here is made up.

use std::sync::atomic::Ordering;

use super::*;
use crate::crypt::Phase;

const PASSWORD: &str = "made-up test password";
/// Many pieces: a job stopped after the first has more to do.
const LARGE: u64 = 4 << 20;

/// An empty folder, removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("eyecansee-crypt-job-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn put(&self, name: &str, data: &[u8]) -> PathBuf {
        std::fs::write(self.0.join(name), data).unwrap();
        self.0.join(name)
    }

    /// A file of `LARGE` zeros, without room on the disk.
    fn large(&self) -> PathBuf {
        let path = self.0.join("big.bin");
        std::fs::File::create(&path).unwrap().set_len(LARGE).unwrap();
        path
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// Everything chosen as the window opens: the originals destroyed.
    fn job(&self, items: &[PathBuf], wanted: &str) -> Encrypt {
        Encrypt { items: items.to_vec(), wanted: self.0.join(wanted), password: PASSWORD.to_string().into(), destroy: true, check: true, base: format!("{}/", self.0.display()) }
    }

    fn open(&self, file: &str) -> Result<PathBuf, Error> {
        crypt::decrypt(&self.0.join(file), &self.0, &PASSWORD.to_string().into(), &Progress::default()).map(|d| d.path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `job` with `then` called once, while the job waits after its first piece of `phase`.
fn during(job: Encrypt, phase: Phase, then: impl FnOnce(&Progress) + Send) -> Result<Done, Error> {
    let p = Progress::default();
    std::thread::scope(|s| {
        let (reached, go) = p.part_way(phase);
        let running = s.spawn(|| encrypt(job, &p));
        if reached.recv_timeout(crate::test_wait::limit(60)).is_err() {
            drop(go);
            panic!("no piece of {phase:?}: {:?}", running.join().unwrap());
        }
        then(&p);
        drop(go);
        running.join().unwrap()
    })
}

/// Destroy: the originals go, and what they were is in the encrypted file. Keep: they stay.
#[test]
fn destroyed_only_when_chosen() {
    let d = Dir::new("chosen");
    let a = d.put("a.jpg", b"a made-up photo");
    let kept = encrypt(Encrypt { destroy: false, ..d.job(std::slice::from_ref(&a), "a.jpg.age") }, &Progress::default()).unwrap();
    assert!(kept.destroyed.is_none() && kept.gone.is_empty() && kept.checked && a.exists(), "{kept:?}");
    let done = encrypt(d.job(std::slice::from_ref(&a), "a.jpg.age"), &Progress::default()).unwrap();
    let did = done.destroyed.as_ref().unwrap();
    assert!(did.gone.len() == 1 && did.left.is_empty() && !a.exists(), "{done:?}");
    assert_eq!((done.gone, done.files, done.wanted == done.path), (vec![a.clone()], 1, false), "a name taken by the first one");
    assert_eq!(std::fs::read(d.open("a.jpg (2).age").or_else(|_| d.open("a (2).jpg.age")).unwrap()).unwrap(), b"a made-up photo");
}

/// S14: with Destroy the file is checked also when the check was asked to be skipped; without it,
/// it is skipped.
#[test]
fn destroying_checks_always() {
    let d = Dir::new("checks");
    let a = d.put("a.jpg", b"a made-up photo");
    let skipped = encrypt(Encrypt { destroy: false, check: false, ..d.job(std::slice::from_ref(&a), "a.jpg.age") }, &Progress::default()).unwrap();
    assert!(!skipped.checked && skipped.files == 1 && a.exists());
    let done = encrypt(Encrypt { check: false, ..d.job(std::slice::from_ref(&a), "b.jpg.age") }, &Progress::default()).unwrap();
    assert!(done.checked && done.destroyed.is_some() && !a.exists(), "{done:?}");
}

/// An encryption that fails leaves the originals, and nothing else.
#[test]
fn an_error_leaves_the_originals() {
    let d = Dir::new("error");
    let a = d.put("a.jpg", b"a made-up photo");
    let e = encrypt(d.job(std::slice::from_ref(&a), "no such folder/a.jpg.age"), &Progress::default());
    assert!(e.is_err(), "{e:?}");
    assert_eq!(d.names(), ["a.jpg"]);
    assert_eq!(std::fs::read(&a).unwrap(), b"a made-up photo");
}

/// S6: a folder that is, or holds, the place of another disk or of a share of the network: nothing
/// is destroyed, nor written; also when it is reached through a link. Kept originals are encrypted.
#[cfg(unix)]
#[test]
fn nothing_destroyed_on_another_disk() {
    let d = Dir::new("mounted");
    let trip = d.0.join("real/Trip");
    std::fs::create_dir_all(trip.join("disk one")).unwrap();
    std::fs::write(trip.join("a.jpg"), b"a made-up photo").unwrap();
    std::fs::write(trip.join("disk one/b.jpg"), b"another one").unwrap();
    std::os::unix::fs::symlink(d.0.join("real"), d.0.join("link")).unwrap();
    let real = d.0.canonicalize().unwrap().join("real/Trip/disk one");
    for kind in ["ext4", "fuse.sshfs"] {
        crate::crypt::MOUNTS.set(Some(format!("made-up {} {kind} rw 0 0\n", real.display().to_string().replace(' ', "\\040"))));
        for item in ["real/Trip", "real/Trip/disk one", "link/Trip"] {
            let r = encrypt(d.job(&[trip.join("a.jpg"), d.0.join(item)], "all.zip.age"), &Progress::default());
            assert!(matches!(&r, Err(Error::OtherDisk(p)) if *p == real), "{kind}, {item}: {r:?}");
            assert_eq!(d.names(), ["link", "real"], "{kind}, {item}: something written");
            assert!(trip.join("a.jpg").exists() && trip.join("disk one/b.jpg").exists());
        }
        let kept = encrypt(Encrypt { destroy: false, ..d.job(std::slice::from_ref(&trip), "all.zip.age") }, &Progress::default()).unwrap();
        assert_eq!(kept.files, 2);
        std::fs::remove_file(kept.path).unwrap();
        // Beside it, not in it.
        let near = trip.join("near.jpg");
        std::fs::write(&near, b"a third").unwrap();
        encrypt(d.job(std::slice::from_ref(&near), "near.jpg.age"), &Progress::default()).unwrap();
        assert!(!near.exists());
        std::fs::remove_file(d.0.join("near.jpg.age")).unwrap();
    }
    crate::crypt::MOUNTS.set(None);
}

/// The encrypted file read again is not as the original (a disk that fails): the originals stay,
/// that file goes.
#[test]
fn a_check_that_fails_leaves_the_originals() {
    let d = Dir::new("check");
    let big = d.large();
    let r = during(d.job(std::slice::from_ref(&big), "big.bin.age"), Phase::Checking, |_| {
        use std::io::{Seek, SeekFrom, Write};
        let part = d.names().into_iter().find(|n| n != "big.bin").expect("the file being checked");
        let mut f = std::fs::OpenOptions::new().write(true).open(d.0.join(part)).unwrap();
        f.seek(SeekFrom::Start(LARGE - 4096)).unwrap();
        f.write_all(b"made-up damage").unwrap();
    });
    assert!(matches!(r, Err(Error::Different(_) | Error::Damaged(_))), "{r:?}");
    assert_eq!(d.names(), ["big.bin"]);
    assert_eq!(big.metadata().unwrap().len(), LARGE);
}

/// Cancel while encrypting or checking leaves the originals and nothing else.
#[test]
fn cancel_leaves_the_originals() {
    for phase in [Phase::Encrypting, Phase::Checking] {
        let d = Dir::new("cancel");
        let big = d.large();
        let r = during(d.job(std::slice::from_ref(&big), "big.bin.age"), phase, |p| p.cancel.store(true, Ordering::Relaxed));
        assert!(matches!(r, Err(Error::Stopped)), "{phase:?}: {r:?}");
        assert_eq!(d.names(), ["big.bin"], "{phase:?}");
        assert_eq!(big.metadata().unwrap().len(), LARGE, "{phase:?}");
    }
}

/// Cancel while destroying: those not reached are as they were, said, and all are in the
/// encrypted file.
#[test]
fn cancel_while_destroying_leaves_the_rest() {
    let d = Dir::new("destroying");
    let big = d.large();
    let after: Vec<PathBuf> = (0..20).map(|i| d.put(&format!("file {i:02}.jpg"), b"a made-up photo")).collect();
    let items: Vec<PathBuf> = std::iter::once(big).chain(after).collect();
    let done = during(d.job(&items, "all.zip.age"), Phase::Destroying, |p| p.cancel.store(true, Ordering::Relaxed)).unwrap();
    let did = done.destroyed.unwrap();
    assert!(!did.left.is_empty() && did.left.iter().all(|(p, why)| *why == Left::Stopped && p.exists()), "{did:?}");
    assert_eq!(did.gone.len() + did.left.len(), 21);
    assert!(done.gone.iter().all(|p| !p.exists()) && done.gone.len() == did.gone.len());
    let all = d.open("all.zip.age").unwrap();
    assert_eq!(std::fs::read_dir(all).unwrap().count(), 21);
}

/// What the thumbnail cache knows of the files destroyed goes, and of no other.
#[test]
fn the_cache_forgets_the_files_destroyed() {
    let d = Dir::new("cache");
    let (a, b) = (d.put("a.jpg", b"a made-up photo"), d.put("b.jpg", b"another one"));
    let job = d.job(std::slice::from_ref(&a), "a.jpg.age");
    let seen = |name: &str| crate::source::File { path: name.into(), size: 5, modified: "m".into() };
    for name in ["a.jpg", "b.jpg"] {
        crate::thumbcache::save_meta(&job.base, &seen(name), "{}".into());
    }
    let base = job.base.clone();
    encrypt(job, &Progress::default()).unwrap();
    assert!(crate::thumbcache::load_meta(&base, &seen("a.jpg")).is_none(), "still in the cache");
    assert!(crate::thumbcache::load_meta(&base, &seen("b.jpg")).is_some() && b.exists(), "another file's gone");
    // Files out of the place they were seen in cannot be looked for: said, not taken for done.
    let gone = Destroyed { gone: vec![(a, crate::crypt::Promise::Flash)], left: Vec::new() };
    assert!(!erase_traces("mtp://made-up/", &gone, &HashMap::new(), Some(&[])));
    // Nothing gone, nothing to say, even where the folders lead not known.
    assert!(erase_traces("mtp://made-up/", &Destroyed::default(), &HashMap::new(), None));
}

/// Audit 30/12 N43.1: the thumbnail, the metadata and the details of a file destroyed go also where it was
/// seen under another path, through a link to its folder, though it was never seen under its own; another
/// file of that name, by its size or its date, keeps its own.
#[test]
fn the_cache_forgets_them_under_another_path_too() {
    use crate::source::File;
    use crate::thumbcache::{load_info, load_meta, save_data, save_info, save_meta, stored};
    let d = Dir::new("cache-link");
    std::fs::create_dir(d.0.join("real")).unwrap();
    let a = d.put("real/a.jpg", b"a made-up photo");
    let date = crate::source::listed_date(a.metadata().unwrap().modified().unwrap()).unwrap();
    let job = d.job(&[d.0.join("real")], "real.zip.age");
    let file = |path: &str, size: u64, modified: &str| File { path: path.into(), size, modified: modified.into() };
    let len = a.metadata().unwrap().len();
    let (link, larger, other) = (file("link/a.jpg", len, &date), file("larger/a.jpg", len + 1, &date), file("other/a.jpg", len, "Fake date 1"));
    for one in [&link, &larger, &other] {
        save_data(&job.base, one, vec![1]);
        save_meta(&job.base, one, "{}".into());
        save_info(&job.base, one, &Default::default());
    }
    let base = job.base.clone();
    assert!(crate::thumbcache::written(crate::test_wait::limit(60)));
    let done = encrypt(job, &Progress::default()).unwrap();
    assert!(!a.exists(), "{done:?}");
    let there = |one: &File| [stored(&base, &one.path).is_some(), load_meta(&base, one).is_some(), load_info(&base, one).is_some()];
    assert_eq!((there(&link), there(&larger), there(&other)), ([false; 3], [true; 3], [true; 3]));
}

/// Reading again after the audit 0.80.0, R15.4: also when the file was changed since it was seen through
/// the link; one of that name in another folder keeps its own. The same when its folder goes with it.
#[cfg(unix)]
#[test]
fn the_cache_forgets_an_earlier_version_under_another_path() {
    use crate::source::File;
    use crate::thumbcache::{load_info, load_meta, save_data, save_info, save_meta, stored};
    for whole in [false, true] {
        let d = Dir::new(&format!("cache-earlier-{whole}"));
        for dir in ["real", "other"] {
            std::fs::create_dir(d.0.join(dir)).unwrap();
        }
        std::os::unix::fs::symlink(d.0.join("real"), d.0.join("link")).unwrap();
        let a = d.put("real/a.jpg", b"a made-up photo, changed since");
        d.put("other/a.jpg", b"another made-up photo");
        let job = d.job(&[if whole { d.0.join("real") } else { a.clone() }], "a.age");
        let file = |path: &str, size: u64| File { path: path.into(), size, modified: "Fake date 1".into() };
        let (link, other) = (file("link/a.jpg", 3), file("other/a.jpg", 4));
        for one in [&link, &other] {
            save_data(&job.base, one, vec![1]);
            save_meta(&job.base, one, "{}".into());
            save_info(&job.base, one, &Default::default());
        }
        let base = job.base.clone();
        assert!(crate::thumbcache::written(crate::test_wait::limit(60)));
        let done = encrypt(job, &Progress::default()).unwrap();
        assert!(!a.exists(), "{done:?}");
        let there = |one: &File| [stored(&base, &one.path).is_some(), load_meta(&base, one).is_some(), load_info(&base, one).is_some()];
        assert_eq!((there(&link), there(&other)), ([false; 3], [true; 3]), "the whole folder: {whole}");
    }
}

/// CACRET: also where the folder was seen as a share of the network, whose path leads nowhere else: the file
/// there is the same by its name, its size and its date, which a share may cut short, and what the cache has
/// of it from before its last change goes. Here the share is a folder with a copy of it; another photo of
/// that name keeps its own.
#[test]
fn the_cache_forgets_an_earlier_version_seen_through_a_share() {
    use crate::source::File;
    use crate::thumbcache::{load_info, load_meta, save_data, save_info, save_meta, stored};
    let d = Dir::new("cache-share");
    let date = std::time::UNIX_EPOCH + std::time::Duration::new(1_000_000_000, 123_456_789);
    let put = |path: &str, data: &[u8], date| {
        std::fs::create_dir_all(d.0.join(path).parent().unwrap()).unwrap();
        let file = d.put(path, data);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(date).unwrap();
        file
    };
    let a = put("real/a.jpg", b"a made-up photo", date);
    put("share/a.jpg", b"a made-up photo", date - std::time::Duration::from_nanos(456_789));
    put("other/a.jpg", b"another made-up photo", date);
    put("later/a.jpg", b"a made-up photo", date + std::time::Duration::from_secs(9));
    let job = d.job(std::slice::from_ref(&a), "a.age");
    let rows = [("share/a.jpg", 3), ("other/a.jpg", 4), ("later/a.jpg", 5)].map(|(path, size)| File { path: path.into(), size, modified: "Fake date 1".into() });
    for one in &rows {
        save_data(&job.base, one, vec![1]);
        save_meta(&job.base, one, "{}".into());
        save_info(&job.base, one, &Default::default());
    }
    let base = job.base.clone();
    assert!(crate::thumbcache::written(crate::test_wait::limit(60)));
    let done = encrypt(job, &Progress::default()).unwrap();
    assert!(!a.exists(), "{done:?}");
    let there = rows.map(|one| [stored(&base, &one.path).is_some(), load_meta(&base, &one).is_some(), load_info(&base, &one).is_some()]);
    assert_eq!(there, [[false; 3], [true; 3], [true; 3]]);
}

/// On Windows the files have "\\?\" before them, and the place they were seen in has not: still in it.
/// Only text: tried the same on Linux.
#[test]
fn listed_without_the_prefix_of_windows() {
    let (base, file) = if cfg!(windows) { (r"C:\", r"C:\made-up\a.png") } else { ("/", "/made-up/a.png") };
    for path in [file.to_string(), format!(r"\\?\{file}")] {
        assert_eq!(listed(base, Path::new(&path)).as_deref(), Some("made-up/a.png"), "{path}");
    }
}

/// The password is in no `Debug` of the job, nor in an error.
#[test]
fn the_password_is_never_shown() {
    let d = Dir::new("shown");
    let a = d.put("a.jpg", b"a made-up photo");
    assert!(!format!("{:?}", d.job(std::slice::from_ref(&a), "a.jpg.age")).contains(PASSWORD));
    let e = encrypt(d.job(&[a], "no such folder/a.jpg.age"), &Progress::default());
    assert!(!format!("{e:?}").contains(PASSWORD));
}

/// A job that breaks down is told, not lost: the box would stay there for good.
#[test]
fn a_job_that_breaks_down_ends() {
    let (tx, rx) = channel();
    start(&Arc::default(), |_| panic!("made up"), move |ended| tx.send(matches!(ended, Ended::Broken)).unwrap());
    assert!(rx.recv_timeout(crate::test_wait::limit(60)).unwrap());
}

/// Of the sidecars the window counted, only those that are of the photo when the job starts go with
/// it: not one also of another photo by then, nor one that could not be read, though it can again.
#[test]
fn sidecars_read_again() {
    let d = Dir::new("sides");
    let a = d.put("a.CR2", b"a made-up photo");
    let sides: Vec<_> = ["a.CR2.xmp", "a.xmp", "b.xmp"].map(|n| (n.to_string(), d.put(n, b"made up"))).into();
    let gone = ("gone.xmp".to_string(), d.0.join("gone.xmp"));
    let all = sides.iter().chain([&gone]).cloned().collect();
    let now = Sides { with: vec![sides[0].clone(), gone.clone()], stay: Vec::new(), unread: vec![(sides[2].0.clone(), sides[2].1.clone(), "made-up reason".into())] };
    let done = encrypt_with(d.job(&[a], "a.zip.age"), all, || now, &Progress::default()).unwrap();
    assert_eq!(d.names(), ["a.xmp", "a.zip.age", "b.xmp"], "{done:?}");
    assert_eq!((done.files, done.stay), (2, vec!["a.xmp".to_string()]));
    assert!(done.skipped.iter().any(|(p, why)| *p == sides[2].1 && *why == Skip::Unreadable("made-up reason".into())), "{:?}", done.skipped);
    assert!(done.skipped.iter().any(|(p, _)| *p == gone.1), "{:?}", done.skipped);
}

/// The one sidecar stays: the photo alone is no archive, and decrypts into the photo.
#[test]
fn a_photo_left_alone_is_no_archive() {
    let d = Dir::new("alone");
    let a = d.put("a.CR2", b"a made-up photo");
    let side = ("a.xmp".to_string(), d.put("a.xmp", b"made up"));
    let done = encrypt_with(d.job(&[a], "b.zip.age"), vec![side], Sides::default, &Progress::default()).unwrap();
    assert_eq!((d.names(), &done.wanted), (vec!["a.xmp".to_string(), "b.CR2.age".into()], &d.0.join("b.CR2.age")));
    assert_eq!(std::fs::read(d.open("b.CR2.age").unwrap()).unwrap(), b"a made-up photo");
    assert_eq!(d.names(), ["a.xmp", "b.CR2", "b.CR2.age"]);
}
