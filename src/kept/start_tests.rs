//! The versions left by an earlier start (2.29f): what is found of the original, the way back of
//! each, and the windows in the app without a screen. A folder of this computer plays the server;
//! names, addresses and contents are made up.

use eframe::egui;

use super::super::note::Note;
use super::*;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::settings::RemoteDelete;

const TRASHED: &str = ".EyeCanSee-trash/a.jpg";

fn rules() -> Rules {
    Rules { word: "edited".into(), remote: RemoteDelete::TrashFolder }
}

fn note(original: Original, send: Send) -> Note {
    Note { base: "sftp://someone@server.invalid/".into(), path: "p/a.jpg".into(), original, send: Some(send), how: Some(Deletion::TrashFolder) }
}

fn seen(size: u64, modified: &str) -> Original {
    Original::Seen { size, modified: modified.into() }
}

#[test]
fn what_is_found_of_the_original() {
    for (original, send, now, what) in [
        (seen(3, "x"), Send::Replace, Some((3, "x")), Found::Same),
        (seen(3, "x"), Send::Again, Some((3, "x")), Found::Same),
        (seen(3, "x"), Send::Replace, Some((3, "y")), Found::Changed),
        (seen(3, "x"), Send::Replace, Some((4, "x")), Found::Changed),
        // No date told: the same size says nothing, another one does.
        (seen(3, ""), Send::Replace, Some((3, "")), Found::Unknown),
        (seen(3, ""), Send::Replace, Some((4, "")), Found::Changed),
        (Original::Unknown, Send::Replace, Some((3, "x")), Found::Unknown),
        (Original::Changed, Send::Keeping, Some((3, "x")), Found::Changed),
        // A copy: its name was free.
        (Original::Unknown, Send::Create, Some((3, "x")), Found::Changed),
        (Original::Unknown, Send::Create, None, Found::Gone),
        (seen(3, "x"), Send::Replace, None, Found::Gone),
    ] {
        assert_eq!(found(&note(original.clone(), send), now), what, "{original:?} {send:?} {now:?}");
    }
}

/// A made-up server in a folder of this computer, and a data folder next to it.
struct Place {
    dir: PathBuf,
    rt: tokio::runtime::Runtime,
    store: Store,
}

