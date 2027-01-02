//! Save as…: the folder the new file goes into. The original's at first; another one, also on
//! another device, chosen with the folder chooser of Convert… (`folder_pick`, issue #127).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui;

use super::Window;
use crate::App;
use crate::folder_pick::{Picker, pick_ui};
use crate::opening::{self, Opened};
use crate::source::{self, Store};

/// A folder other than the original's.
#[derive(Clone)]
pub(crate) struct Folder {
    pub store: Store,
    pub base: String,
    pub dir: String,
    /// The names already there, read in the background once chosen: the page says before saving
    /// which name the file will get (`write_free` checks again when writing).
    names: Arc<Mutex<Option<HashSet<String>>>>,
}

impl Folder {
    fn new(s: source::Source, rt: &tokio::runtime::Handle, ctx: &egui::Context) -> Folder {
        let names: Arc<Mutex<Option<HashSet<String>>>> = Arc::default();
        let (store, base, dir, slot, ctx) = (s.op.clone(), s.base.clone(), s.dir.clone(), names.clone(), ctx.clone());
        rt.spawn(async move {
            let r = store.names(&dir).await;
            if r.is_ok() {
                crate::address_log::opened(&base, &dir);
            }
            log!("save as: {} names in {dir:?}", r.as_ref().map_or(0, HashSet::len));
            *slot.lock().unwrap() = Some(r.unwrap_or_default());
            ctx.request_repaint();
        });
        Folder { store: s.op, base: s.base, dir: s.dir, names }
    }

    /// The folder chosen (`App::pick_folder`); `None` when it is the original's (`base`, `dir`), which
    /// needs nothing more.
    pub(crate) fn chosen(found: Found, base: &str, dir: &str, rt: &tokio::runtime::Handle, ctx: &egui::Context) -> Result<Option<Folder>, source::Error> {
        let address = crate::address_log::for_log(&found.0);
        let folder = other_folder(found, base, dir)?;
        log!(told: "save as: folder {address}");
        Ok(folder.map(|s| Folder::new(s, rt, ctx)))
    }

    /// `name` if free there, otherwise the first free one beside it (`free_name`), from the names
    /// read without copying them (audit 3.10: at every frame); `name` while they are being read.
    pub(crate) fn free(&self, name: &str) -> String {
        self.names.lock().unwrap().as_ref().map_or_else(|| name.to_string(), |set| self.store.free_name(set, name))
    }
}

impl Window {
    /// The place the image is in: the editor's (`place`), or the source open (`open`).
    pub(crate) fn original_base<'a>(&'a self, open: &'a str) -> &'a str {
        self.place.as_ref().map_or(open, |p| p.base.as_str())
    }

    /// The place the new file goes to: the folder chosen, or the image's.
    pub(crate) fn dest_base<'a>(&'a self, open: &'a str) -> &'a str {
        self.folder.as_ref().map_or_else(|| self.original_base(open), |f| f.base.as_str())
    }

    /// The folder the new file goes into: the one chosen, or the original's.
    pub(crate) fn dest_dir(&self) -> String {
        self.folder.as_ref().map_or_else(|| source::parent(&self.path), |f| f.dir.clone())
    }

    /// The store the new file is written to by the page itself, a phone with its session of now;
    /// `None`: the source open (`Loader::save`).
    pub(crate) fn dest_store(&self) -> Option<Store> {
        self.folder.as_ref().map(|f| &f.store).or(self.place.as_ref().map(|p| &p.store)).map(Store::in_use)
    }

    /// The folder chooser, or the question on a picture too large for the memory, is open over
    /// the page: Enter and Esc answer it.
    pub fn asking(&self) -> bool {
        self.picker.is_some() || crate::view_memory::asked(self.original.as_ref()).is_some() || self.large().is_some()
    }

    /// The folder chooser is open, with no name typed over it: Tab and the arrows go through it
    /// (`App::asking_keys`).
    pub fn picking(&self) -> bool {
        self.picker.as_ref().is_some_and(|p| p.naming().is_none())
    }

    /// A new folder's name is typed over the folder chooser: the keys go to its field (`App::forms`).
    pub fn naming(&self) -> bool {
        self.picker.as_ref().is_some_and(|p| p.naming().is_some())
    }
}

