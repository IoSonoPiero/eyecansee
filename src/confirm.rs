//! Confirmation windows: a title, a text and a row of buttons, the last one cancelling. Esc
//! reaches them as `App::key_answer` (`raw_input_hook`), taken by the window on top (`App::answer`)
//! and passed in as `answer`. Tab, Shift+Tab and the arrows move between the buttons, Enter and
//! Space press the one highlighted (#311): they reach the row of buttons (`buttons`) as a `Nav`.
//! Page Down and Page Up scroll a text longer than its window (`turn_page`).
//! Each window opens on its default button: the main choice, or the safe one when the main choice
//! cannot be undone (decided with Piero on 24/11: `bozze/issue-311-pulsanti-fable.md`).

use eframe::egui;

use crate::App;
pub(crate) use crate::ask_look::Ask;

/// A modal that asks (`ask`: title, text, sign, red; drawn as `ask_look` says, at the one width),
/// one button per choice (greyed out when its flag is false) and `cancel`, highlighted at first on
/// `default` (an index of `choices`; `choices.len()` is `cancel`).
/// `Some(Some(choice))` for a choice, `Some(None)` for cancel; otherwise `answer` (Esc),
/// `None` while the window stays open.
pub(crate) fn choose<T>(ctx: &egui::Context, id: &str, ask: Ask, choices: Vec<(String, bool, T)>, cancel: String, answer: Option<Option<T>>, default: usize) -> Option<Option<T>> {
    choose_with(ctx, id, ask, (choices, &[]), cancel, answer, (default, &mut |_| {}))
}

/// The choices of a question (label, usable, answer), and over a greyed one why it is greyed.
type Choices<'a, T> = (Vec<(String, bool, T)>, &'a [Option<String>]);

/// `choose` with, over a choice greyed out, why it cannot be used (`hints`, by choice).
pub(crate) fn choose_hint<T>(ctx: &egui::Context, id: &str, ask: Ask, choices: Choices<T>, cancel: String, answer: Option<Option<T>>, default: usize) -> Option<Option<T>> {
    choose_with(ctx, id, ask, choices, cancel, answer, (default, &mut |_| {}))
}

/// `choose`, with what `extra` draws under the text, before the buttons.
fn choose_with<T>(
    ctx: &egui::Context,
    id: &str,
    ask: Ask,
    (choices, hints): Choices<T>,
    cancel: String,
    mut answer: Option<Option<T>>,
    (default, extra): (usize, &mut dyn FnMut(&mut egui::Ui)),
) -> Option<Option<T>> {
    crate::ask_look::modal_at(ctx, id, ask.width, |ui| {
        crate::ask_look::top(ui, Some(ask.sign), &ask.title, &ask.text, true, extra);
        let mut labels: Vec<(String, bool)> = choices.iter().map(|(l, on, _)| (l.clone(), *on)).collect();
        labels.push((cancel, true));
        if let Some(i) = crate::ask_look::row(ui, id, &labels, default, hints, ask.red.then_some(0)) {
            answer = Some(choices.into_iter().nth(i).map(|(_, _, c)| c));
        }
    });
    answer
}

/// `yes_no` with what `extra` draws under the text (a choice for the yes).
pub(crate) fn yes_no_with(ctx: &egui::Context, id: &str, ask: Ask, (yes, no): (String, String), answer: Option<bool>, extra: &mut dyn FnMut(&mut egui::Ui)) -> Option<bool> {
    choose_with(ctx, id, ask, (vec![(yes, true, ())], &[]), no, answer.map(|yes| yes.then_some(())), (0, extra)).map(|a| a.is_some())
}

/// `choose` with one choice: `Some(true)` yes, `Some(false)` no, `None` still open. `safe`: the
/// window opens on `no`, for a yes that cannot be undone (deleting for good, folders…).
#[allow(clippy::too_many_arguments)]
pub(crate) fn yes_no(ctx: &egui::Context, id: &str, ask: Ask, yes: String, yes_enabled: bool, no: String, answer: Option<bool>, safe: bool) -> Option<bool> {
    choose(ctx, id, ask, vec![(yes, yes_enabled, ())], no, answer.map(|yes| yes.then_some(())), usize::from(safe)).map(|a| a.is_some())
}

/// A key that moves between the buttons of the window on top or presses one (#311).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nav {
    Next,
    Prev,
    Press,
}

/// What is in front in a window that asks a name and a folder: itself, with its field, the folder
/// chooser over it, or the name of a new folder over that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(feature = "pdf"), allow(dead_code, reason = "the PDFs are behind the pdf feature"))]
pub(crate) enum Front {
    Window,
    Chooser,
    NewFolder,
}

/// Where the `Nav` of this frame waits for the row of buttons of the window on top.
fn nav_id() -> egui::Id {
    egui::Id::unique("confirm-nav")
}

/// The keys of the buttons, and those of a long text, are not for the windows of this frame (the
/// guide over them, #196).
pub(crate) fn drop_nav(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<Nav>(nav_id());
        d.remove::<Page>(page_id());
    });
}

/// Page Down (`true`) or Page Up pressed over a window that asks or tells.
#[derive(Clone, Copy)]
struct Page(bool);

/// Where the `Page` of this frame waits for the text of the window on top.
fn page_id() -> egui::Id {
    egui::Id::unique("confirm-page")
}

/// In a scroll area of a window that asks or tells, `height` tall: Page Down and Page Up of this
/// frame turn it, a line of the page before still in sight. Only of the window on top.
pub(crate) fn turn_page(ui: &egui::Ui, height: f32) {
    if top(ui.ctx()).is_some_and(|top| top != ui.layer_id()) {
        return;
    }
    let asked = ui.ctx().data_mut(|d| {
        let p = d.get_temp::<Page>(page_id());
        d.remove::<Page>(page_id());
        p
    });
    let Some(Page(down)) = asked else { return };
    let line = ui.text_style_height(&egui::TextStyle::Body);
    let by = (height - line).max(line);
    // At once: a second press during an animation would start from where the first one is by then.
    ui.scroll_with_delta_animation(egui::vec2(0.0, if down { -by } else { by }), egui::style::ScrollAnimation::none());
}

