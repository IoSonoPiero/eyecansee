//! Taking files out of a copy or a cut (#384): one file from its right-click menu, the selected
//! ones (also Ctrl + Shift + C), or everything (the ✕ of the status bar, Esc in the grid, the Edit menu). The files
//! themselves are never touched; the system clipboard, if it still holds the copy, is written
//! again with the files left, so Ctrl+V pastes exactly what the marks show, or emptied with
//! nothing left, so the file manager does not paste those files either. And a copy that the clipboard no longer holds
//! (something copied in another program since) goes, marks and all, when the clipboard is read.

use std::time::{Duration, Instant};

use eframe::egui::{self, Key};

use crate::App;
use crate::transfer::{self, Clip};

/// `clip` without the items `gone`: each path dropped with its line of `text` (`App::clip` writes
/// one line per path). `None` when nothing is left. A name with a line break in it makes more lines
/// than paths: then `line` writes the text again from the paths left.
pub(crate) fn without(clip: &Clip, gone: &[String], line: impl Fn(&str) -> String) -> Option<Clip> {
    let lines: Vec<&str> = clip.text.split('\n').collect();
    let paired = lines.len() == clip.paths.len();
    let mut paths = Vec::new();
    let mut text = Vec::new();
    for (i, p) in clip.paths.iter().enumerate() {
        if gone.contains(p) {
            continue;
        }
        paths.push(p.clone());
        text.push(if paired { lines[i].to_string() } else { line(p) });
    }
    if paths.is_empty() {
        return None;
    }
    Some(Clip { paths, text: text.join("\n"), ..clip.clone() })
}

/// `path` of the place `base` is among the items of `clip` (it has the mark of the copy).
pub(crate) fn holds(clip: Option<&Clip>, base: &str, path: &str) -> bool {
    clip.is_some_and(|c| c.base == base && c.paths.iter().any(|p| p == path))
}

/// The right-click menu of `clicked`, an item of the grid of the place `base`, with `chosen` the
/// items its actions work on (`App::chosen`): whether "Take this file out" is there (it has the
/// mark), and the number for "Take the N selected out" (more than one of `chosen` with the mark,
/// also the whole copy: the two items always one under the other, Piero 9/12).
pub(crate) fn menu_counts(clip: Option<&Clip>, base: &str, clicked: &str, chosen: &[String]) -> (bool, Option<usize>) {
    if clip.is_none_or(|c| c.base != base) {
        return (false, None);
    }
    let this = holds(clip, base, clicked);
    let n = chosen.iter().filter(|p| holds(clip, base, p)).count();
    (this, (this && n > 1).then_some(n))
}

/// Why taking out of the copy is off (Fluent id): in the viewer, nothing copied, a paste or an undo
/// of files under way (a drop leaves the copy there while it runs), or, for the selected ones
/// (`chosen`: how many of them have the mark; `None` for everything), none of them in the copy.
pub(crate) fn take_out_id(viewing: bool, copied: bool, busy: bool, chosen: Option<usize>) -> Option<&'static str> {
    match () {
        _ if viewing => Some("tb-off-viewer"),
        _ if !copied => Some("off-clip-empty"),
        _ if busy => Some("off-undo-busy"),
        _ if chosen == Some(0) => Some("off-clip-none-chosen"),
        _ => None,
    }
}

/// The clipboard read by egui (Ctrl+V, or Paste chosen in a menu) no longer holds the copy of
/// `copied`: some text that is not its lines, or an image (egui gives one only when there is no
/// text). An empty clipboard gives no event, so it is not seen.
pub(crate) fn stale(copied: &str, events: &[egui::Event], own: Option<u64>) -> bool {
    events.iter().any(|e| match e {
        egui::Event::Paste(text) => !transfer::on_clipboard(copied, text),
        egui::Event::PasteImage(_) => !own_image(own, e),
        _ => false,
    })
}

/// #430 (Piero, 9/12): EyeCanSee remembers its copy or cut of files by itself, and copying the
/// viewer's image does not end it, though the image takes the place of the copy's text on the
/// clipboard. A paste that gives back that image (`own`, the fingerprint of the last one put,
/// `copy_image::put`) is not another program's copy: Ctrl + V and Paste still paste the files,
/// and their marks stay. Something copied in another program since (text, another image) ends the
/// copy as before. The one place where the two copies meet.
pub(crate) fn own_image(own: Option<u64>, event: &egui::Event) -> bool {
    match event {
        egui::Event::PasteImage(image) => own.is_some_and(|own| own == crate::copy_image::fingerprint_pasted(image)),
        _ => false,
    }
}

