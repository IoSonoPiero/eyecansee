//! Each in a process and a folder of its own (`own_folder`): where the originals go is told to the
//! whole program, and the trash of the system must be the test's.

use std::path::PathBuf;

use super::*;
use crate::audit_family_1::{guard, own_folder};
use crate::source::TRASH_DIR;
use crate::trash::{hidden, hidden_in};

/// The folder `p` of the run, its store, and the runtime.
struct Place {
    dir: PathBuf,
    op: Store,
    rt: tokio::runtime::Runtime,
}

impl Place {
    fn new() -> Self {
        let root = guard().join("work");
        std::fs::create_dir_all(root.join("p")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&root.to_string_lossy())).unwrap());
        Place { dir: root.join("p"), op, rt: tokio::runtime::Runtime::new().unwrap() }
    }

    fn put(&self, files: &[(&str, &str)]) {
        for (name, content) in files {
            let file = self.dir.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, content).unwrap();
        }
    }

    /// The save of `photo` that left its original hidden was whole, and that original to go for good.
    fn over(&self, photo: &str, old: &str) {
        self.rt.block_on(crate::save_lock::over(&self.op, &format!("p/{photo}"), &format!("p/{old}"))).unwrap();
    }

    /// The folder listed, as when it is opened.
    fn open(&self) {
        self.rt.block_on(self.op.list("p/")).unwrap();
    }

    /// Every file of the folder with its content, those of its trash folder too.
    fn files(&self) -> Vec<(String, String)> {
        let mut all = Vec::new();
        for (dir, at) in [(self.dir.clone(), String::new()), (self.dir.join(TRASH_DIR), format!("{TRASH_DIR}/"))] {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_file()) {
                all.push((format!("{at}{}", e.file_name().to_string_lossy()), std::fs::read_to_string(e.path()).unwrap()));
            }
        }
        all.sort();
        all
    }

    #[track_caller]
    fn has(&self, files: &[(&str, &str)], what: &str) {
        let files: Vec<_> = files.iter().map(|(n, c)| (n.to_string(), c.to_string())).collect();
        assert_eq!(self.files(), files, "{what}");
    }
}

fn as_set(local_permanent: bool) -> Goes {
    // In doubt an original goes to a trash all the same: elsewhere than here that of the user.
    if local_permanent && !cfg!(target_os = "linux") {
        return Goes::Into(Deletion::Permanent);
    }
    Goes::AsSet { local_permanent, remote: RemoteDelete::default() }
}

/// The items of the trash of the system, by the name each goes back to, with their content: the test's
/// own (`trashed`), as the list has those of every disk there (a photo in the trash of a USB stick, 25/12).
#[cfg(target_os = "linux")]
fn in_the_trash() -> Vec<(String, String)> {
    let held = |i: &::trash::TrashItem| std::fs::read_to_string(Path::new(&i.id).parent().unwrap().with_file_name("files").join(Path::new(&i.id).file_stem().unwrap())).unwrap();
    let mut all: Vec<_> = crate::test_live::trashed(&guard()).iter().map(|i| (i.original_path().file_name().unwrap().to_string_lossy().into_owned(), held(i))).collect();
    all.sort();
    all
}

/// To the trash folder under the photo's own name, or the next free one, from where Restore gives
/// it back; for good when the Options say so. Until the app has said, it stays.
#[test]
fn goes_where_a_deletion_goes() {
    if own_folder("save_left::tests::goes_where_a_deletion_goes") {
        return;
    }
    let p = Place::new();
    p.put(&[("a.jpg", "a saved"), (".a.jpg.eyecansee-old", "a")]);
    p.open();
    p.has(&[(".a.jpg.eyecansee-old", "a"), ("a.jpg", "a saved")], "nothing said yet");
    set(Goes::Into(Deletion::TrashFolder));
    p.open();
    p.has(&[(".EyeCanSee-trash/a.jpg", "a"), ("a.jpg", "a saved")], "to the trash folder");
    p.put(&[(".a.jpg.eyecansee-old", "a before")]);
    p.open();
    p.has(&[(".EyeCanSee-trash/a (2).jpg", "a before"), (".EyeCanSee-trash/a.jpg", "a"), ("a.jpg", "a saved")], "one of that name in the trash");
    std::fs::remove_file(p.dir.join("a.jpg")).unwrap();
    let back = p.rt.block_on(p.op.restore(&format!("p/{TRASH_DIR}/a.jpg"), crate::source::Conflict::Ask));
    assert_eq!(back, Ok("p/a.jpg".to_string()));
    p.has(&[(".EyeCanSee-trash/a (2).jpg", "a before"), ("a.jpg", "a")], "restored");
    // A name cut to fit, also with no extension, and one byte longer, as 0.79.0 left it.
    let long = format!("{}.jpg", "x".repeat(245));
    set(as_set(true));
    for old in [hidden(&long, OLD), hidden_in(254, &long, OLD), hidden_in(255, &long, OLD)] {
        p.put(&[(long.as_str(), "long saved"), (old.as_str(), "long")]);
        p.over(&long, &old);
        p.open();
        p.has(&[(".EyeCanSee-trash/a (2).jpg", "a before"), ("a.jpg", "a"), (long.as_str(), "long saved")], "for good");
    }
}

