//! Folders made ready by others (audit of 30/12/2026: S30.1, S30b.1, S30b.2, S30b.4, L30.1, L30.6, L30.7, K30.8): a link under
//! one of the names of the program, or in place of a trash, leads nowhere. What it leads to, "out/", stays as it was,
//! next to the folder opened. Made-up names and contents.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use super::*;
use crate::audit_family_1::{guard, own_folder};

/// "out/mine.jpg", and an empty "p/", both new in a folder of `test`, its store and a runtime.
fn place(test: &str) -> (PathBuf, Store, tokio::runtime::Runtime) {
    let dir = std::env::temp_dir().join(format!("eyecansee-links-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ["out", "p"].iter().for_each(|d| std::fs::create_dir_all(dir.join(d)).unwrap());
    std::fs::write(dir.join("out/mine.jpg"), "mine").unwrap();
    let op = store(&dir);
    (dir, op, tokio::runtime::Runtime::new().unwrap())
}

fn store(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
}

/// The names in `dir`, and what each file has in it; a link, where it leads.
fn all(dir: &Path) -> Vec<(String, String)> {
    let told = |f: std::fs::DirEntry| {
        let (path, kind) = (f.path(), f.file_type().unwrap());
        let text = if kind.is_symlink() { format!("-> {}", std::fs::read_link(&path).unwrap().display()) } else if kind.is_dir() { "/".into() } else { std::fs::read_to_string(&path).unwrap() };
        (f.file_name().into_string().unwrap(), text)
    };
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| told(f.unwrap())).collect();
    all.sort();
    all
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect()
}

/// S30b.1: a copy in place cut short is made again only over a file with more names, from a file. Read with the folder,
/// also by those that only look through it (L30.10).
#[test]
fn a_copy_in_place_never_follows_a_link() {
    let (dir, op, rt) = place("in-place");
    let p = dir.join("p");
    symlink("../out/mine.jpg", p.join("a.jpg")).unwrap();
    std::fs::write(p.join(".a.jpg.eyecansee-inplace"), "planted").unwrap();
    // One name: no copy in place was ever made of it.
    std::fs::write(p.join("b.jpg"), "of the folder").unwrap();
    std::fs::write(p.join(".b.jpg.eyecansee-inplace"), "planted").unwrap();
    // Two names, the hidden one a link.
    std::fs::write(p.join("c.jpg"), "of the folder").unwrap();
    std::fs::hard_link(p.join("c.jpg"), p.join("d.jpg")).unwrap();
    symlink("../out/mine.jpg", p.join(".c.jpg.eyecansee-inplace")).unwrap();
    let before = all(&p);
    for _ in 0..2 {
        rt.block_on(op.list("p/")).unwrap();
        assert_eq!((all(&p), all(&dir.join("out"))), (before.clone(), owned(&[("mine.jpg", "mine")])));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// L30.1: the hidden new file of a save, of a paste over a file and of a kept version is a file of the folder, whatever has
/// its name: a link that leads nowhere yet, or to a file.
#[test]
fn a_new_file_never_goes_through_a_link() {
    let (dir, op, rt) = place("new");
    let (p, hidden) = (dir.join("p"), dir.join("p/.a.jpg.eyecansee-new"));
    std::fs::write(dir.join("kept.jpg"), "new").unwrap();
    for to in ["../out/new.jpg", "../out/mine.jpg"] {
        for way in ["for good", "folder", "paste", "kept"] {
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir(&p).unwrap();
            std::fs::write(p.join("a.jpg"), "old").unwrap();
            symlink(to, &hidden).unwrap();
            let save = |how| rt.block_on(crate::replace::replace(&op, "p/a.jpg", b"new".to_vec(), how)).map(drop);
            match way {
                "for good" => save(Deletion::Permanent).unwrap(),
                "folder" => save(Deletion::TrashFolder).unwrap(),
                "paste" => rt.block_on(crate::replace::write_file(&op, "p/a.jpg", 3, crate::replace::whole(b"new".to_vec()), Some(true))).unwrap(),
                _ => crate::kept::copy_whole(&dir.join("kept.jpg"), &p.join("a.jpg")).unwrap(),
            }
            let _ = std::fs::remove_dir_all(p.join(TRASH_DIR));
            assert_eq!((all(&p), all(&dir.join("out"))), (owned(&[("a.jpg", "new")]), owned(&[("mine.jpg", "mine")])), "{way}, {to}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// L30.6 (D527): a paste over a link that leads out of the folder, there or not yet, replaces the link, which goes where a
/// file replaced goes. One that leads to a file of the folder stays a link, and that file is the one replaced, as before.
#[test]
fn a_paste_over_a_link_that_leads_out_replaces_the_link() {
    let (dir, op, rt) = place("paste-over");
    let p = dir.join("p");
    let paste = |away| rt.block_on(crate::replace::write_replacing(&op, "p/a.jpg", 3, crate::replace::whole(b"new".to_vec()), Some(true), away, None)).unwrap();
    let anew = |to: &str| {
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir(&p).unwrap();
        std::fs::write(p.join("in.jpg"), "of the folder").unwrap();
        symlink("../out/new.jpg", p.join("far.jpg")).unwrap();
        symlink(to, p.join("a.jpg")).unwrap();
    };
    // The last one leads out by another link of the folder.
    for to in ["../out/mine.jpg", "../out/new.jpg", "far.jpg"] {
        for away in [None, Some(Deletion::TrashFolder)] {
            anew(to);
            let gone = paste(away);
            assert_eq!(all(&dir.join("out")), owned(&[("mine.jpg", "mine")]), "{to}, {away:?}");
            assert_eq!(gone.is_some(), away.is_some(), "{to}");
            if away.is_some() {
                assert_eq!(all(&p.join(TRASH_DIR)), [("a.jpg".to_string(), format!("-> {to}"))]);
                std::fs::remove_dir_all(p.join(TRASH_DIR)).unwrap();
            }
            assert_eq!(all(&p), owned(&[("a.jpg", "new"), ("far.jpg", "-> ../out/new.jpg"), ("in.jpg", "of the folder")]), "{to}, {away:?}");
        }
    }
    for (to, made) in [("in.jpg", "in.jpg"), ("fresh.jpg", "fresh.jpg")] {
        anew(to);
        paste(None);
        assert_eq!((std::fs::read_link(p.join("a.jpg")).unwrap(), std::fs::read_to_string(p.join(made)).unwrap()), (to.into(), "new".into()));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// L30.7, S30b.4: a `.EyeCanSee-trash` that is a link is no trash: not shown as one, and nothing goes there.
#[test]
fn a_trash_folder_that_is_a_link_is_none() {
    let (dir, op, rt) = place("trash-folder");
    let p = dir.join("p");
    std::fs::write(p.join("a.jpg"), "of the folder").unwrap();
    symlink("../out", p.join(TRASH_DIR)).unwrap();
    let before = all(&p);
    let l = rt.block_on(op.list("p/")).unwrap();
    assert_eq!((l.trash.clone(), l.dirs.clone(), l.files.len()), (None, Vec::new(), 1));
    rt.block_on(op.delete("p/a.jpg", Deletion::TrashFolder)).unwrap_err();
    crate::replaced::put_away(&p.join("a.jpg"), Deletion::TrashFolder).unwrap_err();
    // A save says it too, and leaves the file as it was.
    rt.block_on(crate::replace::replace_keeping(&op, "p/a.jpg", b"new".to_vec(), Deletion::TrashFolder)).unwrap_err();
    assert_eq!((all(&p), all(&dir.join("out"))), (before, owned(&[("mine.jpg", "mine")])));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// S30.1, S30b.2, K30.8: the trash of a disk is used only if it and its two folders are folders of that disk. If not a
/// deletion is refused, by our way (FAT) and by that of the crate, one or many, and nothing leaves the disk.
#[test]
fn a_trash_of_the_disk_that_is_a_link_is_refused() {
    if own_folder("trash::links_tests::a_trash_of_the_disk_that_is_a_link_is_refused") {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    crate::save_left::set(crate::save_left::Goes::Into(Deletion::SystemTrash));
    let rt = tokio::runtime::Runtime::new().unwrap();
    // SAFETY: a number of this process, always given.
    let uid = unsafe { libc::getuid() };
    for kind in ["ext4", "vfat"] {
        for link in [format!(".Trash-{uid}"), format!(".Trash-{uid}/files"), format!(".Trash-{uid}/info"), format!(".Trash/{uid}"), format!(".Trash/{uid}/files")] {
            let run = guard().join(format!("{kind}{}", link.replace(['/', '.'], "-")));
            let (top, out) = (run.join("disk"), run.join("out"));
            [&top.join("p/album"), &out].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
            crate::crypt::pretend::mount(&top, kind);
            crate::stick::pretend::plug(&top);
            crate::devices::TOPS.lock().unwrap().push(top.to_str().unwrap().into());
            for d in ["files", "info"] {
                let bin = link.split('/').take(if link.starts_with(".Trash/") { 2 } else { 1 }).collect::<PathBuf>();
                std::fs::create_dir_all(top.join(bin).join(d)).unwrap();
            }
            if link.starts_with(".Trash/") {
                std::fs::set_permissions(top.join(".Trash"), std::fs::Permissions::from_mode(0o1777)).unwrap();
            }
            std::fs::remove_dir_all(top.join(&link)).unwrap();
            symlink(&out, top.join(&link)).unwrap();
            let p = top.join("p");
            for (own, text) in [("x.jpg", "a photo"), ("y.jpg", "another"), (".y.jpg.eyecansee-old", "planted")] {
                std::fs::write(p.join(own), text).unwrap();
            }
            let (op, before) = (store(&top), all(&p));
            let (id, why) = rt.block_on(op.delete("p/x.jpg", Deletion::SystemTrash)).unwrap_err();
            // R02.1: why, not "unexpected error".
            for (lang, said) in [("en", "x.jpg: the trash of this disk is a link, not a folder"), ("it", "x.jpg: il cestino di questo disco è un collegamento, non una cartella")] {
                assert_eq!(crate::i18n::I18n::new(lang).deletion_failed("p/x.jpg", id, &why), said, "{kind} {link}");
            }
            rt.block_on(op.delete("p/album/", Deletion::SystemTrash)).unwrap_err();
            crate::replaced::put_away(&p.join("x.jpg"), Deletion::SystemTrash).unwrap_err();
            assert!(system::delete_together(&[p.join("x.jpg"), p.join("y.jpg")]).iter().all(Option::is_none), "{kind} {link}");
            // Only opened: the original that a save would have left.
            rt.block_on(op.list("p/")).unwrap();
            assert_eq!((all(&p), all(&out)), (before, Vec::new()), "{kind} {link}");
        }
    }
    // The trash of the home folder is the user's, a link too.
    let (data, work) = (PathBuf::from(std::env::var("XDG_DATA_HOME").unwrap()), guard().join("home"));
    [&data, &work, &guard().join("elsewhere")].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
    let _ = std::fs::remove_dir_all(data.join("Trash"));
    symlink(guard().join("elsewhere"), data.join("Trash")).unwrap();
    std::fs::write(work.join("x.jpg"), "a photo").unwrap();
    system::delete(&work.join("x.jpg")).unwrap();
    assert_eq!(all(&guard().join("elsewhere/files")), owned(&[("x.jpg", "a photo")]));
}

/// S30b.2: what an earlier save left is a file; a link under its name is left as it is, and never read.
#[test]
fn an_original_left_that_is_a_link_stays() {
    if own_folder("trash::links_tests::an_original_left_that_is_a_link_stays") {
        return;
    }
    crate::save_left::set(crate::save_left::Goes::Into(Deletion::TrashFolder));
    let (dir, op, rt) = place("old");
    let p = dir.join("p");
    std::fs::write(p.join("a.jpg"), "of the folder").unwrap();
    symlink("../out/mine.jpg", p.join(".a.jpg.eyecansee-old")).unwrap();
    let before = all(&p);
    rt.block_on(op.list("p/")).unwrap();
    assert_eq!((all(&p), all(&dir.join("out"))), (before, owned(&[("mine.jpg", "mine")])));
}
