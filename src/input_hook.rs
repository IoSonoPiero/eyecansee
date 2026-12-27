//! What the keyboard and the mouse give, before egui sees it (`raw_input_hook`): the release of a
//! drag handed to the system, the diagnostic log, the desktop's theme, the keys of the questions
//! and of the boxes in a corner, copy, cut and paste turned into the program's own actions, and
//! Tab taken for the round between the tree and the grid. Moved out of `main.rs` on 2026-12-04
//! (audit S3).

use eframe::egui::{self, Key};

use crate::actions::Act;
use crate::{App, box_keys, browser, input_log, transfer};

impl App {
    pub(crate) fn raw_input(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // A close held back while the window was not shown, given again (`window_close::hidden`).
        self.hidden_close_input(raw_input);
        // Before the keys are read: the keyboard an arrow took under a window, back to it.
        crate::app_dialogs::ring_back(ctx);
        crate::grid_keys::note_field(ctx);
        self.drag_input(ctx, raw_input);
        // The window left: an image on the clipboard may be newer than an object copied in the
        // editor (`edit::dup`).
        self.note_window_left(&raw_input.events);
        // Ctrl + C, X and V, and their like, before anything reads the events (`clip_keys`).
        let own_paste = self.clip_keys(ctx, raw_input);
        // Before the scenes add theirs: what the keyboard and the mouse gave, in the diagnostic log.
        input_log::write(ctx, raw_input);
        // winit does not read the desktop's theme on Linux (#100), and on Windows it follows a
        // change one step late: the portal's, or the registry's.
        #[cfg(any(target_os = "linux", windows))]
        crate::system_theme::fill(ctx, raw_input);
        #[cfg(feature = "shots")]
        self.shots_input(raw_input);
        note_move(ctx, &raw_input.events);
        // The clipboard read to write it again after taking items out of the copy: no paste (#384).
        self.clipboard_read_for_take_out(ctx, raw_input);
        // A paste of text, or of the image copied in the viewer (#430: the files copied still paste).
        // "Paste into this folder" asked for it in a frame before: it comes some frames later (on
        // Windows not in the next one: it went into the folder open, 2026-11-08), or never
        // (nothing on the clipboard: forgotten after a second, `paste_target`).
        let own = self.copy_image.own;
        let pasting = own_paste || raw_input.events.iter().any(|e| matches!(e, egui::Event::Paste(_)) || crate::clip_edit::own_image(own, e));
        let paste_to = crate::clip_edit::paste_target(&mut self.paste_to, pasting, std::time::Instant::now());
        // The clipboard just read holds something else: the copy and its marks go (#384), wherever
        // the paste goes.
        self.forget_stale_clip(&raw_input.events);
        browser::menu_clicks(ctx, raw_input);
        box_keys::f6(ctx, raw_input);
        // Alt, F10 and the keys of the bar of the menus while it has the keyboard (#322).
        self.menu_keys(ctx, raw_input);
        if self.asking_keys(ctx, raw_input) || self.box_keys(ctx, raw_input) {
            return;
        }
        // Tab and Esc of the address bar's completion (#380), before the viewer's and egui's.
        crate::address_complete::keys(ctx, raw_input, &mut self.address);
        self.first_start_keys(ctx, raw_input);
        self.viewer_bar_keys(ctx, raw_input);
        // A PDF in the viewer (#425): Esc and Enter of Ctrl+F's box, which egui would take from it
        // (Esc drops its focus, Enter too even with Shift); Ctrl+C of the text selected, not the file.
        #[cfg(feature = "pdf")]
        {
            self.pdf_find_input(ctx, raw_input);
            self.pdf_select_input(ctx, raw_input);
        }
        // Save as, Find duplicates, Edit pages and the slideshow cover the grid: Tab, copy and paste are not its (#311).
        let page = self.convert.is_some() || self.page_over() || self.show.is_some();
        if page || ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) || self.rename.is_some() || self.new_folder.is_some() {
            return;
        }
        // Copy, cut and paste reach the app as events, not keys. On Windows Shift+Del is a cut
        // for egui: here it is the deletion for good, as everywhere else in EyeCanSee.
        // Shift as it was at the press: `mods` is that of the frame before, and follows the events.
        let mut mods = ctx.input(|i| i.modifiers);
        // In the editor Ctrl+C copies the object selected, or the result (with Selection, that part),
        // Ctrl+X cuts the part, Ctrl+V pastes the object or the part, or an image copied in another
        // program; no files are cut or pasted there.
        // Not with Save in another format open over it: its name field takes them.
        if self.editor.is_some() && self.convert.is_none() {
            if let Some(a) = self.edit_clip_events(&mut raw_input.events) {
                self.act = Some(a);
            }
            return;
        }
        // Text selected with the mouse (a message in the error bar), or Measure's results: Ctrl+C
        // copies them, not the files. egui drops the selection at a click elsewhere.
        let selected = self.measure_copies() || ctx.plugin::<egui::text_selection::LabelSelectionState>().lock().has_selection();
        // A PDF in the viewer (Piero, 9/12): Ctrl+C copies its text selected (`pdf_select_input`),
        // never the file; without a selection it does nothing. Ctrl+X still cuts the file.
        let pdf = self.viewing_pdf();
        // Elsewhere in the viewer Ctrl + C copies the image, for another program (#430).
        let copy = self.copy_key_act();
        let act = &mut self.act;
        let copied = self.clip.as_ref().map(|c| c.text.as_str());
        let viewing = self.viewing.is_some();
        // Ctrl + V with the image copied in the viewer on the clipboard: as its `PasteImage` below.
        if own_paste && !viewing && copied.is_some() {
            *act = Some(Act::PasteNow(paste_to.clone()));
        }
        raw_input.events.retain(|e| {
            let shift_del = shift_del(e, &mut mods, cfg!(windows));
            *act = match e {
                egui::Event::Copy if selected => return true,
                egui::Event::Copy if pdf => return false,
                egui::Event::Copy => Some(copy.clone()),
                egui::Event::Cut if shift_del => Some(Act::Delete(None, true)),
                egui::Event::Cut => Some(Act::Cut(None)),
                egui::Event::Paste(text) if transfer::pastes_items(viewing, copied, text) => Some(Act::PasteNow(paste_to.clone())),
                // The image copied in the viewer on the clipboard: the files copied before it.
                e @ egui::Event::PasteImage(_) if !viewing && copied.is_some() && crate::clip_edit::own_image(own, e) => Some(Act::PasteNow(paste_to.clone())),
                // In the viewer (Edit > Paste is greyed out there), or something copied in another
                // program since: not the old files.
                egui::Event::Paste(_) => return false,
                _ => return true,
            };
            false
        });
        // With the guide open Tab goes into it (`help_window`, #311).
        if self.viewing.is_some() || self.help.open {
            return;
        }
        raw_input.events.retain(|e| match e {
            egui::Event::Key { key: Key::Tab, pressed, modifiers, .. }
                if modifiers.is_none() || modifiers.matches_exact(egui::Modifiers::SHIFT) =>
            {
                if *pressed {
                    self.tab = Some(modifiers.shift);
                }
                false
            }
            _ => true,
        });
    }
}

