//! Encrypting and decrypting, in folders of their own. Every password here is made up.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use super::*;

/// Little work for the password: the tests run fast, the format is the same.
const CHEAP: u8 = 8;

fn pw(text: &str) -> SecretString {
    SecretString::from(text.to_string())
}

fn good() -> SecretString {
    pw("made-up test password")
}

/// An empty folder, removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("eyecansee-crypt-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn put(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.at(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Everything below `dir`: name (with "/" on Windows too), and content (`None` for a folder, a link as "-> target").
fn tree(dir: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).unwrap() {
            let path = e.unwrap().path();
            let name = path.strip_prefix(dir).unwrap().to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
            let meta = path.symlink_metadata().unwrap();
            let content = if meta.is_symlink() {
                Some(format!("-> {}", std::fs::read_link(&path).unwrap().display()).into_bytes())
            } else if meta.is_dir() {
                todo.push(path);
                None
            } else if meta.is_file() {
                Some(std::fs::read(&path).unwrap())
            } else {
                Some(b"special".to_vec())
            };
            all.insert(name, content);
        }
    }
    all
}

/// Bytes that no compression or repetition makes alike, the same at every run.
fn bytes(n: usize) -> Vec<u8> {
    let mut x = 0x2545_f491_4f6c_dd1du64;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

fn lock(items: &[PathBuf], wanted: &Path) -> Result<Encrypted, Error> {
    encrypt_with(CHEAP, items, wanted, &good(), true, &Progress::default())
}

fn unlock(file: &Path, dir: &Path) -> Result<PathBuf, Error> {
    decrypt(file, dir, &good(), &Progress::default()).map(|d| d.path)
}

#[test]
fn a_file_there_and_back() {
    let d = Dir::new("file");
    let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for size in [0, 1, PIECE - 1, PIECE, PIECE + 1, 3 * PIECE, 200_001] {
        let data = bytes(size);
        let src = d.put(&format!("in-{size}/photo.jpg"), &data);
        std::fs::File::options().write(true).open(&src).unwrap().set_modified(date).unwrap();
        let p = Progress::default();
        let made = encrypt_with(CHEAP, std::slice::from_ref(&src), &d.at(&format!("in-{size}/photo.jpg.age")), &good(), true, &p).unwrap();
        assert_eq!(made.checked.unwrap().items.len(), 1);
        assert_eq!((*p.phase.lock().unwrap(), p.done.load(Ordering::Relaxed)), (Phase::Checking, size as u64));
        assert_eq!(std::fs::read(&src).unwrap(), data, "the original as it was");
        let sealed = std::fs::read(&made.path).unwrap();
        assert!(sealed.len() as u64 <= aged::sealed_size(size as u64), "{size}: {} bytes", sealed.len());
        assert!(size < 100 || !sealed.windows(32).any(|w| w == &data[..32]), "in clear");
        let out = d.at(&format!("out-{size}"));
        std::fs::create_dir(&out).unwrap();
        let back = unlock(&made.path, &out).unwrap();
        assert_eq!(back, out.join("photo.jpg"));
        assert_eq!(std::fs::read(&back).unwrap(), data);
        assert_eq!(back.metadata().unwrap().modified().unwrap(), date, "the date of the original");
        assert_eq!((tree(&out).len(), tree(&d.at(&format!("in-{size}"))).len()), (1, 2), "nothing else left");
    }
}

/// A folder with what a real one can have.
fn folder(d: &Dir) -> PathBuf {
    d.put("in/Trip/one.jpg", &bytes(100_000));
    d.put("in/Trip/empty.txt", b"");
    // Windows takes neither "\\" nor ":" in a name.
    d.put(if cfg!(windows) { "in/Trip/Città 😀/due.png" } else { "in/Trip/Città 😀/due \\ tre: quattro.png" }, &bytes(70_000));
    d.put("in/Trip/Città 😀/deep/down/x", b"x");
    std::fs::create_dir(d.at("in/Trip/nothing here")).unwrap();
    d.at("in/Trip")
}

/// Known by how it starts, whatever its name; one in a folder goes in with the folder.
#[test]
fn never_encrypted_twice() {
    let d = Dir::new("twice");
    let clear = d.put("a.txt", b"made up");
    lock(std::slice::from_ref(&clear), &d.at("a.txt.age")).unwrap();
    let hidden = d.at("in/renamed.jpg");
    std::fs::create_dir_all(d.at("in")).unwrap();
    std::fs::rename(d.at("a.txt.age"), &hidden).unwrap();
    let before = std::fs::read(&hidden).unwrap();
    for items in [vec![hidden.clone()], vec![clear.clone(), hidden.clone()]] {
        assert!(matches!(lock(&items, &d.at("new.age")), Err(Error::Sealed(p)) if p == hidden));
    }
    assert!(!d.at("new.age").exists() && std::fs::read(&hidden).unwrap() == before);
    // Too short to be one, and one only called so.
    for (name, data) in [("short", &b"age-enc"[..]), ("called.age", b"made up, in clear")] {
        lock(&[d.put(name, data)], &d.at(&format!("{name}.new.age"))).unwrap();
    }
    lock(&[d.at("in")], &d.at("in.zip.age")).unwrap();
    let back = unlock(&d.at("in.zip.age"), &d.at("")).unwrap();
    assert_eq!(std::fs::read(back.join("renamed.jpg")).unwrap(), before);
}

#[test]
fn a_folder_there_and_back() {
    let d = Dir::new("folder");
    let src = folder(&d);
    let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_111_111_111);
    let set = |p: &str| std::fs::File::options().write(cfg!(windows)).read(true).open(src.join(p)).unwrap().set_modified(date).unwrap();
    #[cfg(unix)]
    let mode = |p: &Path, m: u32| std::fs::set_permissions(p, std::os::unix::fs::PermissionsExt::from_mode(m)).unwrap();
    #[cfg(unix)]
    {
        mode(&src.join("one.jpg"), 0o640);
        mode(&src.join("empty.txt"), 0o444);
    }
    set("one.jpg");
    if cfg!(unix) {
        set("Città 😀");
    }
    let before = tree(&d.at("in"));
    let made = lock(std::slice::from_ref(&src), &d.at("in/Trip.zip.age")).unwrap();
    assert!(made.skipped.is_empty());
    assert_eq!(made.checked.unwrap().items.len(), 9);
    let sealed = std::fs::read(&made.path).unwrap();
    assert!(!sealed.windows(4).any(|w| w == b"Trip" || w == b"PK\x03\x04"), "a name in clear");
    std::fs::create_dir(d.at("out")).unwrap();
    assert_eq!(unlock(&made.path, &d.at("out")).unwrap(), d.at("out/Trip"));
    assert_eq!(tree(&d.at("out")), before);
    let meta = |p: &str| d.at("out/Trip").join(p).metadata().unwrap();
    assert_eq!(meta("one.jpg").modified().unwrap(), date);
    #[cfg(unix)]
    {
        let mode = |p: &str| std::os::unix::fs::PermissionsExt::mode(&meta(p).permissions()) & 0o777;
        assert_eq!(meta("Città 😀").modified().unwrap(), date);
        assert_eq!((mode("one.jpg"), mode("empty.txt")), (0o640, 0o644));
    }
}