/// The button highlighted after `nav`, and the one pressed: `on`, which buttons can be used;
/// `focused`, the one highlighted now (none: the window just opened); `default`, the one it opens
/// on, or the first usable after it (the last one, cancel, at worst). `None` with no usable button.
pub(crate) fn step(on: &[bool], default: usize, focused: Option<usize>, nav: Option<Nav>) -> Option<(usize, Option<usize>)> {
    let usable: Vec<usize> = (0..on.len()).filter(|&i| on[i]).collect();
    let start = usable.iter().copied().find(|&i| i >= default).or_else(|| usable.last().copied())?;
    let now = focused.filter(|f| on.get(*f) == Some(&true)).unwrap_or(start);
    let k = usable.iter().position(|&i| i == now).unwrap_or(0);
    Some(match nav {
        Some(Nav::Next) => (usable[(k + 1) % usable.len()], None),
        Some(Nav::Prev) => (usable[(k + usable.len() - 1) % usable.len()], None),
        Some(Nav::Press) => (now, Some(now)),
        None => (now, None),
    })
}

/// A row of buttons of the window `id` (in the `ui` the caller lays out): `labels` with whether
/// each can be used; the one highlighted (focused) is `default` when the window opens. The
/// window on top takes the keys of the frame (`Nav`); the index of the button pressed, by the
/// mouse or the keys.
pub(crate) fn buttons(ui: &mut egui::Ui, id: &str, labels: &[(String, bool)], default: usize) -> Option<usize> {
    buttons_hint(ui, id, labels, default, &[])
}

/// `buttons`, with `hints[i]` shown over button `i` when it is greyed out (why it cannot be used).
pub(crate) fn buttons_hint(ui: &mut egui::Ui, id: &str, labels: &[(String, bool)], default: usize, hints: &[Option<String>]) -> Option<usize> {
    let rows: Vec<egui::Response> = labels
        .iter()
        .enumerate()
        .map(|(i, (l, on))| {
            let r = ui.add_enabled(*on, egui::Button::new(l.as_str()));
            match hints.get(i) {
                Some(Some(h)) => r.on_disabled_hover_text(h),
                _ => r,
            }
        })
        .collect();
    keys(ui, id, &rows, default)
}

/// The keys of the frame for a row of buttons the caller drew itself (`rows`, greyed ones too, in
/// any order: Tab goes from the left, as they are on screen, also when drawn from the right). The
/// window on top takes them (`Nav`); `default`, an index of `rows`, is highlighted when the window
/// opens, unless a text field has the keyboard (beyond the rows: none is). The index pressed, by the mouse or the keys.
pub(crate) fn keys(ui: &egui::Ui, id: &str, rows: &[egui::Response], default: usize) -> Option<usize> {
    let clicked = rows.iter().position(egui::Response::clicked);
    let opened = just_opened(ui.ctx(), id);
    if !on_top(ui.ctx(), id) {
        return clicked;
    }
    // The controls joined to the row (`join`), drawn before it or after it in the frame before:
    // the keys go through them too; what they do when pressed is theirs.
    let n = rows.len();
    let rows: Vec<egui::Response> = rows.iter().cloned().chain(joined(ui.ctx(), id).into_iter().filter_map(|j| ui.ctx().read_response(j))).collect();
    // What the keys go through here, for the frame after (`only_buttons`).
    let ring: Ring = (ui.layer_id(), ui.ctx().cumulative_frame_nr(), rows.iter().map(|r| r.id).collect());
    let nav = ui.ctx().data_mut(|d| {
        d.insert_temp(ring_id(), ring);
        let n = d.get_temp::<Nav>(nav_id());
        d.remove::<Nav>(nav_id());
        n
    });
    let order = on_screen(&rows.iter().map(|r| r.rect).collect::<Vec<_>>());
    let place = |i: usize| order.iter().position(|&o| o == i);
    let on: Vec<bool> = order.iter().map(|&i| rows[i].enabled()).collect();
    let focused = rows.iter().position(egui::Response::has_focus);
    let Some(start) = place(default).or(focused.and_then(place)) else {
        // No button highlighted at first (`default` beyond the rows: About): Tab goes to the
        // first control, Shift+Tab to the last one.
        let mut usable = (0..on.len()).filter(|&i| on[i]);
        let to = match nav {
            Some(Nav::Next) => usable.next(),
            Some(Nav::Prev) => usable.next_back(),
            _ => None,
        };
        if let Some(to) = to {
            rows[order[to]].request_focus();
        }
        return clicked;
    };
    let (to, pressed) = step(&on, start, focused.and_then(place), nav)?;
    let (to, pressed) = (order[to], pressed.map(|p| order[p]));
    // Another widget of the window (a check box) may hold the focus: left to it, unless a key moved
    // or the window just opened (the button that opened a question inside a form had it, #311).
    let take = nav.is_some() || ui.memory(|m| m.focused().is_none()) || (opened && !ui.ctx().text_edit_focused());
    if focused != Some(to) && take {
        rows[to].request_focus();
    }
    let pressed = clicked.or(pressed.filter(|&p| p < n));
    if pressed.is_some() {
        answered(ui.ctx());
    }
    pressed
}

/// The keyboard leaves the button of a window that has it: one closed keeps it for the frame after,
/// where the page under it takes that for typing. Never out of a field being typed in.
pub(crate) fn keyboard_off_buttons(ctx: &egui::Context) {
    if !ctx.text_edit_focused() {
        ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
    }
}

/// The controls joined to rows of buttons (`join`): for each, its window and the frame it was
/// drawn in.
fn joined_id() -> egui::Id {
    egui::Id::unique("confirm-joined")
}

/// A control of the window `id` that is not one of its buttons (a check box, a list, a link, the
/// small Copy): Tab, Shift+Tab and the arrows go through it with the row of buttons (`keys`), in
/// the order they are on screen; Enter and Space on it are its own, as a click (`chosen`), and
/// never answer the window (#311). Called every frame it is drawn, before or after the row.
pub(crate) fn join(id: &str, r: &egui::Response) {
    let (window, now) = (egui::Id::unique(id), r.ctx.cumulative_frame_nr());
    r.ctx.data_mut(|d| {
        let all = d.get_temp_mut_or_default::<std::collections::HashMap<egui::Id, (egui::Id, u64)>>(joined_id());
        all.retain(|_, (_, frame)| *frame + 1 >= now);
        all.insert(r.id, (window, now));
    });
    // A list closed (Esc, or a choice made in it) with the keyboard in it: the keyboard comes back
    // to the list, not lost (Space then pressed the highlighted button of the window).
    let (open, was) = (egui::Popup::is_id_open(&r.ctx, r.id.with("popup")), r.id.with("list-open"));
    if open {
        r.ctx.data_mut(|d| d.insert_temp(was, ()));
    } else if r.ctx.data_mut(|d| d.remove_temp::<()>(was)).is_some() && r.ctx.memory(|m| m.focused().is_none()) {
        r.request_focus();
    }
}

