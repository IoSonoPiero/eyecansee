//! Two places with the same paths, as two phones or two servers often have: a save on one says and
//! changes nothing of the other. Two made-up SFTP servers (`sftp::tests::fake`), each with its own
//! `up/a.png`; the end of a save comes to the app only when the test says.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use eframe::egui::{Key, Modifiers};

use super::leave_tests::{held_answers, turned, viewed};
use super::left_tests::Answers;
use crate::actions::Act;
use crate::audit_family_1::{Harness, enter, folder, own_folder};
use crate::kept::{Kept, Send};
use crate::loader::Msg;
use crate::sftp::tests::fake::{self, World};
use crate::source::{Deletion, Source, Store};
use crate::transform::Op;

const PATH: &str = "up/a.png";

struct Place {
    store: Store,
    world: Arc<World>,
    base: String,
}

impl Place {
    /// The size of its a.png now.
    fn size(&self) -> (u32, u32) {
        let img = image::load_from_memory(&self.world.wrote("a.png").expect("no a.png there")).unwrap();
        (img.width(), img.height())
    }
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(w, h).write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// The app, and the two servers, their a.png as wide as in the other tests.
fn two(name: &str) -> (Harness, [Place; 2]) {
    let mut h = Harness::new(&folder(name, &["b.png"]));
    h.app.settings.local_permanent = false;
    h.keep_painted = true;
    let places = ["one", "two"].map(|name| {
        let (server, world) = h.app.rt.block_on(fake::start(&[]));
        world.trash.store(true, Ordering::SeqCst);
        let store = Store::Sftp(server);
        h.app.rt.block_on(crate::replace::write_new(&store, PATH, png(8, 6))).unwrap();
        Place { store, world, base: format!("sftp://tester@{name}.invalid/") }
    });
    (h, places)
}

/// `place` opened, as from its row, and its a.png shown in the viewer.
fn show(h: &mut Harness, place: &Place) {
    let ctx = h.ctx.clone();
    let source = Source { op: place.store.clone(), base: place.base.clone(), dir: "up/".into(), start: None, home: false };
    h.app.opened(&ctx, &place.base, false, Ok(source));
    h.until(|a| a.files().iter().any(|f| f.path == PATH), "a.png listed");
    let i = h.app.files().iter().position(|f| f.path == PATH).unwrap();
    h.app.activate(i);
    h.until(|a| a.zoom_of == Some(i) && matches!(a.full.get(&i), Some(Ok(_))), "a.png shown");
}

/// Turned, as Ctrl+R does.
#[track_caller]
fn turn(h: &mut Harness) {
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    assert!(h.app.turn_unsaved() && h.app.notice.is_none(), "not turned");
}

/// The answers given to the app but the ends of saves, those kept in `ends`, until `done`.
#[track_caller]
fn until(h: &mut Harness, answers: &Answers, ends: &mut Vec<Msg>, what: &str, done: impl Fn(&crate::App, &[Msg]) -> bool) {
    let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
    while !done(&h.app, ends) {
        wait.check(|| format!("{what}: saving {:?}, error {:?}, {} ends", h.app.saving, h.app.error, ends.len()));
        for m in answers.try_iter() {
            match m {
                Msg::Replaced(..) | Msg::NotReplaced(_) => ends.push(m),
                m => h.app.tx.send(m).unwrap(),
            }
        }
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Ctrl+S on a.png shown and turned, and Yes: written, its end held.
#[track_caller]
fn save(h: &mut Harness) -> Msg {
    let answers = held_answers(h);
    let mut ends = Vec::new();
    h.key_with(Key::S, Modifiers::COMMAND);
    until(h, &answers, &mut ends, "the question", |a, _| a.save_ready.is_some());
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    h.key(enter());
    until(h, &answers, &mut ends, "written", |_, ends| ends.len() == 1);
    let end = ends.pop().unwrap();
    assert!(matches!(&end, Msg::Replaced(_, path, Ok(())) if path == PATH), "not written");
    end
}

/// The end `m` of a save, heard by the app.
fn hear(h: &mut Harness, m: Msg) {
    h.app.tx.send(m).unwrap();
    h.frame(Vec::new());
}

/// The changes of a.png shown are still to save, and leaving it asks.
#[track_caller]
fn still_to_save(h: &mut Harness) {
    assert!(h.app.turn_unsaved(), "the turn gone");
    h.app.close_viewer();
    assert!(h.app.viewing.is_some() && h.app.after_turn.take().is_some(), "left without asking");
}

/// a.png of `place` turned, not sent there: kept on this computer, its window open.
fn kept(h: &mut Harness, place: &Place) {
    let file = crate::kept::dir().unwrap().join("a.png-made-up").join("a.png");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, png(6, 8)).unwrap();
    let error = ("error-detail", "made up: the line dropped".into());
    h.app.kept.push(Kept { store: Some(place.store.clone()), base: place.base.clone(), path: PATH.into(), file, how: Deletion::TrashFolder, send: Send::Replace, error, broke: Default::default(), still: None, seen: None, left: None });
    for _ in 0..3 {
        h.frame(Vec::new());
    }
}

/// The end of a save of another place changes nothing of the file of that path here: its turn stays,
/// and leaving asks. Said by the place alone: this one's own end takes the turn.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_end_of_a_save_elsewhere_leaves_the_turn() {
    if own_folder("save_dialogs::two_places_tests::the_end_of_a_save_elsewhere_leaves_the_turn") {
        return;
    }
    let (mut h, [a, b]) = two("places-end");
    show(&mut h, &b);
    turn(&mut h);
    for r in [Ok(()), Err(("error-detail", "made up".to_string()))] {
        hear(&mut h, Msg::Replaced(a.base.clone(), PATH.into(), r));
        h.app.error = None;
        still_to_save(&mut h);
    }
    hear(&mut h, Msg::Replaced(b.base.clone(), PATH.into(), Ok(())));
    assert!(h.app.turn.is_none(), "its own end not heard");
}

/// While a server saves a.png, the one of the same path of another server is turned and saved as ever:
/// the end of the first takes neither the turn nor the question, and each is written to its own.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn turned_and_saved_while_another_place_saves() {
    if own_folder("save_dialogs::two_places_tests::turned_and_saved_while_another_place_saves") {
        return;
    }
    let (mut h, [a, b]) = two("places-turned");
    show(&mut h, &a);
    turn(&mut h);
    let end_of_a = save(&mut h);
    show(&mut h, &b);
    turn(&mut h);
    let answers = held_answers(&mut h);
    let mut ends = Vec::new();
    h.key_with(Key::S, Modifiers::COMMAND);
    until(&mut h, &answers, &mut ends, "the question", |a, _| a.save_ready.is_some());
    hear(&mut h, end_of_a);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    assert!(h.app.save_ready.is_some() && h.app.turn_unsaved() && h.app.saving.is_empty(), "the question or the turn gone");
    assert_eq!((a.size(), b.size()), ((6, 8), (8, 6)));
    h.key(enter());
    until(&mut h, &answers, &mut ends, "written", |_, ends| ends.len() == 1);
    hear(&mut h, ends.pop().unwrap());
    assert!(h.app.saving.is_empty() && h.app.turn.is_none() && h.app.error.is_none());
    assert_eq!((a.size(), b.size()), ((6, 8), (6, 8)));
}

