//! NOMSP (Piero, 23/12, P186 and P188): a deletion that stops on FTP, and a move that leaves its
//! originals, say why and name what stopped them (`stopped`), with the space in front of the name
//! seen where the listing drops it. Server: `fake.rs`, greetings with made-up versions, the files
//! made-up too.

use super::names_told::{PYFTPDLIB, SFTPGO, VSFTPD, moved_with, precious_kept, server};
use crate::i18n::I18n;
use crate::source::{Error, Store};
use crate::transfer::Progress;

/// Delete for good of `path`: the error; where the links lead stays.
fn stopped(greeting: &'static str, path: &str) -> Error {
    let (s, seen) = server(greeting);
    let r = tokio::runtime::Runtime::new().unwrap().block_on(Store::Ftp(s).delete(path, crate::source::Deletion::Permanent));
    assert!(precious_kept(&seen), "{greeting}: {path}: where a link leads was touched");
    r.expect_err(path)
}

/// What the error bar says of `e`, the no-break spaces as spaces.
fn bar(lang: &str, (id, detail): &Error) -> String {
    I18n::new(lang).error(id, detail).replace(crate::human::NBSP, " ")
}

/// A name with a space in front: the folder holding it chosen, or itself, or the link `x` beside
/// it; named with its space where LIST alone tells it (vsftpd) and where MLSD does. The trash that
/// `LIST -a` alone shows too (` .x` beside `.x`).
#[test]
fn a_space_in_front_is_named() {
    let cases = [(VSFTPD, "sp/", "sp", " x"), (VSFTPD, "sp/x/", "sp", " x"), (VSFTPD, "lsp/", "lsp", " x"), (VSFTPD, "hsp/.x/", "hsp", " .x"), (PYFTPDLIB, "lsp/", "lsp", " x"), (PYFTPDLIB, "lsp/ x/", "lsp", " x"), (SFTPGO, "lsp/", "lsp", " x")];
    for (greeting, path, folder, name) in cases {
        let e = stopped(greeting, path);
        assert_eq!(bar("it", &e), format!("Eliminazione fermata: in {folder} c'è «{name}», un nome che comincia con uno spazio.\nSu questo server si può confondere con un altro nome: c'è il rischio di eliminare qualcos'altro."), "{greeting}: {path}");
        assert_eq!(bar("en", &e), format!("Deletion stopped: {folder} contains “{name}”, a name that begins with a space.\nOn this server it could be mistaken for another name, and the wrong item could be deleted."), "{greeting}: {path}");
        // At the end of a line of the bar a space goes, a no-break one stays.
        assert!(I18n::new("it").error(e.0, &e.1).contains(&format!("«\u{a0}{}»", name.trim_start())), "{greeting}: {path}");
    }
}

/// A link whose name has " -> ": the link named, whole and without where it leads, also when the
/// folder beside it, read alike, is the one chosen.
#[test]
fn an_arrow_is_named() {
    for (greeting, path, folder) in [(VSFTPD, "arr/", "arr"), (VSFTPD, "arr/a/", "arr"), (SFTPGO, "go-odd/", "go-odd"), (SFTPGO, "go-odd/a/", "go-odd")] {
        let e = stopped(greeting, path);
        assert_eq!(bar("it", &e), format!("Eliminazione fermata: in {folder} c'è «a -> b».\nSu questo server il nome si può confondere con un altro: c'è il rischio di eliminare qualcos'altro."), "{greeting}: {path}");
        assert_eq!(bar("en", &e), format!("Deletion stopped: {folder} contains “a -> b”.\nOn this server the name could be mistaken for another, and the wrong item could be deleted."), "{greeting}: {path}");
    }
}