impl App {
    /// The folder chooser, after Browse…; once a folder is chosen, the new file goes there.
    pub(super) fn convert_pick(&mut self, ctx: &egui::Context, w: &mut Window) {
        let rt = self.rt.handle().clone();
        if std::mem::take(&mut w.browse) {
            let shown = crate::navigation::shown(w.dest_base(&self.base), &w.dest_dir());
            w.picker = Some(Picker::open(&shown, &rt, ctx));
        }
        let Some(found) = self.pick_folder(ctx, &mut w.picker, &mut w.opening) else { return };
        match Folder::chosen(found, w.original_base(&self.base), &source::parent(&w.path), &rt, ctx) {
            Ok(folder) => (w.folder, w.error) = (folder, None),
            Err((id, detail)) => w.error = Some(self.i18n.error(id, &detail)),
        }
    }

    /// The folder chooser of a Save as… (`picker`), drawn while it is open; the folder chosen, once it
    /// has answered (`later` until then). Chosen or cancelled, it is closed.
    pub(crate) fn pick_folder(&mut self, ctx: &egui::Context, picker: &mut Option<Picker>, later: &mut Option<Opening>) -> Option<Found> {
        let Some(p) = picker.as_mut() else { return opened_later(later, ctx) };
        let rt = self.rt.handle().clone();
        let id = "save-as-pick";
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, id);
        let places = self.pick_places();
        let mut picked = None;
        egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
            ui.set_width(680.0);
            picked = pick_ui(ui, p, &places, &self.i18n, &rt, keys, &mut self.key_answer);
        });
        let choice = picked?;
        *picker = None;
        open_folder(choice?, later, &rt, ctx)
    }
}

/// A folder for new files whose disk, a share, has not answered yet: opened away from the window
/// (`opening`), and used when it answers.
pub(crate) struct Opening {
    pub address: String,
    job: opening::Job,
    since: Instant,
}

/// What opening a folder for new files gave, with its address.
pub(crate) type Found = (String, Opened);

/// Opens `address`, a folder for new files, waiting a moment for it; one that has not answered by then is
/// in `later` (`opened_later`), in place of the one that was there.
pub(crate) fn open_folder(address: String, later: &mut Option<Opening>, rt: &tokio::runtime::Handle, ctx: &egui::Context) -> Option<Found> {
    *later = None;
    if !opening::away(&address) {
        let opened = crate::stick::opened(&address);
        return Some((address, opened));
    }
    let job = opening::start(&address, rt, ctx);
    let Some(opened) = job.first(opening::FIRST_WAIT) else {
        log!(told: "folder {}: no answer yet, the window goes on", crate::address_log::for_log(&address));
        *later = Some(Opening { address, job, since: Instant::now() });
        return None;
    };
    let opened = crate::stick::opened_as(&address, opened);
    Some((address, opened))
}

/// What the folder of `later` gave, once it has answered; a share of the network is given up as
/// one opened in the grid (`App::poll_opening`).
pub(crate) fn opened_later(later: &mut Option<Opening>, ctx: &egui::Context) -> Option<Found> {
    let o = later.as_ref()?;
    let opened = match o.job.ready() {
        Some(opened) => crate::stick::opened_as(&o.address, opened),
        None if crate::share_wait::network_address(&o.address) => {
            let left = crate::share_wait::left(o.since, Instant::now());
            if !left.is_zero() {
                ctx.request_repaint_after(left);
                return None;
            }
            Err((source::NETWORK_UNREACHED, crate::address::typed_covered(&o.address)))
        }
        None => return None,
    };
    Some((later.take()?.address, opened))
}

/// The folder at `address`, as opening it gave (`opened`); `None` when it is the original's (`base`,
/// `dir`), which needs nothing more.
fn other_folder((address, opened): Found, base: &str, dir: &str) -> Result<Option<source::Source>, source::Error> {
    let s = opened?;
    if s.start.is_some() {
        return Err(("batch-not-folder", address));
    }
    Ok((s.base != base || s.dir != dir).then_some(s))
}

/// `address` as it fits (`fits`), with "…" in place of its start: its last folders say where the
/// file goes. Cut before a folder's name; inside the last one when not even that fits.
fn cut_start(address: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(address) {
        return address.to_string();
    }
    let from = |at: usize| format!("…{}", &address[at..]);
    let mut folders = address.char_indices().filter(|&(at, c)| at > 0 && at + 1 < address.len() && matches!(c, '/' | '\\'));
    if let Some(short) = folders.by_ref().map(|(at, _)| from(at)).find(|s| fits(s)) {
        return short;
    }
    let letters: Vec<usize> = address.char_indices().map(|(at, _)| at).collect();
    from(letters.get(letters.partition_point(|&at| !fits(&from(at)))).copied().unwrap_or(address.len()))
}