/// Several items, two with the same name: a folder with the archive's name.
#[test]
fn several_items_in_one_archive() {
    let d = Dir::new("several");
    let items = [d.put("a/x.jpg", b"first"), d.put("b/x.jpg", b"second"), d.put("b/sub/y", b"y").parent().unwrap().to_path_buf()];
    let made = lock(&items, &d.at("My things.zip.age")).unwrap();
    // As the archive has them, on Windows too: the check compared each one.
    assert_eq!(made.checked.unwrap().items.iter().map(|i| i.entry.as_str()).collect::<Vec<_>>(), ["x.jpg", "x (2).jpg", "sub", "sub/y"]);
    std::fs::create_dir(d.at("out")).unwrap();
    assert_eq!(unlock(&made.path, &d.at("out")).unwrap(), d.at("out/My things"));
    let got = tree(&d.at("out/My things"));
    assert_eq!(got["x.jpg"].as_deref(), Some(&b"first"[..]));
    assert_eq!(got["x (2).jpg"].as_deref(), Some(&b"second"[..]));
    assert_eq!(got["sub/y"].as_deref(), Some(&b"y"[..]));
    assert_eq!(got.len(), 4);
}

/// A folder that is not there: an error with the system's words, and no folder made.
#[test]
fn a_folder_that_is_not_there() {
    let d = Dir::new("not-there");
    let r = lock(&[d.put("a", b"a")], &d.at("not there/a.age"));
    assert!(matches!(&r, Err(Error::Write(e)) if e.kind() == std::io::ErrorKind::NotFound), "{r:?}");
    assert_eq!(tree_names(&d.0), ["a"]);
}

/// Wrong password, a byte changed anywhere, a file cut short or longer: refused, and nothing in
/// clear is left, not even the pieces that were good.
#[test]
fn a_damaged_file_leaves_nothing() {
    let d = Dir::new("damaged");
    let one = lock(&[d.put("in/photo.jpg", &bytes(300_000))], &d.at("in/photo.jpg.age")).unwrap().path;
    let many = lock(&[folder(&d)], &d.at("in/Trip.zip.age")).unwrap().path;
    let out = d.at("out");
    std::fs::create_dir(&out).unwrap();
    for file in [one, many] {
        let whole = std::fs::read(&file).unwrap();
        let bad = d.at("bad.age");
        let refused = |data: &[u8], what: &str| {
            std::fs::write(&bad, data).unwrap();
            let e = unlock(&bad, &out).expect_err(what);
            assert!(tree(&out).is_empty(), "{what}: left {:?}", tree(&out).keys());
            e
        };
        std::fs::write(&bad, &whole).unwrap();
        for wrong in ["", "made-up test passwor", "made-up test password "] {
            assert!(matches!(decrypt(&bad, &out, &pw(wrong), &Progress::default()), Err(Error::WrongPassword)), "{wrong:?}");
            assert!(tree(&out).is_empty());
        }
        let header = whole.windows(5).position(|w| w == b"\n--- ").unwrap() + 49;
        // The first is in the code of the header itself, the line "--- ".
        for at in [header - 10, header, header + 20, header + 70_000, whole.len() / 2, whole.len() - 1] {
            let mut data = whole.clone();
            data[at] ^= 1;
            assert!(matches!(refused(&data, "a byte changed"), Error::Damaged(_)), "byte {at}");
        }
        // Cut at the end of a piece, inside one, inside the header, and nothing at all.
        for len in [header + 16 + PIECE + 16, header + 16, whole.len() - 1, whole.len() - 30, header - 10, 30] {
            assert!(matches!(refused(&whole[..len], "cut short"), Error::Damaged(_)), "{len} bytes");
        }
        assert!(matches!(refused(&[], "empty"), Error::NotAge));
        assert!(matches!(refused(&[&whole[..], b"x"].concat(), "longer"), Error::Damaged(_)));
        assert!(matches!(refused(&whole[1..], "not age"), Error::NotAge));
        let later = [&b"age-encryption.org/v2\n"[..], &whole[22..]].concat();
        assert!(matches!(refused(&later, "a later version"), Error::NewerAge));
    }
}

/// About where the damage is: what the person is told.
#[test]
fn a_damage_says_where() {
    let d = Dir::new("where");
    let file = lock(&[d.put("a.bin", &bytes(300_000))], &d.at("a.bin.age")).unwrap().path;
    let mut data = std::fs::read(&file).unwrap();
    data[200_000] ^= 1;
    std::fs::write(&file, data).unwrap();
    let e = unlock(&file, &d.0).unwrap_err();
    assert!(matches!(e, Error::Damaged(at) if (100_000..=200_000).contains(&at)), "{e:?}");
}

/// A header made on purpose, its last line without an end: refused without reading it all in memory.
#[test]
fn a_header_without_end_takes_no_memory() {
    let d = Dir::new("header");
    let whole = std::fs::read(lock(&[d.put("a", b"a")], &d.at("a.age")).unwrap().path).unwrap();
    let end = whole.windows(5).position(|w| w == b"\n--- ").unwrap() + 5;
    let bad = d.put("bad.age", &[&whole[..end], &vec![b'A'; 32 << 20]].concat());
    let (r, peak) = crate::test_alloc::peak(|| unlock(&bad, &d.0));
    assert!(matches!(r, Err(Error::Damaged(_))), "{r:?}");
    assert!(peak < 1 << 20, "{peak} bytes");
}

