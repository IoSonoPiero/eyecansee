//! The window of "Extract pages…" and "Remove pages…" of a TIFF (#439): its pages small, each with
//! a check box, the one shown in the viewer chosen already. Extract copies the pages chosen into a
//! new file beside; Remove asks first, saying how many pages go and where the original does. What
//! is written, and which pages, is in `pages_jobs.rs`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::App;
use crate::ask_look;
use crate::confirm;
use crate::confirm::FollowArea;
use crate::frames::{Pages, Sequence};
use crate::i18n::I18n;
use crate::loader::Msg;
use crate::pages_jobs::{self, Choice, Op};
use crate::save_dialogs::{After, md};
use crate::save_stop::Stop;
use crate::source::{self, Deletion, Error};

const ID: &str = "pages";
const ASK_ID: &str = "pages-remove";
const WIDTH: f32 = 640.0;
/// The place of a page: its check box over its picture.
const CELL: egui::Vec2 = egui::vec2(148.0, 166.0);
const COLUMNS: usize = 4;
/// The long side of the small pictures, in pixels: twice their size on screen, for a sharp one.
const SIDE: u32 = 256;
/// The small pictures kept around those on screen: beyond them they are made again.
const KEPT: usize = 60;

#[derive(Default)]
pub(crate) struct State {
    window: Option<Window>,
    /// The new file being written, also with the window closed meanwhile (another place opened).
    writing: Option<Writing>,
}

impl State {
    pub(crate) fn open(&self) -> bool {
        self.window.is_some()
    }

    /// How many pages are chosen, once the file is read.
    #[cfg(test)]
    pub(crate) fn chosen(&self) -> Option<usize> {
        let w = self.window.as_ref()?;
        w.pages().map(|_| w.choice.pages(true).len())
    }

    /// Another source opened: the window is about a file of the one before.
    pub(crate) fn close(&mut self) {
        self.window = None;
    }
}

struct Writing {
    /// The path asked for, as `Msg::Saved` gives it back.
    asked: String,
    base: String,
    stop: Stop,
}

struct Window {
    op: Op,
    path: String,
    /// The page of the viewer, chosen when the window opens.
    shown: Option<usize>,
    file: File,
    choice: Choice,
    small: Arc<Small>,
    /// The small pictures made; `Err`: the page cannot be read.
    pictures: HashMap<usize, Result<TextureHandle, ()>>,
    /// The main button was off in the frame before.
    was_off: bool,
    /// Remove was pressed: the question is open.
    asking: bool,
    error: Option<String>,
}

enum File {
    /// Not asked for yet: a save of it is still under way.
    Wait,
    Reading(Receiver<Result<Arc<Sequence>, Error>>),
    Here(Arc<Sequence>),
    Failed(String),
}

/// The small pictures being made, on a thread of its own.
#[derive(Default)]
struct Small {
    /// Those on screen and not made yet.
    wanted: Mutex<Vec<usize>>,
    made: Mutex<Vec<(usize, Result<ColorImage, String>)>>,
    busy: AtomicBool,
}

enum Press {
    Go,
    Cancel,
}

impl App {
    /// Why "Extract pages…" or "Remove pages…" is off for the files chosen (`path`: the one under
    /// the pointer).
    pub(crate) fn pages_off(&self, op: Op, path: Option<String>) -> Option<String> {
        let files = self.files_chosen(path);
        let known = if let [p] = &files[..] { Some(p.as_str()) } else { None };
        let pages = known.and_then(|p| self.pages_counted(p));
        let tiff = known.is_some_and(|p| pages.is_some() || is_tiff(self.real_name(p)));
        let no_overwrite = known.and_then(|p| self.loader.as_ref()?.no_overwrite(p));
        let id = pages_jobs::off_id(op, known.is_some(), tiff, pages, known.is_some_and(crate::trash::in_trash), no_overwrite);
        self.off(id)
    }

    /// The pages of the TIFF `path`, when they were counted: opened, or for its thumbnail.
    fn pages_counted(&self, path: &str) -> Option<usize> {
        self.page_count(path).or_else(|| self.pages_known(self.files().iter().find(|f| f.path == path)?))
    }

    /// Whether the right-click menu has the two entries: on a TIFF not known to have one page.
    pub(crate) fn pages_offered(&self, files: &[String]) -> bool {
        matches!(files, [p] if self.pages_counted(p).map_or(is_tiff(self.real_name(p)), |n| n > 1))
    }

