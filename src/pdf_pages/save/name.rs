//! "Save as…" of `pdf_pages`: the window that asks the folder and the name of the new file, before
//! the PDF engine makes it. The folder and what is said of a name taken are those of the pictures'
//! Save as… (`convert`): another device or a server too, never over a file that is there.

use eframe::egui::{self, Key};

use super::{Place, State, Step, What};
use crate::App;
use crate::ask_look;
use crate::batch::pdf::file_name;
use crate::confirm::Front;
use crate::convert::folder::{Folder, Opening, folder_row};
use crate::convert::name_row::taken_line;
use crate::folder_pick::Picker;
use crate::save_dialogs::After;
use crate::source;

/// The window, as `confirm` knows it.
const WINDOW: &str = "pdf-pages-name";

/// The folder and the name being chosen.
#[derive(Default)]
pub(in crate::pdf_pages) struct Naming {
    pub(super) typed: String,
    /// Another folder than the original's.
    folder: Option<Folder>,
    /// The folder chooser, open over the window.
    pub(super) picker: Option<Picker>,
    /// The folder chosen, on a share that has not answered yet: Save waits for it.
    opening: Option<Opening>,
    /// Why the folder chosen cannot be used.
    error: Option<String>,
    /// The field has had the keyboard since the window is in front, its name selected without ".pdf".
    ready: bool,
    /// What was asked when the page was left.
    pub(super) then: Option<After>,
}

/// What the window's buttons and keys said in a frame.
enum Said {
    Browse,
    Save,
    Cancel,
}

/// The name as it is drawn: the one the file gets, what is wrong with it.
struct Shown {
    /// The name typed, with its extension; `None`: not one.
    name: Option<String>,
    /// The name it gets, when that one is taken.
    got: Option<String>,
    problem: Option<String>,
}

impl State {
    /// What the keys of Save as… go to, while it asks (`App::asking_keys`).
    pub(in crate::pdf_pages) fn front(&self) -> Option<Front> {
        let Step::Naming(n) = &self.step else { return None };
        Some(match &n.picker {
            None => Front::Window,
            Some(p) if p.naming().is_some() => Front::NewFolder,
            Some(_) => Front::Chooser,
        })
    }
}

impl App {
    /// Save as… asked: the name proposed, beside the original.
    pub(super) fn pdf_pages_ask_name(&mut self, then: Option<After>) {
        let Some(page) = &self.pdf_pages.page else { return };
        let typed = self.pdf_pages_new_name(page, What::SaveAs, &[]);
        self.pdf_pages.save.step = Step::Naming(Box::new(Naming { typed, then, ..Naming::default() }));
    }

    /// The window drawn; Save starts the engine on the new file.
    pub(super) fn pdf_pages_name_window(&mut self, ctx: &egui::Context, mut n: Box<Naming>) {
        let Some(from) = self.pdf_pages.save.place.clone() else { return };
        // Not under the folder chooser, whose keys they are: egui takes a modal opened over another
        // one as the one on top only from its third frame, and in its second Enter saved here, Esc
        // closed this window.
        let keys = if n.picker.is_none() { crate::confirm::answer(ctx, &mut self.key_answer, WINDOW) } else { None };
        let dir = n.folder.as_ref().map_or_else(|| source::parent(&from.path), |f| f.dir.clone());
        let mut to = match &n.folder {
            Some(f) => Place { path: String::new(), base: f.base.clone(), store: f.store.clone() },
            None => from.clone(),
        };
        // Of the name as it is after the field, not of the frame before (#445).
        let shown = |n: &Naming| self.pdf_pages_name_shown(n, &to, &dir);
        let folder = crate::navigation::shown(&to.base, &dir);
        let said = self.pdf_pages_name_draw(ctx, &mut n, keys, &folder, &shown);
        let rt = self.rt.handle().clone();
        match said {
            Some((Said::Cancel, _)) => return log!("pdf pages: Save as… cancelled"),
            Some((Said::Save, Shown { name: Some(name), got, .. })) => {
                to.path = format!("{dir}{}", got.unwrap_or(name));
                return self.pdf_pages_make(ctx, What::SaveAs, to, n.then);
            }
            Some((Said::Browse, _)) => n.picker = Some(Picker::open(&folder, &rt, ctx)),
            _ => {}
        }
        let picking = n.picker.is_some();
        let picked = self.pick_folder(ctx, &mut n.picker, &mut n.opening);
        // The chooser closed: the keyboard back in the name.
        n.ready &= !picking || n.picker.is_some();
        if let Some(found) = picked {
            match Folder::chosen(found, &from.base, &source::parent(&from.path), &rt, ctx) {
                Ok(folder) => (n.folder, n.error) = (folder, None),
                Err((id, detail)) => n.error = Some(self.i18n.error(id, &detail)),
            }
        }
        self.pdf_pages.save.step = Step::Naming(n);
    }