/// Cancel in the middle, of each phase: the half file goes and the originals stay.
#[test]
fn cancel_leaves_nothing() {
    const SIZE: u64 = 4 << 20;
    let d = Dir::new("cancel");
    let src = d.at("in/big.bin");
    std::fs::create_dir(d.at("in")).unwrap();
    std::fs::File::create(&src).unwrap().set_len(SIZE).unwrap();
    let small = lock(&[folder(&d)], &d.at("in/Trip.zip.age")).unwrap().path;
    let before = tree_names(&d.at("in"));
    for phase in [Phase::Encrypting, Phase::Checking] {
        let p = Progress::default();
        let r = std::thread::scope(|s| {
            // Stopped after the first piece of the phase, then cancelled there.
            let (reached, go) = p.part_way(phase);
            let running = s.spawn(|| encrypt_with(CHEAP, std::slice::from_ref(&src), &d.at("in/big.bin.age"), &good(), true, &p));
            reached.recv_timeout(crate::test_wait::limit(60)).expect("the phase not reached");
            p.cancel.store(true, Ordering::Relaxed);
            drop(go);
            running.join().unwrap()
        });
        assert!(matches!(r, Err(Error::Stopped)), "{phase:?}: {r:?}");
        assert!(p.done.load(Ordering::Relaxed) < SIZE);
        assert_eq!(tree_names(&d.at("in")), before, "{phase:?}");
    }
    let p = Progress::default();
    p.cancel.store(true, Ordering::Relaxed);
    std::fs::create_dir(d.at("out")).unwrap();
    assert!(matches!(decrypt(&small, &d.at("out"), &good(), &p), Err(Error::Stopped)));
    assert!(tree(&d.at("out")).is_empty());
}

fn tree_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// A name taken is never written over: the first free one, with its endings kept.
#[test]
fn never_over_another_file() {
    let d = Dir::new("taken");
    let src = d.put("photo.jpg", b"photo");
    d.put("photo.jpg.age", b"another");
    let made = lock(std::slice::from_ref(&src), &d.at("photo.jpg.age")).unwrap();
    assert_eq!(made.path, d.at("photo (2).jpg.age"));
    assert_eq!(std::fs::read(d.at("photo.jpg.age")).unwrap(), b"another");
    assert_eq!(unlock(&made.path, &d.0).unwrap(), d.at("photo (2).jpg"));
    let dir = d.put("Trip/a", b"a").parent().unwrap().to_path_buf();
    let made = lock(&[dir], &d.at("Trip.zip.age")).unwrap();
    assert_eq!(unlock(&made.path, &d.0).unwrap(), d.at("Trip (2)"));
    // As long as a name can be: shorter, to leave room for the number (NOM255).
    let long = format!("{}.jpg.age", "n".repeat(247));
    d.put(&long, b"another");
    let made = lock(std::slice::from_ref(&src), &d.at(&long)).unwrap();
    assert_eq!(made.path, d.at(&format!("{} (2).jpg.age", "n".repeat(243))));
}

/// An archive as `write` makes it, with the names given.
fn made_up(path: &Path, names: &[&str], mark: bool) {
    let out = aged::seal(std::fs::File::create(path).unwrap(), &good(), CHEAP).unwrap();
    let mut zip = zip9::ZipWriter::new_stream(out);
    if mark {
        zip.set_comment("EyeCanSee archive").unwrap();
    }
    let o = zip9::write::SimpleFileOptions::default().compression_method(zip9::CompressionMethod::Stored);
    for name in names {
        zip.start_file(*name, o).unwrap();
        zip.write_all(b"out!").unwrap();
    }
    zip.finish().unwrap().into_inner().finish().unwrap();
}

/// An archive whose names lead out of the folder is refused whole: not one file of it is written.
#[test]
fn names_that_lead_out_are_refused() {
    let d = Dir::new("names");
    std::fs::create_dir_all(d.at("deep/out")).unwrap();
    let absolute = d.at("absolute").to_string_lossy().into_owned();
    for bad in ["../evil", "../../evil", "good/../../evil", &absolute, "good//evil", "./evil", "..", "good/.."] {
        made_up(&d.at("evil.zip.age"), &["good/first.txt", bad], true);
        let before = tree(&d.0);
        let r = unlock(&d.at("evil.zip.age"), &d.at("deep/out"));
        assert!(matches!(&r, Err(Error::UnsafeName(n)) if n == bad), "{bad}: {r:?}");
        assert_eq!(tree(&d.0), before, "{bad}");
    }
}

/// The same names, and those only Windows reads as a way out, on both systems.
#[test]
fn where_a_name_goes() {
    use super::archive::place;
    for bad in ["", "/", "..", "a/..", "../a", "/a", "a//b", "a/./b", "a\0b"] {
        assert_eq!((place(bad, false), place(bad, true)), (None, None), "{bad:?}");
    }
    for bad in [r"..\a", r"a\..\..\b", r"\a", r"\\server\share\a", "C:a", r"C:\a", "a/C:b", r"a\C:\b"] {
        assert_eq!(place(bad, true), None, "{bad:?} on Windows");
        assert!(place(bad, false).is_some(), "{bad:?} is only a name on Linux");
    }
    let windows = [("Beach 12:30.jpg", "Beach 12_30.jpg"), ("a\\b", "a_b"), ("NUL.jpg", "_NUL.jpg"), ("end.", "end_"), ("a/what?/b", "a/what_/b"), ("plain.jpg", "plain.jpg")];
    for (name, there) in windows {
        assert_eq!(place(name, true), Some(PathBuf::from(there)));
        assert_eq!(place(name, false), Some(PathBuf::from(name)));
    }
}

/// A zip encrypted by itself, not an archive made here, comes back as that zip.
#[test]
fn a_zip_comes_back_as_it_was() {
    let d = Dir::new("zip");
    made_up(&d.at("made elsewhere.zip.age"), &["../whatever"], false);
    std::fs::create_dir(d.at("out")).unwrap();
    let zip = unlock(&d.at("made elsewhere.zip.age"), &d.at("out")).unwrap();
    assert_eq!(zip, d.at("out/made elsewhere.zip"));
    let again = lock(std::slice::from_ref(&zip), &d.at("again.zip.age")).unwrap();
    let back = unlock(&again.path, &d.0).unwrap();
    assert_eq!(back, d.at("again.zip"));
    assert_eq!(std::fs::read(back).unwrap(), std::fs::read(zip).unwrap());
}

