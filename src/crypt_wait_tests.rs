//! What waits while the originals are being destroyed, in the app without a screen.

use eframe::egui::{Event, Key, Modifiers, pos2, vec2};

use super::*;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::crypt::Phase;
use crate::crypt_app::tests::made_up;
use crate::drag::tests::{cells, drag_to};
use crate::transform::Op;

/// What was started, by name.
fn started(h: &Harness) -> Vec<&'static str> {
    let a = &h.app;
    [
        ("a question or a window", a.asking()),
        ("a copy", a.transfer.is_some() || a.paste_ask.is_some()),
        ("a conversion", a.batch.is_some()),
        ("the editor", a.editor.is_some()),
        ("Save as…", a.convert.is_some()),
        ("a turn", a.batch_turn.is_some() || a.turn_look.is_some() || !a.saving.is_empty() || !a.turn.is_none()),
        ("the name", a.rename.is_some()),
        ("a job", a.quit_jobs().iter().any(|j| !matches!(j, crate::quit_jobs::Job::Encrypt | crate::quit_jobs::Job::Destroy))),
    ]
    .into_iter()
    .filter_map(|(what, on)| on.then_some(what))
    .collect()
}

/// The folder open with its first file chosen, and an encryption that destroys in `phase`.
fn destroying(name: &str, phase: Phase) -> (std::path::PathBuf, Harness) {
    let dir = folder(name, &["a.png", "b.png"]);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2 && a.listings.get(&a.dir).is_some_and(|l| l.as_ref().is_ok_and(|l| l.dirs.len() == 1)), "the folder");
    (h.app.selected, h.app.cursor) = (1, true);
    h.frame(Vec::new());
    h.app.crypt.job = Some(made_up(&h, phase));
    (dir, h)
}

fn told(h: &mut Harness) -> bool {
    h.app.status.status_note.take() == Some(h.app.i18n.t("tb-off-busy"))
}

/// Every phase of an encryption that destroys holds back every job on files, from the menus and from
/// the keys, and says why; one that keeps the originals, or a decryption, none.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn no_job_starts_on_the_originals() {
    if own_folder("crypt_wait::tests::no_job_starts_on_the_originals") {
        return;
    }
    let pages = crate::pages_jobs::MENU[0].0;
    let acts = [
        Act::Paste(None),
        Act::PasteNow(None),
        Act::UndoFiles,
        Act::Delete(None, false),
        Act::Delete(None, true),
        Act::Restore(None),
        Act::Rename(None),
        Act::Batch(None),
        Act::Resize(crate::batch::Size::Long(4), None),
        Act::ResizeCustom(None),
        Act::CopyMeta(None),
        Act::Audio(crate::audio_job::AudioJob::Strip, None),
        Act::ExportDrawings(None),
        Act::ExportModel(None),
        Act::Pages(pages, None),
        Act::Convert(None),
        Act::Save,
        Act::Transform(Op::Cw, None),
        Act::RotateCrop(None),
        Act::Edit(None),
        Act::Duplicates(None),
        #[cfg(feature = "print")]
        Act::Print,
        #[cfg(feature = "pdf")]
        Act::PdfPages(None),
    ];
    for phase in [Phase::Encrypting, Phase::Checking, Phase::Destroying] {
        let (_, mut h) = destroying("crypt-wait", phase);
        h.app.clip = Some(crate::transfer::Clip { op: h.app.loader.as_ref().unwrap().store(), base: h.app.base.clone(), paths: vec![h.app.files()[0].path.clone()], cut: false, text: String::new() });
        h.app.files_undo.last = crate::file_undo_app::tests::record(true);
        for act in &acts {
            h.app.act = Some(act.clone());
            h.frame(Vec::new());
            assert!(told(&mut h), "{phase:?}, {act:?}: not told");
            assert_eq!(started(&h), [""; 0], "{phase:?}, {act:?}");
        }
        for (key, mods) in [(Key::Delete, Modifiers::NONE), (Key::F2, Modifiers::NONE), (Key::E, Modifiers::COMMAND), (Key::R, Modifiers::COMMAND), (Key::B, Modifiers::COMMAND), (Key::D, Modifiers::COMMAND), (Key::Z, Modifiers::COMMAND)] {
            h.key_with(key, mods);
            h.frame(Vec::new());
            assert!(told(&mut h), "{phase:?}, {key:?}: not told");
            assert_eq!(started(&h), [""; 0], "{phase:?}, {key:?}");
        }
        assert!(!h.app.can_paste(&h.app.dir));
        assert!(h.app.undo_files_off().is_none(), "the undo gone");
    }
    // The same acts start when no original is to be destroyed.
    for phase in [Phase::Encrypting, Phase::Decrypting] {
        for act in [Act::Delete(None, false), Act::Rename(None), Act::Batch(None), Act::Convert(None), Act::Edit(None), Act::Transform(Op::Cw, None), Act::Duplicates(None)] {
            let (_, mut h) = destroying("crypt-wait-kept", phase);
            h.app.crypt.job.as_mut().unwrap().destroy = false;
            h.app.act = Some(act.clone());
            h.frame(Vec::new());
            assert!(!started(&h).is_empty() || h.app.duplicates.is_some(), "{phase:?}, {act:?} held back");
        }
    }
}