impl Place {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("eyecansee-kept-start-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("server/p")).unwrap();
        let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.join("server").to_string_lossy())).unwrap());
        Place { dir, rt: tokio::runtime::Runtime::new().unwrap(), store }
    }

    fn put(&self, name: &str, data: &str) {
        std::fs::write(self.dir.join("server/p").join(name), data).unwrap();
    }

    fn get(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join("server/p").join(name)).ok()
    }

    /// The version "edited" of `p/a.jpg` kept, its note as given.
    fn left(&self, note: Note) -> Left {
        let folder = self.dir.join("edits/a.jpg-1");
        std::fs::create_dir_all(&folder).unwrap();
        note.write(&folder).unwrap();
        // Under its own name: of any other the note says nothing for sure (`Left::of`).
        std::fs::write(folder.join(crate::source::name(&note.path)), "edited").unwrap();
        Left::of(&folder).unwrap()
    }

    /// The original as its folder lists it now.
    fn as_listed(&self) -> Original {
        let listing = self.rt.block_on(self.store.list("p/")).unwrap();
        let f = listing.files.iter().find(|f| f.path == "p/a.jpg").unwrap();
        seen(f.size, &f.modified)
    }

    fn send(&self, left: &Left, way: Option<Way>) -> Result<Result<String, Box<Question>>, Error> {
        self.rt.block_on(sent(&self.dir.join("edits"), &self.store, left, way, &rules()))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The original as it was: the version goes over it, nothing asked, the original in the trash of
/// its folder; over a file EyeCanSee itself had written nothing goes to the trash.
#[test]
fn as_it_was_it_is_sent() {
    for (send, trashed) in [(Send::Replace, Some("old")), (Send::Keeping, Some("old")), (Send::Again, None)] {
        let place = Place::new(&format!("same-{send:?}"));
        place.put("a.jpg", "old");
        let left = place.left(note(place.as_listed(), send));
        let r = place.send(&left, None).unwrap().unwrap();
        assert_eq!((r.as_str(), place.get("a.jpg").as_deref(), place.get(TRASHED).as_deref()), ("p/a.jpg", Some("edited"), trashed), "{send:?}");
        assert!(!left.file.exists(), "{send:?}: still kept once sent");
    }
}

/// EyeCanSee ends once the version has the name of the original: it is not offered again at the start
/// after, except where the sending could still be taken back (the original to the trash).
#[test]
fn in_place_it_is_offered_no_more() {
    let place = Place::new("in-place");
    let root = place.dir.join("edits");
    for (name, send, stays) in [("made-up-again.jpg", Send::Again, 0), ("made-up-over.jpg", Send::Replace, 1)] {
        place.put(name, "old");
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Note { path: format!("p/{name}"), ..note(Original::Unknown, send) }.write(&folder).unwrap();
        std::fs::write(folder.join(name), "edited").unwrap();
        let left = Left::of(&folder).unwrap();
        let how = if send == Send::Again { Deletion::Permanent } else { Deletion::TrashFolder };
        let ((tx, rx), at) = (std::sync::mpsc::channel(), root.clone());
        crate::replace::seen::meanwhile::once(&format!("in place p/{name}"), move || tx.send(super::super::note::left_in(&at).len()).unwrap());
        place.send(&left, Some(Way::Over(how))).unwrap().unwrap();
        assert_eq!((rx.try_recv(), place.get(name).as_deref()), (Ok(stays), Some("edited")), "{send:?}");
        assert!(super::super::note::left_in(&root).is_empty(), "{send:?}: still kept once sent");
    }
}

/// The original read by the save, then changed by another program without changing its size, the
/// folder listed again, and the connection gone before the save could see it: the note says what
/// was read, not what was listed, so the next start asks (audit 24/12, F.1). Nothing listed, as
/// listed where the place gives no date, and one already known to be another file, too.
#[test]
fn the_note_says_what_the_save_read() {
    use crate::source::stamp::Stamp;
    let place = Place::new("as-read");
    let (root, base, path) = (place.dir.join("edits"), "sftp://as-read@server.invalid/", "p/a.jpg");
    place.put("a.jpg", "old");
    let read = place.rt.block_on(crate::replace::seen::Seen::of(&place.store, path));
    place.put("a.jpg", "new");
    let there = std::fs::File::options().write(true).open(place.dir.join("server/p/a.jpg")).unwrap();
    there.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(100)).unwrap();
    let listing = place.rt.block_on(place.store.list("p/")).unwrap();
    let listed = listing.files.iter().find(|f| f.path == path).unwrap();
    let kept = |seen: Option<Stamp>| {
        let file = place.rt.block_on(super::super::keep(Some(root.clone()), base, path, "edited", (Send::Replace, Deletion::TrashFolder), seen)).unwrap();
        Left::of(file.parent().unwrap()).unwrap()
    };
    super::super::note::saw(base, path, Some(listed));
    let left = kept(read.stamp.clone());
    let q = place.send(&left, None).unwrap().expect_err("sent over the file changed meanwhile");
    assert_eq!((q.found, place.get("a.jpg").as_deref()), (Found::Changed, Some("new")));
    // "Try again" of one refused: still another file, whatever is seen now.
    super::super::note::original_changed(&left.file);
    assert_eq!(kept(read.stamp.clone()).note.original, Original::Changed);
    let undated = Some(Stamp { modified: String::new(), ..read.stamp.clone().unwrap() });
    for (seen, original) in [(None, seen(3, &listed.modified)), (undated, seen(3, &listed.modified)), (Some(Stamp { size: Some(4), modified: String::new() }), seen(4, ""))] {
        super::super::note::saw(base, path, Some(listed));
        assert_eq!(kept(seen.clone()).note.original, original, "{seen:?}");
    }
}

/// An FTP server gives the date of one file ("20231114221320.000") in another way than its listing
/// is read: the original as the save read it is the same file, and nothing is asked. Server:
/// `ftp::tests::fake`, `/dup-big/`.
#[test]
fn a_date_written_in_another_way_is_not_a_change() {
    let place = Place::new("ftp-date");
    let (target, _) = crate::ftp::tests::fake::start();
    let (server, path) = (Store::Ftp(crate::ftp::Server::shared(target)), "dup-big/photo.jpg");
    let now = place.rt.block_on(server.stamp(path)).unwrap();
    let listing = place.rt.block_on(server.list("dup-big/")).unwrap();
    assert!(!now.modified.is_empty() && listing.files.iter().all(|f| f.modified != now.modified), "written alike: {now:?}");
    let left = place.left(Note { path: path.into(), how: Some(Deletion::Permanent), ..note(seen(now.size.unwrap(), &now.modified), Send::Replace) });
    let sent = place.rt.block_on(sent(&place.dir.join("edits"), &server, &left, None, &rules()));
    assert!(matches!(&sent, Ok(Ok(at)) if at == path), "{:?}", sent.map(|r| r.map_err(|q| q.found)));
    assert_eq!(place.rt.block_on(server.read(path)).unwrap(), b"edited");
}

