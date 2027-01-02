//! Files and folders of the grid dragged onto a folder (#362): of the grid, of the tree, or of
//! another place of the left panel (a disk, a phone, a server). Without keys a drag moves on the
//! same device and copies onto another one; Ctrl copies, Shift moves (as GNOME Files and Windows
//! File Explorer). The drop is a paste of its own (`App::paste_dropped`): the same questions and
//! copy box as Ctrl+V, and the clipboard stays as it was. Out of the window, to other programs:
//! `drag_out.rs` (#382).

use eframe::egui::{self, CursorIcon, Key, Pos2, Rect, Ui, vec2};

use crate::{App, Focus, source, transfer};

/// Seconds a closed folder of the tree waits under a drag before it opens (as the file managers
/// do), so a folder inside it can be reached.
const SPRING: f64 = 0.8;

/// Where a drop goes: a folder of the place open, or the address of a row of the left panel
/// (another place, or this one reached from its row).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum To {
    Here(String),
    Address(String),
}

/// A folder under the drag, and its name as the panel or the grid shows it.
#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub(crate) to: To,
    pub(crate) label: String,
}

thread_local! {
    /// Where the folders of this computer looked at by the drag under way really are
    /// (`real_dir`): worked out once per folder and drag, not at every frame.
    static REAL: std::cell::RefCell<std::collections::HashMap<String, String>> = Default::default();
}

/// The folder `dir` of this computer ("home/me/NAS/") where it really is ("mnt/nas-prova/"), its
/// links followed on this computer only (`devices::real_on_this_computer`, which never touches a
/// share): a folder reached through a link to a share is on that share, and files dropped on it
/// were moved away from this computer (#429).
fn real_dir(dir: &str) -> String {
    let find = || crate::devices::real_on_this_computer(std::path::Path::new(&format!("/{dir}"))).to_string_lossy().trim_matches('/').to_string();
    REAL.with(|r| r.borrow_mut().entry(dir.to_string()).or_insert_with(find).clone())
}

/// A drag under way.
pub(crate) struct Drag {
    pub(crate) paths: Vec<String>,
    /// The place (`App::base`) they come from.
    pub(crate) base: String,
    /// Where it can drop, gathered while the frame is drawn.
    pub(crate) zones: Vec<(Rect, Target)>,
    /// Those of the frame before, once it was drawn.
    pub(crate) seen: Vec<(Rect, Target)>,
    /// A closed folder of the tree under the pointer, and since when (`SPRING`).
    hover: Option<(egui::Id, f64)>,
    /// The last address looked at, opened once (`source::open`), and where it goes.
    resolved: Option<(String, Option<transfer::Dest>)>,
    /// The address looked at still opening (a share that does not answer): refused until done.
    resolving: Option<(String, crate::opening::Job)>,
    /// Where the pointer was last seen (#382: where the release given to egui goes).
    pub(crate) last: Option<Pos2>,
    /// Out of the window, #382: the status bar said these items stay inside; the system's drag
    /// failed (not tried again).
    pub(crate) told: bool,
    pub(crate) out_failed: bool,
    /// The pointer left the window in this frame (X11, #448: over a window that covers this one
    /// its positions stay inside).
    pub(crate) gone: bool,
    /// The frames drawn since it started, up to two: in the first `seen` may lack the folders laid out
    /// before the cell dragged.
    frames: u8,
    /// The place open when `seen` was laid out (`App::base`).
    place: String,
}

impl Drag {
    pub(crate) fn new(paths: Vec<String>, base: String) -> Drag {
        REAL.with(|r| r.borrow_mut().clear());
        Drag { paths, place: base.clone(), base, frames: 0, zones: Vec::new(), seen: Vec::new(), hover: None, resolved: None, resolving: None, last: None, told: false, out_failed: false, gone: false }
    }
}

#[derive(Default)]
pub(crate) struct Drags {
    pub(crate) now: Option<Drag>,
    /// A drag from a cell outside its picture and name: the selection rectangle starts instead.
    pub(crate) band: bool,
    /// The place a dropped paste under way takes its items from (`App::moved_away`).
    pub(crate) moved_from: Option<String>,
    /// A drag handed to the system (#382): the release egui did not see, given at this position
    /// in the next input (`App::drag_released`).
    pub(crate) release_at: Option<Pos2>,
    /// The drag handed to the system, until it ends: brought back over the window, it is ours again.
    pub(crate) handed: Option<crate::drag_out::Handed>,
    /// Tests: the system's drag stands ready, and takes the files handed over here; what the
    /// compositor would say of it.
    #[cfg(test)]
    pub(crate) out_test: Option<Vec<std::path::PathBuf>>,
    #[cfg(test)]
    pub(crate) out_events: Vec<crate::drag_out::Back>,
    /// Tests: the window as one of X11.
    #[cfg(test)]
    pub(crate) out_x11: bool,
}

/// What a drop does, on the same device or not: Ctrl copies, Shift moves; without them a move on
/// the same device, a copy onto another one (GNOME Files, "Copy or move files and folders";
/// Windows File Explorer the same between drives).
pub(crate) fn copies(ctrl: bool, shift: bool, same_device: bool) -> bool {
    if ctrl {
        true
    } else if shift {
        false
    } else {
        !same_device
    }
}

/// Whether `paths` of `from` may not go into the folder `dir` of `to` (`copy`: copied): not
/// into a trash nor onto the list of a phone's storages, not into a folder dragged or inside one,
/// and not moved into the folder they are in (nothing would happen).
pub(crate) fn refused(paths: &[String], from: &str, to: &str, dir: &str, copy: bool) -> bool {
    let same = from == to;
    source::is_trash(dir)
        || source::in_trash(dir)
        || (to.starts_with("mtp://") && dir.is_empty())
        || (same && paths.iter().any(|p| p.ends_with('/') && dir.starts_with(p.as_str())))
        || (same && !copy && paths.iter().all(|p| source::parent(p) == dir))
}

/// Near the top or bottom edge of `ui` the area scrolls, to reach what is out of sight. `ui` is the
/// inside of a scroll area with all its content already laid out (`edge_step`).
pub(crate) fn edge_scroll(ui: &Ui, at: Pos2) {
    let dy = edge_step(ui.clip_rect().y_range(), ui.min_rect().y_range(), at.y);
    if dy != 0.0 {
        ui.scroll_with_delta(vec2(0.0, dy));
    }
    ui.ctx().request_repaint();
}

/// How far an area scrolls in a frame, the pointer at `at` near its top or bottom edge (`seen`:
/// the part in sight; `content`: all of it): 12 points towards that edge while there is more
/// beyond it, never past it. An area with all in sight stays still: asked to scroll anyway (the
/// Network block of one share), egui moved it past its end and back at every frame, its fade at
/// the edge pulsing over the row under the pointer (DRLMP).
pub(crate) fn edge_step(seen: egui::Rangef, content: egui::Rangef, at: f32) -> f32 {
    const EDGE: f32 = 24.0;
    const STEP: f32 = 12.0;
    // Less than half a point beyond: the rounding of the layout, nothing to reach.
    let (above, below) = ((seen.min - content.min).max(0.0), (content.max - seen.max).max(0.0));
    if at < seen.min + EDGE && above >= 0.5 {
        above.min(STEP)
    } else if at > seen.max - EDGE && below >= 0.5 {
        -below.min(STEP)
    } else {
        0.0
    }
}