/// The controls joined to the window `id` in this frame or the one before (`join`).
fn joined(ctx: &egui::Context, id: &str) -> Vec<egui::Id> {
    let (window, now) = (egui::Id::unique(id), ctx.cumulative_frame_nr());
    let all = ctx.data(|d| d.get_temp::<std::collections::HashMap<egui::Id, (egui::Id, u64)>>(joined_id())).unwrap_or_default();
    let mut ids: Vec<egui::Id> = all.into_iter().filter(|(_, (w, frame))| *w == window && *frame + 1 >= now).map(|(j, _)| j).collect();
    ids.sort_by_key(|j| j.value());
    ids
}

/// The keyboard is on a control joined to a row of buttons (`join`): Enter and Space are its own.
fn chosen(ctx: &egui::Context) -> bool {
    let Some(focused) = ctx.memory(|m| m.focused()) else { return false };
    let now = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<std::collections::HashMap<egui::Id, (egui::Id, u64)>>(joined_id())).is_some_and(|all| all.get(&focused).is_some_and(|(_, frame)| *frame + 2 >= now))
}

/// The order of the widgets on screen (`rects`, as drawn): by rows from the top, a new row when one
/// starts under the bottom of the row before; in a row from the left, by the left edge of each.
fn on_screen(rects: &[egui::Rect]) -> Vec<usize> {
    let mut by_top: Vec<usize> = (0..rects.len()).collect();
    by_top.sort_by(|&a, &b| rects[a].top().total_cmp(&rects[b].top()));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut bottom = f32::NEG_INFINITY;
    for i in by_top {
        match rows.last_mut() {
            Some(row) if rects[i].top() < bottom => {
                row.push(i);
                bottom = bottom.max(rects[i].bottom());
            }
            _ => {
                rows.push(vec![i]);
                bottom = rects[i].bottom();
            }
        }
    }
    for row in &mut rows {
        row.sort_by(|&a, &b| rects[a].left().total_cmp(&rects[b].left()));
    }
    rows.concat()
}

/// The row of buttons of `id` was not drawn in the frame before: its window has just opened.
fn just_opened(ctx: &egui::Context, id: &str) -> bool {
    let (key, now) = (egui::Id::unique(id).with("confirm-drawn"), ctx.cumulative_frame_nr());
    let before = ctx.data_mut(|d| {
        let b = d.get_temp::<u64>(key);
        d.insert_temp(key, now);
        b
    });
    before.is_none_or(|b| b + 1 < now)
}

/// The layer of the modal window `id` (`egui::Modal::new(egui::Id::unique(id))`).
fn modal_layer(id: &str) -> egui::LayerId {
    egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(id))
}

/// `id` may take Enter or Esc, with `top` the modal window on top when the key came: only that
/// one, or any window when no modal was on top (About is not a modal).
fn answers(top: Option<egui::LayerId>, id: &str) -> bool {
    top.is_none_or(|top| top == modal_layer(id))
}

/// The modal window `id` is on top, or no modal is (`answers`).
pub(crate) fn on_top(ctx: &egui::Context, id: &str) -> bool {
    // Known from its first frame on, in which it asks for its keys as it is drawn.
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Asked>(asked_id()).insert(modal_layer(id)));
    answers(top(ctx), id)
}

/// The layers of the windows that ever asked for the keys (`on_top`): what tells a modal from the
/// lists and the menus, which egui draws over it in the same way.
type Asked = std::collections::HashSet<egui::LayerId>;

fn asked_id() -> egui::Id {
    egui::Id::unique("confirm-asked")
}

/// The modal on top in the frame before. egui takes a modal opened over another one as the one on
/// top only from its third frame (`Memory::set_modal_layer` leaves out a layer in the frame it is
/// first drawn, its place among the others not known yet): in its second frame it was on the screen
/// already, and the keys went to the window under it, a deletion under a message (FINTAS).
fn top(ctx: &egui::Context) -> Option<egui::LayerId> {
    let top = ctx.memory(|m| m.top_modal_layer())?;
    let asked = ctx.data(|d| d.get_temp::<Asked>(asked_id())).unwrap_or_default();
    let over = ctx.memory(|m| m.layer_ids().skip_while(|l| *l != top).filter(|l| asked.contains(l) && m.areas().visible_last_frame(l)).last());
    over.or(Some(top))
}

/// The keyboard is on a control of a window under the modal on top, which egui takes it from only
/// once it knows of that one (`top`): a key there is for the modal.
fn covered(ctx: &egui::Context) -> bool {
    let (Some(top), Some(focused)) = (top(ctx), ctx.memory(|m| m.focused())) else { return false };
    let Some(layer) = ctx.viewport(|v| v.prev_pass.widgets.get(focused).map(|w| w.layer_id)) else { return false };
    layer != top && ctx.memory(|m| m.layer_ids().find(|l| *l == layer || *l == top)) == Some(layer)
}

/// The controls the keys of a row of buttons go through (`keys`), of the window on top: its layer,
/// the frame they were drawn in, the buttons and what is joined to them.
type Ring = (egui::LayerId, u64, Vec<egui::Id>);

fn ring_id() -> egui::Id {
    egui::Id::unique("confirm-ring")
}

/// Where the frame of the last answer to the window on top is kept (`answered`).
fn answered_id() -> egui::Id {
    egui::Id::unique("confirm-answered")
}

/// The window on top was answered in this frame, by Enter, Esc or one of its buttons: it is likely
/// closed, and in the next frame egui has it on top still.
fn answered(ctx: &egui::Context) {
    let now = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(answered_id(), now));
}