    fn pdf_pages_name_shown(&self, n: &Naming, to: &Place, dir: &str) -> Shown {
        let windows = source::windows_folder(cfg!(windows), &to.store);
        let typed = file_name(&n.typed);
        let name = typed.clone().filter(|name| source::typed_name_fits(windows, name));
        let free = |name: &String| match &n.folder {
            Some(f) => f.free(name),
            // No good listing of that folder: the name is looked for when it is written.
            None => self.listed_free(&to.base, dir, name).unwrap_or_else(|| name.clone()),
        };
        Shown {
            got: name.as_ref().map(free).filter(|got| Some(got) != name.as_ref()),
            problem: (typed.is_some() && name.is_none()).then(|| self.i18n.t("rename-bad")),
            name,
        }
    }

    /// What was pressed, with what the window showed: the `folder`, and the name as `shown` says,
    /// asked once a frame (it may look at every name of the folder). `keys`: Enter or Esc with the
    /// keyboard on nothing (`confirm::answer`).
    fn pdf_pages_name_draw(&self, ctx: &egui::Context, n: &mut Naming, keys: Option<bool>, folder: &str, shown: &dyn Fn(&Naming) -> Shown) -> Option<(Said, Shown)> {
        // Not of a window over it: the folder chooser, a message.
        let esc = keys == Some(false) || (n.picker.is_none() && crate::confirm::on_top(ctx, WINDOW) && ctx.input(|i| i.key_pressed(Key::Escape)));
        let i18n = &self.i18n;
        let mut said = None;
        let after = ask_look::modal(ctx, WINDOW, |ui| {
            ask_look::heading(ui, &i18n.t("convert-title"));
            ui.add_space(12.0);
            if folder_row(ui, i18n, folder, true) {
                said = Some(Said::Browse);
            }
            ui.add_space(6.0);
            let label = ui.label(i18n.t("convert-name"));
            let field = name_field(ui, n).labelled_by(label.id);
            let now = shown(n);
            ui.add_space(4.0);
            let width = ui.available_width();
            let line = taken_line(ui, i18n, width, now.name.as_deref().unwrap_or("x.pdf"), now.got.as_deref());
            if let Some(problem) = &now.problem {
                // In the room of that line: the window stays as tall.
                crate::error_bar::hint(&mut ui.new_child(egui::UiBuilder::new().max_rect(line)), problem);
            } else if n.opening.is_some() && now.got.is_none() {
                ui.new_child(egui::UiBuilder::new().max_rect(line)).spinner();
            }
            if let Some(e) = &n.error {
                crate::error_bar::inline(ui, e);
            }
            // Of the field only: on a button Enter presses that one.
            let enter = keys == Some(true) || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            let ready = now.name.is_some() && n.opening.is_none();
            if enter && !ready {
                field.request_focus();
            }
            let rows = ask_look::right(ui, |ui| {
                let save = ui.add_enabled(ready, ask_look::full_button(ui, i18n.t("convert-save")));
                let cancel = ui.add(ask_look::plain_button(i18n.t("convert-cancel")));
                [cancel, save]
            });
            ask_look::ring(ui, &rows);
            if rows[1].clicked() || (enter && ready) {
                said = Some(Said::Save);
            }
            if rows[0].clicked() || esc {
                said = Some(Said::Cancel);
            }
            now
        });
        said.map(|said| (said, after))
    }
}

/// The field, with the keyboard when the window opens and its name selected without the extension.
fn name_field(ui: &mut egui::Ui, n: &mut Naming) -> egui::Response {
    let mut out = egui::TextEdit::singleline(&mut n.typed).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)).show(ui);
    // Asked again until it has it: not in the pass that only measures the window.
    if !n.ready && !ui.is_sizing_pass() {
        out.response.request_focus();
        let end = n.typed.rfind('.').unwrap_or(n.typed.len());
        let end = n.typed[..end].chars().count();
        let range = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(end));
        out.state.cursor.set_char_range(Some(range));
        out.state.store(ui.ctx(), out.response.id);
        // Not `has_focus()`: false while the window of EyeCanSee has no keyboard.
        n.ready = ui.memory(|m| m.has_focus(out.response.id));
    }
    out.response.response
}