/// Why nothing can be dropped now (Fluent id): an undo of files under way (its box at the
/// bottom right) says so, not "a copy" (audit 6/12, F.5); a copy, a paste asked or a window
/// asking (`other`) says a copy.
pub(crate) fn busy_id(undoing: bool, other: bool) -> Option<&'static str> {
    match () {
        _ if undoing => Some("drag-busy-undo"),
        _ if other => Some("drag-busy"),
        _ => None,
    }
}

/// What the drop over a target would do, or why it would not.
enum Plan {
    /// Where the items go, copied (`true`) or moved.
    Drop(Box<(transfer::Dest, bool)>),
    /// A copy, a paste asked or an undo of files under way: one at a time. The Fluent id of
    /// why (`busy_id`).
    Busy(&'static str),
    Refused,
}

impl App {
    /// A drag from the cell of item `i` (`path`): from its picture or name (`grip`) the items
    /// selected, or this one alone if it is not selected, with the mouse alone; from the rest of the
    /// cell the selection rectangle, as from the empty space.
    pub(crate) fn cell_drag(&mut self, ui: &Ui, response: &egui::Response, grip: Rect, i: usize, path: &str) {
        if !response.drag_started() {
            return;
        }
        let origin = ui.input(|p| p.pointer.press_origin());
        if !origin.is_some_and(|o| grip.contains(o)) {
            self.drag.band = true;
            return;
        }
        // The mouse alone carries files: a finger that meant to scroll moved a folder into another,
        // without a question.
        if crate::input_hook::pressed_by_finger(ui.ctx()) {
            return;
        }
        let selected = if self.marked.is_empty() { self.cursor && self.selected == i } else { self.marked.contains(path) };
        if !selected {
            self.marked.clear();
            (self.anchor, self.selected, self.cursor, self.up_selected) = (i, i, true, false);
        }
        self.focus = Focus::Grid;
        let paths = self.chosen(Some(path.to_string()));
        if paths.is_empty() || paths.iter().any(|p| source::is_trash(p) || source::in_trash(p)) {
            return;
        }
        log!("drag: {} items from {:?}", paths.len(), self.dir);
        // A press of its own: a drag handed to the system before is over, whatever it said (#382).
        self.drag.handed = None;
        self.drag.now = Some(Drag::new(paths, self.base.clone()));
    }

    /// A folder where a drag under way can drop (`rect` as it is on screen).
    pub(crate) fn drop_zone(&mut self, ui: &Ui, rect: Rect, to: To, label: &str) {
        let Some(d) = &mut self.drag.now else { return };
        let rect = rect.intersect(ui.clip_rect());
        if rect.is_positive() {
            d.zones.push((rect, Target { to, label: label.to_string() }));
        }
    }

    /// A closed folder of the tree (`id`, at `rect`) under a drag for a while: it opens.
    pub(crate) fn spring(&mut self, ui: &Ui, rect: Rect, id: egui::Id) -> bool {
        let Some(d) = &mut self.drag.now else { return false };
        if !ui.rect_contains_pointer(rect) {
            if d.hover.is_some_and(|(h, _)| h == id) {
                d.hover = None;
            }
            return false;
        }
        let now = ui.input(|i| i.time);
        ui.ctx().request_repaint();
        match d.hover {
            Some((h, since)) if h == id => now - since >= SPRING,
            _ => {
                d.hover = Some((id, now));
                false
            }
        }
    }

    /// During a drag, the area of `ui` scrolls near its top and bottom edges. Called once its
    /// rows are laid out (`edge_step`).
    pub(crate) fn drag_scroll(&self, ui: &Ui) {
        // Not in the frame it starts in: its places to drop may not all be known (`drop_target`).
        if self.drag.now.as_ref().is_some_and(|d| d.frames > 0)
            && let Some(at) = ui.ctx().pointer_interact_pos()
            && ui.clip_rect().contains(at)
        {
            edge_scroll(ui, at);
        }
    }

    /// Once the frame is drawn: the drag dropped on the folder under the pointer, given up (Esc,
    /// or the button let go elsewhere), or still going on, with what a drop would do beside it.
    pub(crate) fn drag_end(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.drag.now.take() else { return self.drag_out_pointer(ctx) };
        // Let go and pressed again in a slow frame: the drag ended where it was first let go.
        let (let_go, pointer, held, esc, mut mods) = ctx.input(|i| (crate::input_hook::drag_let_go(i), i.pointer.interact_pos(), i.pointer.primary_down(), i.key_pressed(Key::Escape), i.modifiers));
        let (mut pos, mut released, mut down) = (let_go.map(|(at, _)| at).or(pointer), let_go.is_some(), held && let_go.is_none());
        // Handed to the system and back over the window (#382): the compositor says where and when.
        let guided = self.drag_guided(ctx);
        // The drop of the system is no button let go in this pass.
        if let (None, Some((_, at_drop))) = (&guided, let_go) {
            mods = at_drop;
        }
        match guided {
            Some(crate::drag_out::Guide::Wait) => {
                // Those seen when it was let go stay.
                d.zones.clear();
                self.drag.now = Some(d);
                return;
            }
            Some(crate::drag_out::Guide::Over(at)) => (pos, down, released) = (at, true, false),
            Some(crate::drag_out::Guide::Dropped(at)) => (pos, down, released) = (at, false, true),
            None => {}
        }
        if esc || !(down || released) {
            log!("drag: given up");
            return;
        }
        let away = match guided.map_or_else(|| self.drag_out(ctx, &mut d, pos, down), |_| crate::drag_out::Out::Inside) {
            crate::drag_out::Out::Handed => return,
            out => out == crate::drag_out::Out::Refused,
        };
        let over = self.drop_target(&mut d, pos, released);
        let plan = over.as_ref().map(|(_, t)| self.plan(ctx, &mut d, t, mods.command, mods.shift));
        if released {
            match (plan, &self.loader) {
                (Some(Plan::Drop(drop)), Some(loader)) => {
                    let (to, copy) = *drop;
                    let clip = transfer::Clip { op: loader.store(), base: d.base, paths: d.paths, cut: !copy, text: String::new() };
                    self.paste_dropped(clip, to);
                }
                _ => log!("drag: let go on no folder"),
            }
            return;
        }
        let said = match (&plan, over) {
            _ if away => {
                ctx.set_cursor_icon(CursorIcon::NoDrop);
                Some(self.i18n.t(self.out_refused_id()))
            }
            (Some(Plan::Drop(drop)), Some((rect, t))) => {
                let rect = &rect;
                let copy = &drop.1;
                let color = crate::theme::accent(&ctx.global_style().visuals);
                ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop-target"))).rect_stroke(*rect, 4.0, egui::Stroke::new(2.0, color), egui::StrokeKind::Inside);
                ctx.set_cursor_icon(if *copy { CursorIcon::Copy } else { CursorIcon::Grabbing });
                Some(self.i18n.t_args(if *copy { "drag-copy" } else { "drag-move" }, &[("dir", &crate::save_dialogs::md(&t.label))]))
            }
            (Some(Plan::Busy(id)), _) => {
                ctx.set_cursor_icon(CursorIcon::NoDrop);
                Some(self.i18n.t(id))
            }
            (Some(Plan::Refused), _) => {
                ctx.set_cursor_icon(CursorIcon::NoDrop);
                None
            }
            _ => {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
                None
            }
        };
        self.drag_label(ctx, pos, d.paths.len(), said);
        self.drag.now = Some(d);
        ctx.request_repaint();
    }