/// The modal on top has the keyboard only on its row of buttons and on what is joined to it
/// (`keys`), with no field and no control of its own: its keys are those of a question, also over a
/// window with fields. With the keyboard on its button they were left to that window: Esc closed
/// Convert under FFmpeg needed, which stayed. Not in the frame after it was answered (`answered`):
/// a key then is for the window with fields under it, as the next Esc is for Convert.
fn only_buttons(ctx: &egui::Context) -> bool {
    let now = ctx.cumulative_frame_nr();
    let (Some(top), Some((layer, frame, ring))) = (top(ctx), ctx.data(|d| d.get_temp::<Ring>(ring_id()))) else { return false };
    if layer != top || frame + 1 < now || ctx.data(|d| d.get_temp::<u64>(answered_id())).is_some_and(|frame| frame + 1 >= now) {
        return false;
    }
    // What is joined after the row is drawn (the small Copy) is known to the row only a frame later.
    let joined = ctx.data(|d| d.get_temp::<std::collections::HashMap<egui::Id, (egui::Id, u64)>>(joined_id())).unwrap_or_default();
    // Greyed out too: nothing can be used in the frame a window is first drawn in.
    ctx.viewport(|v| v.prev_pass.widgets.get_layer(top).all(|w| !w.sense.is_focusable() || ring.contains(&w.id) || joined.contains_key(&w.id)))
}

/// Enter (`Some(true)`) or Esc (`Some(false)`) pressed while a window asks (`App::key_answer`,
/// from `raw_input_hook`), for the window whose modal is `id`: only the window on top takes it,
/// the others under it wait. One answer for all of them went to the first one drawn: Enter on a
/// message confirmed the deletion under it (audit 1.6, #196). Not taken by the end of the frame,
/// it is forgotten (`App::windows`), so it never answers a window that comes on top later. A
/// window just opened over another takes it in its second frame too (`top`): there the key was
/// lost (the folder chooser over Save as… of the pages of a PDF, #453).
pub(crate) fn answer(ctx: &egui::Context, key: &mut Option<bool>, id: &str) -> Option<bool> {
    let taken = if on_top(ctx, id) { key.take() } else { None };
    if taken.is_some() {
        answered(ctx);
    }
    taken
}