/// The check tells an original changed since, and an encrypted file that holds something else.
#[test]
fn the_check_compares_with_the_originals() {
    let d = Dir::new("check");
    let p = Progress::default();
    let data = bytes(150_000);
    let src = d.put("a.bin", &data);
    crate::test_wait::an_hour_old(&src);
    let sealed = lock(std::slice::from_ref(&src), &d.at("a.bin.age")).unwrap().path;
    // Their stamps as the encryption takes them.
    let read = |items: &[PathBuf]| {
        let mut list = list::read(items, &p).unwrap();
        list.items.iter_mut().filter(|i| !i.dir).for_each(|i| i.stamp = list::open(&i.path).unwrap().1);
        list
    };
    let check = |sealed: &Path, items: &[PathBuf], archive| verify::check(sealed, &good(), read(items), archive, &p);
    assert!(check(&sealed, std::slice::from_ref(&src), false).is_ok());
    let list = read(std::slice::from_ref(&src));
    std::fs::write(&src, &data).unwrap();
    assert!(matches!(verify::check(&sealed, &good(), list, false, &p), Err(Error::Changed(path)) if path == src), "the same bytes, written again");
    for other in [&data[..149_999], &[&data[..], b"x"].concat(), &{ let mut d = data.clone(); d[99_999] ^= 1; d }] {
        std::fs::write(&src, other).unwrap();
        assert!(matches!(check(&sealed, std::slice::from_ref(&src), false), Err(Error::Different(path)) if path == src));
    }
    // An archive: one item less, one more, another name, a byte.
    let trip = folder(&d);
    let sealed = lock(std::slice::from_ref(&trip), &d.at("Trip.zip.age")).unwrap().path;
    assert!(check(&sealed, std::slice::from_ref(&trip), true).is_ok());
    d.put("in/Trip/new", b"new");
    assert!(matches!(check(&sealed, std::slice::from_ref(&trip), true), Err(Error::Different(_))));
    std::fs::remove_file(trip.join("new")).unwrap();
    std::fs::write(trip.join("Città 😀/deep/down/x"), b"y").unwrap();
    assert!(matches!(check(&sealed, std::slice::from_ref(&trip), true), Err(Error::Different(p)) if p.ends_with("down/x")));
    std::fs::rename(trip.join("Città 😀/deep/down/x"), trip.join("Città 😀/deep/down/z")).unwrap();
    assert!(matches!(check(&sealed, std::slice::from_ref(&trip), true), Err(Error::Different(p)) if p.ends_with("down/z")));
    assert!(matches!(verify::check(&sealed, &pw("another"), read(&[trip]), true, &p), Err(Error::WrongPassword)));
}

/// The same file with another name, and nothing else, is what `publish` makes of the encrypted one.
#[test]
fn a_file_known_after_its_rename() {
    let d = Dir::new("renamed");
    let (a, b) = (d.put("a", b"one"), d.at("b"));
    let stamp = |path: &Path| list::open(path).unwrap().1;
    let before = stamp(&a);
    std::fs::rename(&a, &b).unwrap();
    assert!(before.renamed(&stamp(&b)));
    std::fs::write(&b, b"other").unwrap();
    assert!(!before.renamed(&stamp(&b)));
    // Another file, as long and with the same date.
    let other = d.put("c", b"two");
    std::fs::File::options().write(true).open(&other).unwrap().set_modified(before.modified.unwrap()).unwrap();
    assert!(!before.renamed(&stamp(&other)));
}

/// An original written to after it was opened: the job stops, whether it grew, shrank or not. Windows
/// refuses the writing as long as the job has it open, and the job goes on.
#[test]
fn an_original_that_changes_meanwhile() {
    let d = Dir::new("meanwhile");
    let p = Progress::default();
    for other in [&b"0123456789+"[..], b"012345678", b"9876543210"] {
        let src = d.put("a", b"0123456789");
        crate::test_wait::an_hour_old(&src);
        let mut one = list::read(std::slice::from_ref(&src), &p).unwrap().items.remove(0);
        let (file, stamp) = list::open(&src).unwrap();
        one.stamp = stamp;
        let (written, mut sent) = (std::fs::write(&src, other), Vec::new());
        let r = list::send(&file, &one, &mut sent, &p);
        if cfg!(windows) {
            assert!(written.is_err() && r.is_ok() && sent == b"0123456789", "{other:?}: {written:?}, {r:?}");
        } else {
            assert!(written.is_ok() && matches!(&r, Err(Error::Changed(path)) if *path == src), "{other:?}: {written:?}, {r:?}");
        }
        drop(file);
    }
}

/// The test vectors of the format that have a password (https://github.com/C2SP/CCTV, free to use
/// without attribution): what must open opens with the bytes said, what must not does not.
#[test]
fn the_vectors_of_the_format() {
    let d = Dir::new("vectors");
    let (mut opened, mut refused) = (0, 0);
    for e in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src/crypt/testkit")).unwrap() {
        let path = e.unwrap().path();
        let all = std::fs::read(&path).unwrap();
        let end = all.windows(2).position(|w| w == b"\n\n").unwrap();
        let head: Vec<_> = std::str::from_utf8(&all[..end]).unwrap().lines().filter_map(|l| l.split_once(": ")).collect();
        let field = |k: &str| head.iter().find(|(key, _)| *key == k).map(|(_, v)| *v);
        let file = d.put("vector.age", &all[end + 2..]);
        let password = pw(field("passphrase").unwrap());
        let read = aged::open(&file, &password).and_then(|mut plain| {
            let mut data = Vec::new();
            plain.read_to_end(&mut data).map(|_| data).map_err(|e| aged::read_error(e, &file, 0))
        });
        match (field("expect").unwrap(), read) {
            ("success", Ok(data)) => {
                let sum = ring::digest::digest(&ring::digest::SHA256, &data);
                let hex: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
                assert_eq!(hex, field("payload").unwrap());
                opened += 1;
            }
            // "SCRYPT" is the name of no way to encrypt that there is.
            ("no match", Err(Error::NotPassword)) if path.ends_with("scrypt_uppercase") => refused += 1,
            ("no match", Err(Error::WrongPassword)) if !path.ends_with("scrypt_uppercase") => refused += 1,
            ("header failure", Err(Error::Damaged(_) | Error::TooMuchWork | Error::NotPassword)) => refused += 1,
            (expected, got) => panic!("{path:?}: {expected}, got {got:?}"),
        }
    }
    assert_eq!((opened, refused), (1, 24));
}

/// A file made by the `age` program, 1.3.2, on 23/12/2026, with a made-up password. Never make it
/// again: it stands for the files people have, that every later version must open.
#[test]
fn a_file_of_the_age_program_opens() {
    let d = Dir::new("by-age");
    let file = d.put("by-age.txt.age", include_bytes!("fixed/by-age.txt.age"));
    let back = unlock(&file, &d.0).unwrap();
    assert_eq!(std::fs::read(back).unwrap(), b"made by the age program, not by EyeCanSee\n");
}