/// The entries of the right-click menu and the buttons of the toolbar are greyed out with the same
/// words as during any other job; what only shows a file stays on.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn greyed_out_with_why() {
    if own_folder("crypt_wait::tests::greyed_out_with_why") {
        return;
    }
    let (_, mut h) = destroying("crypt-wait-menu", Phase::Encrypting);
    let busy = h.app.i18n.t("tb-off-busy");
    let a = h.app.files()[0].path.clone();
    let on = |h: &Harness| h.app.item_menu(Some(a.clone()), Some(Act::Open)).into_iter().flatten().filter(|(_, _, act)| !matches!(act, Act::Off(_))).map(|(label, ..)| label).collect::<Vec<_>>();
    let shows = ["menu-open-selected", "menu-slideshow", "menu-redo-thumbs", "menu-cut", "menu-copy"].map(|id| h.app.i18n.t(id));
    assert_eq!(on(&h), shows);
    let whys = |h: &Harness| h.app.item_menu(Some(a.clone()), Some(Act::Open)).into_iter().flatten().filter(|(_, _, act)| matches!(act, Act::Off(w) if *w == busy)).count();
    assert!(whys(&h) >= 9, "{}", whys(&h));
    assert_eq!(h.app.waits(&Act::Delete(None, false)), Some(busy));
    h.app.crypt.job.as_mut().unwrap().destroy = false;
    assert!(on(&h).len() > shows.len() + 5, "{:?}", on(&h));
}

/// Nothing is dragged onto a folder, nor out of the window to another program.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn no_drag_of_the_originals() {
    if own_folder("crypt_wait::tests::no_drag_of_the_originals") {
        return;
    }
    let (dir, mut h) = destroying("crypt-wait-drag", Phase::Destroying);
    h.app.drag.out_test = Some(Vec::new());
    let c = cells(&h);
    assert_eq!(c.len(), 3, "sub/, a.png, b.png: {c:?}");
    let up = |at| Event::PointerButton { pos: at, button: eframe::egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE };
    drag_to(&mut h, c[1].center(), c[0].center());
    h.frame(vec![up(c[0].center())]);
    assert_eq!(started(&h), [""; 0], "dropped on sub/");
    drag_to(&mut h, c[1].center(), c[1].center() + vec2(40.0, 0.0));
    h.frame(vec![Event::PointerMoved(pos2(1300.0, 300.0))]);
    assert_eq!(h.app.drag.out_test.as_deref(), Some(&[][..]), "handed to another program");
    assert!(told(&mut h));
    // Dropped by hand too: a drag that was over the folder when the encryption started.
    let store = h.app.loader.as_ref().unwrap().store();
    let clip = crate::transfer::Clip { op: store.clone(), base: h.app.base.clone(), paths: vec![h.app.files()[0].path.clone()], cut: true, text: String::new() };
    h.app.paste_dropped(clip, crate::transfer::Dest { op: store, base: h.app.base.clone(), dir: format!("{}sub/", h.app.dir), home: false });
    assert_eq!(started(&h), [""; 0]);
    assert!(dir.join("a.png").exists());
}

/// The other order: a job about to start when the window of Encrypt opens. Its button waits for it
/// (the originals kept, it does not), and a question that comes once the encryption started is not asked.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_job_about_to_start() {
    if own_folder("crypt_wait::tests::a_job_about_to_start") {
        return;
    }
    let (_, mut h) = destroying("crypt-wait-queue", Phase::Encrypting);
    let job = h.app.crypt.job.take();
    let a = h.app.files()[0].path.clone();
    let queued = h.app.i18n.t("tb-off-busy");
    type Set = fn(&mut crate::App, String);
    let states: [(&str, Set); 3] = [
        ("being written", |app, a| app.saving.begin(&app.base, a)),
        ("about to be asked", |app, a| app.batch_turn = Some((vec![a], Op::Cw))),
        ("a copy about to start", |app, _| app.paste_ask = Some(crate::file_dialogs::PasteAsk { dir: String::new(), conflicts: None, files: Default::default(), choices: Default::default(), all: false, what: None, dropped: false })),
    ];
    for (what, set) in states {
        set(&mut h.app, a.clone());
        assert_eq!(h.app.encrypted_items(Some(a.clone())).err(), Some(queued.clone()), "{what}");
        h.app.saving.clear();
        (h.app.batch_turn, h.app.paste_ask) = (None, None);
    }
    crate::crypt_app::tests::asked(&mut h, "a.png");
    h.app.saving.begin(&h.app.base, a.clone());
    crate::crypt_app::tests::press(&mut h, "crypt-go-destroy");
    h.frame(Vec::new());
    assert!(h.app.crypt.job.is_none() && h.app.crypt.encrypt.is_some(), "started under a save");
    h.app.crypt.encrypt = None;
    h.app.saving.clear();
    // The question of a turn, and a Save, that come after the start.
    h.app.crypt.job = job;
    h.app.batch_turn = Some((vec![a.clone()], Op::Cw));
    h.frame(Vec::new());
    assert_eq!(started(&h), [""; 0]);
    assert!(told(&mut h));
    h.app.viewing = Some(0);
    h.until(|app| app.viewing.is_some() && !app.full.is_empty(), "the picture");
    h.app.turn = crate::transform::Turn::default().then(Op::Cw);
    h.frame(Vec::new());
    h.app.prepare_save();
    assert!(h.app.saving.is_empty());
    assert_eq!(h.app.notice.as_ref().map(|n| n.text.clone()), Some(queued));
}
