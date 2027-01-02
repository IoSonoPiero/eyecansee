//! A folder chosen inside EyeCanSee, among the same devices as the left panel. The system window
//! did not reach a phone opened directly (on KDE it cannot see it at all) and on GNOME it went
//! through the slow gvfs path.

use std::sync::{Arc, Mutex};

use eframe::egui;
use tokio::runtime::Handle;

use crate::App;
use crate::i18n::I18n;
use crate::icons::{self, Icon};
use crate::opening;
use crate::source::{self, Store};
use crate::confirm::FollowArea;

/// Height of the two columns, in points.
const HEIGHT: f32 = 340.0;

type Dirs = Arc<Mutex<Option<Result<Vec<String>, source::Error>>>>;

#[cfg(test)]
thread_local! {
    /// Names of subfolders copied by the chooser on this thread: the one clicked (audit 1.14: all
    /// of them were copied to draw them, at every frame).
    static COPIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The subfolders drawn by the chooser on this thread, and whether each has the keyboard (R2,
    /// audit 1.14: all of them were drawn at every frame, also out of view).
    static DRAWN: std::cell::RefCell<Vec<(String, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The folder being looked at and its subfolders, read in the background.
#[derive(Clone)]
pub struct Picker {
    base: String,
    /// `None` until a place opens.
    store: Option<Store>,
    /// A place of this computer on its way, by its address: a share that does not answer held the
    /// window (audit 30/12 N04.2, `opening`).
    opening: Option<(String, opening::Job)>,
    dir: String,
    dirs: Dirs,
    /// The address it opened at, until its first listing answers: if that fails, the home
    /// folder instead (a phone unplugged since it was chosen opens, then fails to list).
    first: Option<String>,
    /// The folder a server starts in, once it answers (`go_home`).
    found: Arc<Mutex<Option<String>>>,
    /// New folder: the name being typed, and whether its window opens this frame.
    naming: Option<(String, bool)>,
    /// The folder made (gone into once it answers), or why not.
    made: Arc<Mutex<Option<Result<String, source::Error>>>>,
    made_error: Option<source::Error>,
    /// Whether each folder tells capitals apart, for New folder (#434).
    folds: crate::name_case::Folds,
}

/// Where the chooser can jump to: home, the computer, each device, each saved server.
pub struct Place {
    icon: Icon,
    label: String,
    address: String,
}

impl Picker {
    /// At `address`; if it cannot be read (a phone unplugged since it was chosen, a folder gone),
    /// at the home folder (`settle`). An error is shown in place of the folders only for a place
    /// chosen in the window, or if the home folder fails too.
    pub fn open(address: &str, rt: &Handle, ctx: &egui::Context) -> Picker {
        let mut p = Picker { base: String::new(), store: None, opening: None, dir: String::new(), dirs: Arc::default(), first: None, found: Arc::default(), naming: None, made: Arc::default(), made_error: None, folds: Default::default() };
        p.place(address, rt, ctx);
        p.first = Some(p.address());
        p
    }

    /// Once the first listing answers: if it failed and the window is still there, `home` (the
    /// home folder; a folder of its own in the test, whose runner never finished listing its home).
    fn settle(&mut self, home: Option<std::path::PathBuf>, rt: &Handle, ctx: &egui::Context) {
        if let Some((address, opened)) = self.opening.as_ref().and_then(|(address, job)| Some((address.clone(), job.ready()?))) {
            self.placed(opened, rt, ctx);
            if self.first.as_ref() == Some(&address) {
                self.first = Some(self.address());
            }
        }
        if let Some(dir) = self.found.lock().unwrap().take() {
            self.dir = dir;
        }
        let made = self.made.lock().unwrap().take();
        match made {
            Some(Ok(dir)) => self.go(dir, rt, ctx),
            Some(Err(e)) => self.made_error = Some(e),
            None => {}
        }
        let failed = match &*self.dirs.lock().unwrap() {
            None => return,
            Some(r) => r.is_err(),
        };
        let first = self.first.take();
        if failed
            && first == Some(self.address())
            && let Some(home) = home
        {
            log!("pick: {first:?} cannot be read, the home folder instead");
            self.place(&home.to_string_lossy(), rt, ctx);
        }
    }

    fn place(&mut self, address: &str, rt: &Handle, ctx: &egui::Context) {
        log!(told: "pick place {}", crate::address_log::for_log(address));
        if !opening::away(address) {
            return self.placed(source::open(address), rt, ctx);
        }
        let job = opening::start(address, rt, ctx);
        match job.first(opening::FIRST_WAIT) {
            Some(opened) => self.placed(opened, rt, ctx),
            None => {
                self.leave();
                self.opening = Some((address.to_string(), job));
            }
        }
    }

    /// What opening a place gave.
    fn placed(&mut self, opened: opening::Opened, rt: &Handle, ctx: &egui::Context) {
        match opened {
            Ok(s) => {
                (self.base, self.store) = (s.base, Some(s.op));
                if s.home { self.go_home(rt, ctx) } else { self.go(s.dir, rt, ctx) }
            }
            Err(e) => {
                self.leave();
                *self.dirs.lock().unwrap() = Some(Err(e));
            }
        }
    }

    /// Nothing more of the folder looked at until now, not even one being made in it: its answer went
    /// to the next one (audit 30/12 N51.4).
    fn leave(&mut self) {
        (self.dirs, self.found, self.made) = (Arc::default(), Arc::default(), Arc::default());
        (self.opening, self.naming, self.made_error) = (None, None, None);
    }

    /// Into `dir`: its subfolders are read in the background. A new slot each time, so an
    /// answer arriving late for the folder left behind goes nowhere.
    fn go(&mut self, dir: String, rt: &Handle, ctx: &egui::Context) {
        self.leave();
        let dirs = self.dirs.clone();
        self.dir = dir.clone();
        let Some(store) = self.store.clone() else { return };
        let (base, ctx) = (self.base.clone(), ctx.clone());
        rt.spawn(async move {
            let r = store.list(&dir).await.map(|l| l.dirs);
            if r.is_ok() {
                crate::address_log::opened(&base, &dir);
            }
            log!("pick {dir:?}: {:?}", r.as_ref().map(Vec::len));
            *dirs.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    /// What is wrong with `name` for a new folder here, as for New folder in the grid (the files
    /// of the folder are not listed here: the server says so if one has that name).
    fn name_problem(&self, name: &str, i18n: &I18n) -> Option<String> {
        let folds = self.folds.of(&self.base, &self.dir);
        let dirs = self.dirs.lock().unwrap();
        let taken = dirs.as_ref().and_then(|r| r.as_ref().ok()).and_then(|d| crate::name_case::taken(d.iter().map(|p| source::name(p)), name, None, folds));
        crate::file_dialogs::name_problem_in(self.store.as_ref(), &self.dir, folds, name, taken.is_some()).map(|id| i18n.t(id))
    }

    /// Asks the place whether the folder here tells capitals apart, once per window
    /// (`name_case::Folds`; `fresh`: its first frame).
    fn ask_folds(&self, rt: &Handle, ctx: &egui::Context, fresh: bool) {
        let Some(store) = self.store.clone() else { return };
        let names = || self.dirs.lock().unwrap().as_ref().and_then(|r| r.as_ref().ok()).map(|d| d.iter().map(|p| source::name(p).to_string()).collect());
        if let Some(task) = self.folds.ask(ctx, (&self.base, store), (&self.dir, fresh), names) {
            rt.spawn(task);
        }
    }

    /// The folder `name` made in the folder looked at, in the background (`settle` goes into it).
    fn make(&mut self, name: &str, rt: &Handle, ctx: &egui::Context) {
        let Some(store) = self.store.clone() else { return };
        let (made, ctx, path) = (self.made.clone(), ctx.clone(), format!("{}{name}/", self.dir));
        (self.naming, self.made_error) = (None, None);
        rt.spawn(async move {
            let r = crate::stick::undone(&store, &path, store.create_dir(&path).await).await.map(|()| path.clone());
            log!("pick: new folder {path:?}: {:?}", r.as_ref().err());
            *made.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    /// A server opened without a folder: into the folder it starts in, as the grid does
    /// (`loader.home`). Its root may not be readable: a Hetzner Storage Box refuses "/" over SFTP.
    fn go_home(&mut self, rt: &Handle, ctx: &egui::Context) {
        self.leave();
        let (dirs, found) = (self.dirs.clone(), self.found.clone());
        self.dir = String::new();
        let Some(store) = self.store.clone() else { return };
        let ctx = ctx.clone();
        rt.spawn(async move {
            let home = match &store {
                Store::Sftp(server) => server.home().await,
                Store::Ftp(server) => server.home().await,
                _ => Ok(String::new()),
            };
            let r = match home {
                Ok(home) => {
                    let r = store.list(&home).await.map(|l| l.dirs);
                    log!("pick home {home:?}: {:?}", r.as_ref().map(Vec::len));
                    *found.lock().unwrap() = Some(home);
                    r
                }
                Err(e) => Err(e),
            };
            *dirs.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    /// Its folders are listed (or failed): what is in it can be gone through.
    #[cfg(test)]
    pub(crate) fn dirs_listed(&self) -> bool {
        self.dirs.lock().unwrap().is_some()
    }

    /// The name of a new folder being typed, if any.
    pub(crate) fn naming(&self) -> Option<&str> {
        self.naming.as_ref().map(|(name, _)| name.as_str())
    }

    /// New folder: its name asked, a free one proposed as in the grid.
    pub(crate) fn ask_name(&mut self, i18n: &I18n) {
        let taken = self.dirs.lock().unwrap().as_ref().and_then(|r| r.as_ref().ok()).map(|d| d.iter().map(|p| source::name(p).to_string()).collect()).unwrap_or_default();
        self.naming = Some((source::free_name(&taken, &i18n.t("new-folder-name")), true));
    }

    /// As the address bar takes it; of the place on its way, if any.
    pub fn address(&self) -> String {
        self.opening.as_ref().map_or_else(|| crate::navigation::shown(&self.base, &self.dir), |(address, _)| address.clone())
    }
}

impl App {
    pub(crate) fn pick_places(&self) -> Vec<Place> {
        let mut places = Vec::new();
        if let Some(home) = std::env::home_dir() {
            let home = home.to_string_lossy().into_owned();
            places.push(Place { icon: Icon::Home, label: self.i18n.t("pick-home"), address: home });
        }
        // No "This computer" (/) on Linux: next to the home folder it looked like the same place,
        // and it is two clicks up from there.
        // Unmounted partitions have no folder to choose yet.
        for d in self.devices.iter().filter(|d| d.block.is_none()) {
            let icon = if d.phone { Icon::Phone } else if d.internal { Icon::InternalDisk } else { Icon::Disk };
            places.push(Place { icon, label: d.name.clone(), address: d.path.clone() });
        }
        // The saved servers (File > Server manager), as in the left panel.
        for s in &self.saved_servers {
            if let Some(address) = s.address() {
                places.push(Place { icon: Icon::Server, label: s.name.clone(), address });
            }
        }
        places
    }
}

/// The chooser; `Some(Some(address))` once a folder is chosen, `Some(None)` cancelled.
/// `keys`: Enter and Esc from the window; `key`, those left for the new folder's name over it
/// (`App::key_answer`).
pub fn pick_ui(ui: &mut egui::Ui, p: &mut Picker, places: &[Place], i18n: &I18n, rt: &Handle, keys: Option<bool>, key: &mut Option<bool>) -> Option<Option<String>> {
    let ctx = ui.ctx().clone();
    p.settle(std::env::home_dir(), rt, &ctx);
    crate::theme::title(ui, i18n.t("pick-title"));
    ui.add_space(8.0);
    // The place the folder looked at is in: the longest address in front of it.
    let current = p.address();
    let at = places.iter().enumerate().filter(|(_, pl)| current.starts_with(&pl.address)).max_by_key(|(_, pl)| pl.address.len()).map(|(i, _)| i);
    ui.horizontal_top(|ui| {
        boxed(ui, 160.0, |ui| {
            egui::ScrollArea::vertical().id_salt("pick-places").auto_shrink([false, false]).show_follow(ui, |ui| {
                for (i, place) in places.iter().enumerate() {
                    let label = (icons::image(&ctx, place.icon, 16.0), place.label.as_str());
                    if ui.selectable_label(at == Some(i), label).on_hover_text(&place.address).clicked() {
                        p.place(&place.address, rt, &ctx);
                    }
                }
            });
        });
        // What is left of the row, less the margins of the box.
        boxed(ui, ui.available_width() - 18.0, |ui| folders_ui(ui, p, i18n, rt));
    });
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);
    // Not before the folder answers: a server's starting folder is known only then.
    let answered = p.dirs.lock().unwrap().is_some();
    // While a new folder's name is typed, Enter and Esc are its own.
    let keys = keys.filter(|_| p.naming.is_none());
    let mut answer = keys.filter(|&yes| answered || !yes).map(|yes| yes.then(|| p.address()));
    ui.horizontal(|ui| {
        let ok = crate::theme::main_button(ui, i18n.t("pick-use"));
        if ui.add_enabled(answered, ok).clicked() {
            answer = Some(Some(p.address()));
        }
        if ui.button(i18n.t("delete-no")).clicked() {
            answer = Some(None);
        }
    });
    naming_window(&ctx, p, i18n, rt, key);
    answer
}

/// A framed column. Fixed sizes: in a modal window the columns would otherwise grow without end.
fn boxed(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    // Top to bottom: the row around would lay the items side by side.
    egui::Frame::group(ui.style()).inner_margin(8.0).show(ui, |ui| {
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            ui.set_width(width);
            ui.set_height(HEIGHT);
            add(ui);
        });
    });
}

/// The folder looked at, the way up, and its subfolders: a click goes in.
fn folders_ui(ui: &mut egui::Ui, p: &mut Picker, i18n: &I18n, rt: &Handle) {
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        let up = egui::Button::image(icons::line(ui, icons::Line::Up, 16.0));
        if ui.add_enabled(!p.dir.is_empty() && p.opening.is_none(), up).on_hover_text(i18n.t("pick-up")).clicked() {
            p.go(source::parent(&p.dir), rt, &ctx);
        }
        // Not among the storages of a phone opened directly, as New folder in the grid.
        let listed = matches!(&*p.dirs.lock().unwrap(), Some(Ok(_)));
        let can = listed && p.naming.is_none() && !(p.base.starts_with("mtp://") && p.dir.is_empty());
        let new = egui::Button::image(icons::line(ui, icons::Line::NewFolder, 16.0));
        if ui.add_enabled(can, new).on_hover_text(i18n.t("menu-new-folder")).clicked() {
            p.ask_name(i18n);
        }
        crate::convert::folder::address_line(ui, &p.address());
    });
    if let Some(e) = &p.made_error {
        crate::error_bar::inline(ui, &i18n.error(e.0, &e.1));
    }
    ui.add_space(2.0);
    ui.separator();
    // Drawn from the list itself, not from a copy made at every frame (audit 1.14); the folder
    // clicked is gone into once the list is let go (`go` puts the new one there).
    let shared = p.dirs.clone();
    let dirs = shared.lock().unwrap();
    let mut clicked = None;
    egui::ScrollArea::vertical().id_salt("pick-dirs").auto_shrink([false, false]).show_follow(ui, |ui| match &*dirs {
        None => {
            ui.spinner();
        }
        Some(Err((id, detail))) => {
            crate::error_bar::inline(ui, &i18n.error(id, detail));
        }
        Some(Ok(dirs)) if dirs.is_empty() => {
            ui.weak(i18n.t("pick-empty"));
        }
        Some(Ok(dirs)) => clicked = subfolders_ui(ui, dirs),
    });
    drop(dirs);
    if let Some(dir) = clicked {
        p.go(dir, rt, &ctx);
    }
}

/// The subfolders of the folder looked at; the one clicked. Only those in view are drawn (R2,
/// audit 1.14), with the one that has the keyboard and those next to it, so that Tab, Shift+Tab
/// and the arrows find the next one, and the first and the last, where Tab and Shift+Tab come in
/// from the buttons; the others only take their room, and one id each as drawn, so those drawn
/// after them keep theirs.
fn subfolders_ui(ui: &mut egui::Ui, dirs: &[String]) -> Option<String> {
    let keys = ui.make_persistent_id("keys-at");
    let at = ui.data(|d| d.get_temp::<Option<usize>>(keys)).flatten();
    let (mut pitch, mut focused, mut clicked) = (None, None, None);
    for (i, dir) in dirs.iter().enumerate() {
        let near = at.is_some_and(|k| i + 1 >= k && i <= k + 1) || i + 1 == dirs.len();
        if let Some(pitch) = pitch
            && !near
            && !crate::tree::near_view(ui, pitch)
        {
            ui.allocate_space(egui::vec2(0.0, pitch - ui.spacing().item_spacing.y));
            continue;
        }
        let top = ui.cursor().top();
        let r = ui.selectable_label(false, (icons::image(ui.ctx(), Icon::Folder, 16.0), source::name(dir)));
        pitch.get_or_insert(ui.cursor().top() - top);
        #[cfg(test)]
        DRAWN.with(|d| d.borrow_mut().push((source::name(dir).to_string(), r.has_focus())));
        if r.has_focus() {
            focused = Some(i);
        }
        if r.clicked() {
            #[cfg(test)]
            COPIED.with(|n| n.set(n.get() + 1));
            clicked = Some(dir.clone());
        }
    }
    ui.data_mut(|d| d.insert_temp(keys, focused));
    clicked
}

/// The name of a new folder, in a window over the chooser as New folder in the grid (#311: typed
/// in a line of the chooser, it took no keys from Save as…). Create or Enter makes it, Esc or
/// Cancel leaves it; what is wrong with the name under it.
fn naming_window(ctx: &egui::Context, p: &mut Picker, i18n: &I18n, rt: &Handle, key: &mut Option<bool>) {
    let Some((mut name, first)) = p.naming.clone() else { return };
    p.ask_folds(rt, ctx, first);
    let problem = |name: &str| p.name_problem(name, i18n).map(crate::file_dialogs::NameLine::Problem);
    let texts = (i18n.t("new-folder-title"), i18n.t("new-folder-ok"), i18n.t("delete-no"));
    let select = first.then(|| name.chars().count());
    match crate::file_dialogs::name_window(ctx, "pick-new-folder", texts, &mut name, select, problem, key) {
        Some(true) => p.make(name.trim(), rt, ctx),
        Some(false) => p.naming = None,
        None => p.naming = Some((name, false)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folder looked at, when its address is long: its last folders are seen, with the whole
    /// address in one tooltip (D240 of 24/12), with the separators of Linux and of Windows.
    /// Made-up folders.
    #[test]
    fn a_long_folder_shows_its_end() {
        let (rt, ctx, i18n) = (tokio::runtime::Runtime::new().unwrap(), egui::Context::default(), I18n::new("en"));
        let mut p = Picker::open(&std::env::temp_dir().to_string_lossy(), rt.handle(), &ctx);
        p.dir = format!("{}pdf/copie/", "made-up folder/".repeat(12));
        for (base, end) in [("/", "/pdf/copie/"), ("C:\\", "\\pdf\\copie\\")] {
            p.base = base.into();
            let whole = p.address();
            let seen = crate::theme::tests::texts_pointed(egui::pos2(150.0, 12.0), |ui| {
                ui.set_max_width(400.0);
                folders_ui(ui, &mut p, &i18n, rt.handle());
            });
            assert!(seen.iter().any(|s| s.starts_with('…') && s.ends_with(end)), "{base}: {seen:?}");
            assert_eq!(seen.iter().filter(|s| **s == whole).count(), 1, "{base}: {seen:?}");
        }
    }

    /// RILDUB R04.1: the last character and Enter in one frame: a name that does not go is not taken, as in
    /// New folder of the grid (`file_dialogs`).
    #[test]
    fn a_character_and_enter_in_one_frame() {
        let root = std::env::temp_dir().join(format!("eyecansee-pick-at-once-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a")).unwrap();
        let (rt, ctx, i18n) = (tokio::runtime::Runtime::new().unwrap(), egui::Context::default(), I18n::new("en"));
        let mut p = Picker::open(&root.to_string_lossy(), rt.handle(), &ctx);
        crate::test_wait::Wait::new().until("the folders listed", || p.dirs_listed());
        let typed = |p: &mut Picker, text: &str| {
            p.naming = Some(("made up".into(), true));
            let enter = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
            for events in [vec![], vec![egui::Event::Text(text.into()), enter(true), enter(false)]] {
                let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| naming_window(ui.ctx(), p, &i18n, rt.handle(), &mut None));
                out.textures_delta.clear();
            }
            p.naming().map(str::to_string)
        };
        let seen = [typed(&mut p, "a"), typed(&mut p, "x/"), typed(&mut p, "b")];
        crate::test_wait::Wait::new().until("the folder made", || p.made.lock().unwrap().is_some());
        let made = root.join("b").is_dir();
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!((seen, made), ([Some("a".to_string()), Some("x/".to_string()), None], true));
    }

    #[test]
    fn subfolders_and_up() {
        let root = std::env::temp_dir().join(format!("eyecansee-pick-{}", std::process::id()));
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::write(root.join("x.jpg"), "x").unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ctx = egui::Context::default();
        let wait = |p: &Picker| {
            crate::test_wait::Wait::new().until("the folders listed", || p.dirs.lock().unwrap().is_some());
            p.dirs.lock().unwrap().clone().unwrap().unwrap()
        };
        let mut p = Picker::open(&root.to_string_lossy(), rt.handle(), &ctx);
        let dirs = wait(&p);
        assert_eq!(dirs.iter().map(|d| source::name(d)).collect::<Vec<_>>(), ["a", "b"], "folders only, in order");
        p.go(dirs[0].clone(), rt.handle(), &ctx);
        assert!(wait(&p).is_empty());
        // Both canonical: on Windows one is "C:\…", the other "\\?\C:\…".
        assert_eq!(std::path::Path::new(&p.address()).canonicalize().unwrap(), root.canonicalize().unwrap().join("a"));
        p.go(source::parent(&p.dir), rt.handle(), &ctx);
        assert_eq!(wait(&p).len(), 2);
        // New folder: a name taken or not valid is refused; a new one is made and gone into.
        let i18n = I18n::new("en");
        assert!(p.name_problem("a", &i18n).is_some() && p.name_problem("..", &i18n).is_some() && p.name_problem("x/y", &i18n).is_some());
        assert!(p.name_problem("c", &i18n).is_none());
        // #435: the name of EyeCanSee's trash folder is not valid, also with other capitals until
        // the disk says it tells them apart.
        let bad = Some(i18n.t("rename-bad"));
        assert_eq!((p.name_problem(crate::trash::TRASH_DIR, &i18n), p.name_problem(".eyecansee-trash", &i18n)), (bad.clone(), bad.clone()), "the trash's name");
        // #434: a folder's name with other capitals is taken until the disk says it tells
        // capitals apart (a temporary folder of Linux); on Windows it stays taken.
        assert!(p.name_problem("A", &i18n).is_some(), "a folder's name with other capitals");
        p.ask_folds(rt.handle(), &ctx, true);
        crate::test_wait::Wait::new().until("the disk asked", || p.folds.known(&p.base, &p.dir));
        assert_eq!(p.name_problem("A", &i18n).is_some(), cfg!(windows), "a folder's name with other capitals, the disk asked");
        assert_eq!(p.name_problem(crate::trash::TRASH_DIR, &i18n), bad, "the trash's name, the disk asked");
        assert_eq!(p.name_problem(".EYECANSEE-TRASH", &i18n).is_some(), cfg!(windows), "the trash's name with other capitals, the disk asked");
        p.make("c", rt.handle(), &ctx);
        crate::test_wait::Wait::new().until("the folder made", || p.made.lock().unwrap().is_some());
        p.settle(None, rt.handle(), &ctx);
        assert!(wait(&p).is_empty() && root.join("c").is_dir());
        assert_eq!(source::name(&p.dir), "c");
        p.go(source::parent(&p.dir), rt.handle(), &ctx);
        assert_eq!(wait(&p).len(), 3);
        // A place that does not exist: the error in place of the folders, no panic.
        p.place("/does/not/exist", rt.handle(), &ctx);
        assert!(p.dirs.lock().unwrap().as_ref().unwrap().is_err());
        // Opened there (a phone unplugged since): the home folder instead.
        let mut p = Picker::open("/does/not/exist", rt.handle(), &ctx);
        p.settle(Some(root.clone()), rt.handle(), &ctx);
        assert_eq!(wait(&p).len(), 3, "a, b and the new c");
        assert_eq!(std::path::Path::new(&p.address()).canonicalize().unwrap(), root.canonicalize().unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Audit 30/12 N04.2: a place that does not answer (a share of the network) held the window while the
    /// chooser opened it. Now it opens later, its address said meanwhile; another place chosen takes over.
    #[test]
    fn a_place_that_does_not_answer_opens_later() {
        let root = std::env::temp_dir().join(format!("eyecansee-pick-held-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a/inside")).unwrap();
        std::fs::create_dir_all(root.join("b/other")).unwrap();
        let (rt, ctx) = (tokio::runtime::Runtime::new().unwrap(), egui::Context::default());
        let held = crate::opening::hold_openings();
        let mut p = Picker::open(&root.join("a").to_string_lossy(), rt.handle(), &ctx);
        assert!(p.store.is_none() && !p.dirs_listed(), "opened with the window waiting");
        assert!(p.address().ends_with("a"), "{}", p.address());
        p.settle(None, rt.handle(), &ctx);
        assert!(!p.dirs_listed(), "nothing said while it is on its way");
        p.place(&root.join("b").to_string_lossy(), rt.handle(), &ctx);
        drop(held);
        let wait = crate::test_wait::Wait::new();
        while !p.dirs_listed() {
            wait.check(|| "the place opened later".to_string());
            p.settle(None, rt.handle(), &ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let dirs = p.dirs.lock().unwrap().as_ref().unwrap().as_ref().unwrap().iter().map(|d| source::name(d).to_string()).collect::<Vec<_>>();
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(dirs, ["other"]);
    }

    /// Audit 30/12 N51.4: a new folder that comes (or fails) once another folder is looked at stays with the one it
    /// was made in: the chooser went into it from there, or said its error under the other folder.
    #[test]
    fn a_new_folder_come_late_stays_where_it_was_made() {
        let root = std::env::temp_dir().join(format!("eyecansee-pick-late-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("made up"), "a file").unwrap();
        let (rt, ctx) = (tokio::runtime::Runtime::new().unwrap(), egui::Context::default());
        let until = |done: &dyn Fn() -> bool, what: &str| {
            let wait = crate::test_wait::Wait::new();
            while !done() {
                wait.check(|| what.to_string());
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        let mut p = Picker::open(&root.to_string_lossy(), rt.handle(), &ctx);
        until(&|| p.dirs_listed(), "the first folder");
        let mut seen = Vec::new();
        // One made, one that fails (a file has its name); then another place, or a folder of the list.
        for (name, place) in [("c", true), ("made up", true), ("d", false), ("made up", false)] {
            p.go(p.dir.clone(), rt.handle(), &ctx);
            let made = p.made.clone();
            p.make(name, rt.handle(), &ctx);
            let there = root.join("b").to_string_lossy().into_owned();
            if place { p.place(&there, rt.handle(), &ctx) } else { p.go(format!("{}b/", p.dir), rt.handle(), &ctx) }
            until(&|| made.lock().unwrap().is_some() && p.dirs_listed(), "the new folder, and the other one listed");
            p.settle(None, rt.handle(), &ctx);
            seen.push((source::name(&p.dir).to_string(), p.made_error.is_none()));
            p.place(&root.to_string_lossy(), rt.handle(), &ctx);
            until(&|| p.dirs_listed(), "back in the first folder");
        }
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(seen, vec![("b".to_string(), true); 4]);
    }

    /// D458: New folder of the chooser on a stick pulled out says the disk, as that of the grid; with the
    /// stick there, not. The folder looked at becomes a file, so it fails whoever runs the test.
    #[test]
    fn a_new_folder_on_a_stick_pulled_out_says_the_disk() {
        for pulled in [true, false] {
            let root = std::env::temp_dir().join(format!("eyecansee-pick-stick-{pulled}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("stick")).unwrap();
            let (rt, ctx) = (tokio::runtime::Runtime::new().unwrap(), egui::Context::default());
            let mut p = Picker::open(&root.join("stick").to_string_lossy(), rt.handle(), &ctx);
            crate::test_wait::Wait::new().until("the folder listed", || p.dirs_listed());
            let stick = p.store.as_ref().unwrap().local_file(&p.dir).unwrap();
            if pulled {
                crate::stick::pretend::pull(&stick);
            } else {
                std::fs::remove_dir(&stick).unwrap();
                std::fs::write(&stick, "").unwrap();
            }
            p.make("made up", rt.handle(), &ctx);
            crate::test_wait::Wait::new().until("the folder made or refused", || p.made.lock().unwrap().is_some());
            p.settle(None, rt.handle(), &ctx);
            std::fs::remove_dir_all(&root).unwrap();
            for (lang, said) in [("en", "The disk was disconnected."), ("it", "Il disco è stato scollegato.")] {
                let i18n = I18n::new(lang);
                let seen = crate::theme::tests::texts_pointed(egui::pos2(150.0, 200.0), |ui| folders_ui(ui, &mut p, &i18n, rt.handle()));
                assert_eq!(seen.iter().any(|s| s == said), pulled, "{lang}: {seen:?}");
                assert!(!pulled || !seen.iter().any(|s| s.contains("os error") || s.contains("Unexpected")), "{lang}: {seen:?}");
            }
            assert!(p.made_error.is_some());
        }
    }

    /// Audit 1.14: the chooser draws the subfolders without copying their list at every frame.
    #[test]
    fn subfolders_drawn_without_a_copy() {
        let root = std::env::temp_dir().join(format!("eyecansee-pick-copy-{}", std::process::id()));
        for i in 0..50 {
            std::fs::create_dir_all(root.join(format!("d{i:02}"))).unwrap();
        }
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ctx = egui::Context::default();
        let mut p = Picker::open(&root.to_string_lossy(), rt.handle(), &ctx);
        crate::test_wait::Wait::new().until("the folders listed", || p.dirs.lock().unwrap().is_some());
        let i18n = I18n::new("en");
        COPIED.with(|n| n.set(0));
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| folders_ui(ui, &mut p, &i18n, rt.handle()));
            out.textures_delta.clear();
        }
        let copied = COPIED.with(|n| n.get());
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(copied, 0, "{copied} names of subfolders copied in two frames");
    }

    /// R2 (audit 1.14): the chooser draws only the subfolders in view, of thousands. Tab and
    /// Shift+Tab still go through them one by one past the bottom of the list, and the one with the
    /// keyboard keeps it after a turn of the wheel.
    #[test]
    fn only_the_subfolders_in_view_drawn() {
        const N: usize = 200;
        let root = std::env::temp_dir().join(format!("eyecansee-pick-many-{}", std::process::id()));
        for i in 0..N {
            std::fs::create_dir_all(root.join(format!("d{i:04}"))).unwrap();
        }
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ctx = egui::Context::default();
        let mut p = Picker::open(&root.to_string_lossy(), rt.handle(), &ctx);
        crate::test_wait::Wait::new().until("the folders listed", || p.dirs.lock().unwrap().is_some());
        let i18n = I18n::new("en");
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
        // One frame with `events`: the subfolders drawn, and the one with the keyboard.
        let mut frame = |events: Vec<egui::Event>| {
            DRAWN.with(|d| d.borrow_mut().clear());
            let raw = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| folders_ui(ui, &mut p, &i18n, rt.handle()));
            out.textures_delta.clear();
            let drawn = DRAWN.with(|d| d.take());
            let focused = drawn.iter().find(|(_, f)| *f).map(|(n, _)| n.clone());
            (drawn.len(), focused)
        };
        let tab = |shift: bool| {
            let modifiers = if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
            let ev = |pressed| egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed, repeat: false, modifiers };
            vec![ev(true), ev(false)]
        };
        frame(Vec::new());
        let start = std::time::Instant::now();
        let (first, _) = frame(Vec::new());
        eprintln!("R2, chooser: {first} of {N} subfolders drawn in {:?}", start.elapsed());
        let (mut most, mut focused) = (0, None);
        // Up and New folder first.
        for _ in 0..5 {
            focused = frame(tab(false)).1;
            if focused.is_some() {
                break;
            }
        }
        assert_eq!(focused.as_deref(), Some("d0000"));
        for i in 1..=60 {
            let (drawn, f) = frame(tab(false));
            most = most.max(drawn);
            assert_eq!(f, Some(format!("d{i:04}")), "Tab number {i} in the list");
        }
        for i in (50..60).rev() {
            // egui moves the keyboard back in the next frame.
            frame(tab(true));
            let (drawn, f) = frame(Vec::new());
            most = most.max(drawn);
            assert_eq!(f, Some(format!("d{i:04}")), "Shift+Tab back to {i}");
        }
        // The wheel away from it: it keeps the keyboard, Tab goes on from it.
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -3000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
        frame(vec![egui::Event::PointerMoved(egui::pos2(200.0, 250.0)), wheel]);
        for _ in 0..30 {
            let (drawn, f) = frame(Vec::new());
            most = most.max(drawn);
            assert_eq!(f.as_deref(), Some("d0050"), "the keyboard lost after the wheel");
        }
        assert_eq!(frame(tab(false)).1.as_deref(), Some("d0051"));
        // From after the list (the buttons of the window), Shift+Tab comes in on the last one.
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        frame(Vec::new());
        frame(tab(true));
        assert_eq!(frame(Vec::new()).1, Some(format!("d{:04}", N - 1)), "Shift+Tab into the list from below");
        std::fs::remove_dir_all(root).unwrap();
        assert!(most < 100, "{most} subfolders drawn in one frame, of {N}");
    }
}