/// Any place of the contents, in any order, and nothing past their end.
#[test]
fn read_from_any_place() {
    let d = Dir::new("seek");
    for size in [0, 10, 2 * PIECE, 2 * PIECE + 5] {
        let data = bytes(size);
        let file = lock(&[d.put("a", &data)], &d.at("a.age")).unwrap().path;
        let mut plain = aged::open(&file, &good()).unwrap();
        assert_eq!(plain.len(), size as u64);
        for at in [0, size, PIECE, 3, size + 1, PIECE - 1, size.saturating_sub(1), PIECE + 1, 10 * PIECE, 0] {
            plain.seek(SeekFrom::Start(at as u64)).unwrap();
            let mut got = Vec::new();
            plain.read_to_end(&mut got).unwrap();
            assert!(got == data[at.min(size)..], "{size} bytes from {at}");
        }
        assert!(plain.seek(SeekFrom::Current(-1_000_000)).is_err());
        std::fs::remove_file(file).unwrap();
    }
}

/// The memory does not grow with the file.
#[test]
fn memory_does_not_grow_with_the_file() {
    let d = Dir::new("memory");
    let peak = |name: &str, size: u64| {
        std::fs::create_dir_all(d.at(name)).unwrap();
        std::fs::File::create(d.at(name).join("x")).unwrap().set_len(size).unwrap();
        let (file, one) = crate::test_alloc::peak(|| lock(&[d.at(name)], &d.at("x.zip.age")).unwrap().path);
        let (_, two) = crate::test_alloc::peak(|| unlock(&file, &d.at(name)).unwrap());
        one.max(two)
    };
    let (small, large) = (peak("small", 1 << 20), peak("large", 64 << 20));
    assert!(large < small + (1 << 20), "{small} bytes for 1 MB, {large} for 64 MB");
}

/// What the next start does with the notes of the folder `notes`, to its end: the originals to ask about.
fn tidy_in(notes: &Path) -> Vec<Remaining> {
    part::tidy_away(&[notes.to_path_buf()]).map(|thread| thread.join().unwrap()).unwrap_or_default()
}

/// What a job cut by force left is removed at the next start; nothing else that a note may say.
#[test]
fn leftovers_removed_at_the_next_start() {
    let d = Dir::new("tidy");
    let (file, dir) = (d.put(".a.jpg.eyecansee-part", b"half"), d.put(".Trip.eyecansee-part-2/in/x", b"x"));
    let mine = d.put("mine.jpg", b"mine");
    let away = d.put("away/z", b"z").parent().unwrap().to_path_buf();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&away, d.at(".Trip.eyecansee-part-2/link")).unwrap();
    let dir = dir.ancestors().nth(2).unwrap().to_path_buf();
    for (n, path) in [&file, &dir, &mine, &d.at("gone/.b.eyecansee-part")].into_iter().enumerate() {
        d.put(&format!("notes/{n}"), path.to_str().unwrap().as_bytes());
    }
    d.put("notes/9", b".relative.eyecansee-part");
    tidy_in(&d.at("notes"));
    assert!(!file.exists() && !dir.exists());
    assert!(mine.exists() && away.join("z").exists());
    assert_eq!(tree_names(&d.at("notes")), ["3"], "its disk may come back");
}

/// The notes of the hidden file `hidden`, moved from the cache into the folder "notes" of `d`, where
/// `tidy_in` reads no other test's: what they say, but for the disk.
fn notes_of(d: &Dir, hidden: &Path) -> Vec<String> {
    std::fs::create_dir_all(d.at("notes")).unwrap();
    let mut all = Vec::new();
    for note in std::fs::read_dir(part::notes().unwrap()).into_iter().flatten().flatten().map(|e| e.path()) {
        // Another test's can go meanwhile.
        let Ok(text) = std::fs::read_to_string(&note) else { continue };
        if text.split('\0').next() == hidden.to_str() {
            std::fs::copy(&note, d.at("notes").join(note.file_name().unwrap())).unwrap();
            std::fs::remove_file(note).unwrap();
            all.push(text.split('\0').filter(|said| !said.starts_with("disk ")).collect::<Vec<_>>().join("\0"));
        }
    }
    all
}

/// The power goes after the originals were destroyed, on a disk that never wrote the new name of the
/// encrypted file, the only copy left: the next start gives it that name, and does not remove it as
/// what a job cut short leaves. Never over another file; a note already followed does nothing.
#[test]
fn an_encrypted_file_under_its_hidden_name_is_kept() {
    let d = Dir::new("power");
    let hidden = crate::trash::part_name(&d.at("a.jpg.age"), 0);
    for (taken, back) in [(false, "a.jpg.age"), (true, "a (2).jpg.age")] {
        let src = d.put("a.jpg", b"a made-up photo");
        part::NOT_SURE.set(true);
        let made = lock(std::slice::from_ref(&src), &d.at("a.jpg.age")).unwrap().path;
        part::NOT_SURE.set(false);
        assert_eq!(made, d.at("a.jpg.age"));
        std::fs::remove_file(&src).unwrap();
        std::fs::rename(&made, &hidden).unwrap();
        if taken {
            d.put("a.jpg.age", b"another");
        }
        assert_eq!(notes_of(&d, &hidden).len(), 1, "no note left on a disk that is not sure");
        tidy_in(&d.at("notes"));
        assert!(!hidden.exists() && tree_names(&d.at("notes")).is_empty());
        assert_eq!(std::fs::read(unlock(&d.at(back), &d.0).unwrap()).unwrap(), b"a made-up photo");
        if taken {
            assert_eq!(std::fs::read(d.at("a.jpg.age")).unwrap(), b"another");
        }
        for name in tree_names(&d.0).into_iter().filter(|n| n != "notes") {
            std::fs::remove_file(d.at(&name)).unwrap();
        }
    }
    // The name was on the disk after all: nothing to do, the note goes.
    let made = d.put("a.jpg.age", b"made up");
    d.put("notes/1", format!("{}\0{}", hidden.display(), made.display()).as_bytes());
    tidy_in(&d.at("notes"));
    assert_eq!((tree_names(&d.0), std::fs::read(&made).unwrap()), (vec!["a.jpg.age".to_string(), "notes".into()], b"made up".to_vec()));
    assert!(tree_names(&d.at("notes")).is_empty());
}