/// The folder of "Paste into this folder" (`paste_to`, asked at its instant) when a paste came
/// (`pasting`), however late: eframe reads the clipboard on the window's thread before the frame,
/// seconds for a large image (#430, C1), and that wait is no reason to paste into the folder open.
/// With no paste, the folder waits up to `PASTE_WAIT` (`None` then: nothing on the clipboard to
/// read), so a later Ctrl+V goes where it is.
pub(crate) fn paste_target(paste_to: &mut Option<(String, Instant)>, pasting: bool, now: Instant) -> Option<String> {
    if pasting {
        return paste_to.take().map(|(dir, _)| dir);
    }
    if paste_to.as_ref().is_some_and(|(_, at)| now.saturating_duration_since(*at) > PASTE_WAIT) {
        *paste_to = None;
    }
    None
}

/// How long "Paste into this folder" waits for the clipboard's read with nothing read.
pub(crate) const PASTE_WAIT: Duration = Duration::from_secs(1);

/// A rewrite of the clipboard waiting for it to be read (`ask_to_rewrite`): the copy's text there
/// (`old`), what it gets if it still holds that (`new`: the items left, empty for none), and when.
#[derive(Clone)]
struct Rewrite {
    old: String,
    new: String,
    at: std::time::Instant,
}

fn rewrite_id() -> egui::Id {
    egui::Id::unique("clip-edit-rewrite")
}

/// Items taken out of the copy: the clipboard is written again with `new`, the items left (empty
/// once everything is out, Piero, 5/12: the file manager would still paste those files, and move
/// them after a cut), only if it still holds the copy's `old` text: something copied in another
/// program since stays (audit 6/12, F.3). It is read as Ctrl+V reads it (`App::request_paste`), and
/// `rewrite_clipboard` writes it. A rewrite still waiting keeps its `old`: the clipboard holds that.
fn ask_to_rewrite(app: &App, ctx: &egui::Context, old: String, new: String) {
    let old = ctx.data(|d| d.get_temp::<Rewrite>(rewrite_id())).map_or(old, |w| w.old);
    ctx.data_mut(|d| d.insert_temp(rewrite_id(), Rewrite { old, new, at: std::time::Instant::now() }));
    app.request_paste(ctx);
}

/// Before the frame (`raw_input_hook`): the clipboard read for `ask_to_rewrite` arrives as a
/// paste, taken out of the events (it pastes nothing); if it holds the copy (`on_clipboard`, as for
/// Ctrl+V), it gets the items left, or is emptied; otherwise (another program's copy since) it stays
/// as it is, and the text of the items left is given back: the copy with that text goes (as
/// `forget_stale_clip`). Nothing read within a second (an empty clipboard sends nothing): forgotten.
fn rewrite_clipboard(ctx: &egui::Context, raw: &mut egui::RawInput, own: Option<u64>, now: std::time::Instant) -> Option<String> {
    let w = ctx.data(|d| d.get_temp::<Rewrite>(rewrite_id()))?;
    let read = raw.events.iter().position(|e| matches!(e, egui::Event::Paste(_) | egui::Event::PasteImage(_)));
    if read.is_none() && now.saturating_duration_since(w.at) < std::time::Duration::from_secs(1) {
        return None;
    }
    ctx.data_mut(|d| d.remove::<Rewrite>(rewrite_id()));
    match read.map(|i| raw.events.remove(i)) {
        Some(egui::Event::Paste(now)) if transfer::on_clipboard(&w.old, &now) => {
            log!("the copy taken out: the clipboard {}", if w.new.is_empty() { "emptied" } else { "written with the items left" });
            ctx.copy_text(w.new);
            None
        }
        // The viewer's image (#430): left there, the copy stays.
        Some(e) if own_image(own, &e) => None,
        Some(_) => Some(w.new),
        None => None,
    }
}

/// "yes" for a cut: the texts that say "out of the cut" (Fluent selector `$cut`).
fn cut_arg(clip: Option<&Clip>) -> &'static str {
    if clip.is_some_and(|c| c.cut) { "yes" } else { "no" }
}

impl App {
    /// The item `path` of the grid has the mark of the copy.
    pub(crate) fn clip_holds(&self, path: &str) -> bool {
        holds(self.clip.as_ref(), &self.base, path)
    }

    fn take_out_busy(&self) -> bool {
        self.transfer.is_some() || self.paste_ask.is_some() || self.undoing_files()
    }

    /// Edit > Take the selected out of the copy: why it is off.
    pub(crate) fn take_out_chosen_off(&self) -> Option<String> {
        let n = self.chosen_now().iter().filter(|p| self.clip_holds(p)).count();
        self.off(take_out_id(self.viewing.is_some(), self.clip.is_some(), self.take_out_busy(), Some(n)))
    }