    /// "Extract pages…" and "Remove pages…". A turn not saved of the page shown is asked about
    /// first: both work on the file.
    pub(crate) fn open_pages(&mut self, op: Op, path: Option<String>) {
        if self.pages_off(op, path.clone()).is_some() || self.page_choice.writing.is_some() {
            return;
        }
        if self.viewing.is_some() && self.hold_for_turn(After::Pages(op)) {
            return;
        }
        let Some(path) = self.files_chosen(path).pop() else { return };
        let shown = self.viewed(&path).then(|| self.frame_at(&path)).flatten();
        log!("pages: {op:?} of {path:?}, page shown {shown:?}");
        self.page_choice.window = Some(Window { op, path, shown, file: File::Wait, choice: Choice::default(), small: Arc::default(), pictures: HashMap::new(), was_off: true, asking: false, error: None });
    }

    pub(crate) fn pages_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.page_choice.window.take() else { return };
        self.read_for_pages(ctx, &mut w);
        w.pictures_come(ctx);
        let writing = self.page_choice.writing.is_some();
        let key = confirm::answer(ctx, &mut self.key_answer, ID);
        let press = ask_look::modal_at(ctx, ID, WIDTH, |ui| window(ui, &mut w, &self.i18n, writing));
        let go = w.can_go(writing);
        let press = press.or(key.and_then(|yes| if yes { go.then_some(Press::Go) } else { Some(Press::Cancel) }));
        match press {
            Some(Press::Cancel) => {
                if let Some(job) = &self.page_choice.writing {
                    job.stop.raise();
                }
                return;
            }
            Some(Press::Go) if w.op == Op::Extract => self.extract_pages(ctx, &w),
            Some(Press::Go) => w.asking = true,
            None => {}
        }
        if w.asking && self.ask_remove(ctx, &mut w) {
            return;
        }
        self.page_choice.window = Some(w);
    }

    /// The file of the window: the one the viewer has, else read, once no save of it is under way.
    fn read_for_pages(&mut self, ctx: &egui::Context, w: &mut Window) {
        let come = match &w.file {
            File::Wait if self.saving.contains(&w.path) => return,
            File::Wait => match self.frames.read.get(&w.path).filter(|s| matches!(***s, Sequence::Pages(_))) {
                Some(seq) => Ok(seq.clone()),
                None => {
                    let Some(loader) = &self.loader else { return };
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (op, base, path, ctx) = (loader.store(), self.base.clone(), w.path.clone(), ctx.clone());
                    self.rt.spawn(async move {
                        let _ = tx.send(pages_jobs::read(&op, &base, &path).await);
                        ctx.request_repaint();
                    });
                    w.file = File::Reading(rx);
                    return;
                }
            },
            File::Reading(rx) => match rx.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err(("error-detail", "stopped".into())),
            },
            File::Here(_) | File::Failed(_) => return,
        };
        w.file = match come {
            Ok(seq) => {
                if let Sequence::Pages(p) = &*seq {
                    self.frames.count(&self.base, &w.path, p.len());
                    w.choice = Choice::new(p.len(), w.shown);
                }
                File::Here(seq)
            }
            Err((id, detail)) => {
                log!("pages: {:?}: ERROR {id} {detail}", w.path);
                if id == pages_jobs::ONE_PAGE {
                    self.frames.count(&self.base, &w.path, 1);
                }
                File::Failed(self.i18n.error(id, &detail))
            }
        };
    }

    /// Extract: the new file written in the background, the window waiting for it.
    fn extract_pages(&mut self, ctx: &egui::Context, w: &Window) {
        let (Some(loader), File::Here(seq)) = (&self.loader, &w.file) else { return };
        let keep = w.choice.pages(true);
        let asked = format!("{}{}", source::parent(&w.path), new_name(&self.i18n, &w.path, &keep));
        let (op, stop, tx, seq) = (loader.store(), Stop::default(), self.tx.clone(), seq.clone());
        log!("pages: {} of {:?} into {asked:?}", keep.len(), w.path);
        self.ending.quit_jobs.saves.push(crate::quit_jobs::SaveAs { path: asked.clone(), phone: matches!(op, source::Store::Mtp(_)), stop: stop.clone() });
        self.page_choice.writing = Some(Writing { asked: asked.clone(), base: self.base.clone(), stop: stop.clone() });
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let r = pages_jobs::extract(&op, &asked, seq, keep, &stop).await;
            let _ = tx.send(Msg::Saved(asked, r));
            ctx.request_repaint();
        });
    }

    /// The end of a file saved, `asked` for: `true` if it was that of Extract. In the grid the new
    /// file is selected; the viewer stays on the original and the status bar says its name.
    pub(crate) fn on_extracted(&mut self, ctx: &egui::Context, asked: &str, r: &Result<String, Error>) -> bool {
        let Some(job) = self.page_choice.writing.take_if(|j| j.asked == asked) else { return false };
        self.ending.quit_jobs.saved(asked);
        match r {
            Ok(path) => {
                log!("pages: saved {path:?}");
                self.page_choice.window = None;
                self.status.status_note = Some(self.i18n.t_plain("pages-extracted", &[("name", source::name(path))]));
                self.status.note_until = Some(ctx.input(|i| i.time) + 8.0);
                if job.base == self.base {
                    if self.viewing.is_none() && source::parent(path) == self.dir {
                        self.select_after = Some(path.clone());
                    }
                    self.relist(source::parent(path));
                }
            }
            Err((crate::save_stop::STOPPED, _)) => log!("pages: {asked:?} stopped"),
            Err((id, detail)) => {
                log!("pages: {asked:?}: ERROR {id} {detail}");
                let text = self.i18n.save_failed(&(id, detail.clone()));
                match &mut self.page_choice.window {
                    Some(w) => w.error = Some(text),
                    None => self.error = Some(text),
                }
            }
        }
        true
    }

    /// The question of Remove: how many pages go, how many stay, where the original goes. `true`
    /// when it was answered yes: the file is written as by Save (`on_replaced` tells its end).
    fn ask_remove(&mut self, ctx: &egui::Context, w: &mut Window) -> bool {
        let (Some(loader), File::Here(seq)) = (&self.loader, &w.file) else { return false };
        let how = loader.deletion(&w.path, self.settings.local_permanent, self.settings.remote_delete, crate::recycle_bin::Check::Keep);
        let (gone, keep) = (w.choice.pages(true), w.choice.pages(false));
        let text = remove_text(&self.i18n, &w.path, &gone, keep.len(), how);
        let safe = how == Deletion::Permanent;
        let ask = confirm::Ask::signed(safe, self.i18n.t("pages-remove-title"), text);
        let yes = self.i18n.t_args("pages-remove-yes", &[("n", &gone.len().to_string())]);
        let key = confirm::answer(ctx, &mut self.key_answer, ASK_ID);
        match confirm::yes_no(ctx, ASK_ID, ask, yes, true, self.i18n.t("delete-no"), key, safe) {
            Some(true) => {}
            Some(false) => {
                w.asking = false;
                return false;
            }
            None => return false,
        }
        log!("pages: {} removed from {:?}, {} left, {how:?}", gone.len(), w.path, keep.len());
        let (op, base, path, seq) = (loader.store(), self.base.clone(), w.path.clone(), seq.clone());
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.saving.insert(path.clone());
        self.frames.removing(&path, Some(gone));
        self.rt.spawn(async move {
            let r = pages_jobs::remove(&op, &base, &path, seq, keep, how).await;
            let _ = tx.send(crate::loader::replaced(path, r));
            ctx.request_repaint();
        });
        true
    }
}