impl App {
    /// Confirmation open: the keys answer it and reach nothing else (Esc would close the viewer);
    /// F1 still opens the guide, and what is typed in its search field stays (`help::stays`).
    /// Open location, Convert and resize and the editor's Resize have fields to type in: there
    /// the keys go to the field. `true`: the keys were the confirmation's (`raw_input_hook`).
    pub(crate) fn asking_keys(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) -> bool {
        drop_nav(ctx);
        // The folder chooser of Save as and Convert, a modal: its folders and buttons take Tab,
        // the arrows and Enter as egui gives them (Piero, 24/11, W3.4).
        let picking = self.convert.as_ref().is_some_and(crate::convert::Window::picking) || (self.batch.is_some() && self.batch_form.as_ref().is_some_and(crate::batch_page::Form::picking)) || self.pdf_pages_name() == Some(Front::Chooser);
        // Modals with fields and no row of buttons (`keys`): Tab with nothing focused goes to their
        // controls too, as in Server manager (Piero, 24/11).
        let own_ring = picking || self.open_address.is_some() || self.server_manager.is_some() || self.bookmarks.configuring || self.unlock.is_some() || self.pdf_password_open() || self.crypt.asking() || self.pdf_pages_name() == Some(Front::Window) || self.batch.as_ref().is_some_and(crate::batch_page::Window::asking) || self.editor.as_ref().is_some_and(crate::edit_page::Window::resizing);
        let fields = own_ring || self.forms();
        // A question inside a form has the keys of a question, unless a text field has them (#311);
        // a message over a form too: Esc only took the keyboard from its Close.
        let told = self.notice.is_some() && on_top(ctx, "notice");
        // And so has any window just opened over one with the keyboard in it, in a text field too.
        let covered = !self.help.open && covered(ctx);
        // And any window with buttons only that is on top of one with fields (`only_buttons`).
        let fields = fields && !covered && !((self.form_asks() || told || only_buttons(ctx)) && !ctx.text_edit_focused());
        // An open drop-down list (Language, Unit) has its own keys too (`browser::menu_keys`). Under
        // the guide only a text field keeps them: Enter on a highlighted button answered the window.
        let own = ctx.text_edit_focused() || (!self.help.open && (ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx)));
        // A list of a question opened from the keyboard (`join`) takes its keys too: ↓ and Enter
        // chose and pressed a button of the window, Esc cancelled it (#311).
        let list = !self.help.open && egui::Popup::is_any_open(ctx);
        if !self.asking() || (fields && own) || list {
            return false;
        }
        // The tip's first frame: egui keeps what is under a modal from the mouse only from the frame
        // after it is drawn, so a click now would reach the grid, the tree or the toolbar behind it.
        // The phone's copy window too, which comes by itself while the user may be clicking (#354).
        if (self.tip.is_some() || self.phone_copy_modal()) && ctx.memory(|m| m.top_modal_layer()).is_none() {
            raw_input.events.retain(|e| !matches!(e, egui::Event::PointerButton { .. }));
        }
        // Options read no `Nav` (no row of buttons): Tab goes to egui, which gives the keyboard to the
        // window's first control (`app_dialogs::in_ring`); not under the guide, which has it first.
        // Server manager, a modal, the same (Piero, 24/11): egui keeps the keyboard inside it.
        let options = self.options && ctx.memory(|m| m.top_modal_layer()).is_none();
        // The modals with fields too (`own_ring`, above).
        let free_tab = (options || own_ring) && self.notice.is_none() && !self.form_asks() && !self.help.open;
        let (answer, typing) = (&mut self.key_answer, self.help.in_field());
        // The tip of the day (audit 1.13, D6): ← and → turn it, unless the guide is over it. A key
        // held down from before it came (Enter on Done of the first-start window) does not close it.
        // Only with the tip on top: a message over it keeps its arrows for its buttons (#311).
        let tip = self.tip.is_some() && !self.help.open && on_top(ctx, "tip");
        let mut turn = None;
        let (mut nav, mut page) = (None, None);
        let chosen = !covered && chosen(ctx);
        raw_input.events.retain(|e| match e {
            e if crate::help::stays(typing, e) => true,
            // The guide over the window has Tab: it goes round inside the guide (`help_window`),
            // also from its search field; taken for the window's buttons it was lost (W1.4).
            egui::Event::Key { key: egui::Key::Tab, .. } if self.help.open => true,
            // A check box, a list or a link of the window (`join`): pressed as with a click.
            egui::Event::Key { key: egui::Key::Enter | egui::Key::Space, .. } if chosen => true,
            egui::Event::Key { key: egui::Key::Tab, pressed: true, .. } if free_tab => true,
            egui::Event::Key { key, pressed: true, repeat, modifiers, .. } => {
                use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Escape, PageDown, PageUp, Space, Tab};
                match key {
                    Enter | Escape | Space if *repeat => {}
                    // Enter still says "yes" to the windows that read `answer` only; the rows of
                    // buttons (`buttons`) take Press instead, the highlighted button.
                    Enter => {
                        *answer = Some(true);
                        nav = Some(Nav::Press);
                    }
                    Space => nav = Some(Nav::Press),
                    Escape => *answer = Some(false),
                    ArrowLeft | ArrowRight if tip => turn = Some(*key == ArrowRight),
                    // ← and → turn the tip: ↑ and ↓ move nothing there (#311).
                    ArrowUp | ArrowDown if tip => {}
                    Tab => nav = Some(if modifiers.shift { Nav::Prev } else { Nav::Next }),
                    ArrowRight | ArrowDown => nav = Some(Nav::Next),
                    ArrowLeft | ArrowUp => nav = Some(Nav::Prev),
                    PageDown | PageUp => page = Some(Page(*key == PageDown)),
                    _ => {}
                }
                false
            }
            egui::Event::Key { .. } | egui::Event::Text(_) => false,
            _ => true,
        });
        if let Some(n) = nav {
            ctx.data_mut(|d| d.insert_temp(nav_id(), n));
        }
        if let Some(p) = page {
            ctx.data_mut(|d| d.insert_temp(page_id(), p));
        }
        if let (Some(next), Some(open)) = (turn, &mut self.tip) {
            open.turn(next);
        }
        true
    }

    /// A confirmation or a message is open: deletion, a name already taken when restoring or
    /// pasting, a message to close, the first-start window's question on closing, the tip of the
    /// day… Its keys are its own (`raw_input_hook`).
    pub(crate) fn asking(&self) -> bool {
        self.options || self.answering()
    }

    /// `asking`, but not the Options alone: a window whose Enter answers it and whose Esc closes
    /// it, as the Keys list says (`hint-asking`). In the Options Enter only presses the control
    /// that has the keyboard, or does nothing (`options_keep_their_keys`); a question inside them
    /// (emptying the thumbnail cache, `form_asks`) is answered.
    pub(crate) fn answering(&self) -> bool {
        let pasting = self.paste_ask.as_ref().is_some_and(|a| a.conflicts.as_ref().is_some_and(|c| !c.is_empty()));
        self.delete_restore.delete_confirm.is_some() || self.delete_restore.restore_conflict.is_some() || pasting || self.save_ready.is_some() || self.save_big.is_some() || self.left_asking() || self.ffmpeg_ask.is_some() || self.batch_turn.is_some() || self.notice.is_some() || !self.kept.is_empty() || self.kept_start_asking() || self.crypt_left_asking() || self.batch_summary.is_some() || self.jobs_report.is_some() || self.update_note.is_some() || self.about || self.kiod_ask || self.host_ask || self.open_address.is_some() || self.server_manager.is_some() || self.bookmarks.configuring || self.unlock.is_some() || self.duplicates.as_ref().is_some_and(crate::dup_page::Window::asking) || self.editor.as_ref().is_some_and(crate::edit_page::Window::asking) || self.after_turn.is_some() || self.batch.as_ref().is_some_and(crate::batch_page::Window::asking) || self.convert.as_ref().is_some_and(crate::convert::Window::asking) || self.first_start.as_ref().is_some_and(crate::first_start_ui::Open::asking) || self.tip.is_some() || self.model_export.is_some() || self.page_choice.open() || self.phone_copy_modal() || self.ending.quit_phone.asking.is_some() || self.ending.quit_convert.asking || self.ending.quit_jobs.asks() || self.undo_quit_asking() || self.other_forms() || self.form_asks() || self.pdf_password_open() || self.pdf_pages_question() || self.crypt.asking()
    }

    /// The window that asks the password of a PDF (PDFPW); never without the PDFs.
    fn pdf_password_open(&self) -> bool {
        #[cfg(feature = "pdf")]
        return self.pdf_password_asking();
        #[cfg(not(feature = "pdf"))]
        false
    }

    /// The windows of a save of the pages of a PDF; never without the PDFs.
    fn pdf_pages_question(&self) -> bool {
        #[cfg(feature = "pdf")]
        return self.pdf_pages_asking();
        #[cfg(not(feature = "pdf"))]
        false
    }

    /// Save as… of the pages of a PDF, asking the folder and the name; never without the PDFs.
    fn pdf_pages_name(&self) -> Option<Front> {
        #[cfg(feature = "pdf")]
        return self.pdf_pages_front();
        #[cfg(not(feature = "pdf"))]
        None
    }

    /// EyeCanSee's print window (#385, PS4), with its fields; never without printing.
    #[cfg(not(feature = "print"))]
    pub(crate) fn print_asking(&self) -> bool {
        false
    }

    /// Rename, New folder, Options, New image, Print and the OCR: windows with fields, whose keys reach
    /// nothing under them either (#311).
    fn forms(&self) -> bool {
        self.options || self.other_forms()
    }

    /// The windows of `forms` but the Options.
    fn other_forms(&self) -> bool {
        self.rename.is_some() || self.new_folder.is_some() || self.new_image.is_some() || self.print_asking() || self.ocr_asking() || self.convert.as_ref().is_some_and(crate::convert::Window::naming) || self.pdf_pages_name() == Some(Front::NewFolder)
    }

    /// A question inside a form, in place of its buttons: deleting a server, removing the master
    /// password, emptying the thumbnail cache (#311), deleting for good the original the OCR replaces.
    fn form_asks(&self) -> bool {
        let purge = self.options && self.options_tab == crate::OptTab::Thumbnails && self.purge_confirm.as_ref().is_some_and(|(_, found)| found.get().is_some());
        purge || self.ocr_question() || self.server_manager.as_ref().is_some_and(|f| f.deleting || f.master == crate::vault_page::Change::Remove)
    }
}