    /// The ✕, Esc, Edit > Take everything out of the copy: why it is off.
    pub(crate) fn take_out_all_off(&self) -> Option<String> {
        self.off(take_out_id(self.viewing.is_some(), self.clip.is_some(), self.take_out_busy(), None))
    }

    /// A text that says "copy" or "cut" as the copy is (`$cut`), with `args`.
    pub(crate) fn clip_text(&self, id: &str, args: &[(&str, &str)]) -> String {
        let mut all = vec![("cut", cut_arg(self.clip.as_ref()))];
        all.extend_from_slice(args);
        self.i18n.t_args(id, &all)
    }

    /// The items of the right-click menu of `clicked`, an item of the grid, after Cut and Copy:
    /// "Take this file (folder) out of the copy", which takes out only that one even with the
    /// others still selected, and "Take the N selected out of the copy" (`menu_counts`).
    pub(crate) fn take_out_items(&self, path: Option<String>, clicked: &str) -> Vec<crate::browser::MenuItem> {
        if self.take_out_all_off().is_some() {
            return Vec::new();
        }
        let (this, n) = menu_counts(self.clip.as_ref(), &self.base, clicked, &self.chosen(path.clone()));
        let mut items = Vec::new();
        if this {
            let id = if clicked.ends_with('/') { "menu-take-out-folder" } else { "menu-take-out-file" };
            items.push(Some((self.clip_text(id, &[]), String::new(), crate::actions::Act::TakeOut(clicked.to_string()))));
        }
        if let Some(n) = n {
            let keys = self.i18n.t("key-take-out-chosen");
            items.push(Some((self.clip_text("menu-take-out-n", &[("n", &n.to_string())]), keys, crate::actions::Act::TakeOutChosen(path))));
        }
        items
    }

    /// Takes `paths` out of the copy; the system clipboard, if it still holds the copy, gets the
    /// items left, or is emptied with none left, the copy gone (`ask_to_rewrite`).
    pub(crate) fn take_out(&mut self, ctx: &egui::Context, paths: &[String]) {
        if self.take_out_all_off().is_some() || paths.is_empty() {
            return;
        }
        let Some(clip) = &self.clip else { return };
        log!("take out of the {}: {} of {}", if clip.cut { "cut" } else { "copy" }, paths.len(), clip.paths.len());
        let left = without(clip, paths, |p| self.display(p));
        // The viewer's image on the clipboard (#430): no copy's text there to write again.
        if self.own_image_held() {
            log!("take out: the viewer's image still on the clipboard, left as it is");
        } else {
            ask_to_rewrite(self, ctx, clip.text.clone(), left.as_ref().map(|l| l.text.clone()).unwrap_or_default());
        }
        self.clip = left;
        self.grid_shown.copied.take();
    }

    /// The selected items with the mark (`None`: as Edit > Take the selected out of the copy).
    pub(crate) fn take_out_chosen(&mut self, ctx: &egui::Context, path: Option<String>) {
        let paths: Vec<String> = self.chosen(path).into_iter().filter(|p| self.clip_holds(p)).collect();
        self.take_out(ctx, &paths);
    }

    /// Everything out of the copy (the ✕, Esc, the Edit menu): the status bar says how many for a
    /// while. The clipboard is emptied if it still holds the copy (`ask_to_rewrite`).
    pub(crate) fn take_out_all(&mut self, ctx: &egui::Context) {
        if self.take_out_all_off().is_some() {
            return;
        }
        let Some(clip) = self.clip.take() else { return };
        let n = clip.paths.len().to_string();
        log!("take everything out of the {}: {n}", if clip.cut { "cut" } else { "copy" });
        if self.own_image_held() {
            log!("take out: the viewer's image still on the clipboard, left as it is");
        } else {
            ask_to_rewrite(self, ctx, clip.text, String::new());
        }
        let cut = if clip.cut { "yes" } else { "no" };
        self.status.status_note = Some(self.i18n.t_args("status-taken-out", &[("cut", cut), ("n", &n)]));
        self.status.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
    }