/// NOMTAG: the original of a save cut short, its name cut in the hidden one and nothing left that tells
/// it: seen again by what the hidden name holds, never over another file; the new file, which may be
/// cut, goes. One left with no extension stays hidden, as before. On a server, only once it is quiet.
#[test]
fn an_original_under_a_cut_name_is_seen_again() {
    if own_folder("save_left::tests::an_original_under_a_cut_name_is_seen_again") {
        return;
    }
    let p = Place::new();
    let long = format!("{}.jpg", "x".repeat(245));
    let [old, new] = [OLD, NEW].map(|end| hidden(&long, end));
    let (start, tag) = old[1..old.len() - OLD.len()].split_once('~').unwrap();
    let shown = |n: &str| format!("{}~{}{n}.jpg", &start[..start.len() - 4], tag.trim_end_matches(".jpg"));
    let (first, second) = (shown(""), shown(" (2)"));
    p.put(&[(&old, "original")]);
    p.open();
    p.has(&[(&first, "original")], "alone");
    p.put(&[(&old, "another"), (&new, "half")]);
    p.open();
    p.has(&[(&second, "another"), (&first, "original")], "with its new file, the name taken");
    // Seen again, then saved and cut short: its own name comes back.
    p.put(&[(&hidden(&second, OLD), "another")]);
    std::fs::remove_file(p.dir.join(&second)).unwrap();
    p.open();
    p.has(&[(&second, "another"), (&first, "original")], "cut short again");
    let before = [254, 255].map(|max| hidden_in(max, &long, OLD));
    p.put(&before.each_ref().map(|n| (n.as_str(), "before")));
    p.open();
    assert!(before.iter().all(|n| p.dir.join(n).exists()) && p.files().len() == 4, "with no extension: {:?}", p.files());

    let (server, world) = p.rt.block_on(crate::sftp::tests::fake::start(&[]));
    let op = Store::Sftp(server);
    p.rt.block_on(async {
        let mut left = Vec::new();
        for (n, text) in [(&old, "original"), (&new, "half")] {
            crate::replace::write_whole(&op, &format!("up/{n}"), text.into()).await.unwrap();
            left.push(File { path: format!("up/{n}"), size: text.len() as u64, modified: String::new() });
        }
        let start = Instant::now();
        for (after, seen) in [(0, false), (299, false), (301, true)] {
            op.recover_at("up/", &left, start + std::time::Duration::from_secs(after)).await;
            let there = [&old, &new, &first].map(|n| world.up().contains(n));
            assert_eq!(there, [!seen, !seen, seen], "after {after} seconds");
        }
        assert_eq!(world.wrote(&first).as_deref(), Some(&b"original"[..]));
    });
}