/// The buttons of the mouse let go in this pass, in order: which, where, and with what held.
fn all_let_go(i: &egui::InputState) -> impl DoubleEndedIterator<Item = (egui::PointerButton, egui::Pos2, egui::Modifiers)> {
    i.events.iter().filter_map(|e| if let egui::Event::PointerButton { pos, button, pressed: false, modifiers } = e { Some((*button, *pos, *modifiers)) } else { None })
}

/// The last button of the mouse let go in this pass: where, and with what held.
fn let_go(i: &egui::InputState) -> Option<(egui::Pos2, egui::Modifiers)> {
    all_let_go(i).next_back().map(|(_, at, held)| (at, held))
}

/// Where a drag of the left button under way was let go in this pass, and with what held: the first
/// time it was. A click after it in the same slow frame, of any button, is no part of the drag.
pub(crate) fn drag_let_go(i: &egui::InputState) -> Option<(egui::Pos2, egui::Modifiers)> {
    all_let_go(i).find(|(b, ..)| *b == egui::PointerButton::Primary).map(|(_, at, held)| (at, held))
}

/// How far a drag of `response` went in this pass; `None` without one. As `Response::drag_delta`,
/// which says nothing of the pass a drag ends in: its last move may come in it, up to where the
/// first button was let go (there egui ends a drag).
pub(crate) fn drag_moved(ui: &egui::Ui, response: &egui::Response) -> Option<egui::Vec2> {
    if response.dragged() {
        return Some(response.drag_delta());
    }
    if !response.drag_stopped() {
        return None;
    }
    ui.input(|i| {
        let (_, at, _) = all_let_go(i).next()?;
        let (to, moved) = (i.pointer.latest_pos()?, i.pointer.delta());
        // Back into the window in this pass: from where is not known, and egui says it did not move.
        (moved != egui::Vec2::ZERO).then(|| at - (to - moved))
    })
}

/// Where the pointer went in this pass in a drag of the left button, move by move, up to where it was
/// first let go: a slow frame brings many moves at once, and may go on after the drag.
pub(crate) fn drag_path(i: &egui::InputState) -> Vec<egui::Pos2> {
    let (mut path, mut pressed_here) = (Vec::new(), false);
    for e in &i.events {
        match e {
            egui::Event::PointerMoved(at) => path.push(*at),
            egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, .. } => {
                path.clear();
                pressed_here = true;
            }
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, .. } => {
                path.push(*pos);
                // Pressed in this pass too: a click, and the drag may come after it.
                if !pressed_here {
                    break;
                }
            }
            _ => {}
        }
    }
    path
}