/// "Try again" of a picture kept for a server, the same path of another one shown and turned: sent to
/// its own, the turn here stays to save.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn try_again_leaves_the_turn_of_another_place() {
    if own_folder("save_dialogs::two_places_tests::try_again_leaves_the_turn_of_another_place") {
        return;
    }
    let (mut h, [a, b]) = two("places-again");
    show(&mut h, &b);
    turn(&mut h);
    kept(&mut h, &a);
    h.key(enter());
    assert!(h.app.kept.is_empty(), "Try again not pressed");
    h.until(|app| app.saving.is_empty(), "sent");
    assert!(h.app.error.is_none(), "{:?}", h.app.error);
    assert_eq!((a.size(), b.size()), ((6, 8), (8, 6)));
    still_to_save(&mut h);
}

/// "Try again" for a server while the same path of another one is being saved: the end of the first
/// does not let the second be deleted or renamed, nor EyeCanSee close under it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn try_again_while_another_place_saves() {
    if own_folder("save_dialogs::two_places_tests::try_again_while_another_place_saves") {
        return;
    }
    let (mut h, [a, b]) = two("places-both");
    show(&mut h, &b);
    turn(&mut h);
    let end_of_b = save(&mut h);
    let answers = held_answers(&mut h);
    kept(&mut h, &a);
    h.key(enter());
    assert_eq!((h.app.kept.len(), h.app.saving.len()), (0, 2), "one of the two not counted");
    let mut ends = Vec::new();
    until(&mut h, &answers, &mut ends, "sent", |_, ends| ends.len() == 1);
    hear(&mut h, ends.pop().unwrap());
    assert!(h.app.saving.len() == 1 && h.app.saving.has(&b.base, PATH), "{:?}", h.app.saving);
    h.app.ask_delete_paths(vec![PATH.into()], false, None);
    assert!(h.app.delete_restore.delete_confirm.is_none() && h.app.notice.take().is_some(), "deleted under its save");
    h.app.ask_rename(Some(PATH.into()));
    assert!(h.app.rename.is_none() && h.app.notice.take().is_some(), "renamed under its save");
    hear(&mut h, end_of_b);
    assert!(h.app.saving.is_empty() && h.app.turn.is_none() && h.app.error.is_none());
    assert_eq!((a.size(), b.size()), ((6, 8), (6, 8)));
}