/// The original changed, or not known (0.79.0 and before): asked, and nothing touched; then
/// Replace, or Save next to it under the editor's name for a copy, a taken one numbered.
#[test]
fn a_changed_original_is_asked_about() {
    for (original, what) in [(seen(1, "made up"), Found::Changed), (Original::Unknown, Found::Unknown)] {
        for beside in [false, true] {
            let place = Place::new(&format!("changed-{what:?}-{beside}"));
            place.put("a.jpg", "changed since");
            place.put("a (edited).jpg", "another copy");
            let left = place.left(note(original.clone(), Send::Replace));
            let q = place.send(&left, None).unwrap().unwrap_err();
            assert_eq!((q.found, q.how, q.beside.as_str()), (what, Deletion::TrashFolder, "p/a (edited 2).jpg"));
            assert!(left.file.exists() && place.get("a.jpg").as_deref() == Some("changed since"), "touched before the answer");
            let way = if beside { Way::New(q.beside.clone()) } else { Way::Over(q.how) };
            place.send(&left, Some(way)).unwrap().unwrap();
            assert!(!left.file.exists());
            let now = ["a.jpg", "a (edited 2).jpg", TRASHED].map(|n| place.get(n));
            let of = |names: [Option<&str>; 3]| names.map(|n| n.map(str::to_string));
            assert_eq!(now, if beside { of([Some("changed since"), Some("edited"), None]) } else { of([Some("edited"), None, Some("changed since")]) });
        }
    }
}

/// No file of that name: asked, then made; one that took the name while the question was open is
/// never written over, and the version stays.
#[test]
fn a_gone_original_is_asked_about() {
    let place = Place::new("gone");
    let left = place.left(note(seen(3, "x"), Send::Replace));
    let q = place.send(&left, None).unwrap().unwrap_err();
    assert_eq!(q.found, Found::Gone);
    place.put("a.jpg", "come meanwhile");
    let r = place.send(&left, Some(Way::New("p/a.jpg".into())));
    assert_eq!(r.unwrap_err().0, "error-exists");
    assert_eq!((place.get("a.jpg").as_deref(), left.file.exists()), (Some("come meanwhile"), true));
    std::fs::remove_file(place.dir.join("server/p/a.jpg")).unwrap();
    place.send(&left, Some(Way::New("p/a.jpg".into()))).unwrap().unwrap();
    assert_eq!((place.get("a.jpg").as_deref(), left.file.exists()), (Some("edited"), false));
}

/// The folder itself is not there: an error, the version stays, and no folder is made. Never the
/// question of a file gone ("not in the folder"), which a place that lists a missing folder as an
/// empty one would get (this made-up server does, as OpenDAL's `fs`).
#[test]
fn a_folder_gone_is_an_error() {
    let place = Place::new("no-folder");
    let left = place.left(Note { path: "q/a.jpg".into(), ..note(seen(3, "x"), Send::Replace) });
    assert_eq!(place.send(&left, None).unwrap_err().0, source::NOT_FOUND);
    assert!(left.file.exists() && !place.dir.join("server/q").exists());
    // The folder there, and empty: the question of a file gone.
    std::fs::create_dir_all(place.dir.join("server/q")).unwrap();
    assert_eq!(place.send(&left, None).unwrap().unwrap_err().found, Found::Gone);
    assert!(left.file.exists());
}

/// The new file read again is not what was written: an error, and the file there stays, since it
/// may be another program's by now.
#[test]
fn a_file_not_as_written_is_never_deleted() {
    let place = Place::new("not-as-written");
    place.put("b.jpg", "of another program");
    assert_eq!(place.rt.block_on(whole_there(&place.store, "p/b.jpg", b"edited")).unwrap_err().0, "tiff-error-check");
    assert_eq!(place.get("b.jpg").as_deref(), Some("of another program"));
    place.rt.block_on(whole_there(&place.store, "p/b.jpg", b"of another program")).unwrap();
}

/// Arrived, but EyeCanSee was closed before it knew: nothing asked, nothing sent again.
#[test]
fn already_there() {
    let place = Place::new("there");
    place.put("a.jpg", "edited");
    let left = place.left(note(seen(3, "x"), Send::Replace));
    assert!(place.send(&left, None).unwrap().is_ok());
    assert_eq!((place.get("a.jpg").as_deref(), place.get(TRASHED), left.file.exists()), (Some("edited"), None, false));
}