/// E.48: on a disk that does not say when a name is written (Windows) the note of an encrypted file stays
/// once it has its name. It is gone before another file is made under the same hidden name, or, cut short
/// just then, the new one, empty, would be given the name of a whole one. One that cannot go has the
/// next hidden name used; one of a file still there stays.
#[test]
fn no_note_of_a_whole_file_as_another_is_made() {
    let d = Dir::new("made-again");
    let (src, wanted) = (d.put("a.jpg", b"a made-up photo"), d.at("a.jpg.age"));
    let hidden = [0, 1].map(|n| crate::trash::part_name(&wanted, n));
    let whole = |path: &Path| {
        let notes = std::fs::read_dir(part::notes().unwrap()).unwrap().flatten().filter_map(|n| std::fs::read_to_string(n.path()).ok());
        notes.filter(|text| text.split('\0').next() == path.to_str() && text.split('\0').any(|said| Some(said) == wanted.to_str())).count()
    };
    // The name it is made under, and the notes of a whole file with that name just then.
    let made = || {
        let seen = std::cell::Cell::new(0);
        let new = |path: &Path| {
            let file = std::fs::File::create_new(path)?;
            seen.set(whole(path));
            Ok(file)
        };
        let (part, _) = part::Part::make(&wanted, new).unwrap();
        (part.path.clone(), seen.get())
    };
    part::NOT_SURE.set(true);
    lock(&[src], &wanted).unwrap();
    part::NOT_SURE.set(false);
    assert_eq!(whole(&hidden[0]), 1, "no note left on a disk that is not sure");

    // Back under its hidden name after a power cut: whole, and the next start gives it its own.
    std::fs::rename(&wanted, &hidden[0]).unwrap();
    assert_eq!((made(), whole(&hidden[0])), ((hidden[1].clone(), 0), 1), "there");
    std::fs::rename(&hidden[0], &wanted).unwrap();

    part::HELD.set(true);
    let held = made();
    part::HELD.set(false);
    assert_eq!([held, made()], [(hidden[1].clone(), 0), (hidden[0].clone(), 0)], "held, then not");
    assert_eq!(whole(&hidden[0]), 0);
}

/// The encrypted file has its name, and its folder cannot be asked whether that is on the disk (a
/// stick taken out then): encrypted all the same, its note kept for the next start (audit 24/12, F.3).
#[test]
fn a_folder_that_fails_after_the_name_was_given() {
    let d = Dir::new("asked");
    let src = d.put("in/a.jpg", b"a made-up photo");
    std::fs::create_dir(d.at("out")).unwrap();
    part::FAILS.set(Some(d.at("out")));
    let made = lock(std::slice::from_ref(&src), &d.at("out/a.jpg.age"));
    part::FAILS.set(None);
    assert_eq!(made.expect("said as not encrypted").path, d.at("out/a.jpg.age"));
    assert_eq!(notes_of(&d, &crate::trash::part_name(&d.at("out/a.jpg.age"), 0)).len(), 1, "no note left on a disk that is not sure");
}

/// Audit 30/12 X30.4: the same of a folder decrypted, which has its name with all it holds: decrypted, not said
/// failed with everything there.
#[test]
fn a_folder_decrypted_whose_own_folder_fails_after_the_name() {
    let d = Dir::new("asked-folder");
    let src = folder(&d);
    let before = tree(&d.at("in"));
    lock(&[src], &d.at("Trip.zip.age")).unwrap();
    std::fs::create_dir(d.at("out")).unwrap();
    part::FAILS.set(Some(d.at("out")));
    let made = unlock(&d.at("Trip.zip.age"), &d.at("out"));
    part::FAILS.set(None);
    assert_eq!(made.expect("said as not decrypted"), d.at("out/Trip"));
    assert_eq!(tree(&d.at("out")), before);
}

/// The encrypted file touched by another program just after it had its name: it stays there, so
/// what is said is that it changed, not that it was deleted (audit 24/12, F.3).
#[test]
fn an_encrypted_file_changed_once_named() {
    let d = Dir::new("once-named");
    let made = lock(&[d.put("a.jpg", b"a made-up photo")], &d.at("a.jpg.age")).unwrap();
    std::fs::write(&made.path, b"another program was here").unwrap();
    let e = made.checked.unwrap().named(&made.path, String::new()).unwrap_err();
    assert!(matches!(&e, Error::Changed(path) if *path == made.path), "{e:?}");
    assert!(made.path.exists());
}

/// On a disk that wrote the name no note stays; and one of a file that had the hidden name before
/// does not make a good file of the half one that has it now.
#[test]
fn no_note_out_of_its_time() {
    let d = Dir::new("notes");
    let (wanted, hidden) = (d.at("a.age"), crate::trash::part_name(&d.at("a.age"), 0));
    std::fs::create_dir_all(part::notes().unwrap()).unwrap();
    let old = part::notes().unwrap().join(format!("older-{}", std::process::id()));
    std::fs::write(&old, format!("{}\0{}", hidden.display(), wanted.display())).unwrap();
    let (half, _) = part::Part::file(&wanted).unwrap();
    // Closed by force here.
    std::mem::forget(half);
    assert_eq!(notes_of(&d, &hidden), [hidden.to_str().unwrap()]);
    tidy_in(&d.at("notes"));
    assert!(!hidden.exists() && !wanted.exists(), "a half file kept");
    lock(&[d.put("a", b"a")], &wanted).unwrap();
    // Windows does not say when the name is written.
    assert_eq!(notes_of(&d, &hidden).len(), usize::from(cfg!(windows)));
}

/// `dir` does not answer, as a share of a computer turned off, until dropped.
struct Silent(PathBuf);

impl Silent {
    fn new(dir: PathBuf) -> Self {
        part::SILENT.lock().unwrap().push(dir.clone());
        Silent(dir)
    }
}

impl Drop for Silent {
    fn drop(&mut self) {
        part::SILENT.lock().unwrap().retain(|s| *s != self.0);
    }
}

/// A job cut short in a folder that does not answer now: the start does not wait for it (audit
/// 24/12, A.1). A job begun meanwhile, under the same hidden name, keeps its file as it is, whatever
/// the old note says; without one, the old file goes, or takes its name, once the folder answers.
#[test]
fn the_start_does_not_wait_for_a_folder_that_does_not_answer() {
    for (keep, begun) in [(false, false), (true, false), (false, true), (true, true)] {
        let d = Dir::new("silent");
        std::fs::create_dir(d.at("share")).unwrap();
        let (wanted, notes) = (d.at("share/a.age"), d.at("notes"));
        let hidden = crate::trash::part_name(&wanted, 0);
        let said = if keep { format!("{}\0{}", hidden.display(), wanted.display()) } else { hidden.display().to_string() };
        d.put("notes/old", said.as_bytes());
        if !begun {
            std::fs::write(&hidden, b"old").unwrap();
        }
        let silent = Silent::new(d.at("share"));
        let (tx, rx) = std::sync::mpsc::channel();
        let there = notes.clone();
        std::thread::spawn(move || tx.send(part::tidy_away(&[there])));
        let thread = rx.recv_timeout(crate::test_wait::limit(60)).expect("the start waited for the folder").unwrap();
        let new = begun.then(|| {
            let (new, mut file) = part::Part::file(&wanted).unwrap();
            file.write_all(b"new").unwrap();
            assert_eq!(notes_of(&d, &hidden).len(), 1);
            new
        });
        drop(silent);
        thread.join().unwrap();
        let what = format!("keep {keep}, begun {begun}");
        if let Some(new) = new {
            assert_eq!(tree(&d.at("share")), BTreeMap::from([(hidden.file_name().unwrap().to_str().unwrap().to_string(), Some(b"new".to_vec()))]), "{what}: the file of the new job touched");
            assert_eq!(new.publish(&wanted).unwrap(), wanted);
        } else {
            let left = if keep { BTreeMap::from([("a.age".to_string(), Some(b"old".to_vec()))]) } else { BTreeMap::new() };
            assert_eq!(tree(&d.at("share")), left, "{what}");
            assert!(tree_names(&notes).is_empty(), "{what}: the note followed stays");
        }
    }
}