/// COPRES: the copy of an original a save was making when it was cut short, on a disk without hard
/// links: it goes when its photo is there, and only then; it never takes the name. It stays while that
/// photo is being saved, by this window or another one, and on a share until it is quiet. A cut name
/// goes only when one photo there has it. What is not ours, or a paste's, is not touched.
#[test]
fn the_copy_of_an_original_cut_short_goes() {
    if own_folder("save_left::tests::the_copy_of_an_original_cut_short_goes") {
        return;
    }
    let p = Place::new();
    let piece = |own: &str| crate::trash::copy_name(&format!("p/{own}"))["p/".len()..].to_string();
    let (a, paste) = (piece("a.jpg"), ".a.jpg.eyecansee-paste-0123abcd");
    let there = |n: &str| p.files().iter().any(|(f, c)| f == n && c == "pho");
    assert_ne!(a, piece("a.jpg"), "one name for two saves");
    p.put(&[("a.jpg", "photo"), (&a, "pho"), (&piece("a.jpg"), "photo"), (paste, "pho")]);
    p.open();
    p.has(&[(paste, "pho"), ("a.jpg", "photo")], "beside its photo");
    std::fs::remove_file(p.dir.join("a.jpg")).unwrap();
    for other in ["", "a.jpg", "a.jpg/x.txt"] {
        p.put(&[(&a, "pho")]);
        if !other.is_empty() {
            let _ = std::fs::remove_file(p.dir.join("a.jpg"));
            p.put(&[(other, "")]);
        }
        p.open();
        p.open();
        assert!(there(&a) && !there("a.jpg"), "beside {other:?}: {:?}", p.files());
    }
    std::fs::remove_dir_all(p.dir.join("a.jpg")).unwrap();
    std::fs::remove_file(p.dir.join(&a)).unwrap();

    p.put(&[("here.jpg", "photo"), ("window.jpg", "photo")]);
    let saved = ["here.jpg", "window.jpg"].map(piece);
    p.put(&saved.each_ref().map(|n| (n.as_str(), "pho")));
    let here = crate::save_lock::saving(&p.op, vec!["p/here.jpg".into()]);
    let window = crate::save_lock::take(&p.op.local_file("p/window.jpg").unwrap()).unwrap();
    p.open();
    assert_eq!(saved.each_ref().map(|n| there(n)), [true; 2], "being saved");
    drop((here, window));
    p.open();
    assert_eq!(saved.each_ref().map(|n| there(n)), [false; 2], "no longer being saved");

    // Cut names: of a photo not there, beside one that begins the same; as no version made them; of two.
    let [long, like] = ["jpg", "png"].map(|e| format!("{}.{e}", "x".repeat(245)));
    let cut = piece(&long);
    let (holds, end) = cut[1..].split_at(cut.rfind(".eyecansee").unwrap() - 1);
    let odd = hidden_in(255, &long, end);
    p.put(&[(&like, "photo"), (&cut, "pho"), (&odd, "pho")]);
    p.open();
    assert!(there(&cut) && there(&odd), "its photo not there");
    p.put(&[(&long, "photo"), (holds, "photo")]);
    p.open();
    assert!(there(&cut) && there(&odd), "of one of two");
    std::fs::remove_file(p.dir.join(holds)).unwrap();
    p.open();
    assert!(!there(&cut) && there(&odd), "of the one there");

    // Not made by us: a link, a folder.
    #[cfg(unix)]
    {
        let (link, folder, theirs) = (piece("here.jpg"), piece("here.jpg"), guard().join("theirs"));
        std::fs::write(&theirs, "pho").unwrap();
        std::os::unix::fs::symlink(&theirs, p.dir.join(&link)).unwrap();
        p.put(&[(&format!("{folder}/x.txt"), "pho")]);
        p.open();
        assert!(there(&link) && theirs.exists() && p.dir.join(&folder).join("x.txt").exists());
    }

    // Where another computer may be saving: after a while; on a server, where none is made, never.
    let (server, world) = p.rt.block_on(crate::sftp::tests::fake::start(&[]));
    let sftp = Store::Sftp(server);
    p.put(&[(&a, "pho"), ("a.jpg", "photo")]);
    p.rt.block_on(crate::replace::write_whole(&sftp, &format!("up/{a}"), "pho".into())).unwrap();
    crate::trash::ON_SHARE.store(true, std::sync::atomic::Ordering::Relaxed);
    let start = Instant::now();
    for (after, gone) in [(0, false), (299, false), (301, true)] {
        for (op, dir) in [(&p.op, "p/"), (&sftp, "up/")] {
            let left = [File { path: format!("{dir}{a}"), size: 3, modified: String::new() }];
            p.rt.block_on(op.recover_at(dir, &left, start + std::time::Duration::from_secs(after)));
        }
        assert_eq!((there(&a), world.up().contains(&a)), (!gone, true), "after {after} seconds");
    }
}

/// To the trash of the system: one that is there already, by another name of the same file or, on a
/// disk without them (FAT), as a whole copy, as a save sends it before the new file has the name, only
/// loses its hidden name; any other goes, also one as long as what is there, and can be put back.
#[cfg(target_os = "linux")]
#[test]
fn to_the_trash_of_the_system_once() {
    use std::io::ErrorKind;
    if own_folder("save_left::tests::to_the_trash_of_the_system_once") {
        return;
    }
    let p = Place::new();
    set(as_set(false));
    // Both ways a save makes the second name, and one that is neither.
    for (n, link) in [("link.jpg", true), ("copy.jpg", false), ("other.jpg", false)] {
        p.put(&[(n, "original")]);
        let (photo, old) = (p.dir.join(n), p.dir.join(hidden(n, OLD)));
        let copy = || std::fs::copy(&photo, &old).map(drop);
        let made = if link { std::fs::hard_link(&photo, &old) } else { copy() };
        // A disk without hard links (FAT): a copy there, as the program makes (`link_or_copy`).
        made.or_else(|e| if link && matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::Unsupported) { copy() } else { Err(e) }).unwrap();
        if n == "other.jpg" {
            std::fs::write(&old, "originaL").unwrap();
        }
        ::trash::delete(&photo).unwrap();
        p.put(&[(n, "saved")]);
    }
    p.open();
    p.has(&[("copy.jpg", "saved"), ("link.jpg", "saved"), ("other.jpg", "saved")], "left hidden");
    let one = |n: &str| (n.to_string(), "original".to_string());
    assert_eq!(in_the_trash(), [one("copy.jpg"), one("link.jpg"), ("other (2).jpg".into(), "originaL".into()), one("other.jpg")]);
    let items = crate::test_live::trashed(&p.dir).into_iter().filter(|i| i.name.to_string_lossy() == "other (2).jpg");
    ::trash::os_limited::restore_all(items).unwrap();
    p.has(&[("copy.jpg", "saved"), ("link.jpg", "saved"), ("other (2).jpg", "originaL"), ("other.jpg", "saved")], "put back");
}