/// Not written: the version stays, the original as it was. A trash that cannot be made (a file has
/// its name); a server that refuses the file (`ftp::tests::fake`, `/in-refused/`).
#[test]
fn not_sent_it_stays() {
    let place = Place::new("fails");
    place.put("a.jpg", "old");
    place.put(".EyeCanSee-trash", "a file");
    let left = place.left(note(place.as_listed(), Send::Replace));
    assert!(place.send(&left, None).is_err());
    assert_eq!((place.get("a.jpg").as_deref(), left.file.exists()), (Some("old"), true));

    let (target, seen) = crate::ftp::tests::fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    let refused = place.left(Note { path: "in-refused/a.jpg".into(), ..note(Original::Unknown, Send::Replace) });
    for way in [Way::Over(Deletion::Permanent), Way::New("in-refused/b.jpg".into())] {
        assert!(place.rt.block_on(sent(&place.dir.join("edits"), &server, &refused, Some(way), &rules())).is_err());
        assert!(refused.file.exists(), "lost: the server did not take it");
    }
    assert!(seen.stored.lock().unwrap().is_empty(), "left on the server");
}

/// Save to a folder…: a name taken gets " (2)", what is there stays; once whole there it is no
/// longer kept, unless the folder is the program's own, which would go with it.
#[test]
fn saved_to_a_folder() {
    let place = Place::new("folder");
    let (root, to) = (place.dir.join("edits"), place.dir.join("server/p"));
    place.put("a.jpg", "another photo");
    let left = place.left(note(Original::Unknown, Send::Replace));
    assert_eq!(into_folder(&root, &left.file, &to).unwrap(), to.join("a (2).jpg"));
    assert_eq!((place.get("a.jpg").as_deref(), place.get("a (2).jpg").as_deref(), left.file.exists()), (Some("another photo"), Some("edited"), false));
    let left = place.left(note(Original::Unknown, Send::Replace));
    into_folder(&root, &left.file, left.file.parent().unwrap()).unwrap();
    assert!(left.file.exists());
    assert!(into_folder(&root, &left.file, &place.dir.join("not there")).is_err() && left.file.exists());
}

/// The version `text` of the file `name` of `dir` (this computer, as a server) kept in the data
/// folder of this run, as an earlier start left it.
fn kept(dir: &Path, name: &str, original: Original, text: &str) -> PathBuf {
    let path = dir.join(name).to_string_lossy().trim_start_matches('/').to_string();
    let folder = super::super::dir().unwrap().join(format!("{name}-1"));
    std::fs::create_dir_all(&folder).unwrap();
    Note { base: "file:///".into(), path, original, send: Some(Send::Replace), how: Some(Deletion::TrashFolder) }.write(&folder).unwrap();
    std::fs::write(folder.join(name), text).unwrap();
    folder.join(name)
}

/// A button of the window on top pressed with the keys: `tabs` after the highlighted one.
fn press(h: &mut Harness, tabs: usize) {
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    for _ in 0..tabs {
        h.key(egui::Key::Tab);
        h.frame(Vec::new());
    }
    h.key(egui::Key::Enter);
    h.frame(Vec::new());
}

/// One file: the window at the grid, no tip that day; Later and Esc leave it for the next start;
/// Delete… asks, on Cancel first; nothing left, no window.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_file_at_the_start() {
    if own_folder("kept::start::tests::one_file_at_the_start") {
        return;
    }
    let dir = folder("kept-one", &["a.png", "b.png"]);
    let file = kept(&dir, "a.png", Original::Unknown, "edited");
    let shown = |h: &Harness| h.app.kept_start_asking() && h.app.asking();
    let start = |dir: &Path| {
        let mut h = Harness::start_with(&format!("{}/", dir.display()), |s| s.tips = true);
        h.until(|a| !a.files().is_empty() && !a.kept_start.to_come(), "the grid in front");
        h
    };
    let mut h = start(&dir);
    assert!(shown(&h) && h.app.tip.is_none());
    for lang in ["en", "it"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        (0..3).for_each(|_| h.frame(Vec::new()));
        let rect = h.ctx.memory(|m| m.area_rect(egui::Id::unique("kept-start"))).expect("no window");
        assert!(rect.width() <= 522.0, "{lang}: {} points wide", rect.width());
    }
    h.key(egui::Key::Escape);
    assert!(!shown(&h) && file.exists(), "Esc is Later");
    drop(h);
    let mut h = start(&dir);
    assert!(shown(&h), "offered again at the next start");
    // Delete…, then Enter on Cancel; again, then Delete.
    press(&mut h, 2);
    assert!(h.app.kept_start.deleting.is_some());
    press(&mut h, 0);
    assert!(h.app.kept_start.deleting.is_none() && file.exists() && shown(&h), "Cancel deleted it");
    press(&mut h, 2);
    press(&mut h, 1);
    assert!(!file.exists() && !shown(&h), "still there after Delete");
    drop(h);
    let h = start(&dir);
    assert!(!shown(&h));
    assert!(dir.join("a.png").exists(), "the original touched");
}