/// A decryption closed by force, stuck while the disk writes (`quit_jobs::CLOSE_AT_MOST`): the file in
/// clear it was making is written down from its start, and goes at the next one.
#[test]
fn a_decryption_cut_short_is_written_down() {
    let d = Dir::new("cut");
    std::fs::create_dir(d.at("out")).unwrap();
    std::fs::File::create(d.at("big")).unwrap().set_len(4 << 20).unwrap();
    let sealed = lock(&[d.at("big")], &d.at("big.age")).unwrap().path;
    let (p, hidden) = (Progress::default(), crate::trash::part_name(&d.at("out/big"), 0));
    let said = std::thread::scope(|s| {
        // Stopped after its first piece, the file in clear begun.
        let (reached, go) = p.part_way(Phase::Decrypting);
        let running = s.spawn(|| decrypt(&sealed, &d.at("out"), &good(), &p));
        reached.recv_timeout(crate::test_wait::limit(60)).expect("nothing decrypted");
        assert!(hidden.exists(), "the file in clear not under its hidden name");
        let said = notes_of(&d, &hidden);
        p.cancel.store(true, Ordering::Relaxed);
        drop(go);
        assert!(matches!(running.join().unwrap(), Err(Error::Stopped)));
        said
    });
    assert_eq!(said, [hidden.to_str().unwrap()]);
    std::fs::write(&hidden, b"half of it, in clear").unwrap();
    tidy_in(&d.at("notes"));
    assert!(tree(&d.at("out")).is_empty());
}

/// A `Part` whose note is gone already removes, when dropped, no note of another one.
#[test]
fn a_part_dropped_removes_no_other_note() {
    let d = Dir::new("other-note");
    let hidden = |name: &str| crate::trash::part_name(&d.at(name), 0);
    let (first, _) = part::Part::file(&d.at("a")).unwrap();
    assert_eq!(notes_of(&d, &hidden("a")).len(), 1);
    let (second, _) = part::Part::file(&d.at("b")).unwrap();
    drop(first);
    // Closed by force here.
    std::mem::forget(second);
    assert_eq!(notes_of(&d, &hidden("b")).len(), 1, "the note of another file removed");
}

/// `f` done while the system does not let `path` be deleted: on Windows another program has it open,
/// on Linux its folder cannot be written.
fn while_kept(path: &Path, f: impl FnOnce()) {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
        let open = std::fs::File::options().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(path).unwrap();
        f();
        drop(open);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |mode| std::fs::set_permissions(path.parent().unwrap(), std::fs::Permissions::from_mode(mode)).unwrap();
        mode(0o500);
        f();
        mode(0o700);
    }
}

/// A hidden file, in clear when it is of a decryption, that could not be removed stays written down
/// until a start that removes it; so does one on a disk gone meanwhile.
#[test]
fn a_part_that_stays_is_removed_at_another_start() {
    #[cfg(unix)]
    crate::test_skip::as_a_user();
    let d = Dir::new("stays");
    let (out, notes) = (d.at("out"), d.at("notes"));
    std::fs::create_dir(&out).unwrap();
    let hidden = crate::trash::part_name(&out.join("a.jpg"), 0);

    let (half, _) = part::Part::file(&out.join("a.jpg")).unwrap();
    while_kept(&hidden, || drop(half));
    assert!(hidden.exists());
    assert_eq!(notes_of(&d, &hidden), [hidden.to_str().unwrap()], "left, and forgotten when dropped");
    while_kept(&hidden, || _ = tidy_in(&notes));
    assert!(hidden.exists());
    assert_eq!(tree_names(&notes).len(), 1, "left, and forgotten at the next start");
    tidy_in(&notes);
    assert!(!hidden.exists() && tree_names(&notes).is_empty());

    let (half, _) = part::Part::file(&out.join("a.jpg")).unwrap();
    std::fs::rename(&out, d.at("unplugged")).unwrap();
    drop(half);
    std::fs::rename(d.at("unplugged"), &out).unwrap();
    assert_eq!(notes_of(&d, &hidden).len(), 1, "forgotten with its disk away");
    tidy_in(&notes);
    assert!(!hidden.exists() && tree_names(&notes).is_empty());
}

/// What is at `stick` put aside as `out`, and what is at `back`, or nothing, put there: the disk `id`.
fn swapped(stick: &Path, out: &str, back: Option<&str>, id: &str) {
    std::fs::rename(stick, stick.with_file_name(out)).unwrap();
    match back {
        Some(back) => std::fs::rename(stick.with_file_name(back), stick).unwrap(),
        None => std::fs::create_dir(stick).unwrap(),
    }
    disk::pretend::connect(stick, Some(id));
}

/// Another disk at the path of what a job cut short left, half made or whole under its hidden name:
/// nothing there is touched, a file of that very name either, and the note waits for its own disk,
/// which it does not name. The identities are made up.
#[test]
fn what_is_left_waits_for_its_own_disk() {
    for whole in [false, true] {
        let d = Dir::new(&format!("part-disk-{whole}"));
        let (stick, notes) = (d.at("stick"), d.at("notes"));
        std::fs::create_dir(&stick).unwrap();
        disk::pretend::connect(&stick, Some("made-up disk one"));
        let wanted = stick.join("a.age");
        let hidden = crate::trash::part_name(&wanted, 0);
        if whole {
            part::NOT_SURE.set(true);
            lock(&[d.put("a", b"a made-up photo")], &wanted).unwrap();
            part::NOT_SURE.set(false);
            std::fs::rename(&wanted, &hidden).unwrap();
        } else {
            std::mem::forget(part::Part::file(&wanted).unwrap().0);
        }
        assert_eq!(notes_of(&d, &hidden).len(), 1);
        let said = || tree(&notes).into_values().flatten().map(|text| String::from_utf8(text).unwrap()).collect::<Vec<_>>();
        let before = said();
        assert!(!before[0].contains("made-up disk"), "{before:?}");
        swapped(&stick, "one", None, "made-up disk two");
        for same_name in [false, true] {
            if same_name {
                std::fs::write(&hidden, b"of the other disk").unwrap();
            }
            tidy_in(&notes);
            assert_eq!(said(), before, "whole {whole}, same name {same_name}: the note");
            assert_eq!(std::fs::read(&hidden).ok(), same_name.then(|| b"of the other disk".to_vec()), "whole {whole}");
        }
        swapped(&stick, "two", Some("one"), "made-up disk one");
        tidy_in(&notes);
        assert!(!hidden.exists() && wanted.exists() == whole && said().is_empty(), "whole {whole}: {:?}", tree_names(&stick));
    }
}