/// Two saves left, of the same path in two places, the second one written first: each ends its own.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn two_left_end_the_other_way_round() {
    if own_folder("save_dialogs::two_places_tests::two_left_end_the_other_way_round") {
        return;
    }
    let (mut h, [a, b]) = two("places-left");
    show(&mut h, &a);
    turn(&mut h);
    let end_of_a = save(&mut h);
    show(&mut h, &b);
    turn(&mut h);
    let end_of_b = save(&mut h);
    show(&mut h, &a);
    assert_eq!((h.app.left_saves.len(), h.app.saving.len()), (2, 2));
    hear(&mut h, end_of_b);
    assert!(h.app.saving.len() == 1 && h.app.saving.has(&a.base, PATH), "{:?}", h.app.saving);
    assert!(h.app.left_saving(&a.base, PATH) && !h.app.left_saving(&b.base, PATH), "the other one ended");
    hear(&mut h, end_of_a);
    assert!(h.app.saving.is_empty() && h.app.left_saves.is_empty() && h.app.error.is_none());
    assert_eq!((a.size(), b.size()), ((6, 8), (6, 8)));
}

/// Ctrl+S on a picture that is being saved already: said, never nothing; also while it is prepared.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_s_under_a_save_is_told() {
    if own_folder("save_dialogs::two_places_tests::ctrl_s_under_a_save_is_told") {
        return;
    }
    let (_, mut h) = turned("places-told");
    let path = h.app.files()[0].path.clone();
    let text = h.app.i18n.t_args("batch-busy", &[("n", "1"), ("name", "a\\.png")]);
    let _answers = held_answers(&mut h);
    for what in ["prepared", "written"] {
        if what == "written" {
            h.app.drop_saves_prepared();
            h.app.ending.quit_dropped_turn = false;
            h.app.saving.begin(&h.app.base, path.clone());
        } else {
            h.key_with(Key::S, Modifiers::COMMAND);
            h.frame(Vec::new());
            assert!(h.app.turn_leaving() && h.app.notice.is_none(), "not being prepared");
        }
        h.key_with(Key::S, Modifiers::COMMAND);
        h.frame(Vec::new());
        assert!(h.app.notice.as_ref().is_some_and(|n| n.text == text), "{what}: not told");
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        h.key(Key::Escape);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.notice.is_none() && viewed(&h).as_deref() == Some("a.png"), "{what}");
    }
    // The same path of another place is another file: nothing in the way.
    h.app.saving.clear();
    h.app.saving.begin("sftp://elsewhere.invalid/", path);
    assert!(h.app.can_save(), "held by the save of another place");
}