/// Without hard links the hidden original is a copy of the photo: it goes only when they are the same to
/// the last byte, over a piece too; one that differs there, that is a part of the photo, or empty as
/// it, is never deleted, also where originals go for good.
#[test]
fn a_copy_of_the_photo_only_goes_when_whole() {
    if own_folder("save_left::tests::a_copy_of_the_photo_only_goes_when_whole") {
        return;
    }
    let p = Place::new();
    let whole = "0123456789".repeat(150_000);
    let (mut last, part) = (whole.clone(), &whole[..700_000]);
    last.replace_range(last.len() - 1.., "x");
    for how in [None, Some(Goes::Into(Deletion::TrashFolder)), Some(as_set(true))] {
        how.into_iter().for_each(set);
        p.put(&["a.jpg", ".a.jpg.eyecansee-old"].map(|n| (n, whole.as_str())));
        p.open();
        assert!(p.files() == [("a.jpg".to_string(), whole.clone())], "{how:?}: the same");
        for old in [last.as_str(), part] {
            p.put(&[(".a.jpg.eyecansee-old", old)]);
            p.open();
            assert!(p.files().iter().any(|(n, c)| n != "a.jpg" && c == old) || trashed(old), "{how:?}: {} bytes gone", old.len());
        }
        let _ = std::fs::remove_dir_all(p.dir.join(TRASH_DIR));
        p.put(&[("a.jpg", ""), (".a.jpg.eyecansee-old", "")]);
        p.open();
        p.has(&[(".a.jpg.eyecansee-old", ""), ("a.jpg", "")], &format!("{how:?}: empty"));
    }
}

/// Whether the trash of the system has a file with this content: the test's, on Linux only.
fn trashed(content: &str) -> bool {
    #[cfg(target_os = "linux")]
    return in_the_trash().iter().any(|(_, c)| c == content);
    #[cfg(not(target_os = "linux"))]
    return content.is_empty();
}

/// Stopped before the original went anywhere: the photo is still the original, and the hidden one
/// another name of it. That goes, and nothing to the trash; the new file goes too, whichever of the two the
/// folder gives first (a disk gives them as they were made, another the last one first).
#[test]
fn a_second_name_of_the_photo_only_goes() {
    if own_folder("save_left::tests::a_second_name_of_the_photo_only_goes") {
        return;
    }
    let p = Place::new();
    let left = |name: &str, size| File { path: format!("p/{name}"), size, modified: String::new() };
    let (new, old) = (left(NEW_A, 3), left(OLD_A, 8));
    for how in [None, Some(Goes::Into(Deletion::TrashFolder)), Some(as_set(true))] {
        how.into_iter().for_each(set);
        // As this folder gives them, then in each order.
        for order in [None, Some([new.clone(), old.clone()]), Some([old.clone(), new.clone()])] {
            p.put(&[("a.jpg", "original"), (NEW_A, "sav")]);
            std::fs::hard_link(p.dir.join("a.jpg"), p.dir.join(OLD_A)).unwrap();
            match &order {
                None => p.open(),
                Some(given) => assert!(p.rt.block_on(p.op.recover_at("p/", given, Instant::now())), "{how:?}: nothing touched"),
            }
            p.has(&[("a.jpg", "original")], &format!("{how:?}, the hidden ones given as {:?}", order.map(|o| o.map(|f| f.path))));
        }
    }
}

/// A drive of the network that gives every file the same number, or none: a photo and an original as
/// long and as old are not taken for one file. With a name more each, it is the number that is not
/// believed; and so for one there in the trash of the system.
#[cfg(target_os = "linux")]
#[test]
fn an_original_on_a_drive_that_numbers_no_file_is_kept() {
    if own_folder("save_left::tests::an_original_on_a_drive_that_numbers_no_file_is_kept") {
        return;
    }
    let p = Place::new();
    let then = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let put = |more: bool| {
        p.put(&[("a.jpg", "saved!!!"), (".a.jpg.eyecansee-old", "original")]);
        for (i, n) in ["a.jpg", ".a.jpg.eyecansee-old"].into_iter().enumerate() {
            let file = p.dir.join(n);
            std::fs::File::options().write(true).open(&file).unwrap().set_modified(then).unwrap();
            if more {
                std::fs::hard_link(&file, guard().join(format!("more-{i}"))).unwrap();
            }
        }
    };
    set(Goes::Into(Deletion::TrashFolder));
    for (number, more) in [(7, false), (0, true)] {
        *crate::crypt::NUMBER.lock().unwrap() = Some(number);
        put(more);
        p.open();
        p.has(&[(".EyeCanSee-trash/a.jpg", "original"), ("a.jpg", "saved!!!")], &format!("number {number}"));
        std::fs::remove_file(p.dir.join(TRASH_DIR).join("a.jpg")).unwrap();
    }
    *crate::crypt::NUMBER.lock().unwrap() = Some(7);
    std::fs::remove_file(p.dir.join("a.jpg")).unwrap();
    p.put(&[("a.jpg", "another!")]);
    std::fs::File::options().write(true).open(p.dir.join("a.jpg")).unwrap().set_modified(then).unwrap();
    ::trash::delete(p.dir.join("a.jpg")).unwrap();
    put(false);
    set(as_set(false));
    p.open();
    assert_eq!(in_the_trash(), [("a (2).jpg".to_string(), "original".to_string()), ("a.jpg".to_string(), "another!".to_string())]);
}