/// `Response::interact_pointer_pos`, where a button of the mouse was let go in this pass: at the end
/// of a slow frame (`PointerState::interact_pos`) the pointer may have gone on to somewhere else.
pub(crate) fn dragged_to(ui: &egui::Ui, response: &egui::Response) -> Option<egui::Pos2> {
    response.interact_pointer_pos().map(|p| ui.input(let_go).map_or(p, |(at, _)| at))
}

/// Ctrl, Shift and Alt as they were when a button of the mouse was let go in this pass (a click, a
/// drop, the end of a drag); with none let go, as they are now. At the end of a slow frame
/// (`InputState::modifiers`) they may be up already, or down for what comes next.
pub(crate) fn at_release(i: &egui::InputState) -> egui::Modifiers {
    let_go(i).map_or(i.modifiers, |(_, held)| held)
}

/// Where a drag of `response` is, and Ctrl, Shift and Alt with it: let go in this pass, as then, at
/// the first button let go (there egui ends a drag). A click after it in the same slow frame is not
/// of the drag; without a drag that ends, `dragged_to` and `at_release`.
pub(crate) fn drag_at(ui: &egui::Ui, response: &egui::Response) -> Option<(egui::Pos2, egui::Modifiers)> {
    let ended = if response.drag_stopped() { ui.input(|i| all_let_go(i).next()) } else { None };
    match ended {
        Some((_, at, held)) => Some((at, held)),
        None => dragged_to(ui, response).map(|at| (at, ui.input(at_release))),
    }
}

/// `at_release` for a control that Space and Enter click too.
pub(crate) fn at_click(i: &egui::InputState) -> egui::Modifiers {
    [Key::Space, Key::Enter].into_iter().find_map(|k| crate::viewer::presses(i, k).last()).unwrap_or_else(|| at_release(i))
}

const AT_MOVE: &str = "held at the last move of the pointer";

/// Before the pass: what was held at the last move of the pointer among `events`, for `at_move`. The
/// move does not say it: the events before it do, from what was held in the pass before.
fn note_move(ctx: &egui::Context, events: &[egui::Event]) {
    let (mut held, mut moved, mut ended) = (ctx.input(|i| i.modifiers), None, false);
    for e in events {
        match e {
            egui::Event::ModifiersChanged(m) => held = *m,
            // Once the button is let go the pointer moves for nothing.
            egui::Event::PointerButton { pressed, .. } => ended = !pressed,
            egui::Event::PointerMoved(_) if !ended => moved = Some(held),
            _ => {}
        }
    }
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(AT_MOVE), moved));
}

/// Ctrl, Shift and Alt as they were at the last move of the pointer in this pass; when it did not
/// move, as they are now. For a drag that goes on by what the pointer moved.
pub(crate) fn at_move(ctx: &egui::Context) -> egui::Modifiers {
    let moved = ctx.data(|d| d.get_temp::<Option<egui::Modifiers>>(egui::Id::unique(AT_MOVE))).flatten();
    moved.unwrap_or_else(|| ctx.input(|i| i.modifiers))
}

/// Whether the last button pressed among `events` was a finger on a touch screen (or a pen on
/// Windows): egui-winit gives the touch, then the pointer pressed at its very place. `None`: none was.
pub(crate) fn finger_press(events: &[egui::Event]) -> Option<bool> {
    let (mut touched, mut finger) = (None, None);
    for e in events {
        match e {
            egui::Event::Touch { phase: egui::TouchPhase::Start, pos, .. } => touched = Some(*pos),
            egui::Event::PointerButton { pos, pressed: true, .. } => finger = Some(touched.take() == Some(*pos)),
            _ => {}
        }
    }
    finger
}

const BY_FINGER: &str = "the last press by a finger";

/// Before the pass: whether the last press was a finger's, for `pressed_by_finger`. Every press says it
/// anew, so nothing of a finger is left when the mouse is pressed, not even one whose end never came.
pub(crate) fn note_press(ctx: &egui::Context, events: &[egui::Event]) {
    if let Some(finger) = finger_press(events) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(BY_FINGER), finger));
    }
}

/// Whether the press under way, or the last one, is a finger's and not the mouse's.
pub(crate) fn pressed_by_finger(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::unique(BY_FINGER))).unwrap_or(false)
}

/// Whether `e` is the cut of Shift + Del (`clip_keys`), with `mods` as the events before it left
/// them, and after it as it leaves them.
fn shift_del(e: &egui::Event, mods: &mut egui::Modifiers, windows: bool) -> bool {
    if let egui::Event::ModifiersChanged(m) = e {
        *mods = *m;
    }
    windows && matches!(e, egui::Event::Cut) && mods.shift && !mods.command
}