/// The picture held after a save on a place is never drawn for the file of that path of another one,
/// nor one that comes later from the editor of the first; nothing else known by path stays either.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_of_a_place_left_is_shown() {
    if own_folder("save_dialogs::two_places_tests::nothing_of_a_place_left_is_shown") {
        return;
    }
    let (mut h, [a, b]) = two("places-held");
    show(&mut h, &a);
    let turned = crate::transform::Turn::default().then(Op::Cw);
    h.app.held = crate::held::shown(&h.app.full, h.app.viewing, PATH, turned);
    assert!(h.app.held.is_some());
    h.app.real_names.insert(PATH.into(), "a.jpg".into());
    h.app.own_sizes.insert(PATH.into(), [80, 60]);
    h.app.animated.insert(PATH.into());
    h.app.motion.read.insert(PATH.into(), Arc::new(vec![0; 16]));
    let ctx = h.ctx.clone();
    let source = Source { op: b.store.clone(), base: b.base.clone(), dir: "up/".into(), start: None, home: false };
    h.app.opened(&ctx, &b.base, false, Ok(source));
    assert!(h.app.held.is_none(), "the picture of the first held for the second");
    assert!(h.app.real_name(PATH) == PATH && h.app.own_sizes.is_empty() && !h.app.animated.contains(PATH) && h.app.motion.read.is_empty());
    show(&mut h, &b);
    let picture = || crate::mipmap::Halved::of(crate::decode::preview(&image::DynamicImage::new_rgb8(6, 8)));
    hear(&mut h, Msg::Held(a.base.clone(), PATH.into(), picture()));
    assert!(h.app.held.is_none(), "the picture of the editor of the first");
    h.app.on_held(&ctx, &b.base, PATH.into(), picture());
    assert!(h.app.held.is_some(), "not its own either");
}

/// Save as… of a.png shown, Save pressed: the page left writing, and the end of the file, held.
#[track_caller]
fn save_as(h: &mut Harness) -> Msg {
    h.app.open_convert(Some(PATH.into()));
    h.until(|a| a.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "Save as… encoded");
    let answers = held_answers(h);
    let mut w = h.app.convert.take().unwrap();
    let (to, name) = h.app.convert_dest(&w);
    h.app.convert_save(&h.ctx.clone(), &mut w, &to, &name);
    h.app.convert = Some(w);
    let limit = crate::test_wait::limit(crate::test_wait::SECS);
    loop {
        match answers.recv_timeout(limit).expect("the end of Save as…") {
            m @ Msg::Saved(..) => return m,
            m => h.app.tx.send(m).unwrap(),
        }
    }
}