/// A note cut short as it was written, at any place: the file is a half one, and is never given a name.
#[test]
fn a_note_cut_short_keeps_no_half_file() {
    let d = Dir::new("note-cut");
    let hidden = crate::trash::part_name(&d.at("a"), 0);
    let disk = format!("\0disk {}", "0".repeat(64));
    disk::pretend::connect(&d.0, None);
    for end in 0..=disk.len() {
        std::fs::write(&hidden, b"half").unwrap();
        d.put("notes/0", format!("{}{}", hidden.display(), &disk[..end]).as_bytes());
        tidy_in(&d.at("notes"));
        assert_eq!((tree_names(&d.0), tree_names(&d.at("notes")).len()), (vec!["notes".to_string()], 0), "{:?}", &disk[..end]);
    }
}

/// The disk changed while a job was writing: its file is not gone with it, and the note stays; so it
/// does when a job on the other disk takes the same hidden name.
#[test]
fn a_job_on_another_disk_forgets_no_note() {
    let d = Dir::new("part-disk-job");
    let stick = d.at("stick");
    std::fs::create_dir(&stick).unwrap();
    disk::pretend::connect(&stick, Some("made-up disk one"));
    let hidden = crate::trash::part_name(&stick.join("a"), 0);
    let (first, _) = part::Part::file(&stick.join("a")).unwrap();
    swapped(&stick, "one", None, "made-up disk two");
    drop(first);
    let (second, _) = part::Part::file(&stick.join("a")).unwrap();
    assert_eq!(notes_of(&d, &hidden).len(), 2, "the note of the first forgotten");
    drop(second);
}

/// A file called "..age" or "...age": without the ending it would be the folder itself, or the one
/// above. It is decrypted beside, with a name of its own (audit 24/12).
#[test]
fn a_name_of_dots_only_is_not_given() {
    let d = Dir::new("dots");
    let sealed = lock(&[d.put("a.jpg", b"a made-up photo")], &d.at("a.jpg.age")).unwrap().path;
    let several = lock(&[d.put("b", b"b"), d.put("c", b"c")], &d.at("two.zip.age")).unwrap().path;
    for (from, own, made) in [(&sealed, "..age", "..age.decrypted"), (&sealed, "...age", "...age.decrypted"), (&sealed, "....AGE", "....AGE.decrypted"), (&several, "..zip.age", "..zip"), (&several, "...age", ".. (2).age")] {
        let out = d.at("above/out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::copy(from, out.join(own)).unwrap();
        assert_eq!(unlock(&out.join(own), &out).unwrap(), out.join(made), "{own}");
        assert_eq!(tree_names(&d.at("above")), ["out"], "{own}: written out of its folder");
        std::fs::remove_dir_all(d.at("above")).unwrap();
    }
    assert_eq!((strip(".a.age", AGE), strip("a..age", AGE), strip(". .age", AGE), strip(".age", AGE)), (Some(".a"), Some("a."), None, None));
}

#[test]
fn the_hidden_name_is_not_a_save_to_recover() {
    let part = crate::trash::part_name(Path::new("d/a.jpg.age"), 0);
    assert_eq!(part, Path::new("d/.a.jpg.age.eyecansee-part"));
    let names = [part, crate::trash::part_name(Path::new("a"), 1), crate::trash::part_name(Path::new(&"x".repeat(255)), 0)];
    for name in names.map(|p| p.file_name().unwrap().to_str().unwrap().to_string()) {
        assert!(crate::trash::is_part(&name) && !crate::trash::leftover(&name) && name.len() <= 255, "{name}");
    }
    for name in ["a.jpg", "a.eyecansee-part", ".a.eyecansee-party", ".a.eyecansee-part-x", ".a.eyecansee-new"] {
        assert!(!crate::trash::is_part(name), "{name}");
    }
}

#[test]
fn the_password_is_not_in_an_error() {
    let secret = pw("Pa55phrase of this test");
    let d = Dir::new("secret");
    let (src, other) = (d.put("a", b"a"), lock(&[d.put("b", b"b")], &d.at("b.age")).unwrap().path);
    let p = Progress::default();
    let encrypt = |items: &[PathBuf], to: &Path| encrypt_with(CHEAP, items, to, &secret, true, &p).map(|made| made.path);
    let sealed = encrypt(std::slice::from_ref(&src), &d.at("a.age")).unwrap();
    let whole = std::fs::read(&sealed).unwrap();
    let cut = d.put("cut.age", &whole[..whole.len() - 1]);
    let decrypt = |file: &Path, dir: &Path| decrypt(file, dir, &secret, &p).map(|made| made.path);
    // Each as the program can have it: those of the password, of the file, of the disk; the last after Cancel.
    let mut errors = vec![
        decrypt(&other, &d.0),
        decrypt(&src, &d.0),
        decrypt(&cut, &d.0),
        decrypt(&d.at("missing.age"), &d.0),
        decrypt(&sealed, &d.at("missing")),
        encrypt(&[d.at("missing")], &d.at("c.age")),
        encrypt(std::slice::from_ref(&src), &d.at("missing/c.age")),
    ];
    p.cancel.store(true, Ordering::Relaxed);
    errors.push(encrypt(&[src], &d.at("c.age")));
    let mut kinds = Vec::new();
    for e in errors.into_iter().map(|r| r.unwrap_err()) {
        let told = ["en", "it"].map(|lang| crate::crypt_said::error(&crate::i18n::I18n::new(lang), &e));
        assert!(!format!("{e:?} {told:?} {secret:?}").contains("Pa55"), "{e:?}");
        kinds.push(std::mem::discriminant(&e));
    }
    kinds.dedup();
    assert!(kinds.len() >= 5, "all the same error: {kinds:?}");
}

mod destroy;
mod unfinished;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod win;