/// A PDF saved by adding at its end begins with all of the original: the hidden original is no copy
/// of it, whatever is beside it, and is never deleted for that: with a new file there too, it is seen
/// again as "a (2).pdf".
#[test]
fn an_original_the_new_version_begins_with_is_kept() {
    if own_folder("save_left::tests::an_original_the_new_version_begins_with_is_kept") {
        return;
    }
    let p = Place::new();
    let all = [(".a.pdf.eyecansee-new", "one more save"), (".a.pdf.eyecansee-old", "pages"), ("a.pdf", "pages and a page")];
    p.put(&all);
    p.open();
    p.open();
    p.has(&all[1..], "the Options not known");
    p.put(&all);
    set(as_set(true));
    for time in 1..=3 {
        p.open();
        p.has(&[all[0], ("a (2).pdf", "pages"), all[2]], &format!("for good, listed {time} times"));
    }
    std::fs::remove_file(p.dir.join("a (2).pdf")).unwrap();
    p.put(&all);
    set(Goes::Into(Deletion::TrashFolder));
    p.open();
    p.has(&all[1..], "the new file first");
    p.open();
    p.has(&[(".EyeCanSee-trash/a.pdf", "pages"), ("a.pdf", "pages and a page")], "then the original");
}

/// The photo may be cut, is empty, or is no file; a paste's original waits beside it; it is being
/// saved, by this window or another one: the original stays as it is, also where it would go for good.
/// The paste's is seen again as "aside (2).jpg" (D328): from then on the save's goes to a trash, never
/// for good, though its save was whole (D353).
#[test]
fn stays_when_the_photo_is_not_certain() {
    if own_folder("save_left::tests::stays_when_the_photo_is_not_certain") {
        return;
    }
    let p = Place::new();
    for how in [Goes::Into(Deletion::TrashFolder), as_set(true)] {
        set(how);
        let olds = ["aside", "cut", "empty", "folder", "here", "window"].map(|n| format!(".{n}.jpg.eyecansee-old"));
        p.put(&olds.each_ref().map(|n| (n.as_str(), "original")));
        p.put(&[("aside.jpg", "pasted"), (".aside.jpg.eyecansee-aside", "before"), ("empty.jpg", ""), ("folder.jpg/x.txt", "x"), ("here.jpg", "saved"), ("window.jpg", "saved")]);
        // The rest of a copy into the photo in place: made again, it goes on this time only.
        p.put(&[("cut.jpg", "the new"), (".cut.jpg.eyecansee-inplace", "the new content")]);
        let here = crate::save_lock::saving(&p.op, vec!["p/here.jpg".into()]);
        // Another window is told by its lock alone.
        let window = crate::save_lock::take(&p.op.local_file("p/window.jpg").unwrap()).unwrap();
        p.over("aside.jpg", &olds[0]);
        p.open();
        let kept = |n: &String| p.files().contains(&(n.clone(), "original".into()));
        assert_eq!(olds.iter().filter(|n| !kept(n)).collect::<Vec<_>>(), Vec::<&String>::new(), "{how:?}: gone");
        assert!(!p.dir.join(TRASH_DIR).exists());
        assert!(p.files().contains(&("aside (2).jpg".into(), "before".into())), "{how:?}: the paste's own original not seen again");
        // Done: those two go, and the one the paste's was beside.
        drop((window, here));
        p.over("here.jpg", &olds[4]);
        p.over("window.jpg", &olds[5]);
        p.open();
        p.open();
        assert_eq!(olds.iter().filter(|n| kept(n)).collect::<Vec<_>>(), [&olds[2], &olds[3]], "{how:?}");
        let trash: Vec<_> = p.files().into_iter().filter_map(|(n, _)| Some(n.strip_prefix(TRASH_DIR)?.trim_start_matches('/').to_string())).collect();
        #[cfg(target_os = "linux")]
        let trash: Vec<_> = trash.into_iter().chain(in_the_trash().into_iter().map(|(n, _)| n)).collect();
        let expected: &[&str] = match how {
            Goes::Into(Deletion::TrashFolder) => &["aside.jpg", "cut.jpg", "here.jpg", "window.jpg"],
            Goes::Into(_) => &["aside.jpg", "cut.jpg"],
            Goes::AsSet { .. } => &["aside (3).jpg", "cut (2).jpg"],
        };
        assert_eq!(trash, expected, "{how:?}");
        std::fs::remove_dir_all(&p.dir).unwrap();
        std::fs::create_dir_all(&p.dir).unwrap();
    }
}