/// Two Save as… of the same path in two places, the page of the first closed (Esc) while it writes:
/// the end of one, whichever comes first and however it goes, is not the other's. The ✕ still waits
/// for that one, and its page, its error and the picture turned under it stay.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn two_save_as_end_each_its_own() {
    if own_folder("save_dialogs::two_places_tests::two_save_as_end_each_its_own") {
        return;
    }
    for case in ["first", "first-failed", "second"] {
        let (mut h, [a, b]) = two(&format!("places-save-as-{case}"));
        show(&mut h, &a);
        let mut end_of_a = save_as(&mut h);
        h.key(Key::Escape);
        assert!(h.app.convert.is_none(), "{case}: the page of the first still open");
        show(&mut h, &b);
        turn(&mut h);
        let end_of_b = save_as(&mut h);
        let paths: Vec<_> = [&end_of_a, &end_of_b].map(|m| if let Msg::Saved(_, asked, Ok(_)) = m { asked.clone() } else { panic!("{case}: not written") }).into();
        assert_eq!(paths[0], paths[1], "{case}: not the same path");
        let waited = |h: &Harness| h.app.ending.quit_jobs.saves.iter().map(|s| s.base.clone()).collect::<Vec<_>>();
        assert_eq!(waited(&h), [a.base.clone(), b.base.clone()], "{case}");
        if case == "second" {
            hear(&mut h, end_of_b);
            assert_eq!(waited(&h), [a.base.as_str()], "{case}: the ✕ waits for the wrong one");
            assert!(h.app.convert.is_none(), "{case}: its own page still open");
            hear(&mut h, end_of_a);
        } else {
            if let ("first-failed", Msg::Saved(_, _, r)) = (case, &mut end_of_a) {
                *r = Err(("error-detail", "made up".into()));
            }
            hear(&mut h, end_of_a);
            assert_eq!(waited(&h), [b.base.as_str()], "{case}: the ✕ waits for the wrong one");
            assert_eq!(h.app.error.take().is_some(), case == "first-failed", "{case}: the error");
            let page = h.app.convert.as_ref().unwrap_or_else(|| panic!("{case}: the page of the second closed"));
            assert!(page.saving.is_some() && page.error_shown().is_none(), "{case}: the page of the second changed");
            assert!(h.app.viewing.is_some() && h.app.turn_unsaved(), "{case}: the viewer under it changed");
            assert!(!h.close() && h.app.ending.quit_jobs.asking, "{case}: the ✕ does not wait for the second");
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            h.key(Key::Escape);
            assert!(!h.app.ending.quit_jobs.asking && h.app.convert.is_some(), "{case}: Keep saving");
            hear(&mut h, end_of_b);
            assert!(h.app.convert.is_none(), "{case}: its own end not heard");
        }
        assert!(h.app.ending.quit_jobs.saves.is_empty() && h.app.error.is_none(), "{case}: {:?}", h.app.error);
        let name = crate::source::name(&paths[0]);
        assert!(a.world.wrote(name).is_some() && b.world.wrote(name).is_some(), "{case}: {name} not in both");
    }
}