/// Started with a picture: nothing over it; the window at the first return to the grid. A file
/// opened by another start hides it until the grid is back.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn started_with_a_picture() {
    if own_folder("kept::start::tests::started_with_a_picture") {
        return;
    }
    let dir = folder("kept-picture", &["a.png", "b.png"]);
    kept(&dir, "a.png", Original::Unknown, "edited");
    let mut h = Harness::start(&dir.join("b.png").display().to_string());
    h.until(|a| a.viewing.is_some(), "the picture open");
    (0..5).for_each(|_| h.frame(Vec::new()));
    assert!(h.app.kept_start.to_come() && !h.app.asking(), "over the picture");
    h.key(egui::Key::Escape);
    h.until(|a| a.kept_start_asking(), "the window at the grid");
    let ctx = h.ctx.clone();
    h.app.open_outside(&ctx, &dir.join("b.png").display().to_string());
    h.until(|a| a.viewing.is_some(), "the picture of another start");
    assert!(!h.app.asking(), "over the picture of another start");
    h.key(egui::Key::Escape);
    h.until(|a| a.kept_start_asking(), "the window again");
}

/// Several files, all ticked: Save sends them one at a time; the changed original asks, and Cancel
/// brings its file back to the window; the one that fails does not stop the others, and stays.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn several_files_saved() {
    if own_folder("kept::start::tests::several_files_saved") {
        return;
    }
    let dir = folder("kept-many", &["a.png", "b.png", "c.png"]);
    let store = source::open(&format!("{}/", dir.display())).unwrap();
    let listing = tokio::runtime::Runtime::new().unwrap().block_on(store.op.list(&store.dir)).unwrap();
    let as_listed = |name: &str| listing.files.iter().find(|f| f.path.ends_with(name)).map(|f| seen(f.size, &f.modified)).unwrap();
    let a = kept(&dir, "a.png", as_listed("a.png"), "edited a");
    let b = kept(&dir, "b.png", seen(1, "made up"), "edited b");
    let nowhere = kept(&dir.join("not there"), "d.png", Original::Unknown, "edited d");
    let mut h = Harness::new(&dir);
    // The texts and the word of a copy ("edited") are read below: not in the computer's language.
    h.app.i18n = crate::i18n::I18n::new("en");
    h.until(|a| a.kept_start_asking(), "the window");
    assert_eq!((h.app.kept_start.rows.len(), h.app.kept_start.ticked().len()), (3, 3));
    press(&mut h, 0);
    h.until(|a| a.kept_start.question.is_some(), "the question on b.png");
    assert_eq!(std::fs::read(dir.join("a.png")).unwrap(), b"edited a");
    assert!(!a.exists() && b.exists());
    h.key(egui::Key::Escape);
    h.until(|a| a.notice.is_some(), "how it went");
    let text = plain(&h);
    assert!(text.starts_with("1 of 2 files not saved.") && text.contains("d.png: ") && nowhere.exists(), "{text}");
    h.key(egui::Key::Escape);
    h.until(|a| a.kept_start_asking(), "b.png in the window again");
    assert_eq!(h.app.kept_start.rows.iter().map(|r| r.left.name()).collect::<Vec<_>>(), ["b.png"]);
    // Save, then Save next to it, the highlighted one.
    press(&mut h, 0);
    h.until(|a| a.kept_start.question.is_some(), "the question again");
    press(&mut h, 0);
    h.until(|a| a.notice.is_some(), "saved");
    let copy = std::fs::read_dir(&dir).unwrap().flatten().find(|e| std::fs::read(e.path()).is_ok_and(|d| d == b"edited b")).expect("no copy");
    assert_eq!(copy.file_name(), "b (edited).png");
    assert!(!b.exists() && plain(&h).contains("b (edited).png"), "{}", plain(&h));
}