/// A combo box whose list follows the keyboard (`follow_focus`): `show_list` in place of egui's
/// `show_ui`, in every combo box of the app. An entry chosen with the keyboard gives it back to the
/// list: it was on nothing, and Tab went on from the start of the window.
pub(crate) trait FollowList {
    fn show_list<R>(self, ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<Option<R>>;
}

impl FollowList for egui::ComboBox<'_> {
    fn show_list<R>(self, ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<Option<R>> {
        let list = self.show_ui(ui, |ui| {
            // Just opened: no frame of this list right before this one (`choice`).
            let (seen, now) = (egui::Id::unique(LIST_ID).with(ui.layer_id()), ui.ctx().cumulative_frame_nr());
            let fresh = ui.data(|d| d.get_temp::<u64>(seen)).is_none_or(|f| f.saturating_add(1) < now);
            ui.data_mut(|d| {
                d.insert_temp(seen, now);
                d.insert_temp(egui::Id::unique(LIST_ID), (ui.layer_id(), fresh));
            });
            let r = contents(ui);
            follow_focus(ui);
            r
        });
        // In the frame after, drawn with the new entry: a screen reader said the one before.
        let (back, now) = (egui::Id::unique(LIST_BACK), ui.ctx().cumulative_frame_nr());
        if ui.data(|d| d.get_temp(back)) == Some((list.response.id, now.saturating_sub(1))) {
            ui.memory_mut(|m| m.request_focus(list.response.id));
        }
        if ui.data_mut(|d| d.remove_temp::<()>(egui::Id::unique(LIST_CHOSEN))).is_some() {
            ui.data_mut(|d| d.insert_temp(back, (list.response.id, now)));
            ui.ctx().request_repaint();
        }
        list
    }
}

/// A scroll area that follows the keyboard (`follow_focus`): `show_follow` in place of `show`, in
/// the lists and pages of the windows (the grid and the tree move with their own keys).
pub(crate) trait FollowArea {
    fn show_follow<R>(self, ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R>;
}

impl FollowArea for egui::ScrollArea {
    fn show_follow<R>(self, ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
        self.show(ui, |ui| {
            let r = contents(ui);
            follow_focus(ui);
            r
        })
    }
}

/// The list of `show_list` drawn now: its layer, and whether it has just opened.
const LIST_ID: &str = "list-open";

/// An entry of the list drawn now was just chosen with the keyboard (`list_entry`).
const LIST_CHOSEN: &str = "list-chosen";

/// The list it was chosen in, and the frame.
const LIST_BACK: &str = "list-back";

/// An entry of a drop-down list opened with `show_list`, as `selectable_value` (#311, Piero,
/// 24/11): the list opens with the keyboard on the entry chosen, so the arrows go on from it and
/// not from the first; Enter or Space on an entry chooses it and closes the list, as a click.
pub(crate) fn choice<V: PartialEq>(ui: &mut egui::Ui, current: &mut V, value: V, text: impl Into<egui::WidgetText>) -> egui::Response {
    let selected = *current == value;
    let mut r = ui.selectable_label(selected, text);
    if r.clicked() && !selected {
        *current = value;
        r.mark_changed();
    }
    list_entry(ui, &r, selected);
    r
}

/// A drop-down list in place of a row of round buttons for each of many choices: every entry in
/// view, `current` with the keyboard on it (`choice`). Each of `entries` is its value, its text and,
/// when it cannot be chosen, why (under the pointer).
pub(crate) fn list<V: PartialEq + Copy>(ui: &mut egui::Ui, id: &str, current: &mut V, entries: Vec<(V, String, Option<String>)>) -> egui::Response {
    let shown = entries.iter().find(|(v, ..)| v == current).map(|(_, text, _)| text.clone()).unwrap_or_default();
    egui::ComboBox::from_id_salt(id).width(150.0).height(300.0).selected_text(shown).show_list(ui, |ui| {
        for (value, text, off) in entries {
            let r = ui.add_enabled_ui(off.is_none(), |ui| choice(ui, current, value, text)).inner;
            if let Some(why) = off {
                r.on_disabled_hover_text(why);
            }
        }
    })
    .response
}

/// What `choice` does for an entry drawn otherwise (`selectable_label` with its own logic).
pub(crate) fn list_entry(ui: &egui::Ui, r: &egui::Response, selected: bool) {
    let Some((layer, fresh)) = ui.data(|d| d.get_temp::<(egui::LayerId, bool)>(egui::Id::unique(LIST_ID))) else { return };
    if layer != ui.layer_id() {
        return;
    }
    if fresh && selected {
        r.request_focus();
    }
    if r.clicked() {
        ui.close();
        if !r.clicked_by(egui::PointerButton::Primary) {
            ui.data_mut(|d| d.insert_temp(egui::Id::unique(LIST_CHOSEN), ()));
        }
    }
}

/// A list or a page that scrolls follows the keyboard (#311): when the focus moves (Tab, the
/// arrows) to a widget of `ui` out of sight, `ui` scrolls to show it. egui moves the focus but
/// does not scroll (a long list of a combo box, opened with the keyboard, stayed still below its
/// last visible row: Piero, 24/11, the sizes of New image). Called at the end of the contents of a
/// scroll area: a combo box's list, a page, a list in a window. Only when the focus has just moved,
/// so a scroll made with the mouse stays.
pub(crate) fn follow_focus(ui: &egui::Ui) {
    let ctx = ui.ctx();
    let Some(id) = ctx.memory(|m| m.focused()) else { return };
    let seen = ui.scope_id().with("follow-focus");
    if ctx.data(|d| d.get_temp::<egui::Id>(seen)) == Some(id) {
        return;
    }
    let read = ctx.read_response(id);
    // Reading it takes the keyboard from it in the pass of a click elsewhere, as the one that opened
    // a list on its entry: given back (a widget left by the click has lost it when drawn). The
    // window's button got it, and Enter on the open list pressed that one (PS4).
    if ctx.memory(|m| m.focused().is_none()) {
        ctx.memory_mut(|m| m.request_focus(id));
    }
    let Some(r) = read else { return };
    // A widget of this list is cut by its clip: its sensitive part is inside it, or nothing when
    // out of sight. A button under the list that its contents reach past, as Download under the
    // five add-ons of the first start, is not of the list (IMN: the list ran to its bottom).
    let of_list = !r.interact_rect.is_positive() || ui.clip_rect().contains_rect(r.interact_rect);
    if r.layer_id != ui.layer_id() || !ui.min_rect().contains(r.rect.center()) || !of_list {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(seen, id));
    if !ui.clip_rect().contains_rect(r.rect) {
        ui.scroll_to_rect(r.rect, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Page Down and Page Up turn a text longer than its window (a message; `ask_look::told`, the
    /// same for the others): to its last line and back, a line of the page before still in sight;
    /// the highlighted button and what is under the window stay as they are.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn page_down_and_up_turn_a_long_message() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("confirm::tests::page_down_and_up_turn_a_long_message") {
            return;
        }
        let mut h = Harness::new(&folder("confirm-page", &["a.png", "b.png"]));
        (h.size, h.keep_painted) = (egui::vec2(675.0, 400.0), true);
        let lines: Vec<String> = (0..60).map(|i| format!("Made-up line {i}")).collect();
        h.app.tell_notice(crate::save_dialogs::Notice::new("Made-up title".into(), lines.join("\n\n")));
        // The handle of the bar of the window: narrow, at the right of its middle.
        let bar = |h: &Harness| {
            let window = h.ctx.memory(|m| m.area_rect(egui::Id::unique("notice"))).unwrap();
            let handle = |r: &egui::Rect| r.width() <= 12.0 && r.height() >= 12.0 && r.left() > window.center().x && window.contains_rect(*r);
            h.shapes.iter().find_map(|s| if let egui::Shape::Rect(r) = s { (r.fill.a() > 0 && handle(&r.rect)).then_some(r.rect) } else { None })
        };
        let settle = |h: &mut Harness| (0..3).for_each(|_| h.frame(Vec::new()));
        let seen = |h: &Harness| (0..60).filter(|i| h.visible(&lines[*i])).collect::<Vec<_>>();
        settle(&mut h);
        let (first, selected, button) = (seen(&h), h.app.selected, h.ctx.memory(|m| m.focused()));
        assert!(first.first() == Some(&0) && first.len() > 2 && first.len() < 30, "{first:?}");
        assert!(bar(&h).is_some_and(|b| h.painted.iter().filter(|(t, _)| lines.contains(t)).all(|(_, r)| r.right() <= b.left())), "no bar beside the text, the pointer away: {:?}", bar(&h));
        h.key(egui::Key::PageDown);
        settle(&mut h);
        let second = seen(&h);
        assert!(second[0] > 0 && second[0] <= first.last().unwrap() + 1, "a line skipped: {first:?} {second:?}");
        // One press for each frame, as a key held down: to the end, not beyond.
        (0..60).for_each(|_| h.key(egui::Key::PageDown));
        settle(&mut h);
        assert_eq!(seen(&h).last(), Some(&59));
        h.key(egui::Key::PageUp);
        settle(&mut h);
        assert!(!seen(&h).contains(&59));
        (0..60).for_each(|_| h.key(egui::Key::PageUp));
        settle(&mut h);
        assert_eq!(seen(&h), first);
        assert!(h.app.notice.is_some() && h.app.selected == selected && button.is_some() && h.ctx.memory(|m| m.focused()) == button, "the keys reached something else");
    }

    /// Enter and Esc go to the modal on top only, and to any window when none is on top (#196).
    #[test]
    fn answer_only_for_the_window_on_top() {
        assert!(answers(None, "delete"));
        assert!(answers(Some(modal_layer("delete")), "delete"));
        assert!(!answers(Some(modal_layer("notice")), "delete"));
        assert!(!answers(Some(modal_layer("notice")), "about"));
    }

    /// A modal opened over another one takes Enter and Esc from its second frame, the first after
    /// it is drawn; egui calls it the one on top only from its third (#453).
    #[test]
    fn a_modal_just_opened_over_another_answers() {
        let ctx = egui::Context::default();
        let modal = |ui: &egui::Ui, id: &str| _ = egui::Modal::new(egui::Id::unique(id)).show(ui.ctx(), |ui| ui.label(id));
        let draw = |over: bool| {
            crate::addons_ui::tests::frame(&ctx, Vec::new(), |ui| {
                modal(ui, "under");
                if over {
                    modal(ui, "over");
                }
            });
        };
        draw(false);
        draw(false);
        assert_eq!(answer(&ctx, &mut Some(true), "over"), None, "not drawn yet");
        draw(true);
        assert_eq!(answer(&ctx, &mut Some(true), "under"), None, "the window under it, in the second frame");
        assert!(on_top(&ctx, "over") && !on_top(&ctx, "under"), "the keys of the buttons, in the second frame");
        assert_eq!(answer(&ctx, &mut Some(true), "over"), Some(true), "in its second frame");
        draw(true);
        assert_eq!(answer(&ctx, &mut Some(false), "over"), Some(false), "in its third frame");
        assert_eq!(answer(&ctx, &mut Some(true), "under"), None, "the window under it");
        // Closed: the window under it again.
        draw(false);
        assert_eq!((answer(&ctx, &mut Some(true), "over"), answer(&ctx, &mut Some(true), "under")), (None, Some(true)));
    }

    /// The default button at first, the first usable after it when it is greyed out; Tab and the
    /// arrows go round the usable ones; Enter and Space press the one highlighted (#311).
    #[test]
    fn keys_move_between_the_buttons() {
        let all = [true, true, true];
        assert_eq!(step(&all, 0, None, None), Some((0, None)));
        assert_eq!(step(&all, 2, None, None), Some((2, None)));
        assert_eq!(step(&all, 2, None, Some(Nav::Press)), Some((2, Some(2))));
        assert_eq!(step(&all, 0, Some(1), Some(Nav::Next)), Some((2, None)));
        assert_eq!(step(&all, 0, Some(2), Some(Nav::Next)), Some((0, None)));
        assert_eq!(step(&all, 0, Some(0), Some(Nav::Prev)), Some((2, None)));
        // Delete while the folders are read: the default greyed out, Cancel instead.
        let reading = [false, true];
        assert_eq!(step(&reading, 0, None, Some(Nav::Press)), Some((1, Some(1))));
        assert_eq!(step(&reading, 0, Some(1), Some(Nav::Next)), Some((1, None)));
        // Save, Save as (off), Don't save, Cancel: Tab skips the greyed one.
        let off = [true, false, true, true];
        assert_eq!(step(&off, 0, Some(0), Some(Nav::Next)), Some((2, None)));
        assert_eq!(step(&[false, false], 0, None, None), None);
        // Drawn from the right (Close, Next, Back): Tab still goes from the left.
        let at = |x: f32, y: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(80.0, 30.0));
        assert_eq!(on_screen(&[at(300.0, 100.0), at(200.0, 100.0), at(100.0, 100.0)]), [2, 1, 0]);
        // The tip: the link above the buttons, the check box under them, at the left; a smaller
        // widget in the middle of the row stays in it.
        let small = egui::Rect::from_min_size(egui::pos2(150.0, 110.0), egui::vec2(20.0, 10.0));
        let rects = [at(0.0, 50.0), at(300.0, 100.0), at(200.0, 100.0), at(0.0, 140.0), small];
        assert_eq!(on_screen(&rects), [0, 4, 2, 1, 3]);
    }

    /// #311: the arrows move the focus down a long list in a scroll area, past its last visible
    /// row: the list scrolls to show the row focused (before, it stayed still: Piero, 24/11, the
    /// sizes of New image needed the mouse).
    #[test]
    fn a_list_follows_the_keyboard() {
        let ctx = egui::Context::default();
        let mut ids = Vec::new();
        let mut offset = 0.0;
        let draw = |ui: &mut egui::Ui, ids: &mut Vec<egui::Id>, offset: &mut f32| {
            let out = egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                ids.clear();
                for i in 0..40 {
                    ids.push(ui.selectable_label(false, format!("row {i}")).id);
                }
                follow_focus(ui);
            });
            *offset = out.state.clamped_offset().y;
        };
        let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        crate::addons_ui::tests::frame(&ctx, Vec::new(), |ui| draw(ui, &mut ids, &mut offset));
        ctx.memory_mut(|m| m.request_focus(ids[0]));
        for _ in 0..20 {
            crate::addons_ui::tests::frame(&ctx, vec![key(egui::Key::ArrowDown)], |ui| draw(ui, &mut ids, &mut offset));
        }
        crate::addons_ui::tests::frame(&ctx, Vec::new(), |ui| draw(ui, &mut ids, &mut offset));
        let focused = ctx.memory(|m| m.focused()).and_then(|f| ids.iter().position(|i| *i == f));
        assert!(focused.is_some_and(|i| i >= 10), "the arrows moved the focus down: {focused:?}");
        assert!(offset > 100.0, "the list scrolled to the row focused: offset {offset}");
    }