/// Two addresses that may lead to one file hold a second save of it back, and only that: each save
/// still ends by its own address. Servers, phones and disks made up.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_file_by_two_addresses_is_held_back() {
    if own_folder("save_dialogs::two_places_tests::one_file_by_two_addresses_is_held_back") {
        return;
    }
    let mut h = Harness::new(&folder("places-addresses", &["b.png"]));
    let one = "sftp://tester@one.invalid/";
    // Made-up servers connected to: two names of one, another one, one by IPv6.
    for (host, peer) in [("name.test", "192.0.2.1"), ("Alias.test", "::ffff:192.0.2.1"), ("other.test", "192.0.2.2"), ("six.test", "2001:db8::1")] {
        super::saving::reached(host, peer.parse().unwrap());
    }
    // Made-up drives: two letters of one share, and one of another.
    crate::network::DRIVES.lock().unwrap().extend([('M', r"\\made-up\photos"), ('N', r"\\MADE-UP\Photos"), ('O', r"\\made-up\films")]);
    for (first, second, held) in [
        ("sftp://tester@name.test/", "sftp://tester@192.0.2.1/", true),
        ("ftp://192.0.2.1/", "sftp://tester@NAME.test:2222/", true),
        ("sftp://tester@name.test/", "ftps://alias.test/", true),
        ("sftp://tester@[2001:db8::1]/", "sftp://tester@six.test/", true),
        ("sftp://tester@name.test/", "sftp://tester@192.0.2.2/", false),
        ("sftp://tester@name.test/", "sftp://tester@other.test/", false),
        // Never connected to.
        ("sftp://tester@never.test/", "sftp://tester@192.0.2.1/", false),
        ("sftp://tester@never.test/", "sftp://tester@unknown.test/", false),
        (one, "ftps://tester@one.invalid/", true),
        ("ftp://one.invalid/", one, true),
        (one, "sftp://tester@ONE.invalid/", true),
        (one, "sftp://tester@one.invalid:22/", true),
        // Another account may see the same folders, or others: held back all the same.
        (one, "sftp://other@one.invalid/", true),
        (r"Z:\", r"\\made-up\photos\", true),
        (r"\\made-up\photos\", r"\\MADE-UP\Photos\", true),
        (one, "sftp://tester@two.invalid/", false),
        (one, "/", false),
        ("mtp://made-up-1/", "mtp://made-up-2/", false),
        ("mtp://one.invalid/", one, false),
        (r"Y:\", r"Z:\", false),
        (r"M:\", r"n:\", true),
        (r"M:\", r"O:\", false),
        (r"M:\", r"Z:\", false),
        (r"\\made-up\photos\", r"\\made-up\films\", false),
    ] {
        h.app.saving.clear();
        h.app.saving.begin(first, PATH);
        h.app.base = second.into();
        assert_eq!(h.app.told_being_saved(PATH), held, "{first} {second}: turned");
        assert_eq!(h.app.notice.take().is_some(), held, "{first} {second}: told");
        assert_eq!((h.app.saves_in(second, PATH), h.app.saves_in(second, "up/")), (held, held), "{first} {second}: deleted, renamed or moved");
        assert!(!h.app.told_being_saved("up/b.png") && !h.app.saves_in(second, "down/"), "{first} {second}: another file");
        h.app.saving.end(second, PATH);
        assert!(h.app.saving.has(first, PATH) && !h.app.saving.has(second, PATH), "{first} {second}: ended by the other address");
    }
}

/// a.png being saved, and the same server opened by another address: there it is neither turned nor
/// saved, and it is told; once the save ended it is, as ever.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn saved_once_through_two_addresses() {
    if own_folder("save_dialogs::two_places_tests::saved_once_through_two_addresses") {
        return;
    }
    let (mut h, [a, _]) = two("places-one-server");
    let other = Place { store: a.store.clone(), world: a.world.clone(), base: "sftp://tester@ONE.invalid:22/".into() };
    show(&mut h, &a);
    turn(&mut h);
    let end_of_a = save(&mut h);
    show(&mut h, &other);
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    assert!(!h.app.turn_unsaved() && h.app.notice.take().is_some(), "turned under the save of the other address");
    // The message is gone, and the keys are the viewer's again.
    let closed = |h: &mut Harness| (0..3).for_each(|_| h.frame(Vec::new()));
    closed(&mut h);
    // Turned already when that save began: Ctrl+S waits for it, and the turn stays to save.
    h.app.turn = crate::transform::Turn::default().then(Op::Cw);
    h.key_with(Key::S, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert_eq!(h.app.saving.len(), 1, "saved twice at once");
    assert!(h.app.notice.take().is_some(), "not told");
    assert!(h.app.turn_unsaved(), "the turn gone");
    closed(&mut h);
    hear(&mut h, end_of_a);
    assert!(h.app.saving.is_empty());
    still_to_save(&mut h);
    let end = save(&mut h);
    hear(&mut h, end);
    assert!(h.app.saving.is_empty() && h.app.turn.is_none() && h.app.error.is_none(), "{:?}", h.app.error);
    assert_eq!(a.size(), (8, 6), "not turned twice");
}

/// "Try again" while the same file is being saved already: told, and the version kept stays with its
/// window, to be sent once that save ended.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn try_again_waits_for_a_save_of_the_file() {
    if own_folder("save_dialogs::two_places_tests::try_again_waits_for_a_save_of_the_file") {
        return;
    }
    let (mut h, [a, _]) = two("places-again-held");
    show(&mut h, &a);
    kept(&mut h, &a);
    h.app.saving.begin(&a.base, PATH);
    h.key(enter());
    assert_eq!((h.app.kept.len(), h.app.notice.take().is_some()), (1, true), "sent under the other save, or not told");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    assert_eq!((h.app.saving.len(), a.size()), (1, (8, 6)));
    h.app.saving.end(&a.base, PATH);
    h.key(enter());
    h.until(|app| app.kept.is_empty() && app.saving.is_empty(), "sent");
    assert_eq!(a.size(), (6, 8));
}

/// "Close anyway" with a photo half sent to a server: the original there is as it was, and the
/// next start offers the photo turned, kept on this computer (`kept::start`).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn closed_anyway_the_photo_is_offered_again() {
    use crate::audit_family_1::{guard, own_folder_phases, phase};
    if own_folder_phases("save_dialogs::two_places_tests::closed_anyway_the_photo_is_offered_again", &[], &["close", "open"]) {
        return;
    }
    if phase() == "open" {
        let mut h = Harness::new(&guard().join("places-anyway"));
        h.until(|a| a.kept_start_asking(), "the photo not sent offered");
        let left = &h.app.kept_start.rows[0].left;
        assert_eq!((h.app.kept_start.rows.len(), left.note.path.as_str(), image::image_dimensions(&left.file).unwrap()), (1, PATH, (6, 8)));
        return;
    }
    let (mut h, [a, _]) = two("places-anyway");
    show(&mut h, &a);
    turn(&mut h);
    let write = crate::replace::seen::meanwhile::held(PATH);
    h.key_with(Key::S, Modifiers::COMMAND);
    h.until(|a| a.save_ready.is_some(), "the question");
    (0..3).for_each(|_| h.frame(Vec::new()));
    h.key(enter());
    h.until(|_| write.begun(), "being sent");
    super::closing_tests::close_anyway(&mut h);
    drop(h);
    assert_eq!(a.size(), (8, 6), "the original touched");
    std::mem::forget(write);
}

/// The same with a drawing of the editor, Overwrite half sent.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn closed_anyway_the_drawing_is_offered_again() {
    use crate::audit_family_1::{guard, own_folder_phases, phase};
    use crate::edit::doc::{Area, Obj, Pt, Shape, Style};
    if own_folder_phases("save_dialogs::two_places_tests::closed_anyway_the_drawing_is_offered_again", &[], &["close", "open"]) {
        return;
    }
    if phase() == "open" {
        let mut h = Harness::new(&guard().join("places-drawn"));
        h.until(|a| a.kept_start_asking(), "the drawing not sent offered");
        let left = &h.app.kept_start.rows[0].left;
        let drawn = image::open(&left.file).unwrap().to_rgb8();
        assert_eq!((h.app.kept_start.rows.len(), left.note.path.as_str(), drawn.get_pixel(4, 3).0), (1, PATH, [255, 0, 0]));
        return;
    }
    let (mut h, [a, _]) = two("places-drawn");
    show(&mut h, &a);
    h.app.settings.edit_main_overwrite = true;
    h.app.open_editor(Some(PATH.into()), crate::edit_page::Tool::Select);
    h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the picture in the editor");
    (0..3).for_each(|_| h.frame(Vec::new()));
    let area = Area { centre: Pt::new(0.0, 0.0), w: 8.0, h: 6.0, rot: 0.0 };
    h.app.editor.as_mut().unwrap().doc.objects.push(Obj { shape: Shape::Cover(area), style: Style { color: [255, 0, 0], ..Style::default() } });
    let write = crate::replace::seen::meanwhile::held(PATH);
    h.key_with(Key::S, Modifiers::COMMAND);
    h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::asking), "the confirmation");
    (0..3).for_each(|_| h.frame(Vec::new()));
    h.key(enter());
    h.until(|_| write.begun(), "being sent");
    super::closing_tests::close_anyway(&mut h);
    drop(h);
    assert_eq!(a.size(), (8, 6), "the original touched");
    std::mem::forget(write);
}