/// LISTLN: the file `x.jpg` beside the link `x.jpg -> y.jpg`, whose size does not tell its name: the
/// folder shows two `x.jpg`, and a deletion for good of either, which deleted the file, stops and names
/// the link. Not one of a file shown once, nor once the folder shows them apart. A move leaves it and says why.
#[test]
fn a_file_beside_a_link_read_as_it_stays() {
    let (s, seen) = server(VSFTPD);
    let (rt, op) = (tokio::runtime::Runtime::new().unwrap(), Store::Ftp(s));
    let delete = |path: &str| rt.block_on(op.delete(path, crate::source::Deletion::Permanent));
    let shown = || rt.block_on(op.list("arr-file/")).unwrap().files.into_iter().map(|f| f.path).collect::<Vec<_>>();
    assert_eq!(shown(), ["arr-file/x.jpg", "arr-file/x.jpg"]);
    let r = delete("arr-file/x.jpg");
    println!("delete {r:?}; DELE {:?}", seen.deles.lock().unwrap());
    assert!(!seen.deleted("arr-file", "x.jpg"), "the file was deleted, maybe in place of the link");
    let e = r.unwrap_err();
    assert!(seen.deles.lock().unwrap().is_empty());
    assert_eq!(bar("it", &e), "Eliminazione fermata: in arr-file c'è «x.jpg -> y.jpg».\nSu questo server il nome si può confondere con un altro: c'è il rischio di eliminare qualcos'altro.");
    assert_eq!(bar("en", &e), "Deletion stopped: arr-file contains “x.jpg -> y.jpg”.\nOn this server the name could be mistaken for another, and the wrong item could be deleted.");
    // Another folder read meanwhile changes nothing; this one read again, the link renamed, does.
    rt.block_on(op.list("lf-real/")).unwrap();
    assert_eq!(delete("arr-file/x.jpg").unwrap_err(), e);
    assert_eq!(delete("lf-real/long.jpg"), Ok(()));
    rt.block_on(op.rename("arr-file/x.jpg -> y.jpg", "z.jpg")).unwrap();
    assert_eq!(shown(), ["arr-file/x.jpg", "arr-file/z.jpg"]);
    assert_eq!(delete("arr-file/x.jpg"), Ok(()));


    // Cut in that folder, then pasted on this computer.
    let (s, seen) = server(VSFTPD);
    rt.block_on(s.list("arr-file/")).unwrap();
    let dir = std::env::temp_dir().join(format!("eyecansee-why-arrow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let clip = crate::transfer::Clip { op: Store::Ftp(s), base: "ftp://test-why-arrow/".into(), paths: vec!["arr-file/x.jpg".into()], cut: true, text: String::new() };
    let p = Progress::default();
    let (_, r) = rt.block_on(crate::transfer::run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p));
    let (arrived, kept) = (dir.join("x.jpg").exists(), p.kept.load(std::sync::atomic::Ordering::Relaxed));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((r, arrived, kept, p.kept_why.get()), (Ok(()), true, 1, Some(&e)));
    assert!(seen.deles.lock().unwrap().is_empty(), "the original was deleted");
}

/// A folder that the listings do not tell from a link: its name, not that of the folder chosen.
#[test]
fn a_folder_or_link_is_named() {
    for (greeting, path, name) in [("made-up server", "pure-ftpd-b/", "pure-ftpd-b"), (PYFTPDLIB, "py-dotless/", ".hidden"), (VSFTPD, "vs-no-a/.EyeCanSee-trash/", ".EyeCanSee-trash")] {
        let e = stopped(greeting, path);
        assert_eq!(bar("it", &e), format!("Eliminazione fermata: il server non dice se {name} è una cartella o un collegamento a un'altra cartella.\nSe fosse un collegamento, si eliminerebbero i file di quell'altra cartella."), "{path}");
        assert_eq!(bar("en", &e), format!("Deletion stopped: the server does not say whether {name} is a folder or a link to another folder.\nIf it were a link, the files of that other folder would be deleted."), "{path}");
    }
}

/// A move to this computer that leaves originals: the line under their count says why, in bold the
/// folder and the name; a move with none left, or a copy, has no such line.
#[test]
fn a_move_says_why_originals_stayed() {
    let end = |lang: &str, p: &Progress, cut: bool| {
        let i18n = I18n::new(lang);
        crate::transfer_end::ended_lines(&i18n, &crate::transfer_end::Done::of(p, cut), "/to/").replace(crate::human::NBSP, " ")
    };
    for (greeting, path, tag, it, en) in [
        (PYFTPDLIB, "lsp/", "why-space", "Motivo: in **lsp** c'è **« x»**, un nome che comincia con uno spazio.\nSu questo server si può confondere con un altro nome, quindi lì EyeCanSee non elimina niente.", "Reason: **lsp** contains **“ x”**, a name that begins with a space.\nOn this server it could be mistaken for another name, so EyeCanSee deletes nothing there."),
        ("made-up server", "pure-ftpd-b/", "why-link", "Motivo: il server non dice se **pure\\-ftpd\\-b** è una cartella o un collegamento a un'altra cartella, quindi EyeCanSee non la elimina.", "Reason: the server does not say whether **pure\\-ftpd\\-b** is a folder or a link to another folder, so EyeCanSee does not delete it."),
    ] {
        let p = Progress::default();
        let (dir, r, _, kept, _, _) = moved_with(greeting, &[path], tag, &p);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((r, kept), (Ok(()), 1), "{path}");
        for (lang, why, count) in [("it", it, "ma l'originale è rimasto dov'era."), ("en", en, "but the original stayed where it was.")] {
            assert!(end(lang, &p, true).contains(&format!("{count}\n{why}")), "{path}: {}", end(lang, &p, true));
            assert!(!end(lang, &p, false).contains(why), "{path}: said of a copy");
        }
    }
    let p = Progress::default();
    let (dir, r, _, kept, _, _) = moved_with(VSFTPD, &["vs-hidden/.album/"], "why-none", &p);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((r, kept, p.kept_why.get()), (Ok(()), 0, None));
}

/// In the app (no screen): the error of Delete for good and of Empty trash in the bar, whole and
/// inside a narrow window, the name with its space.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_bar_says_it() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::loader::Msg;
    if own_folder("ftp::tests::why_told::the_bar_says_it") {
        return;
    }
    let mut h = Harness::new(&folder("why-told", &["a.png"]));
    h.app.i18n = I18n::new("it");
    h.size = eframe::egui::vec2(700.0, 500.0);
    let e = stopped(PYFTPDLIB, "lsp/");
    let why = h.app.i18n.error(e.0, &e.1);
    let trash = format!("{}{}/", h.app.dir, crate::source::TRASH_DIR);
    for (path, emptying) in [(format!("{}lsp/", h.app.dir), false), (trash, true)] {
        h.app.deleting.left = 1;
        h.app.deleting.emptying = crate::emptying::Emptying::of(&[(path.clone(), crate::source::Deletion::Permanent)]);
        h.app.tx.send(Msg::Deleted(path, crate::source::Deletion::Permanent, Err(e.clone()))).unwrap();
        h.frame(Vec::new());
        let said = if emptying { format!("{}\n{why}", h.app.i18n.t("trash-emptying-stopped")) } else { why.clone() };
        assert_eq!(h.app.error.as_deref(), Some(said.as_str()), "emptying {emptying}");
        h.keep_painted = true;
        h.frame(Vec::new());
        for line in why.lines() {
            let rect = h.painted.iter().find(|(t, _)| t == line).unwrap_or_else(|| panic!("not in the bar: {line}")).1;
            assert!(h.ctx.content_rect().contains_rect(rect), "outside the window: {line}: {rect:?}");
        }
    }
}