    /// The folder at `pos` for the drag `d`, and where it is. `released`: let go there in this frame.
    /// What counts then is what was on the screen, the folders as the frame before laid them out: this
    /// one is not seen yet, and near an edge it has scrolled, another folder under the pointer than
    /// the one with the border.
    fn drop_target(&self, d: &mut Drag, pos: Option<Pos2>, released: bool) -> Option<(Rect, Target)> {
        let now = std::mem::take(&mut d.zones);
        let before = std::mem::replace(&mut d.seen, now);
        let at = |zones: &[(Rect, Target)]| pos.and_then(|p| zones.iter().rev().find(|(r, _)| r.contains(p))).cloned();
        let over = match released {
            false => at(&d.seen),
            // Another place opened in this frame: the folder seen is not of this one.
            true if d.place != self.base => None,
            true => at(&before).or_else(|| if d.frames < 2 { at(&d.seen) } else { None }),
        };
        d.frames = (d.frames + 1).min(2);
        if d.place != self.base {
            d.place.clone_from(&self.base);
        }
        over
    }

    /// Beside the pointer: how many items, and what letting go here would do.
    fn drag_label(&self, ctx: &egui::Context, pos: Option<Pos2>, n: usize, said: Option<String>) {
        let Some(pos) = pos else { return };
        let mut text = self.i18n.t_args("drag-items", &[("n", &n.to_string())]);
        if let Some(said) = said {
            text = format!("{text}\n\n{said}");
        }
        egui::Area::new(egui::Id::unique("drag-label")).order(egui::Order::Tooltip).fixed_pos(pos + vec2(18.0, 18.0)).interactable(false).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(360.0);
                crate::save_dialogs::notice_text(ui, &text);
            });
        });
    }

    /// What dropping `d` on `t` would do: where, copied or moved; or why not.
    fn plan(&mut self, ctx: &egui::Context, d: &mut Drag, t: &Target, ctrl: bool, shift: bool) -> Plan {
        // Another place opened meanwhile: the items would be taken from the same paths of that one.
        if d.base != self.base {
            return Plan::Refused;
        }
        if self.originals_in_use() {
            return Plan::Busy("tb-off-busy");
        }
        if let Some(id) = busy_id(self.undoing_files(), self.transfer.is_some() || self.paste_ask.is_some() || self.asking()) {
            return Plan::Busy(id);
        }
        let Some(to) = self.dest(ctx, d, &t.to) else { return Plan::Refused };
        // A phone opened through the file manager (gvfs): its root lists its storages.
        if self.devices.iter().any(|p| p.phone && p.path.trim_matches('/') == to.dir.trim_end_matches('/')) {
            return Plan::Refused;
        }
        let copy = copies(ctrl, shift, self.same_device(&d.base, &d.paths, &to));
        if refused(&d.paths, &d.base, &to.base, &to.dir, copy) {
            return Plan::Refused;
        }
        Plan::Drop(Box::new((to, copy)))
    }

    /// The place and folder of `to`: an address opened once (no connection yet), the store of the
    /// place open when it is that one. One of this computer opens away from the window (a share
    /// that does not answer stood it still while the pointer was over its row, audit of 9/12):
    /// refused until it has opened.
    pub(crate) fn dest(&self, ctx: &egui::Context, d: &mut Drag, to: &To) -> Option<transfer::Dest> {
        let loader = self.loader.as_ref()?;
        let address = match to {
            To::Here(dir) => return Some(transfer::Dest { op: loader.store(), base: self.base.clone(), dir: dir.clone(), home: false }),
            To::Address(a) => a,
        };
        if d.resolved.as_ref().is_none_or(|(a, _)| a != address) {
            let opened = if crate::opening::away(address) {
                // Waited for a moment when first over the row; then only looked at, every frame.
                let (job, ready) = match d.resolving.take().filter(|(a, _)| a == address) {
                    Some((_, job)) => (job.clone(), job.ready()),
                    None => {
                        let job = crate::opening::start(address, self.rt.handle(), ctx);
                        (job.clone(), job.first(crate::opening::HOVER_WAIT))
                    }
                };
                match ready {
                    Some(opened) => opened,
                    None => {
                        d.resolving = Some((address.clone(), job));
                        return None;
                    }
                }
            } else {
                let _guard = self.rt.enter();
                source::open(address)
            };
            // An address of a file is no folder to drop into.
            let dest = opened.ok().filter(|s| s.start.is_none()).map(|s| {
                let op = if s.base == self.base { loader.store() } else { s.op };
                transfer::Dest { op, base: s.base, dir: s.dir, home: s.home }
            });
            d.resolved = Some((address.clone(), dest));
        }
        d.resolved.as_ref().and_then(|(_, dest)| dest.clone())
    }

    /// Whether the items `paths` of `base` and the folder of `to` are on one device: the same
    /// place, and on this computer the same external disk (or none) and the same share of the
    /// Network block (or none): a share mounted as a folder is another computer's disk, and files
    /// dropped on it were moved away from this one (#429). On Windows the bases differ already.
    fn same_device(&self, base: &str, paths: &[String], to: &transfer::Dest) -> bool {
        let from = paths.first().map(|p| source::parent(p)).unwrap_or_default();
        let share = |dir: &str| crate::network::mount_holding(&self.shares.network, &real_dir(dir));
        base == to.base && (base != "/" || (self.disk_of(&from) == self.disk_of(&to.dir) && share(&from) == share(&to.dir)))
    }

    /// The end of a move dropped from the place open into another (#362): what went away leaves
    /// the grid, as `on_pasted` does when the destination is the place open.
    pub(crate) fn moved_away(&mut self, to_base: &str, gone: &[String]) {
        let from = self.drag.moved_from.take();
        if from.as_deref() == Some(self.base.as_str()) && to_base != self.base && !gone.is_empty() {
            self.remove_items(&gone.iter().map(|p| (p.clone(), false)).collect::<Vec<_>>());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{To, busy_id, copies, edge_step, refused};
    use crate::transfer;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use eframe::egui::{Event, Modifiers, PointerButton, Pos2, Rect, Sense, vec2};

    /// The cells of the grid as the last frame laid them out, in their order (folders, then
    /// files): the widgets that take both clicks and drags, smaller than the grid.
    pub(crate) fn cells(h: &Harness) -> Vec<Rect> {
        h.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense == Sense::click_and_drag() && (60.0..400.0).contains(&w.rect.width()) && w.rect.height() > 60.0).map(|w| w.rect).collect())
    }

    /// The button pressed at `from`, the pointer taken past egui's threshold and on to `to`.
    pub(crate) fn drag_to(h: &mut Harness, from: Pos2, to: Pos2) {
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        h.frame(vec![Event::PointerMoved(from)]);
        h.frame(vec![button(from, true)]);
        h.frame(vec![Event::PointerMoved(from + vec2(12.0, 12.0))]);
        h.frame(vec![Event::PointerMoved(to)]);
        h.frame(vec![Event::PointerMoved(to)]);
    }

    /// Let go at `at`, with `mods` held.
    fn drop_at(h: &mut Harness, at: Pos2, mods: Modifiers) {
        h.frame(vec![Event::ModifiersChanged(mods), Event::PointerMoved(at)]);
        h.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: mods }]);
        h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// #362: a photo dragged onto a folder of the grid moves there (the same disk); with Ctrl
    /// held when it is let go, another is copied there and stays. A drag from the edge of a cell,
    /// outside its picture and name, still draws the selection rectangle, and a click still selects.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn dragged_onto_a_folder_of_the_grid() {
        if own_folder("drag::tests::dragged_onto_a_folder_of_the_grid") {
            return;
        }
        let dir = folder("drag-grid", &["a.png", "b.png", "c.png"]);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 3 && a.listings.get(&a.dir).is_some_and(|l| l.as_ref().is_ok_and(|l| l.dirs.len() == 1)), "the folder and sub/ listed");
        h.frame(Vec::new());
        let c = cells(&h);
        assert_eq!(c.len(), 4, "sub/, a.png, b.png, c.png: {c:?}");
        // A click on b.png selects it.
        let click = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        h.frame(vec![Event::PointerMoved(c[2].center())]);
        h.frame(vec![click(c[2].center(), true)]);
        h.frame(vec![click(c[2].center(), false)]);
        assert!(h.app.cursor && h.app.selected == 2 && h.app.drag.now.is_none(), "the click did not select b.png");
        // From the edge of the cell of sub/ across to c.png: the rectangle marks them all.
        drag_to(&mut h, c[0].left_center() + vec2(2.0, 0.0), c[3].center());
        assert!(h.app.drag.now.is_none() && h.app.marked.len() == 4, "the rectangle did not mark the four cells: {}", h.app.marked.len());
        drop_at(&mut h, c[3].center(), Modifiers::NONE);
        h.frame(vec![Event::PointerMoved(c[1].center())]);
        h.frame(vec![click(c[1].center(), true)]);
        h.frame(vec![click(c[1].center(), false)]);
        // a.png onto sub/: moved.
        drag_to(&mut h, c[1].center(), c[0].center());
        let d = h.app.drag.now.as_ref().expect("the drag of a.png started");
        assert_eq!(d.paths.len(), 1, "only a.png dragged: {:?}", d.paths);
        assert!(d.seen.iter().any(|(_, t)| matches!(&t.to, To::Here(p) if p.ends_with("sub/"))), "sub/ not a place to drop");
        drop_at(&mut h, c[0].center(), Modifiers::NONE);
        h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && dir.join("sub/a.png").exists(), "a.png moved into sub/");
        assert!(!dir.join("a.png").exists(), "a.png was copied, not moved");
        h.until(|a| a.files().len() == 2, "a.png gone from the grid");
        h.frame(Vec::new());
        // b.png (now the first file) onto sub/ with Ctrl: copied.
        let c = cells(&h);
        drag_to(&mut h, c[1].center(), c[0].center());
        drop_at(&mut h, c[0].center(), Modifiers::COMMAND);
        h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && dir.join("sub/b.png").exists(), "b.png copied into sub/");
        assert!(dir.join("b.png").exists(), "b.png was moved, not copied");
        assert!(h.app.clip.is_none(), "the drag went through the clipboard");
    }

    /// A finger dragged from a file or a folder onto a folder carries nothing, in the cells and in the
    /// rows; the mouse does, in the very next frame after the finger too.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_finger_carries_no_files() {
        use crate::grid_list::View;
        use crate::input_hook::tests::finger;
        use eframe::egui::TouchPhase::{End, Move, Start};
        if own_folder("drag::tests::a_finger_carries_no_files") {
            return;
        }
        let dir = folder("drag-finger", &["a.png", "b.png"]);
        for sub in ["one", "two", "three"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 2 && a.listing_dirs() == 3, "the folder listed");
        h.keep_painted = true;
        // The name of an item in its cell or in its row.
        let at = |h: &Harness, name: &str| {
            let grid = h.app.grid_rect.unwrap();
            h.painted.iter().find(|(t, r)| t.starts_with(name) && grid.contains_rect(*r)).map(|(_, r)| r.center()).unwrap_or_else(|| panic!("no {name} in the grid"))
        };
        for (view, photo, sub) in [(View::Grid, "a.png", "one"), (View::Details, "b.png", "three")] {
            h.app.settings.view = view;
            h.frame(Vec::new());
            h.frame(Vec::new());
            for name in [photo, sub] {
                let (from, two) = (at(&h, name), at(&h, "two"));
                for events in [finger(Start, from), finger(Move, from + vec2(12.0, 12.0)), finger(Move, two), finger(Move, two), finger(End, two)] {
                    h.frame(events);
                    assert!(h.app.drag.now.is_none() && !h.app.drag.band, "{view:?}: a finger carries {name}");
                }
                assert!(h.app.transfer.is_none() && h.app.paste_ask.is_none() && dir.join(name).exists(), "{view:?}: a finger moved {name}");
                // The mouse, right after the finger.
                drag_to(&mut h, from, two);
                assert!(h.app.drag.now.is_some(), "{view:?}: the mouse does not carry {name} after a finger");
                drop_at(&mut h, two, Modifiers::NONE);
                h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && dir.join("two").join(name).exists() && !dir.join(name).exists(), "moved with the mouse");
                h.until(|a| (0..a.items()).filter_map(|i| a.item_path(i)).all(|p| p.trim_end_matches('/').rsplit('/').next() != Some(name)), "gone from the grid");
                h.frame(Vec::new());
            }
        }
    }

    /// The names of what is marked in the grid, in order.
    pub(crate) fn marked(h: &Harness) -> Vec<String> {
        let mut names: Vec<String> = h.app.marked.iter().map(|p| crate::source::name(p).to_string()).collect();
        names.sort_unstable();
        names
    }

    /// The rectangle drawn from the edge of a cell marks what it touches where the button is let go,
    /// also when the program is slow. It marked nothing when it was let go in the frame after the one
    /// it starts in, and its last move was lost when it came in one frame with the button let go.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn rectangle_let_go_in_a_slow_frame() {
        if own_folder("drag::tests::rectangle_let_go_in_a_slow_frame") {
            return;
        }
        let mut h = Harness::new(&folder("drag-short", &["a.png", "b.png", "c.png"]));
        h.until(|a| a.files().len() == 3, "the three pictures listed");
        h.frame(Vec::new());
        let c = cells(&h);
        let (from, to) = (c[0].left_center() + vec2(2.0, 0.0), c[1].center());
        let moved = Event::PointerMoved;
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        // Past egui's threshold.
        let near = from + vec2(12.0, 0.0);
        let mut wrong = Vec::new();
        for (what, frames) in [
            ("a frame for each event", vec![vec![moved(near)], vec![moved(to)], vec![button(to, false)]]),
            ("drawn in one frame, let go in the next", vec![vec![moved(near), moved(to)], vec![button(to, false)]]),
            ("the last move and the button let go in one frame", vec![vec![moved(near)], vec![moved(to), button(to, false)]]),
            ("the pointer gone on in the frame the button is let go", vec![vec![moved(near)], vec![moved(to), button(to, false), moved(c[2].center())]]),
            ("the button pressed again in the frame it is let go", vec![vec![moved(near)], vec![moved(to), button(to, false), moved(c[2].center()), button(c[2].center(), true)]]),
        ] {
            h.app.marked.clear();
            h.frame(vec![moved(from)]);
            h.frame(vec![button(from, true)]);
            frames.into_iter().for_each(|events| h.frame(events));
            h.frame(Vec::new());
            let got = marked(&h);
            if got != ["a.png", "b.png"] || h.app.band.is_some() {
                wrong.push(format!("{what}: {got:?}, the rectangle goes on: {}", h.app.band.is_some()));
            }
            // The press of the last case, over: long before the next one, or it is a double click.
            h.frame(vec![button(c[2].center(), false)]);
            (0..40).for_each(|_| h.frame(Vec::new()));
        }
        assert!(wrong.is_empty(), "not a.png and b.png: {wrong:#?}");
    }

    /// Esc gives up the rectangle, drawn from the edge of a cell as from the empty space: the pointer
    /// goes on and marks nothing more. From the edge of a cell it went on.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn esc_gives_up_the_rectangle() {
        if own_folder("drag::tests::esc_gives_up_the_rectangle") {
            return;
        }
        let mut h = Harness::new(&folder("drag-esc", &["a.png", "b.png", "c.png"]));
        h.until(|a| a.files().len() == 3, "the three pictures listed");
        h.frame(Vec::new());
        let c = cells(&h);
        let empty = Pos2::new(c[0].left() + 2.0, c[0].bottom() + 60.0);
        let got = [empty, c[0].left_center() + vec2(2.0, 0.0)].map(|from| {
            h.app.marked.clear();
            drag_to(&mut h, from, c[1].center());
            assert!(h.app.band.is_some() && marked(&h) == ["a.png", "b.png"], "no rectangle from {from:?}: {:?}", marked(&h));
            h.key(eframe::egui::Key::Escape);
            let at_esc = (marked(&h), h.app.band.is_some());
            h.frame(vec![Event::PointerMoved(c[2].center())]);
            h.frame(vec![Event::PointerButton { pos: c[2].center(), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
            let end = marked(&h);
            (0..40).for_each(|_| h.frame(Vec::new()));
            (at_esc, end)
        });
        assert_eq!(got[0], ((got[0].1.clone(), false), got[0].1.clone()), "from the empty space Esc does not give it up");
        assert_eq!(got[1], got[0], "from the edge of a cell, not as from the empty space");
    }

    /// The items dropped go into the folder under the pointer when the button is let go: not into the
    /// one of the frame before, nor into the one the pointer has gone on to when a slow frame ends.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn dropped_where_the_button_is_let_go() {
        if own_folder("drag::tests::dropped_where_the_button_is_let_go") {
            return;
        }
        let dir = folder("drag-slow", &["a.png", "b.png", "c.png", "d.png", "e.png"]);
        for sub in ["one", "two"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 5 && a.listing_dirs() == 2, "the folder with one/ and two/ listed");
        h.frame(Vec::new());
        // Every picture on the disk, and the folder it is in.
        let on_disk = || {
            let mut all = Vec::new();
            for sub in ["", "one", "two"] {
                all.extend(std::fs::read_dir(dir.join(sub)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".png")).map(|n| format!("{sub}/{n}")));
            }
            all.sort_unstable();
            all
        };
        let c = cells(&h);
        let (one, two) = (c[0].center(), c[1].center());
        let button = |pos, button, pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        let let_go = button(two, PointerButton::Primary, false);
        // Let go over two/, and a click on one/ in the same frame.
        let and_click = |b| vec![vec![Event::PointerMoved(two), button(two, PointerButton::Primary, false), Event::PointerMoved(one), button(one, b, true), button(one, b, false)]];
        let mut wrong = Vec::new();
        for (what, name, frames, wanted) in [
            ("a frame for each event", "a.png", vec![vec![Event::PointerMoved(two)], vec![let_go.clone()], vec![Event::PointerMoved(one)]], ["/b.png", "/c.png", "/d.png", "/e.png", "two/a.png"]),
            ("over two/ and let go in one frame", "b.png", vec![vec![Event::PointerMoved(two), let_go.clone()]], ["/c.png", "/d.png", "/e.png", "two/a.png", "two/b.png"]),
            ("let go over two/, then over one/ in the same frame", "c.png", vec![vec![Event::PointerMoved(two), let_go, Event::PointerMoved(one)]], ["/d.png", "/e.png", "two/a.png", "two/b.png", "two/c.png"]),
            ("let go over two/, then a click on one/ in the same frame", "d.png", and_click(PointerButton::Primary), ["/e.png", "two/a.png", "two/b.png", "two/c.png", "two/d.png"]),
            // The last: it leaves a menu open.
            ("let go over two/, then a right click on one/ in the same frame", "e.png", and_click(PointerButton::Secondary), ["two/a.png", "two/b.png", "two/c.png", "two/d.png", "two/e.png"]),
        ] {
            let i = 2 + h.app.files().iter().position(|f| f.path.ends_with(name)).unwrap();
            let at = cells(&h)[i].center();
            drag_to(&mut h, at, one);
            assert!(h.app.drag.now.is_some(), "{what}: {name} not dragged");
            frames.into_iter().for_each(|events| h.frame(events));
            let left = h.app.files().len();
            h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && !dir.join(name).exists() && a.files().len() < left, "the picture moved");
            let got = on_disk();
            if got != wanted {
                wrong.push(format!("{what}: {got:?}, not {wanted:?}"));
            }
            (0..40).for_each(|_| h.frame(Vec::new()));
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Let go in the frame after the one the drag starts in, on a folder drawn before the picture: the
    /// places to drop of the first frame were not all there yet.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn dropped_in_the_second_frame() {
        if own_folder("drag::tests::dropped_in_the_second_frame") {
            return;
        }
        let dir = folder("drag-second", &["a.png", "b.png"]);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 2 && a.listing_dirs() == 1, "the folder with sub/ listed");
        h.frame(Vec::new());
        let c = cells(&h);
        let (from, sub) = (c[1].center(), c[0].center());
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for events in [vec![Event::PointerMoved(from)], vec![button(from, true)], vec![Event::PointerMoved(from + vec2(12.0, 12.0))]] {
            h.frame(events);
        }
        let d = h.app.drag.now.as_ref().expect("the drag did not start");
        assert!(d.seen.iter().all(|(r, _)| !r.contains(sub)), "sub/ a place to drop already: the test proves nothing");
        h.frame(vec![Event::PointerMoved(sub), button(sub, false)]);
        h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && a.files().len() == 1, "a.png moved");
        assert!(dir.join("sub/a.png").exists() && dir.join("b.png").exists());
    }

    /// A picture dragged to the top edge of a grid of folders, which scrolls under the pointer, and let
    /// go in the frame that brings another folder there: it goes into the one with the border around it.
    /// `system`: the drag was brought back over the window, and the system ends it (`drag_out`).
    fn dropped_while_it_scrolls(system: bool) {
        let dir = folder("drag-scroll", &["a.png"]);
        for n in 0..60 {
            std::fs::create_dir_all(dir.join(format!("sub{n:02}"))).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 1 && a.listing_dirs() == 60, "the folder listed");
        // The picture is the last item, at the end of the grid.
        h.app.focus = crate::Focus::Grid;
        h.key(eframe::egui::Key::End);
        (0..40).for_each(|_| h.frame(Vec::new()));
        let (from, grid) = (cells(&h).last().unwrap().center(), h.app.grid_rect.unwrap());
        let edge = Pos2::new(grid.left() + 60.0, grid.top() + 10.0);
        if system {
            h.app.drag.out_test = Some(Vec::new());
            drag_to(&mut h, from, from + vec2(40.0, 0.0));
            assert!(h.app.drag.now.is_some(), "the drag did not start");
            h.frame(vec![Event::PointerMoved(Pos2::new(1300.0, 300.0))]);
            assert!(h.app.drag.now.is_none() && h.app.drag.handed.is_some(), "not handed to the system");
            h.frame(Vec::new());
            h.app.drag.out_events.push(crate::drag_out::Back::Over(edge.x, edge.y));
            h.frame(Vec::new());
        } else {
            drag_to(&mut h, from, edge);
        }
        // The folder with the border: its name, and the top of its cell.
        let under = |h: &Harness| {
            let d = h.app.drag.now.as_ref().expect("the drag is over");
            d.seen.iter().rev().find(|(r, _)| r.contains(edge)).map(|(r, t)| (t.label.clone(), r.top())).expect("no folder under the pointer")
        };
        // Until the next frame brings the folder above under the pointer.
        let (mut last, mut frames) = (under(&h), 0);
        loop {
            h.frame(Vec::new());
            let before = std::mem::replace(&mut last, under(&h));
            let step = last.1 - before.1;
            if last.0 == before.0 && step > 0.0 && last.1 + step > edge.y {
                break;
            }
            frames += 1;
            assert!(frames < 1000, "the grid does not scroll: {last:?}");
        }
        if system {
            h.app.drag.out_events.push(crate::drag_out::Back::Dropped);
            h.frame(Vec::new());
        } else {
            h.frame(vec![Event::PointerButton { pos: edge, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
        }
        h.until(|a| a.drag.now.is_none() && a.transfer.is_none() && a.paste_ask.is_none() && !dir.join("a.png").exists(), "the picture moved");
        let into: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap()).filter(|e| e.path().join("a.png").exists()).map(|e| e.file_name().into_string().unwrap()).collect();
        assert_eq!(into, [last.0.trim_end_matches('/')], "not into the folder with the border");
    }

    /// Near the edge the grid scrolls under the pointer: the items dropped went into the folder that
    /// the frame being drawn brought there, not into the one with the border around it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn dropped_on_the_folder_with_the_border_while_it_scrolls() {
        if !own_folder("drag::tests::dropped_on_the_folder_with_the_border_while_it_scrolls") {
            dropped_while_it_scrolls(false);
        }
    }

    /// The same for a drag gone out of the window and back, which the system ends (#382).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn dropped_by_the_system_while_it_scrolls() {
        if !own_folder("drag::tests::dropped_by_the_system_while_it_scrolls") {
            dropped_while_it_scrolls(true);
        }
    }

    /// The folder with the border gone from the disk just before the button is let go on it: an error is
    /// said, the picture stays where it is, and no folder is made in the place of the one gone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn dropped_on_a_folder_gone() {
        if own_folder("drag::tests::dropped_on_a_folder_gone") {
            return;
        }
        let mut wrong = Vec::new();
        // Moved, and copied (Ctrl).
        for (name, mods) in [("drag-gone-move", Modifiers::NONE), ("drag-gone-copy", Modifiers::COMMAND)] {
            let dir = folder(name, &["a.png"]);
            std::fs::create_dir_all(dir.join("sub")).unwrap();
            let mut h = Harness::new(&dir);
            h.until(|a| a.files().len() == 1 && a.listing_dirs() == 1, "the folder with sub/ listed");
            h.frame(Vec::new());
            let c = cells(&h);
            drag_to(&mut h, c[1].center(), c[0].center());
            assert!(h.app.drag.now.is_some(), "the drag did not start");
            std::fs::remove_dir(dir.join("sub")).unwrap();
            h.frame(vec![Event::ModifiersChanged(mods), Event::PointerButton { pos: c[0].center(), button: PointerButton::Primary, pressed: false, modifiers: mods }]);
            h.until(|a| a.transfer.is_none() && a.paste_ask.is_none(), "the drop over");
            h.frame(Vec::new());
            let (stays, made) = (dir.join("a.png").exists(), dir.join("sub").exists());
            if h.app.error.as_ref().is_none_or(|e| !e.contains("sub")) || !stays || made {
                wrong.push(format!("{name}: said {:?}, a.png stays {stays}, sub/ made again {made}", h.app.error));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Another place opened while the drag is over a folder, in the very frame the button is let go:
    /// that folder is no longer there to drop into, and nothing is moved.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn no_drop_when_the_place_changes() {
        if own_folder("drag::tests::no_drop_when_the_place_changes") {
            return;
        }
        let dir = folder("drag-place", &["a.png"]);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 1 && a.listing_dirs() == 1, "the folder with sub/ listed");
        h.frame(Vec::new());
        let c = cells(&h);
        drag_to(&mut h, c[1].center(), c[0].center());
        assert!(h.app.drag.now.as_ref().is_some_and(|d| d.seen.iter().any(|(r, _)| r.contains(c[0].center()))), "not over sub/");
        // A made-up server.
        let base = std::mem::replace(&mut h.app.base, "ftp://made-up.invalid/".into());
        h.frame(vec![Event::PointerButton { pos: c[0].center(), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
        assert!(h.app.drag.now.is_none() && h.app.transfer.is_none() && h.app.paste_ask.is_none(), "dropped into a folder of another place");
        h.app.base = base;
        assert!(dir.join("a.png").exists());
    }

    /// Audit 30/12 F30.1: another place opened by itself during the drag, and drawn before the button is let go
    /// (the folder under the pointer is the new place's): the items dragged are the old one's, and
    /// nothing is copied or moved from the same paths of the new one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn no_drop_from_a_place_left_meanwhile() {
        if own_folder("drag::tests::no_drop_from_a_place_left_meanwhile") {
            return;
        }
        let dir = folder("drag-place-left", &["a.png"]);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 1 && a.listing_dirs() == 1, "the folder with sub/ listed");
        h.frame(Vec::new());
        let c = cells(&h);
        drag_to(&mut h, c[1].center(), c[0].center());
        // A made-up server, which has a folder and a photo of the same paths.
        let base = std::mem::replace(&mut h.app.base, "ftp://made-up.invalid/".into());
        for _ in 0..2 {
            h.frame(vec![Event::PointerMoved(c[0].center())]);
        }
        assert!(h.app.drag.now.as_ref().is_some_and(|d| d.seen.iter().any(|(r, _)| r.contains(c[0].center()))), "not over sub/ of the new place");
        h.frame(vec![Event::PointerButton { pos: c[0].center(), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
        assert!(h.app.drag.now.is_none() && h.app.transfer.is_none() && h.app.paste_ask.is_none(), "items of the place left taken from the new one");
        h.app.base = base;
        assert!(dir.join("a.png").exists());
    }

    /// R03.3: another place opened during the drag, and the pointer then taken out of the window: the
    /// system is given nothing, which would be the files of the same paths of the new place. Back in
    /// the place it began in, the drag goes out as any other.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn nothing_goes_out_of_a_place_left_meanwhile() {
        if own_folder("drag::tests::nothing_goes_out_of_a_place_left_meanwhile") {
            return;
        }
        let dir = folder("drag-out-place-left", &["a.png"]);
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 1, "the folder listed");
        h.frame(Vec::new());
        h.app.drag.out_test = Some(Vec::new());
        let from = cells(&h)[0].center();
        drag_to(&mut h, from, from + vec2(40.0, 0.0));
        // A made-up place, which has the same paths.
        let base = std::mem::replace(&mut h.app.base, "made-up:/".into());
        let out = vec![Event::PointerMoved(Pos2::new(1300.0, 300.0))];
        h.frame(out.clone());
        assert!(h.app.drag.out_test.as_ref().is_some_and(Vec::is_empty) && h.app.drag.handed.is_none(), "files of the new place handed over");
        assert!(h.app.drag.now.is_some(), "the drag ended by itself");
        h.app.base = base;
        h.frame(out);
        assert_eq!(h.app.drag.out_test, Some(vec![dir.join("a.png")]));
    }

    /// #362, between places: photos of a server dragged onto a folder of this computer in the left
    /// panel. Without keys they are copied (another device) and stay on the server; with Shift
    /// moved: the server deletes its own, which leaves the grid.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn dragged_from_a_server_onto_this_computer() {
        if own_folder("drag::tests::dragged_from_a_server_onto_this_computer") {
            return;
        }
        use crate::audit_family_1::fake_ftp;
        // A long name, whatever the folder of the run: the computer's last folder is shown whole in
        // the left panel, which grew as wide as it (to 1000 points of 1280 with a TMPDIR in the
        // home), and the cells were not where the test took them.
        let local = folder(&format!("drag-server-{}", "long-name-".repeat(12)), &["x.png"]);
        let png = std::fs::read(local.join("x.png")).unwrap();
        let mut tree = fake_ftp::Tree::default();
        tree.folder("/album", &[("a.png", &png), ("b.png", &png)]);
        let (target, tree) = fake_ftp::start(tree);
        let mut h = Harness::new(&local);
        let ctx = h.ctx.clone();
        h.app.open_source(&ctx, &format!("ftp://tester:x@127.0.0.1:{}/album/", target.port));
        h.until(|a| a.base.starts_with("ftp://") && a.files().len() == 2, "the server's album listed");
        h.frame(Vec::new());
        let left = cells(&h).iter().map(|c| c.left()).fold(f32::MAX, f32::min);
        assert!(left < 500.0, "the left panel as wide as the last folder's path: the grid starts at {left}");
        let target_of = |h: &Harness| {
            let d = h.app.drag.now.as_ref().expect("a drag under way");
            d.seen.iter().find(|(_, t)| matches!(&t.to, To::Address(a) if std::path::Path::new(a) == local)).map(|(r, _)| r.center()).unwrap_or_else(|| panic!("the computer's folder not a place to drop: {:?}", d.seen))
        };
        let c = cells(&h);
        drag_to(&mut h, c[0].center(), c[0].center() + vec2(40.0, 40.0));
        let at = target_of(&h);
        h.frame(vec![Event::PointerMoved(at)]);
        drop_at(&mut h, at, Modifiers::NONE);
        h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && local.join("a.png").exists(), "a.png copied to the computer");
        assert!(tree.lock().unwrap().files.contains_key("/album/a.png"), "a.png left the server");
        assert_eq!(h.app.files().len(), 2, "the grid lost a.png");
        let c = cells(&h);
        drag_to(&mut h, c[1].center(), c[1].center() + vec2(40.0, 40.0));
        let at = target_of(&h);
        h.frame(vec![Event::PointerMoved(at)]);
        drop_at(&mut h, at, Modifiers::SHIFT);
        h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && local.join("b.png").exists(), "b.png moved to the computer");
        // At once, in the frame the move ended: not when a thumbnail read again finds it gone.
        assert_eq!(h.app.files().len(), 1, "b.png still in the grid");
        assert!(!tree.lock().unwrap().files.contains_key("/album/b.png"), "b.png still on the server");
    }

    /// #429, Piero's list 9: on Linux a folder on a share of the Network block is another device:
    /// files dragged from this computer onto its row, a folder of it in the tree or a folder tile
    /// on it are copied, not moved away; and back. Within one share, and within this computer, a
    /// move as before.
    #[test]
    #[cfg_attr(windows, ignore = "the bases of Windows differ by drive and share already")]
    fn a_share_of_the_network_is_another_device() {
        if own_folder("drag::tests::a_share_of_the_network_is_another_device") {
            return;
        }
        let dir = folder("drag-share", &["a.png"]);
        let mut h = Harness::new(&dir);
        h.until(|a| a.loader.is_some() && a.files().len() == 1, "the folder listed");
        let share = |path: &str| crate::network::Share { name: "foto (nas-prova)".into(), path: path.into(), unc: None };
        h.app.shares.network = vec![share("/mnt/nas-prova/"), share("/run/user/1000/gvfs/smb-share:server=nas-prova,share=foto/")];
        let op = h.app.loader.as_ref().unwrap().store();
        let to = |dir: &str| transfer::Dest { op: op.clone(), base: "/".into(), dir: dir.into(), home: false };
        let photo = |dir: &str| vec![format!("{dir}a.png")];
        let local = "home/me/Pictures/";
        // From this computer onto the share's row (its mount point), a folder inside it, a gvfs one.
        assert!(!h.app.same_device("/", &photo(local), &to("mnt/nas-prova/")), "moved onto the share's row");
        assert!(!h.app.same_device("/", &photo(local), &to("mnt/nas-prova/Films/")), "moved onto a folder of the share");
        assert!(!h.app.same_device("/", &photo(local), &to("run/user/1000/gvfs/smb-share:server=nas-prova,share=foto/")), "moved onto a gvfs share");
        // Back, and between two shares.
        assert!(!h.app.same_device("/", &photo("mnt/nas-prova/Films/"), &to(local)), "moved from the share to this computer");
        assert!(!h.app.same_device("/", &photo("mnt/nas-prova/"), &to("run/user/1000/gvfs/smb-share:server=nas-prova,share=foto/")), "moved between shares");
        // The same share, the same computer, and a folder beside the share named alike.
        assert!(h.app.same_device("/", &photo("mnt/nas-prova/Films/"), &to("mnt/nas-prova/Old/")), "copied within the share");
        assert!(h.app.same_device("/", &photo(local), &to("home/me/Other/")), "copied within this computer");
        assert!(h.app.same_device("/", &photo(local), &to("mnt/nas-prova2/")), "a folder beside the share taken for it");
    }

    /// #429 (Piero, 9/12): on Linux a folder reached through a link to a share (`~/NAS` →
    /// `/mnt/nas-prova`) is on that share: files dropped on it from this computer are copied, and
    /// back; a link to a folder of this computer is this computer, a move as before.
    #[test]
    #[cfg(not(windows))]
    fn a_link_to_a_share_is_the_share() {
        if own_folder("drag::tests::a_link_to_a_share_is_the_share") {
            return;
        }
        let dir = folder("drag-link-share", &["a.png"]);
        let (home, mount) = (dir.join("home"), dir.join("mnt/nas-prova"));
        for d in [home.join("Pictures"), mount.join("Films")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::os::unix::fs::symlink(&mount, home.join("NAS")).unwrap();
        std::os::unix::fs::symlink("Pictures", home.join("Local")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.loader.is_some() && a.files().len() == 1, "the folder listed");
        let rel = |p: &std::path::Path| format!("{}/", p.display().to_string().trim_matches('/'));
        h.app.shares.network = vec![crate::network::Share { name: "foto (nas-prova)".into(), path: format!("/{}", rel(&mount)), unc: None }];
        let op = h.app.loader.as_ref().unwrap().store();
        let to = |dir: &str| transfer::Dest { op: op.clone(), base: "/".into(), dir: dir.into(), home: false };
        let photo = |dir: &str| vec![format!("{dir}a.png")];
        let (pictures, nas, local) = (rel(&home.join("Pictures")), rel(&home.join("NAS")), rel(&home.join("Local")));
        assert!(!h.app.same_device("/", &photo(&pictures), &to(&nas)), "moved onto the link to the share");
        assert!(!h.app.same_device("/", &photo(&pictures), &to(&format!("{nas}Films/"))), "moved onto a folder of the share through the link");
        assert!(!h.app.same_device("/", &photo(&format!("{nas}Films/")), &to(&pictures)), "moved from the share, opened through the link");
        assert!(h.app.same_device("/", &photo(&format!("{nas}Films/")), &to(&rel(&mount))), "copied within the share");
        assert!(h.app.same_device("/", &photo(&pictures), &to(&local)), "a link to this computer copied");
    }

    /// #362: without keys a move on the same device, a copy onto another; Ctrl copies, Shift
    /// moves, wherever.
    #[test]
    fn copy_or_move() {
        assert!(!copies(false, false, true));
        assert!(copies(false, false, false));
        assert!(copies(true, false, true) && copies(true, false, false));
        assert!(!copies(false, true, true) && !copies(false, true, false));
    }

    /// Audit 6/12, F.5: dragging during an undo of files said "A copy is under way", with no copy
    /// anywhere; it says an undo now. A copy, a paste asked or a window asking still say a copy.
    #[test]
    fn f5_dragging_during_an_undo_says_an_undo() {
        assert_eq!(busy_id(true, false), Some("drag-busy-undo"));
        assert_eq!(busy_id(false, true), Some("drag-busy"));
        assert_eq!(busy_id(false, false), None);
        for ftl in [include_str!("../locales/en.ftl"), include_str!("../locales/it.ftl")] {
            assert!(ftl.lines().any(|l| l.starts_with("drag-busy-undo = ")), "the text of the undo in both languages");
        }
    }

    /// DRLMP: near an edge during a drag, an area scrolls towards it only while there is more
    /// beyond it, at most 12 points, never past it; with all in sight it stays still, also one row
    /// high, the pointer near both edges at once. Made-up points, an area from 100 to 300.
    #[test]
    fn drlmp_scrolls_only_towards_what_is_out_of_sight() {
        use eframe::egui::Rangef;
        let seen = Rangef::new(100.0, 300.0);
        assert_eq!(edge_step(seen, Rangef::new(100.0, 250.0), 110.0), 0.0, "all in sight, at the top");
        assert_eq!(edge_step(seen, Rangef::new(100.0, 250.0), 290.0), 0.0, "all in sight, at the bottom");
        assert_eq!(edge_step(seen, Rangef::new(40.0, 600.0), 110.0), 12.0, "more above");
        assert_eq!(edge_step(seen, Rangef::new(40.0, 600.0), 290.0), -12.0, "more below");
        assert_eq!(edge_step(seen, Rangef::new(40.0, 600.0), 200.0), 0.0, "away from the edges");
        assert_eq!(edge_step(seen, Rangef::new(95.0, 600.0), 110.0), 5.0, "5 points above: no further");
        assert_eq!(edge_step(seen, Rangef::new(100.0, 303.0), 290.0), -3.0, "3 points below: no further");
        assert_eq!(edge_step(seen, Rangef::new(99.8, 300.3), 110.0), 0.0, "the rounding of the layout");
        // One row high, the pointer near both edges: only where there is more.
        let row = Rangef::new(100.0, 120.0);
        assert_eq!(edge_step(row, Rangef::new(100.0, 120.0), 110.0), 0.0);
        assert_eq!(edge_step(row, Rangef::new(100.0, 180.0), 110.0), -12.0);
        assert_eq!(edge_step(row, Rangef::new(60.0, 120.0), 110.0), 12.0);
    }

    /// #362: no drop into a trash, onto a phone's storages, into a folder dragged or inside it,
    /// nor a move into the folder the items are in (a copy there makes "name (2)").
    #[test]
    fn folders_refused() {
        let paths = vec!["home/me/a.jpg".to_string(), "home/me/Trip/".to_string()];
        assert!(refused(&paths, "/", "/", "home/me/.EyeCanSee-trash/", true));
        assert!(refused(&paths, "/", "mtp://X/", "", true));
        assert!(!refused(&paths, "/", "mtp://X/", "Internal storage/", true));
        assert!(refused(&paths, "/", "/", "home/me/Trip/", true));
        assert!(refused(&paths, "/", "/", "home/me/Trip/Day 1/", false));
        // The same path on another place is another folder.
        assert!(!refused(&paths, "/", "sftp://me@nas/", "home/me/Trip/", false));
        assert!(refused(&paths, "/", "/", "home/me/", false));
        assert!(!refused(&paths, "/", "/", "home/me/", true));
        assert!(!refused(&paths, "/", "/", "home/", false));
    }

    /// #362 on a real SFTP server (`EYECANSEE_SFTP=sftp://user:password@host:port/folder/`, the
    /// test server only): in a new folder of its own there, two photos dragged onto this
    /// computer's folder in the left panel, one copied (no keys), one moved (Shift). The folder on
    /// the server is deleted at the end.
    /// `EYECANSEE_SFTP=… cargo test drag_server_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
    fn drag_server_live() {
        if own_folder("drag::tests::drag_server_live") {
            return;
        }
        use crate::source::{self, Store};
        let url = crate::test_live::address("EYECANSEE_SFTP");
        let local = folder("drag-live", &["x.png"]);
        let png = std::fs::read(local.join("x.png")).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let s = source::open(&url).unwrap();
        let Store::Sftp(server) = &s.op else { panic!("not SFTP") };
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let home = rt.block_on(server.home()).unwrap();
        let dir = format!("{}eyecansee-drag-{secs}/", if s.home { &home } else { &s.dir });
        let sent = async {
            for name in ["a.png", "b.png"] {
                crate::replace::write_whole(&s.op, &format!("{dir}{name}"), png.clone()).await.unwrap();
            }
        };
        crate::test_live::in_a_folder_of(&rt, &s.op, &dir, || {
            rt.block_on(sent);
            // The server's root, with its login, then the new folder.
            let after = url.find("://").unwrap() + 3;
            let end = url[after..].find('/').map_or(url.len(), |i| after + i);
            let address = format!("{}/{dir}", &url[..end]);
            let mut h = Harness::new(&local);
            let ctx = h.ctx.clone();
            h.app.open_source(&ctx, &address);
            h.until(|a| a.base.starts_with("sftp://") && a.files().len() == 2, "the folder on the server listed");
            h.frame(Vec::new());
            let at_home = |h: &Harness| {
                let d = h.app.drag.now.as_ref().expect("a drag under way");
                d.seen.iter().find(|(_, t)| matches!(&t.to, To::Address(a) if std::path::Path::new(a) == local)).map(|(r, _)| r.center()).expect("the computer's folder not a place to drop")
            };
            for (i, (name, mods)) in [("a.png", Modifiers::NONE), ("b.png", Modifiers::SHIFT)].into_iter().enumerate() {
                let c = cells(&h);
                drag_to(&mut h, c[i].center(), c[i].center() + vec2(40.0, 40.0));
                let at = at_home(&h);
                h.frame(vec![Event::PointerMoved(at)]);
                drop_at(&mut h, at, mods);
                h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && local.join(name).exists(), "the photo on this computer");
                eprintln!("{name}: on this computer; the grid has {} files", h.app.files().len());
                assert_eq!(h.app.files().len(), 2 - i, "{name}: the grid after the drop");
            }
            let there = async |name: &str| s.op.exists(&format!("{dir}{name}")).await;
            assert_eq!(rt.block_on(async { (there("a.png").await, there("b.png").await) }), (true, false), "on the server after a copy and a move: a.png stays, b.png goes");
        });
    }
}