/// The new file, the original and a photo that is not that original, all there: the photo may have
/// been put there by another program after the save was cut short. Where originals go for good, the
/// original is seen again as "a (2).jpg", once, and the new file, which may be cut, stays hidden at
/// every listing; one that a later save left goes. With a trash nothing is lost, and the original goes
/// there once the new file is gone.
#[test]
fn an_original_next_to_a_new_file_is_never_lost() {
    if own_folder("save_left::tests::an_original_next_to_a_new_file_is_never_lost") {
        return;
    }
    let p = Place::new();
    let all = [(".a.jpg.eyecansee-new", "saved"), (".a.jpg.eyecansee-old", "original"), ("a.jpg", "another")];
    p.put(&all);
    set(as_set(true));
    for time in 1..=3 {
        p.open();
        p.has(&[all[0], ("a (2).jpg", "original"), all[2]], &format!("for good, listed {time} times"));
    }
    p.put(&[(all[0].0, "half of a later save")]);
    p.open();
    p.has(&[("a (2).jpg", "original"), all[2]], "the new file of a later save");
    std::fs::remove_file(p.dir.join("a (2).jpg")).unwrap();
    p.put(&all);
    set(Goes::Into(Deletion::TrashFolder));
    p.open();
    p.has(&all[1..], "the new file first");
    p.open();
    p.has(&[(".EyeCanSee-trash/a.jpg", "original"), ("a.jpg", "another")], "then the original");
}

/// The original a move put aside, a file or a folder, its name taken: it is seen again under a free
/// one, but not while the move may be on its way, of this window, of another one, or, on a server, of
/// another computer: the move would not find it any more.
#[test]
fn what_a_move_put_aside_waits_for_the_move() {
    if own_folder("save_left::tests::what_a_move_put_aside_waits_for_the_move") {
        return;
    }
    let p = Place::new();
    let taken = [("album/there.jpg", "there"), ("here.jpg", "there"), ("window.jpg", "there")];
    let asides = [(".album.eyecansee-moving/in.jpg", "aside"), (".here.jpg.eyecansee-moving", "aside"), (".window.jpg.eyecansee-moving", "aside")];
    p.put(&taken);
    p.put(&asides);
    let here = crate::save_lock::saving(&p.op, vec!["p/here.jpg".into(), "p/album".into()]);
    let window = crate::save_lock::take(&p.op.local_file("p/window.jpg").unwrap()).unwrap();
    let read = |n: &str| std::fs::read_to_string(p.dir.join(n)).unwrap_or_default();
    p.open();
    assert_eq!(asides.map(|(n, _)| read(n)), ["aside"; 3], "on their way");
    drop((here, window));
    p.open();
    assert_eq!(["album (2)/in.jpg", "here (2).jpg", "window (2).jpg"].map(read), ["aside"; 3], "over");
    assert_eq!(taken.map(|(n, _)| read(n)), ["there"; 3], "what took their names");
    assert_eq!(asides.map(|(n, _)| p.dir.join(n).exists()), [false; 3]);

    let (server, _world) = p.rt.block_on(crate::sftp::tests::fake::start(&[]));
    let op = Store::Sftp(server);
    p.rt.block_on(async {
        for (n, text) in [("up/x.jpg", "there"), ("up/.x.jpg.eyecansee-moving", "aside")] {
            crate::replace::write_whole(&op, n, text.into()).await.unwrap();
        }
        let l = op.list("up/").await.unwrap();
        let first = Instant::now();
        for (after, seen) in [(0, false), (299, false), (301, true)] {
            op.recover_at("up/", &l.leftovers, first + std::time::Duration::from_secs(after)).await;
            let name = if seen { "up/x (2).jpg" } else { "up/.x.jpg.eyecansee-moving" };
            assert_eq!(op.read(name).await.ok().as_deref(), Some(&b"aside"[..]), "after {after} seconds");
        }
        assert_eq!(op.read("up/x.jpg").await.unwrap(), b"there");
    });
}

/// A trash that refuses: the original stays hidden, under the same name, never deleted instead, and
/// is not tried again at each listing; it is once the Options send it elsewhere.
#[test]
fn a_trash_that_refuses_leaves_it_hidden() {
    if own_folder("save_left::tests::a_trash_that_refuses_leaves_it_hidden") {
        return;
    }
    let p = Place::new();
    // A file has the name of the trash folder.
    let all = [(".EyeCanSee-trash", "a file"), (".a.jpg.eyecansee-old", "original"), ("a.jpg", "saved")];
    p.put(&all);
    set(Goes::Into(Deletion::TrashFolder));
    p.open();
    p.has(&all, "the trash folder");
    std::fs::remove_file(p.dir.join(TRASH_DIR)).unwrap();
    p.open();
    p.has(&all[1..], "tried again");
    // The trash of the system, a file where its folder would be.
    #[cfg(target_os = "linux")]
    {
        std::fs::write(guard().join("data/Trash"), b"a file").unwrap();
        set(as_set(false));
        p.open();
        p.has(&all[1..], "the trash of the system");
    }
    set(as_set(true));
    p.over("a.jpg", ".a.jpg.eyecansee-old");
    p.open();
    p.has(&all[2..], "for good, as the Options say now");
}