/// The address of a folder in the room left, a long one cut at its start (`cut_start`): whole when
/// pointed at and for a screen reader.
pub(crate) fn address_line(ui: &mut egui::Ui, address: &str) {
    let room = ui.available_width();
    let fits = |s: &str| egui::WidgetText::from(s).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x <= room;
    let line = cut_start(address, fits);
    crate::theme::one_line(ui, egui::RichText::new(line).strong(), address).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, address));
}

/// The folder the file goes into, and Browse… (off while saving, `on`) to choose another: `true` when
/// it is pressed (the chooser opens after drawing). In the Save as… of the pages of a PDF; the page
/// of Save as… has its own (`panel`).
#[cfg(any(test, feature = "pdf"))]
pub(crate) fn folder_row(ui: &mut egui::Ui, i18n: &crate::i18n::I18n, shown: &str, on: bool) -> bool {
    let address = |ui: &mut egui::Ui, room: f32| {
        ui.scope(|ui| {
            ui.set_max_width(room);
            address_line(ui, shown);
        });
    };
    let (mut under, mut browse) = (false, false);
    ui.horizontal(|ui| {
        ui.label(i18n.t("convert-folder"));
        // What the row leaves after the button; with less than 80 points the address goes on the
        // row under it: Browse… went past the window's edge in a narrow window (G2, 30/11).
        let room = ui.available_width() - 110.0;
        under = room < 80.0;
        if !under {
            address(ui, room);
        }
        browse = ui.add_enabled(on, egui::Button::new(i18n.t("batch-browse"))).clicked();
    });
    if under {
        address(ui, ui.available_width());
    }
    browse
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long address keeps its last folders (D236 of 24/12), on Windows too; a last folder too
    /// long keeps its end; a short address stays. Made-up folders.
    #[test]
    fn a_long_address_is_cut_at_its_start() {
        let most = |n: usize| move |s: &str| s.chars().count() <= n;
        assert_eq!(cut_start("/home/pdf/", most(12)), "/home/pdf/");
        assert_eq!(cut_start("/made-up/long/pdf/extra/", most(12)), "…/pdf/extra/");
        assert_eq!(cut_start("/made-up/long/pdf/extra/", most(11)), "…/extra/");
        assert_eq!(cut_start("C:\\made-up\\long\\pdf\\extra\\", most(12)), "…\\pdf\\extra\\");
        assert_eq!(cut_start("/made-up/àèìòùàèìòù/", most(5)), "…ìòù/");
        assert_eq!(cut_start("/made-up/", |_| false), "…");
    }

    /// The row of a long folder: its end is seen, with the whole address in one tooltip (two came
    /// up, ours and egui's), wherever the row puts the address.
    #[test]
    fn a_long_folder_shows_its_end_and_one_tooltip() {
        let shown = format!("/{}pdf/extra/", "made-up folder/".repeat(12));
        let i18n = crate::i18n::I18n::new("en");
        for (width, at) in [(420.0, egui::pos2(150.0, 10.0)), (180.0, egui::pos2(40.0, 36.0))] {
            let seen = crate::theme::tests::texts_pointed(at, |ui| {
                ui.set_max_width(width);
                folder_row(ui, &i18n, &shown, true);
            });
            assert!(seen.iter().any(|s| s.starts_with('…') && s.ends_with("/pdf/extra/")), "{width}: {seen:?}");
            assert_eq!(seen.iter().filter(|s| **s == shown).count(), 1, "{width}: {seen:?}");
        }
    }

    fn found(folder: &std::path::Path) -> Found {
        let address = folder.to_string_lossy().into_owned();
        let opened = crate::stick::opened(&address);
        (address, opened)
    }

    /// Issue #127: the folder chosen is used unless it is the original's; a file is not a folder.
    #[test]
    fn another_folder_or_the_originals() {
        let root = std::env::temp_dir().join(format!("eyecansee-save-as-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("there")).unwrap();
        std::fs::write(root.join("a.jpg"), b"x").unwrap();
        std::fs::write(root.join("a.txt"), b"x").unwrap();
        let here = source::open(&root.to_string_lossy()).unwrap();
        let other = |p: &str| other_folder(found(&root.join(p)), &here.base, &here.dir);
        assert!(other("").unwrap().is_none());
        let there = other("there").unwrap().unwrap();
        assert_eq!(there.dir, format!("{}there/", here.dir));
        assert_eq!(other("a.jpg").err().map(|e| e.0), Some("batch-not-folder"));
        assert_eq!(other("a.txt").err().map(|e| e.0), Some("batch-not-folder"));
        assert!(other("gone").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The folder chosen on a stick pulled out meanwhile (Save as…, the pages of a PDF): said of the
    /// disk, not as an address to check; a folder deleted, its disk there, as before.
    #[test]
    fn a_folder_on_a_stick_pulled_out_says_the_disk() {
        let root = std::env::temp_dir().join(format!("eyecansee-save-as-stick-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("stick").join("out")).unwrap();
        std::fs::create_dir_all(root.join("here")).unwrap();
        // On Windows a disk is told gone only if it was seen (`win_root::seen_here`), as here.
        crate::devices::on_network(&root);
        let said = |dir: &str, name: &str| other_folder(found(&root.join(dir).join(name)), "", "").err();
        assert_eq!(said("stick", "out"), None);
        crate::stick::pretend::pull(&root.join("stick"));
        let (pulled, deleted) = (said("stick", "out"), said("here", "gone"));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(pulled, Some(("error-detail", crate::stick::GONE.to_string())));
        assert_eq!(deleted.map(|e| e.0), Some(source::ADDRESS_MISSING));
    }

    /// Issue #127: the file goes into the folder chosen, with its names; otherwise beside the
    /// original, in the editor's place when opened from the editor.
    #[test]
    fn where_the_file_goes() {
        let root = std::env::temp_dir().join(format!("eyecansee-save-as-dest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("b.png"), b"x").unwrap();
        let mut w = Window::new("p/a.jpg".into());
        assert_eq!((w.dest_dir(), w.dest_base("/"), w.dest_store().is_none()), ("p/".into(), "/", true));
        let server = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&root.to_string_lossy())).unwrap());
        w.place = Some(crate::edit_page::Place { store: server, base: "sftp://u@server/".into() });
        assert_eq!((w.dest_dir(), w.dest_base("/"), w.dest_store().is_some()), ("p/".into(), "sftp://u@server/", true));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ctx = egui::Context::default();
        let f = Folder::new(source::open(&root.to_string_lossy()).unwrap(), rt.handle(), &ctx);
        crate::test_wait::Wait::new().until("the names of the folder", || f.names.lock().unwrap().is_some());
        assert!(f.names.lock().unwrap().as_ref().unwrap().contains("b.png"));
        let dir = f.dir.clone();
        w.folder = Some(f);
        // The base of this computer: "/" here, the drive (as "C:\\") on Windows.
        let base = if cfg!(windows) { root.to_string_lossy()[..3].to_string() } else { "/".to_string() };
        assert_eq!((w.dest_dir(), w.dest_base("/"), w.original_base("/")), (dir, base.as_str(), "sftp://u@server/"));
        assert_eq!(w.folder.as_ref().unwrap().free("b.png"), "b (2).png");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #311: the folder chooser of Save as… is gone through with the keys (Piero, 24/11, W3.4):
    /// with nothing focused Tab gives the keyboard to its controls and goes on, the arrows move
    /// on; the page and the chooser stay.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_folder_chooser_takes_the_keys() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::Key;
        if own_folder("convert::folder::tests::the_folder_chooser_takes_the_keys") {
            return;
        }
        let dir = folder("save-as-keys", &["a.png"]);
        std::fs::create_dir_all(dir.join("Inside")).unwrap();
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.frame(Vec::new());
        h.app.convert.as_mut().unwrap().browse = true;
        let picker = |app: &App| app.convert.as_ref().and_then(|w| w.picker.clone());
        h.until(|app| picker(app).is_some_and(|p| p.dirs_listed()), "the chooser open and listed");
        h.blur();
        h.frame(Vec::new());
        let focused = |h: &Harness| h.ctx.memory(|m| m.focused());
        let mut seen = std::collections::HashSet::new();
        for i in 1..=4 {
            h.key(Key::Tab);
            h.frame(Vec::new());
            assert!(focused(&h).is_some(), "Tab pressed {i} times: nothing has the keyboard");
            seen.extend(focused(&h));
        }
        assert!(seen.len() >= 3, "Tab went through {} controls", seen.len());
        assert!(picker(&h.app).is_some(), "the chooser closed");
        crate::window_keys::both_ways(&mut h, "folder chooser of Save as", 4);
        // Up from where Tab left it, then down again: the arrows move between its controls.
        let before = focused(&h);
        h.key(Key::ArrowUp);
        h.frame(Vec::new());
        let up = focused(&h);
        h.key(Key::ArrowDown);
        h.frame(Vec::new());
        assert!(up.is_some() && (up != before || focused(&h) != up), "the arrows moved nothing");
        assert!(picker(&h.app).is_some(), "the chooser closed");
    }

    /// #311: in Save as…, the name of a new folder in the folder chooser takes what is typed (the
    /// chooser's keys were all dropped, as a question's: nothing could be written); Enter makes
    /// the folder and goes into it; Esc leaves the name, and the chooser and the page stay.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn new_folder_named_from_save_as() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::{Event, Key};
        if own_folder("convert::folder::tests::new_folder_named_from_save_as") {
            return;
        }
        let dir = folder("save-as-new-folder", &["a.png"]);
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.frame(Vec::new());
        h.app.convert.as_mut().unwrap().browse = true;
        let picker = |app: &App| app.convert.as_ref().and_then(|w| w.picker.clone());
        h.until(|app| picker(app).is_some(), "the chooser open");
        let ask = |h: &mut Harness| {
            h.app.convert.as_mut().and_then(|w| w.picker.as_mut()).unwrap().ask_name(&crate::i18n::I18n::new("en"));
            for _ in 0..3 {
                h.frame(Vec::new());
            }
        };
        ask(&mut h);
        h.frame(vec![Event::Text("Trips".into())]);
        assert_eq!(picker(&h.app).as_ref().and_then(Picker::naming), Some("Trips"), "what was typed did not reach the name");
        h.key(Key::Enter);
        h.until(|app| picker(app).is_some_and(|p| p.address().ends_with("Trips/")), "the folder made and gone into");
        assert!(dir.join("Trips").is_dir());
        ask(&mut h);
        h.key(Key::Escape);
        h.frame(Vec::new());
        let p = picker(&h.app);
        assert!(p.as_ref().is_some_and(|p| p.naming().is_none()), "Esc did not leave the name, or closed the chooser");
    }

    /// The folder chosen is on a share that does not answer: the window goes on, and Save waits
    /// for it, so that the file does not go beside the original instead.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_that_does_not_answer_leaves_the_window_free() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::folder::tests::a_folder_that_does_not_answer_leaves_the_window_free") {
            return;
        }
        let dir = folder("save-as-share", &["a.png"]);
        let there = folder("save-as-share-there", &[]);
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the new file made");
        let (rt, ctx) = (h.app.rt.handle().clone(), h.ctx.clone());
        h.app.convert.as_mut().unwrap().picker = Some(Picker::open(&there.to_string_lossy(), &rt, &ctx));
        h.until(|app| app.convert.as_ref().unwrap().picker.as_ref().is_some_and(Picker::dirs_listed), "the folder listed");
        let held = crate::opening::hold_openings();
        h.blur();
        h.key(egui::Key::Enter);
        h.frame(Vec::new());
        let w = h.app.convert.as_ref().unwrap();
        assert!(w.picker.is_none(), "the chooser still open");
        assert!(w.folder.is_none(), "the window waited for the share");
        let save = h.app.i18n.t("convert-save");
        let at = h.painted.iter().find(|(t, _)| *t == save).expect("no Save").1.center();
        h.click(at);
        h.frame(Vec::new());
        assert!(h.app.convert.as_ref().is_some_and(|w| w.saving.is_none()), "saved before the folder answered");
        drop(held);
        h.until(|app| app.convert.as_ref().is_some_and(|w| w.folder.is_some()), "the folder once it answered");
        assert!(h.app.convert.as_ref().unwrap().dest_dir().ends_with("save-as-share-there/"));
        h.frame(Vec::new());
        h.click(at);
        h.until(|app| app.convert.is_none(), "saved");
        let names = |dir: &std::path::Path| std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!((names(&dir), names(&there)), (vec!["a.png".to_string()], vec!["a.jpg".to_string()]));
    }
}