    /// #311 (Piero, 24/11): a drop-down list opened from the keyboard starts on the entry chosen,
    /// not on the first; the arrows go on from there; Enter chooses the entry and closes the list,
    /// which has the keyboard again, and Tab goes on from it; chosen with the mouse it has not.
    #[test]
    fn a_list_opens_on_its_choice_and_enter_closes_it() {
        let ctx = egui::Context::default();
        let mut chosen = 6usize;
        // The list, the button after it, and the entry 3 while the list is open.
        let drawn = std::cell::Cell::new((egui::Id::NULL, egui::Id::NULL, egui::Rect::NOTHING));
        let draw = |ui: &mut egui::Ui, chosen: &mut usize| {
            let (mut third, before) = (egui::Rect::NOTHING, *chosen);
            let list = egui::ComboBox::from_id_salt("list-test").selected_text(chosen.to_string()).show_list(ui, |ui| {
                for i in 0..10 {
                    let r = choice(ui, chosen, i, format!("entry {i}"));
                    if i == 3 {
                        third = r.rect;
                    }
                }
            });
            drawn.set((list.response.id, ui.button("after").id, third));
            let old = *chosen != before && ui.memory(|m| m.has_focus(list.response.id));
            assert!(!old, "the list has the keyboard while it still shows {before}: a screen reader says that");
        };
        let focused = || ctx.memory(|m| m.focused());
        let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let frame = |ctx: &egui::Context, events, chosen: &mut usize| crate::addons_ui::tests::frame(ctx, events, |ui| draw(ui, chosen));
        frame(&ctx, Vec::new(), &mut chosen);
        frame(&ctx, vec![key(egui::Key::Tab)], &mut chosen);
        frame(&ctx, vec![key(egui::Key::Space)], &mut chosen);
        frame(&ctx, Vec::new(), &mut chosen);
        frame(&ctx, Vec::new(), &mut chosen);
        assert!(egui::Popup::is_any_open(&ctx), "Space did not open the list");
        frame(&ctx, vec![key(egui::Key::ArrowDown)], &mut chosen);
        frame(&ctx, Vec::new(), &mut chosen);
        frame(&ctx, vec![key(egui::Key::Enter)], &mut chosen);
        frame(&ctx, Vec::new(), &mut chosen);
        frame(&ctx, Vec::new(), &mut chosen);
        assert_eq!(chosen, 7, "the arrow did not go on from the entry chosen (6), or Enter did not choose");
        assert!(!egui::Popup::is_any_open(&ctx), "Enter chose but left the list open");
        assert_eq!(focused(), Some(drawn.get().0), "the list has not the keyboard again");
        frame(&ctx, vec![key(egui::Key::Space)], &mut chosen);
        frame(&ctx, Vec::new(), &mut chosen);
        frame(&ctx, Vec::new(), &mut chosen);
        assert!(egui::Popup::is_any_open(&ctx), "Space did not open the list again");
        let at = drawn.get().2.center();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], Vec::new()] {
            frame(&ctx, events, &mut chosen);
        }
        assert_eq!((chosen, egui::Popup::is_any_open(&ctx)), (3, false), "the click did not choose");
        assert_ne!(focused(), Some(drawn.get().0), "the keyboard went to the list after a click");
        ctx.memory_mut(|m| m.request_focus(drawn.get().0));
        frame(&ctx, Vec::new(), &mut chosen);
        frame(&ctx, vec![key(egui::Key::Tab)], &mut chosen);
        frame(&ctx, Vec::new(), &mut chosen);
        assert_eq!(focused(), Some(drawn.get().1), "Tab does not go on from the list");
    }

    /// Audit 27/11 A.4 (#177): the question of Save in the viewer on a picture too large for the
    /// memory was not among the windows that ask: Esc did not close it, F11 and the other keys
    /// reached the viewer under it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_too_large_keeps_its_keys() {
        use crate::audit_family_1::{keys_stay_over_viewer, own_folder, turned_middle};
        if own_folder("confirm::tests::save_too_large_keeps_its_keys") {
            return;
        }
        let mut h = turned_middle("save-big-keys");
        let path = h.app.files()[1].path.clone();
        h.app.save_big = Some((path, h.app.turn, 1 << 40));
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(h.app.save_big.is_some(), "the question did not stay open");
        keys_stay_over_viewer(&mut h, |a| a.save_big.is_some(), None);
        h.key(egui::Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.save_big.is_none(), "Esc did not close the question");
        assert!(h.app.viewing.is_some() && h.app.turn_unsaved(), "Esc closed the viewer, or its turn, under the question");
    }
}