/// On a server it may be another computer's save on its way: it goes only once it has stayed as it
/// is for a while, by this computer's clock (`Store::quiet`). Server: `ftp/tests/fake.rs`.
#[test]
fn on_a_server_only_once_it_is_quiet() {
    if own_folder("save_left::tests::on_a_server_only_once_it_is_quiet") {
        return;
    }
    let (target, seen) = crate::ftp::tests::fake::start();
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let rt = tokio::runtime::Runtime::new().unwrap();
    set(as_set(false));
    let l = rt.block_on(op.list("old-left/")).unwrap();
    let old = "old-left/.a.jpg.eyecansee-old";
    assert_eq!(l.leftovers.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), [old]);
    assert_eq!(seen.names(&format!("old-left/{TRASH_DIR}")), Vec::<String>::new(), "taken from another computer's save");
    let after = |secs| Instant::now() + std::time::Duration::from_secs(secs);
    assert!(!rt.block_on(op.recover_at("old-left/", &l.leftovers, after(60))), "a minute later");
    assert!(rt.block_on(op.recover_at("old-left/", &l.leftovers, after(5 * 60 + 1))));
    assert_eq!(rt.block_on(op.read(&format!("old-left/{TRASH_DIR}/a.jpg"))).unwrap(), crate::ftp::tests::fake::ELSE);
    // Moved, not deleted.
    let mut there = seen.names("old-left");
    there.sort();
    assert_eq!((there, seen.names(&format!("old-left/{TRASH_DIR}"))), (vec![TRASH_DIR.to_string(), "a.jpg".to_string()], vec!["a.jpg".to_string()]));
    assert!(!seen.deleted("old-left", "a.jpg"));
}

/// The app's own Options, from the first folder opened on, and once changed.
#[cfg(target_os = "linux")]
#[test]
fn as_the_options_of_the_app_say() {
    use crate::audit_family_1::Harness;
    if own_folder("save_left::tests::as_the_options_of_the_app_say") {
        return;
    }
    let p = Place::new();
    p.put(&[("a.jpg", "a saved"), (".a.jpg.eyecansee-old", "a")]);
    let mut h = Harness::start_with(&format!("{}/", p.dir.display()), |s| s.local_permanent = false);
    h.until(|app| !app.files().is_empty(), "the folder listed");
    p.has(&[("a.jpg", "a saved")], "left hidden at the start");
    assert_eq!(in_the_trash(), [("a (2).jpg".to_string(), "a".to_string())]);
    h.app.settings.local_permanent = true;
    h.frame(Vec::new());
    p.put(&[(".a.jpg.eyecansee-old", "a again")]);
    p.over("a.jpg", ".a.jpg.eyecansee-old");
    p.open();
    p.has(&[("a.jpg", "a saved")], "left hidden");
    assert_eq!(in_the_trash().len(), 1, "sent to the trash, not deleted");
}

const NEW_A: &str = ".a.jpg.eyecansee-new";
const OLD_A: &str = ".a.jpg.eyecansee-old";

/// Files of a folder, each with its content.
type Files = &'static [(&'static str, &'static str)];

/// The cases of `told_only_when_surely_as_it_was` in a folder of this computer: what each is, what is
/// there, the photos told, and what `a.jpg` holds afterwards.
const CUT_SHORT: [(&str, Files, &[&str], &str); 11] = [
    ("its new file", &[("a.jpg", "a"), (NEW_A, "ha")], &["a.jpg"], "a"),
    ("two photos", &[("a.jpg", "a"), (NEW_A, "ha"), ("b.jpg", "b"), (".b.jpg.eyecansee-new", "")], &["a.jpg", "b.jpg"], "a"),
    // Whichever of the two is found first, the same answer: told only when the new file came first (26/12).
    ("its original not gone yet", &[("a.jpg", "a"), (OLD_A, "a"), (NEW_A, "ha")], &[], "a"),
    ("its original not gone yet, made after", &[("a.jpg", "a"), (NEW_A, "ha"), (OLD_A, "a")], &[], "a"),
    ("the new file alone", &[(NEW_A, "a new")], &[], "a new"),
    ("between the two names", &[(OLD_A, "a"), (NEW_A, "ha")], &[], "a"),
    ("the save had worked", &[("a.jpg", "a new"), (OLD_A, "a")], &[], "a new"),
    ("a photo that may be another", &[("a.jpg", "other"), (OLD_A, "a"), (NEW_A, "ha")], &[], "other"),
    ("a new file of a paste", &[("a.jpg", "a"), (".a.jpg.eyecansee-paste-0123abcd", "ha")], &[], "a"),
    ("written into", &[("a.jpg", "a n"), (".a.jpg.eyecansee-inplace", "a new"), (NEW_A, "ha")], &[], "a new"),
    ("a move beside it", &[("a.jpg", "a"), (".a.jpg.eyecansee-moving", "moved"), (NEW_A, "ha")], &[], "a"),
];