fn is_tiff(name: &str) -> bool {
    crate::encode::Format::of_file(name) == Some(crate::encode::Format::Tiff)
}

fn new_name(i18n: &I18n, path: &str, pages: &[usize]) -> String {
    pages_jobs::new_name(source::name(path), pages, |n, list| {
        let known = if list.is_some() { "yes" } else { "no" };
        i18n.t_plain("pages-new-name", &[("n", &n.to_string()), ("known", known), ("pages", list.unwrap_or_default())])
    })
}

fn remove_text(i18n: &I18n, path: &str, gone: &[usize], left: usize, how: Deletion) -> String {
    let id = match how {
        Deletion::SystemTrash => "pages-remove-trash",
        Deletion::TrashFolder => "pages-remove-folder",
        Deletion::Permanent => "pages-remove-permanent",
    };
    let (n, list) = (gone.len().to_string(), pages_jobs::ranges(gone));
    let what = i18n.t_args("pages-remove-what", &[("n", &n), ("pages", &list), ("name", &md(source::name(path)))]);
    let stay = i18n.t_args("pages-remove-left", &[("left", &left.to_string())]);
    format!("{what}\n\n{stay}\n{}", i18n.t(id))
}

impl Window {
    fn pages(&self) -> Option<&Pages> {
        match &self.file {
            File::Here(seq) => match &**seq {
                Sequence::Pages(p) => Some(p),
                _ => None,
            },
            _ => None,
        }
    }