/// The original is being saved already: its version waits for that save, and goes after it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_save_of_a_file_at_a_time() {
    if own_folder("kept::start::tests::one_save_of_a_file_at_a_time") {
        return;
    }
    let dir = folder("kept-held", &["a.png"]);
    let store = source::open(&format!("{}/", dir.display())).unwrap();
    let listing = tokio::runtime::Runtime::new().unwrap().block_on(store.op.list(&store.dir)).unwrap();
    let file = kept(&dir, "a.png", seen(listing.files[0].size, &listing.files[0].modified), "edited a");
    let before = std::fs::read(dir.join("a.png")).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.kept_start_asking(), "the window");
    let Note { base, path, .. } = h.app.kept_start.rows[0].left.note.clone();
    h.app.saving.begin(&base, path.clone());
    press(&mut h, 0);
    assert!(h.app.kept_start.run.as_ref().is_some_and(|run| run.now.is_none() && run.queue.len() == 1), "sent under the other save");
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(h.app.saving.has(&base, &path) && std::fs::read(dir.join("a.png")).unwrap() == before);
    h.app.saving.end(&base, &path);
    h.until(|a| a.notice.is_some(), "saved");
    assert!(std::fs::read(dir.join("a.png")).unwrap() == b"edited a" && !file.exists() && h.app.saving.is_empty());
}

fn plain(h: &Harness) -> String {
    h.app.notice.as_ref().map(|n| crate::save_dialogs::plain(&n.text)).unwrap_or_default()
}

/// One file whose place does not answer: the window of a save that failed; Try again looks at the
/// original as Save does; closed, the file stays for the next start.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_file_not_sent() {
    if own_folder("kept::start::tests::one_file_not_sent") {
        return;
    }
    let dir = folder("kept-fails", &["a.png"]);
    let there = dir.join("later");
    let file = kept(&there, "d.png", seen(1, "made up"), "edited d");
    let mut h = Harness::new(&dir);
    h.until(|a| a.kept_start_asking(), "the window");
    press(&mut h, 0);
    h.until(|a| !a.kept.is_empty(), "the window of a save that failed");
    assert!(file.exists() && h.app.saving.is_empty());
    std::fs::create_dir_all(&there).unwrap();
    std::fs::write(there.join("d.png"), "another file").unwrap();
    press(&mut h, 0);
    h.until(|a| a.kept_start.question.is_some(), "Try again asks about the file there now");
    assert_eq!(std::fs::read(there.join("d.png")).unwrap(), b"another file");
    h.key(egui::Key::Escape);
    assert!(file.exists() && h.app.kept.is_empty());
}

/// On an FTP server whose listings leave out the names that begin with a dot (vsftpd as installed,
/// #459), an original with such a name is there: it was said to be gone, and Save next to it
/// proposed the name of another hidden file, then refused. Save next to it and Replace both go
/// through. Server: `ftp::tests::fake`, `/hname-kept/`.
#[test]
fn an_original_the_server_does_not_list_is_there() {
    for (send, what) in [(Send::Replace, Found::Unknown), (Send::Create, Found::Changed)] {
        for beside in [false, true] {
            let place = Place::new(&format!("unlisted-{what:?}-{beside}"));
            let (target, seen) = crate::ftp::tests::fake::start();
            let server = Store::Ftp(crate::ftp::Server::shared(target));
            let left = place.left(Note { path: "hname-kept/.x.jpg".into(), ..note(Original::Unknown, send) });
            let go = |way| place.rt.block_on(sent(&place.dir.join("edits"), &server, &left, way, &rules()));
            let q = go(None).unwrap().unwrap_err();
            assert_eq!((q.found, q.beside.as_str()), (what, "hname-kept/.x (edited 2).jpg"));
            assert!(seen.stors.lock().unwrap().is_empty() && left.file.exists(), "sent before the answer");
            let (way, at) = if beside { (Way::New(q.beside.clone()), q.beside) } else { (Way::Over(Deletion::Permanent), "hname-kept/.x.jpg".to_string()) };
            assert_eq!(go(Some(way)).unwrap().unwrap(), at);
            assert_eq!(place.rt.block_on(server.read(&at)).unwrap(), b"edited");
            assert_eq!(seen.deleted("hname-kept", ".x.jpg"), !beside);
            assert!(!seen.deleted("hname-kept", ".x (edited).jpg") && !left.file.exists());
        }
    }
}