    /// An Esc for the grid or the panel on the left, pressed on purpose: not a repeat of the key held
    /// down, nor one still held from leaving full screen in the viewer (`viewer::esc_held`); not
    /// while dragging (`drag_end` reads that Esc to give the drag up), nor under a window.
    pub(crate) fn esc_free(&self, ctx: &egui::Context) -> bool {
        let held = crate::viewer::esc_held(ctx);
        let pressed = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Escape, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none())));
        pressed && !held && self.drag.now.is_none() && !self.asking() && !self.help.open && !egui::Popup::is_any_open(ctx)
    }

    /// Esc in the grid (`name_keys`) or in the panel on the left (`panel_esc`), after the box of the
    /// letters and the filter left it: the third step, everything out of the copy.
    pub(crate) fn clip_esc(&mut self, ctx: &egui::Context) {
        if self.esc_free(ctx) && self.take_out_all_off().is_none() {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
            self.take_out_all(ctx);
        }
    }

    /// Ctrl + Shift + C in the grid: the selected items with the mark out of the copy, as Edit >
    /// Take the selected out of the copy (decided on 5/12); none of them with the mark, nothing.
    /// Never a copy: `clip_keys` makes `Event::Copy` of Ctrl + C alone, so this comes as the C key.
    /// Not under a window, the guide, a menu or while dragging, as Esc (`clip_esc`).
    pub(crate) fn take_out_key(&mut self, ctx: &egui::Context) {
        if self.asking() || self.help.open || self.drag.now.is_some() || egui::Popup::is_any_open(ctx) {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::C)) && self.take_out_chosen_off().is_none() {
            log!("Ctrl+Shift+C: the selected out of the copy");
            self.take_out_chosen(ctx, None);
        }
    }

    /// Before the frame: the clipboard read after taking items out of the copy, written again if
    /// it still holds the copy (`rewrite_clipboard`); if it holds something else, the copy left
    /// goes, as below: Ctrl+V would not paste it (audit 6/12, F.3). Only that copy: not one made
    /// since.
    pub(crate) fn clipboard_read_for_take_out(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(left) = rewrite_clipboard(ctx, raw, self.copy_image.own, std::time::Instant::now())
            && self.clip.as_ref().is_some_and(|c| c.text == left)
        {
            log!("the clipboard holds something else: the copy left goes");
            self.clip = None;
        }
    }

    /// Point 6 of #384: the clipboard, read by egui for a paste, holds something else now (copied
    /// in another program): Ctrl+V would not paste these items, so the copy goes, and its marks.
    /// Read only when egui reads it: nothing asks the clipboard over and over.
    pub(crate) fn forget_stale_clip(&mut self, events: &[egui::Event]) {
        if self.clip.as_ref().is_some_and(|c| stale(&c.text, events, self.copy_image.own)) {
            log!("the clipboard holds something else: the copy goes");
            self.clip = None;
        }
    }

    /// The viewer's image is about to take the place of what is on the clipboard (`copy_image`): if
    /// another program's copy is there, the files copied or cut before it are over now, as at a
    /// Ctrl + V (D242). Afterwards only our image would be seen there, and Ctrl + V would paste, or
    /// move, those files. An image of ours is not read, nor is the clipboard while one is going on
    /// it (`own_image_held`, D237); nothing read, the files stay (#430).
    pub(crate) fn forget_clip_before_image(&mut self) {
        if self.clip.is_none() || self.own_image_held() {
            return;
        }
        if let Some(read) = (self.copy_image.clipboard)(true) {
            self.forget_stale_clip(&[read]);
        }
    }

    /// In the status bar: "N items copied: Ctrl + V to paste", with where the copy comes from on hover,
    /// and the ✕ that takes everything out (`Act::TakeOutAll`), light as the Keys button.
    pub(crate) fn clip_status(&self, ui: &mut egui::Ui) -> Option<crate::actions::Act> {
        use crate::icons;
        let clip = self.clip.as_ref()?;
        let (icon, id) = if clip.cut { (icons::Icon::Cut, "status-cut") } else { (icons::Icon::Copied, "status-copied") };
        ui.add(icons::image(ui.ctx(), icon, 16.0));
        let r = ui.label(self.i18n.t_args(id, &[("n", &clip.paths.len().to_string())]));
        if let Some(from) = self.clip_from() {
            r.on_hover_text(from);
        }
        let close = ui.add_enabled(self.take_out_all_off().is_none(), icons::bar_icon(ui, icons::Line::Close, icons::SMALL_ICON));
        let clicked = close.on_hover_text(self.clip_text("menu-take-out-all", &[])).clicked();
        ui.separator();
        clicked.then_some(crate::actions::Act::TakeOutAll)
    }

    /// The tooltip of "N items copied" in the status bar: where the copy comes from, and how to correct it.
    pub(crate) fn clip_from(&self) -> Option<String> {
        let clip = self.clip.as_ref()?;
        let dir = crate::source::parent(clip.paths.first()?);
        let shown = crate::address::without_password(&crate::navigation::shown(&clip.base, &dir));
        Some(self.clip_text("status-clip-from", &[("dir", &crate::navigation::as_text(&shown))]))
    }
}

#[cfg(test)]
mod tests;