    /// Why the main button is off (a Fluent id).
    fn off(&self) -> Option<&'static str> {
        let Some(pages) = self.pages() else { return Some("loading-file") };
        let chosen = self.choice.pages(true).len();
        match self.op {
            _ if chosen == 0 => Some("pages-none-chosen"),
            Op::Remove if pages.cut => Some("tiff-error-cut"),
            Op::Remove if chosen == pages.len() => Some("tiff-error-no-pages"),
            _ => None,
        }
    }

    fn can_go(&self, writing: bool) -> bool {
        !writing && self.off().is_none()
    }

    /// The small pictures made since the last frame, on the graphics card.
    fn pictures_come(&mut self, ctx: &egui::Context) {
        for (n, made) in std::mem::take(&mut *self.small.made.lock().unwrap()) {
            let tex = made.map(|image| ctx.load_texture(format!("page {}", n + 1), image, TextureOptions::LINEAR));
            self.pictures.insert(n, tex.map_err(|e| log!("pages: page {} small: ERROR {e}", n + 1)));
        }
    }

    /// The pages `on` are on screen: their small pictures are made, those far from them let go.
    fn want(&mut self, ctx: &egui::Context, on: std::ops::Range<usize>) {
        self.pictures.retain(|n, _| *n + KEPT >= on.start && *n < on.end + KEPT);
        let File::Here(seq) = &self.file else { return };
        let missing: Vec<usize> = on.filter(|n| !self.pictures.contains_key(n)).collect();
        let none = missing.is_empty();
        *self.small.wanted.lock().unwrap() = missing;
        if none || self.small.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let (small, seq, ctx) = (self.small.clone(), seq.clone(), ctx.clone());
        crate::logging::spawn_named("small-pages", move || {
            let Sequence::Pages(pages) = &*seq else { return };
            // Until none is wanted, or the window is closed.
            while Arc::strong_count(&small) > 1 {
                let next = {
                    let mut wanted = small.wanted.lock().unwrap();
                    if wanted.is_empty() {
                        small.busy.store(false, Ordering::Release);
                        return;
                    }
                    wanted.remove(0)
                };
                let made = pages.thumb(next, SIDE);
                small.made.lock().unwrap().push((next, made));
                ctx.request_repaint();
            }
        });
    }
}

fn window(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, writing: bool) -> Option<Press> {
    let name = source::name(&w.path).to_string();
    let (title, what, ok) = match w.op {
        Op::Extract => ("pages-extract-title", "pages-extract-what", "pages-extract-ok"),
        Op::Remove => ("pages-remove-title", "pages-choose-remove", "pages-remove-ok"),
    };
    ask_look::heading(ui, &i18n.t(title));
    ui.add_space(6.0);
    crate::save_dialogs::notice_text(ui, &i18n.t_args(what, &[("name", &md(&name))]));
    ui.add_space(8.0);
    if w.pages().is_some_and(|p| p.cut) {
        ui.colored_label(ui.visuals().warn_fg_color, i18n.t("frames-pages-cut"));
        ui.add_space(6.0);
    }
    ui.add_enabled_ui(!writing, |ui| list(ui, w, i18n));
    ui.add_space(8.0);
    choice_row(ui, w, i18n, writing);
    if let Some(e) = &w.error {
        ui.add_space(6.0);
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.add_space(12.0);
    let hint = w.off().map(|id| i18n.t(id));
    // On again (the file has come, a page clicked): Enter is its, not of Cancel, which took the
    // highlight meanwhile. Not from a box ticked with the keyboard, which keeps it.
    let by_key = ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter));
    if std::mem::replace(&mut w.was_off, hint.is_some()) && hint.is_none() && !by_key {
        ui.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
    }
    let labels = [(i18n.t(ok), w.can_go(writing)), (i18n.t("delete-no"), true)];
    ask_look::buttons(ui, ID, &labels, 0, &[hint]).map(|i| if i == 0 { Press::Go } else { Press::Cancel })
}