/// The photos that a listing of the folder of `p` tells as they were before a change cut short.
fn told(p: &Place) -> Vec<String> {
    let mut told = p.rt.block_on(p.op.list("p/")).unwrap().cut_short;
    told.sort();
    told
}

/// D431: a file is told, once, only when it is surely as it was before a change cut short: in its place,
/// its new file taken away, on a disk of this computer. Every case that may be otherwise tells nothing.
#[test]
fn told_only_when_surely_as_it_was() {
    if own_folder("save_left::tests::told_only_when_surely_as_it_was") {
        return;
    }
    #[cfg(unix)]
    crate::test_skip::as_a_user();
    let p = Place::new();
    let has = |n: &str| p.dir.join(n).exists();
    let mut wrong = Vec::new();
    let mut check = |what: &str, got: Vec<String>, said: &[&str]| {
        if got != said {
            wrong.push(format!("{what}: {got:?}"));
        }
    };
    for (what, files, said, photo) in CUT_SHORT {
        std::fs::remove_dir_all(&p.dir).unwrap();
        std::fs::create_dir_all(&p.dir).unwrap();
        p.put(files);
        // The photos were there before the save: written in the same moment as its new file, a disk that rounds
        // its dates up may say them later than one with nothing in it, which has the date it was made (EXFATDETTO).
        for (name, _) in files.iter().filter(|(name, _)| !name.starts_with('.')) {
            let file = std::fs::File::options().write(true).open(p.dir.join(name)).unwrap();
            file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60)).unwrap();
        }
        check(what, told(&p), said);
        assert!(!has(NEW_A) &&std::fs::read_to_string(p.dir.join("a.jpg")).unwrap() == photo, "{what}: {:?}", p.files());
        check(&format!("{what}, again"), told(&p), &[]);
    }

    std::fs::remove_dir_all(&p.dir).unwrap();
    p.put(&[("a.jpg", "a"), (NEW_A, "ha")]);
    let window = crate::save_lock::take(&p.op.local_file("p/a.jpg").unwrap()).unwrap();
    check("saved by another window", told(&p), &[]);
    assert!(has(NEW_A));
    drop(window);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let set = |mode| std::fs::set_permissions(&p.dir, std::fs::Permissions::from_mode(mode)).unwrap();
        set(0o555);
        check("not taken away", told(&p), &[]);
        assert!(has(NEW_A));
        set(0o755);
    }
    check("then taken away", told(&p), &["a.jpg"]);
    // Another program saved over the photo after the change cut short: no more the file from before it.
    p.put(&[(NEW_A, "ha")]);
    let before = std::fs::metadata(p.dir.join("a.jpg")).unwrap().modified().unwrap() - std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(p.dir.join(NEW_A)).unwrap().set_modified(before).unwrap();
    check("written since its new file was", told(&p), &[]);
    assert!(!has(NEW_A));
    told_nowhere_else(&p, &mut check);
    assert!(wrong.is_empty(), "told: {wrong:#?}");
}

/// The rest of `told_only_when_surely_as_it_was`, `a.jpg` alone in the folder of `p`: nothing is told of a
/// new file gone since the folder was read, nor on a share of the network, nor on a server.
fn told_nowhere_else(p: &Place, check: &mut impl FnMut(&str, Vec<String>, &[&str])) {
    let has = |n: &str| p.dir.join(n).exists();
    let left = [File { path: format!("p/{NEW_A}"), size: 2, modified: String::new() }];
    let later = Instant::now() + std::time::Duration::from_secs(301);
    let mut names = Vec::new();
    p.rt.block_on(p.op.recover_told("p/", &left, later, &mut names));
    check("a save ended since the folder was read", std::mem::take(&mut names), &[]);
    p.put(&[(NEW_A, "ha")]);
    crate::trash::ON_SHARE.store(true, std::sync::atomic::Ordering::Relaxed);
    for (now, there) in [(Instant::now(), true), (later + std::time::Duration::from_secs(60), false)] {
        p.rt.block_on(p.op.recover_told("p/", &left, now, &mut names));
        assert_eq!(has(NEW_A), there, "on a share");
    }
    check("on a share of the network", std::mem::take(&mut names), &[]);

    let (server, world) = p.rt.block_on(crate::sftp::tests::fake::start(&[]));
    let op = Store::Sftp(server);
    p.rt.block_on(async {
        // Beside the a.jpg it has there.
        crate::replace::write_whole(&op, &format!("up/{NEW_A}"), "ha".into()).await.unwrap();
        let left = [File { path: format!("up/{NEW_A}"), ..left[0].clone() }];
        for now in [Instant::now(), later + std::time::Duration::from_secs(60)] {
            op.recover_told("up/", &left, now, &mut names).await;
        }
    });
    assert_eq!(world.up(), ["a.jpg", "full-b.jpg"], "on a server");
    check("on a server", names, &[]);
}