#[cfg(test)]
pub(crate) mod tests {
    use eframe::egui::{Event, Modifiers, PointerButton, Pos2, TouchDeviceId, TouchId, TouchPhase, pos2};

    use crate::audit_family_1::{Harness, folder, own_folder};

    /// In the viewer on an image Ctrl+C copies the image, not the file (#430, Piero's choice 1 of
    /// 9/12: `copy_image_app` tests it), and Ctrl+X marks the file shown for a move.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_c_on_an_image_in_the_viewer_copies_no_file() {
        if own_folder("input_hook::tests::ctrl_c_on_an_image_in_the_viewer_copies_no_file") {
            return;
        }
        let mut h = Harness::new(&folder("viewer-ctrl-c", &["a.png", "b.png"]));
        h.app.activate(1);
        h.until(|a| a.zoom_of == Some(1), "b.png shown");
        let b = h.app.files()[1].path.clone();
        h.frame(vec![Event::Copy]);
        assert!(h.app.clip.is_none() && h.copied.is_none(), "Ctrl+C copied the file: {:?}, the clipboard {:?}", h.app.clip.as_ref().map(|c| &c.paths), h.copied);
        h.frame(vec![Event::Cut]);
        assert!(h.app.clip.as_ref().is_some_and(|c| c.paths == [b.clone()] && c.cut), "Ctrl+X did not cut b.png");
    }

    /// What egui-winit gives for a finger put down at `at`, moved there or lifted (`on_touch`).
    pub(crate) fn finger(phase: TouchPhase, at: Pos2) -> Vec<Event> {
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let mut events = vec![Event::Touch { device_id: TouchDeviceId(1), id: TouchId(1), phase, pos: at, force: None }];
        events.extend(match phase {
            TouchPhase::Start => vec![Event::PointerMoved(at), button(true)],
            TouchPhase::Move => vec![Event::PointerMoved(at)],
            TouchPhase::End => vec![button(false), Event::PointerGone],
            TouchPhase::Cancel => vec![Event::PointerGone],
        });
        events
    }

    /// The finger and the mouse told apart by the last press, also in one slow frame, with a finger
    /// still down, or with one that is no pointer (the second).
    #[test]
    fn a_press_of_a_finger() {
        let (here, there) = (pos2(50.0, 60.0), pos2(200.0, 90.0));
        let mouse = |pressed| vec![Event::PointerMoved(there), Event::PointerButton { pos: there, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        let (down, up) = (finger(TouchPhase::Start, here), finger(TouchPhase::End, here));
        for (what, events, by) in [
            ("a finger down", vec![down.clone()], Some(true)),
            ("a finger moved", vec![finger(TouchPhase::Move, there)], None),
            ("a finger lifted", vec![up.clone()], None),
            ("the mouse", vec![mouse(true)], Some(false)),
            ("a tap, then the mouse", vec![down.clone(), up.clone(), mouse(true)], Some(false)),
            ("the mouse, a finger still down", vec![down.clone(), mouse(true)], Some(false)),
            ("a second finger, then the mouse", vec![down[..1].to_vec(), mouse(true)], Some(false)),
            ("a click, then a finger", vec![mouse(true), mouse(false), down], Some(true)),
        ] {
            assert_eq!(super::finger_press(&events.concat()), by, "{what}");
        }
    }

    /// CTRLAL: on Windows Shift + Del comes as a cut. In a slow frame, with Shift down and up again
    /// in it, it cut the files; and Ctrl + X right after Shift was let go asked to delete them for good.
    #[test]
    fn shift_del_is_known_in_a_slow_frame() {
        let changed = Event::ModifiersChanged;
        let (none, shift, ctrl) = (Modifiers::NONE, Modifiers::SHIFT, Modifiers::COMMAND);
        let mut wrong = Vec::new();
        // What was held when the frame started, its events, and whether its cut is Shift + Del.
        for (what, before, events, wanted) in [
            ("Shift + Del, a frame each", shift, vec![Event::Cut], true),
            ("Shift + Del, all in one frame", none, vec![changed(shift), Event::Cut, changed(none)], true),
            ("Ctrl + X, a frame each", ctrl, vec![Event::Cut], false),
            ("Ctrl + X, all in one frame", none, vec![changed(ctrl), Event::Cut, changed(none)], false),
            ("Shift let go, then Ctrl + X", shift, vec![changed(none), changed(ctrl), Event::Cut], false),
            ("Ctrl + X, then Shift down", ctrl, vec![Event::Cut, changed(none), changed(shift)], false),
        ] {
            for windows in [true, false] {
                let mut mods = before;
                let got = events.iter().any(|e| super::shift_del(e, &mut mods, windows));
                if got != (wanted && windows) {
                    wrong.push(format!("{what}, windows {windows}: {got}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