/// All, None, how many pages are chosen, and for Extract the new file; while it is written, that.
fn choice_row(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, writing: bool) {
    let Some(len) = w.pages().map(Pages::len) else { return };
    let chosen = w.choice.pages(true);
    ui.horizontal(|ui| {
        for (id, on) in [("pages-all", true), ("pages-none", false)] {
            let r = ui.add_enabled(!writing, egui::Button::new(i18n.t(id)));
            confirm::join(ID, &r);
            if r.clicked() {
                w.choice.all(on);
            }
        }
        ui.label(i18n.t_args("pages-chosen", &[("n", &chosen.len().to_string()), ("total", &len.to_string())]));
        if writing {
            ui.add(egui::Spinner::new().size(16.0));
            ui.label(i18n.t_args("status-saving-n", &[("n", "1")]));
        }
    });
    ui.add_space(4.0);
    // The place is kept with nothing chosen, so that the buttons under it do not move.
    let line = if w.op == Op::Extract && !chosen.is_empty() { i18n.t_plain("pages-new-file", &[("name", &new_name(i18n, &w.path, &chosen))]) } else { i18n.t("pages-shift-hint") };
    ui.add(egui::Label::new(egui::RichText::new(line).weak()).truncate());
}

/// The pages, small, in rows of `COLUMNS`; or the wait for the file, or why it cannot be read.
fn list(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) {
    let height = (ui.ctx().content_rect().height() - 330.0).clamp(CELL.y, 3.0 * CELL.y);
    let Some(len) = w.pages().map(Pages::len) else {
        ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
            ui.set_min_height(height);
            match &w.file {
                File::Failed(e) => {
                    ui.centered_and_justified(|ui| ui.label(e));
                }
                _ => crate::theme::loading(ui, i18n.t("loading-file"), None),
            }
        });
        return;
    };
    let gap = ui.spacing().item_spacing.y;
    let mut on = 0..0;
    egui::ScrollArea::vertical().id_salt("pages-list").max_height(height).auto_shrink([false, true]).show_follow(ui, |ui| {
        let top = ui.clip_rect().top() - ui.min_rect().top();
        let rows = len.div_ceil(COLUMNS);
        let first = ((top / (CELL.y + gap)).floor().max(0.0) as usize).min(rows.saturating_sub(1));
        let last = (first + (height / (CELL.y + gap)).ceil() as usize + 1).min(rows);
        ui.set_min_height(rows as f32 * (CELL.y + gap) - gap);
        let origin = ui.min_rect().min;
        for row in first..last {
            for column in 0..COLUMNS {
                let n = row * COLUMNS + column;
                if n < len {
                    let at = origin + egui::vec2(column as f32 * (CELL.x + 8.0), row as f32 * (CELL.y + gap));
                    page(ui, w, i18n, n, egui::Rect::from_min_size(at, CELL));
                }
            }
        }
        on = first * COLUMNS..(last * COLUMNS).min(len);
    });
    w.want(ui.ctx(), on);
}

/// The page `n` at `rect`: its check box with its number, its picture under it, which a click
/// chooses too.
fn page(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, n: usize, rect: egui::Rect) {
    let mut on = w.choice.has(n);
    let place = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 22.0));
    let check = ui.scope_builder(egui::UiBuilder::new().id_salt(("page", n)).max_rect(place), |ui| ui.checkbox(&mut on, i18n.t_args("pages-page", &[("n", &(n + 1).to_string())]))).inner;
    confirm::join(ID, &check);
    if check.gained_focus() {
        // In the middle: the rows after it are on screen, for the next Tab.
        ui.scroll_to_rect(rect, Some(egui::Align::Center));
    }
    let under = egui::Rect::from_min_max(egui::pos2(rect.left(), place.bottom() + 2.0), rect.max);
    let picture = ui.interact(under, check.id.with("picture"), egui::Sense::CLICK);
    if check.clicked() || picture.clicked() {
        w.choice.click(n, ui.input(|i| i.modifiers.shift));
    }
    let painter = ui.painter_at(under);
    let (visuals, chosen) = (ui.visuals(), w.choice.has(n));
    painter.rect_filled(under, 4.0, if chosen { visuals.selection.bg_fill.gamma_multiply(0.45) } else { visuals.faint_bg_color });
    match w.pictures.get(&n) {
        Some(Ok(tex)) => {
            let room = under.shrink(6.0);
            let size = tex.resolution_vec2();
            let size = size * (room.width() / size.x).min(room.height() / size.y);
            let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            painter.image(tex.id(), egui::Rect::from_center_size(room.center(), size), uv, egui::Color32::WHITE);
        }
        Some(Err(())) => {
            painter.text(under.center(), egui::Align2::CENTER_CENTER, i18n.t("pages-unreadable"), egui::TextStyle::Small.resolve(ui.style()), visuals.weak_text_color());
        }
        None => egui::Spinner::new().paint_at(ui, egui::Rect::from_center_size(under.center(), egui::vec2(20.0, 20.0))),
    }
    if chosen {
        painter.rect_stroke(under, 4.0, egui::Stroke::new(2.0, visuals.selection.stroke.color), egui::StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests;
