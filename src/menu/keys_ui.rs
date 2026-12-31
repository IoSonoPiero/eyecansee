//! #322 with egui: the keys of the bar of the menus taken from the raw input, before the windows
//! and the grid read them (`App::menu_keys`); the menus opened and closed as `keys::Nav` says;
//! the entries of the menus noted as they are drawn (`note`), with their letters underlined while
//! Alt is down or the bar has the keyboard (`text`). An entry chosen from the keyboard is clicked
//! as egui clicks a button with the keyboard (Enter on it), so it does what the mouse does.

use std::sync::Arc;

use eframe::egui::{self, Id, Response, Ui};
use egui::containers::menu::{MenuButton, MenuState, SubMenu};

use super::keys::{AltAlone, Chosen, Entry, Key, Nav, Seen, letter_of, underlined};
use crate::App;

/// What the bar keeps from frame to frame.
#[derive(Clone, Default)]
struct Bar {
    nav: Nav,
    alt: AltAlone,
    /// The buttons of the bar (File, Edit…) as drawn last, with their letters.
    buttons: Vec<(Id, Option<char>)>,
    /// The pass that drew the bar last: the editor, the full screen and the pages over the window
    /// draw none.
    drawn: u64,
    /// An entry was chosen from the keyboard: the menus close once the frame has clicked it.
    close: bool,
    /// Keys that came before their menu was drawn (it is drawn the frame after it opens).
    waiting: Vec<Key>,
}

/// The menus as they are drawn in this pass.
#[derive(Clone, Default)]
struct Drawn {
    /// The bar is being drawn: its menus' entries are noted.
    drawing: bool,
    /// Alt is down or the bar has the keyboard: the letters are underlined.
    underline: bool,
    /// The language's entries with their letters (`I18n::menu_letters`), and the language.
    letters: Arc<Vec<(String, char)>>,
    lang: &'static str,
    /// The menu of the bar lit from the keyboard.
    menu_lit: Option<usize>,
    /// The entries lit: in the open menu and in its submenu (the menu's layer, the entry's place).
    lit: [Option<(Id, usize)>; 2],
    pass: u64,
    buttons: Vec<(Id, Option<char>)>,
    entries: Vec<Noted>,
    /// The texts drawn with `text` this pass, with their layer (for the tests).
    #[cfg(test)]
    texts: Vec<(Id, String)>,
}

fn bar_id() -> Id {
    Id::unique("menu-keys-bar")
}

fn drawn_id() -> Id {
    Id::unique("menu-keys-drawn")
}

fn with_drawn<R>(ctx: &egui::Context, f: impl FnOnce(&mut Drawn) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Drawn>(drawn_id())))
}

/// An entry as drawn: the layer of its menu, its id, the entry.
type Noted = (Id, Id, Entry);

/// The open menu and its open submenu: their layers and their entries as drawn last.
struct Open {
    menu: Option<Id>,
    entries: Vec<(Id, Entry)>,
    sub: Option<Id>,
    sub_entries: Vec<(Id, Entry)>,
}

/// What the keys of a frame did besides moving the bar: the entry chosen, and whether the text
/// of the key just taken is dropped too (Alt + F also types "f").
#[derive(Default)]
struct Taken {
    chosen: Option<Id>,
    eat: bool,
}

/// The popup of a button of the bar (egui's `Popup::menu`).
fn popup(button: Id) -> Id {
    button.with("popup")
}

/// The entries of the menu on layer `layer`, as drawn last.
fn entries_in(drawn: &[Noted], layer: Id) -> Vec<(Id, Entry)> {
    drawn.iter().filter(|e| e.0 == layer).map(|e| (e.1, e.2)).collect()
}

/// Where the keyboard is in the bar now (for the tests).
#[cfg(test)]
pub(crate) fn nav(ctx: &egui::Context) -> Nav {
    ctx.data(|d| d.get_temp::<Bar>(bar_id())).unwrap_or_default().nav
}

impl Bar {
    /// The layers of the open menu and of its open submenu, and their entries as drawn last.
    fn menus(&self, drawn: &[Noted]) -> Open {
        let menu = self.nav.open.then(|| self.buttons.get(self.nav.menu).map(|b| popup(b.0))).flatten();
        let entries = menu.map(|m| entries_in(drawn, m)).unwrap_or_default();
        let sub = self.nav.sub.and(self.nav.lit).and_then(|l| entries.get(l)).map(|e| SubMenu::id_from_widget_id(e.0));
        let sub_entries = sub.map(|s| entries_in(drawn, s)).unwrap_or_default();
        Open { menu, entries, sub, sub_entries }
    }

    /// `key` on the bar: whether it was taken, and the id of the entry it chose.
    fn step(&mut self, key: Key, drawn: &[Noted], chosen: &mut Option<Id>) -> bool {
        let Open { entries: menu, sub, sub_entries, .. } = self.menus(drawn);
        // The menu (or submenu) opened this frame or the one before has not been drawn yet: the
        // key waits for it, as typed fast after Alt + F.
        let moves = matches!(key, Key::Up | Key::Down | Key::Enter | Key::Letter(_));
        if self.nav.open && moves && (menu.is_empty() || (sub.is_some() && sub_entries.is_empty())) {
            self.waiting.push(key);
            return true;
        }
        let letters: Vec<Option<char>> = self.buttons.iter().map(|b| b.1).collect();
        let plain = |v: &[(Id, Entry)]| v.iter().map(|e| e.1).collect::<Vec<_>>();
        let step = self.nav.key(key, &letters, &plain(&menu), &plain(&sub_entries));
        *chosen = match step.chosen {
            Some(Chosen::Entry(i)) => menu.get(i).map(|e| e.0),
            Some(Chosen::Sub(i)) => sub_entries.get(i).map(|e| e.0),
            None => *chosen,
        };
        step.used
    }

    /// One event of the raw input: whether it goes on to egui and the app. `free`: the bar can
    /// take the keyboard; `eat`: the text of a key the bar took (Alt + F also types "f").
    fn event(&mut self, e: &egui::Event, free: bool, drawn: &[Noted], taken: &mut Taken) -> bool {
        use egui::Event as E;
        match e {
            E::ModifiersChanged(m) => {
                let alone = self.alt.see(Seen::Mods { alt: m.alt, others: m.ctrl || m.shift || m.command || m.mac_cmd });
                if alone && free {
                    self.step(Key::Toggle, drawn, &mut taken.chosen);
                }
                true
            }
            E::Key { key, pressed, .. } => {
                // Alt itself comes as a key too (on Windows after its `ModifiersChanged`): only
                // another key makes it Alt + something.
                if *pressed && !is_modifier(*key) {
                    self.alt.see(Seen::Other);
                }
                !free || self.key(e, drawn, taken)
            }
            E::Text(_) => !(self.nav.on || std::mem::take(&mut taken.eat)),
            E::PointerButton { pressed: true, .. } | E::MouseWheel { .. } | E::WindowFocused(_) => {
                self.alt.see(Seen::Other);
                // A click elsewhere, or the window left, with only the bar lit: the bar lets go
                // (an open menu is closed by `browser::menu_clicks`).
                if !matches!(e, E::MouseWheel { .. }) && self.nav.on && !self.nav.open {
                    self.nav = Nav::default();
                }
                true
            }
            _ => true,
        }
    }

    /// A key: F10, Alt + a letter, or, while the bar has the keyboard, any key but F1 (the guide).
    fn key(&mut self, e: &egui::Event, drawn: &[Noted], taken: &mut Taken) -> bool {
        use egui::Key as K;
        let &egui::Event::Key { key, pressed, repeat, modifiers: mods, .. } = e else { return true };
        let chosen = &mut taken.chosen;
        let letter = letter(key);
        if key == K::F10 && mods.is_none() {
            if pressed && !repeat {
                self.step(Key::Toggle, drawn, chosen);
            }
            return false;
        }
        let alt = mods.alt && !mods.ctrl && !mods.command;
        if let (true, Some(c), true) = (alt, letter, pressed) {
            if self.step(Key::AltLetter(c), drawn, chosen) {
                taken.eat = true;
                return false;
            }
            return true;
        }
        if !self.nav.on || key == K::F1 {
            return true;
        }
        let k = match key {
            K::ArrowLeft => Some(Key::Left),
            K::ArrowRight => Some(Key::Right),
            K::ArrowUp => Some(Key::Up),
            K::ArrowDown => Some(Key::Down),
            K::Enter | K::Space if !repeat => Some(Key::Enter),
            K::Escape if !repeat => Some(Key::Esc),
            _ if repeat || mods.ctrl || mods.command => None,
            _ => letter.map(Key::Letter),
        };
        if let (true, Some(k)) = (pressed, k) {
            self.step(k, drawn, chosen);
        }
        false
    }

    /// The bar follows the menus the mouse opened, switched or closed.
    fn follow(&mut self, ctx: &egui::Context) {
        let open = self.buttons.iter().position(|b| egui::Popup::is_id_open(ctx, popup(b.0)));
        match open {
            Some(i) if !self.nav.open || self.nav.menu != i => self.nav = Nav { on: true, menu: i, open: true, lit: None, sub: None },
            None if self.nav.open => self.nav = Nav::default(),
            _ => {}
        }
        if let (Some(_), Some(i)) = (self.nav.sub, open)
            && MenuState::from_id(ctx, popup(self.buttons[i].0), |s| s.open_item).is_none()
        {
            self.nav.sub = None;
        }
    }

    /// The menus open and close as the keys moved the bar.
    fn apply(&self, ctx: &egui::Context, drawn: &[Noted]) {
        let have = self.buttons.iter().map(|b| popup(b.0)).find(|p| egui::Popup::is_id_open(ctx, *p));
        let Open { menu: want, sub, .. } = self.menus(drawn);
        if have != want {
            if let Some(h) = have {
                egui::Popup::close_id(ctx, h);
            }
            if let Some(w) = want {
                egui::Popup::open_id(ctx, w);
            }
        }
        let Some(menu) = want else { return };
        if MenuState::from_id(ctx, menu, |s| s.open_item) != sub {
            // A submenu stays open only if egui takes it as shown in the last pass (`MenuState::from_id`).
            if let Some(s) = sub {
                MenuState::mark_shown(ctx, s);
            }
            MenuState::from_id(ctx, menu, |s| s.open_item = sub);
        }
    }
}

/// The letter of a key, A to Z.
fn letter(key: egui::Key) -> Option<char> {
    let name = key.name();
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Some(c),
        _ => None,
    }
}

/// Shift, Ctrl, Alt or the Windows key, which egui also sends as keys.
pub(crate) fn is_modifier(key: egui::Key) -> bool {
    use egui::Key as K;
    matches!(key, K::ShiftLeft | K::ShiftRight | K::ControlLeft | K::ControlRight | K::AltLeft | K::AltRight | K::SuperLeft | K::SuperRight)
}

impl App {
    /// From `raw_input`: Alt let go alone, F10, Alt + a letter and, while the bar has the
    /// keyboard, its keys, taken before anything else reads them (Esc in the grid takes the files
    /// out of the copy: not while the bar has it). Nothing while a window asks (#311), with the
    /// Options, New image or the guide open, nor where the bar is not drawn.
    pub(crate) fn menu_keys(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let mut bar = ctx.data_mut(|d| d.remove_temp::<Bar>(bar_id())).unwrap_or_default();
        let drawn = with_drawn(ctx, |d| {
            if d.lang != self.i18n.code {
                (d.lang, d.letters) = (self.i18n.code, Arc::new(self.i18n.menu_letters()));
            }
            d.entries.clone()
        });
        let free = bar.drawn + 1 >= ctx.cumulative_pass_nr() && !self.asking() && !self.help.open;
        bar.follow(ctx);
        if !free {
            bar.nav = Nav::default();
        }
        if !bar.nav.open {
            bar.waiting.clear();
        }
        let before = bar.nav;
        let mut taken = Taken::default();
        for key in std::mem::take(&mut bar.waiting) {
            bar.step(key, &drawn, &mut taken.chosen);
        }
        raw.events.retain(|e| bar.event(e, free, &drawn, &mut taken));
        if let Some(id) = taken.chosen {
            // Clicked as egui clicks the button with the keyboard: Enter on it.
            ctx.memory_mut(|m| m.request_focus(id));
            let enter = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
            raw.events.extend([enter(true), enter(false)]);
            bar.close = true;
        } else if bar.nav != before {
            bar.apply(ctx, &drawn);
        }
        if bar.nav != before || !bar.waiting.is_empty() {
            ctx.request_repaint();
        }
        let lit = lit(&bar, &drawn);
        with_drawn(ctx, |d| {
            d.underline = bar.nav.on || bar.alt.held();
            d.menu_lit = bar.nav.on.then_some(bar.nav.menu);
            d.lit = lit;
        });
        ctx.data_mut(|d| d.insert_temp(bar_id(), bar));
    }
}

/// The bar has the keyboard: one of its menus is lit.
pub(crate) fn lit_bar(ctx: &egui::Context) -> bool {
    with_drawn(ctx, |d| d.menu_lit.is_some())
}

/// The entries lit: in the open menu, and in its submenu.
fn lit(bar: &Bar, drawn: &[Noted]) -> [Option<(Id, usize)>; 2] {
    let Open { menu, sub, .. } = bar.menus(drawn);
    [menu.zip(bar.nav.lit), sub.zip(bar.nav.sub.flatten())]
}

/// At the start of the bar: its menus' entries are noted from here, and Shift+Tab passes over the
/// menus (`menu::skip_tab`).
pub(crate) fn start(ctx: &egui::Context) {
    if !egui::Popup::is_any_open(ctx) {
        let buttons = ctx.data(|d| d.get_temp::<Bar>(bar_id())).unwrap_or_default().buttons;
        crate::tab_order::pass_back(ctx, |id| buttons.iter().any(|b| b.0 == id));
    }
    let pass = ctx.cumulative_pass_nr();
    with_drawn(ctx, |d| {
        d.drawing = true;
        if d.pass != pass {
            d.pass = pass;
            d.entries.clear();
            d.buttons.clear();
            #[cfg(test)]
            d.texts.clear();
        }
    });
}

/// At the end of the bar: the menus close after an entry chosen from the keyboard.
pub(crate) fn finish(ctx: &egui::Context) {
    let buttons = with_drawn(ctx, |d| {
        d.drawing = false;
        d.buttons.clone()
    });
    let pass = ctx.cumulative_pass_nr();
    let close = ctx.data_mut(|d| {
        let bar = d.get_temp_mut_or_default::<Bar>(bar_id());
        (bar.drawn, bar.buttons) = (pass, buttons);
        std::mem::take(&mut bar.close)
    });
    if close {
        egui::Popup::close_all(ctx);
        // The Enter that pressed the entry is the entry's: egui does not take it, and with the
        // keyboard let go the grid, the left panel and New image read it too (A1, audit of 6/12).
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }
}

/// A label of the bar or of its menus: with its letter underlined while Alt is down or the bar
/// has the keyboard; the letter, if it has one. Outside the bar, the label as it is.
pub(crate) fn text(ui: &Ui, label: String) -> (egui::WidgetText, Option<char>) {
    let (drawing, underline, letters) = with_drawn(ui.ctx(), |d| (d.drawing, d.underline, Arc::clone(&d.letters)));
    let letter = drawing.then(|| letter_of(&letters, &label)).flatten();
    #[cfg(test)]
    if drawing && !ui.is_sizing_pass() {
        let text = (ui.layer_id().id, label.clone());
        with_drawn(ui.ctx(), |d| d.texts.push(text));
    }
    let at = letter.filter(|_| underline).and_then(|c| underlined(&label, c));
    let Some(at) = at else { return (label.into(), letter) };
    let end = at + label[at..].chars().next().map_or(0, char::len_utf8);
    let plain = egui::TextFormat { font_id: egui::TextStyle::Button.resolve(ui.style()), color: egui::Color32::PLACEHOLDER, ..Default::default() };
    let under = egui::TextFormat { underline: egui::Stroke::new(1.0, ui.visuals().text_color()), ..plain.clone() };
    let mut job = egui::text::LayoutJob::default();
    job.append(&label[..at], 0.0, plain.clone());
    job.append(&label[at..end], 0.0, under);
    job.append(&label[end..], 0.0, plain);
    (job.into(), letter)
}

/// A menu of the bar (File, Edit…): lit while the bar has the keyboard on it.
pub(crate) fn bar_menu<R>(ui: &mut Ui, label: String, content: impl FnOnce(&mut Ui) -> R) -> Response {
    let (text, letter) = text(ui, label);
    let lit = with_drawn(ui.ctx(), |d| d.menu_lit == Some(d.buttons.len()));
    let (r, _) = MenuButton::from_button(egui::Button::new(text).selected(lit)).ui(ui, content);
    with_drawn(ui.ctx(), |d| d.buttons.push((r.id, letter)));
    if lit {
        crate::tab_order::said::lit(&r);
    }
    r
}

/// An entry of a menu of the bar, just drawn: noted for the keys, and lit if they are on it.
pub(crate) fn note(ui: &Ui, r: &Response, letter: Option<char>, sub: bool) {
    // The first frame of a menu only measures it, with every entry greyed out.
    if ui.is_sizing_pass() {
        return;
    }
    let layer = ui.layer_id().id;
    let lit = with_drawn(ui.ctx(), |d| {
        if !d.drawing {
            return false;
        }
        let at = d.entries.iter().filter(|e| e.0 == layer).count();
        d.entries.push((layer, r.id, Entry { letter, enabled: r.enabled(), sub }));
        d.lit.contains(&Some((layer, at)))
    });
    if lit {
        ui.ctx().highlight_widget(r.id);
        crate::tab_order::said::lit(r);
    }
}

/// A greyed out entry says why under the mouse, and when the keys light it; one that can be chosen says nothing.
pub(crate) fn greyed(r: Response, why: String) -> Response {
    let deepest = with_drawn(&r.ctx, |d| {
        let lit = d.lit[1].or(d.lit[0]);
        let mut at = d.entries.iter().filter(|e| Some(e.0) == lit.map(|l| l.0));
        lit.is_some_and(|(_, i)| at.nth(i).is_some_and(|e| e.1 == r.id))
    });
    if deepest && !r.enabled() {
        r.show_tooltip_text(why.clone());
    }
    r.on_disabled_hover_text(why)
}

/// A submenu of a menu of the bar (Sort by, Show…).
pub(crate) fn sub_menu<R>(ui: &mut Ui, icon: egui::Image<'static>, label: String, content: impl FnOnce(&mut Ui) -> R) -> Response {
    let (text, letter) = text(ui, label);
    let r = ui.menu_button((icon, text), content).response;
    note(ui, &r, letter, true);
    r
}

/// A choice of a submenu of the bar (a sort order, what to show).
pub(crate) fn radio(ui: &mut Ui, on: bool, label: String) -> Response {
    let (text, letter) = text(ui, label);
    let r = ui.radio(on, text);
    note(ui, &r, letter, false);
    r
}

/// A box to tick in a submenu of the bar (Descending order, the metadata boxes).
pub(crate) fn check(ui: &mut Ui, mut on: bool, label: String) -> Response {
    let (text, letter) = text(ui, label);
    let r = ui.checkbox(&mut on, text);
    note(ui, &r, letter, false);
    r
}

/// The letters of the deepest menu open, as drawn last (for the tests).
#[cfg(test)]
pub(crate) fn open_letters(ctx: &egui::Context) -> Vec<Option<char>> {
    let bar = ctx.data(|d| d.get_temp::<Bar>(bar_id())).unwrap_or_default();
    let drawn = with_drawn(ctx, |d| d.entries.clone());
    let open = bar.menus(&drawn);
    let entries = if open.sub.is_some() { open.sub_entries } else { open.entries };
    entries.iter().map(|e| e.1.letter).collect()
}

/// The texts of the open menu (or of its open submenu) as drawn last (for the tests).
#[cfg(test)]
pub(crate) fn open_texts(ctx: &egui::Context) -> Vec<String> {
    let bar = ctx.data(|d| d.get_temp::<Bar>(bar_id())).unwrap_or_default();
    let open = bar.menus(&with_drawn(ctx, |d| d.entries.clone()));
    let Some(layer) = open.sub.or(open.menu) else { return Vec::new() };
    with_drawn(ctx, |d| d.texts.iter().filter(|t| t.0 == layer).map(|t| t.1.clone()).collect())
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Event, Key, Modifiers};

    use super::{nav, open_letters, open_texts};
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::menu::keys::{MENUS, NOW_AND_THEN, Nav};

    /// Alt down or up as winit gives it on Windows: the modifiers first, then Alt as a key.
    fn alt(h: &mut Harness, down: bool) {
        let mods = if down { Modifiers::ALT } else { Modifiers::NONE };
        let key = Event::Key { key: Key::AltLeft, physical_key: Some(Key::AltLeft), pressed: down, repeat: false, modifiers: mods };
        h.frame(vec![Event::ModifiersChanged(mods), key]);
    }

    /// Alt pressed and let go alone.
    fn alt_alone(h: &mut Harness) {
        alt(h, true);
        alt(h, false);
    }

    /// Alt + `key`, with the text the window gives with it.
    fn alt_letter(h: &mut Harness, key: Key, text: &str) {
        alt(h, true);
        let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::ALT };
        h.frame(vec![ev(true), Event::Text(text.into()), ev(false)]);
        alt(h, false);
    }

    fn open(h: &Harness) -> bool {
        egui::Popup::is_any_open(&h.ctx)
    }

    /// #322: Alt alone lights File and opens nothing; → five times reaches Tools, ↓ opens it, ↑
    /// goes round to Options (the last entry on Linux), Enter opens the Options as the mouse does.
    #[test]
    fn alt_then_arrows_and_enter_open_the_options() {
        if own_folder("menu::keys_ui::tests::alt_then_arrows_and_enter_open_the_options") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-options", &["a.png", "b.png"]));
        h.frame(Vec::new());
        alt_alone(&mut h);
        assert_eq!(nav(&h.ctx), Nav { on: true, ..Nav::default() }, "File lit");
        assert!(!open(&h), "nothing open yet");
        let selected = h.app.selected;
        for _ in 0..5 {
            h.key(Key::ArrowRight);
        }
        assert_eq!((nav(&h.ctx).menu, h.app.selected), (5, selected), "Tools lit; the grid did not move");
        h.key(Key::ArrowDown);
        h.frame(Vec::new());
        assert!(open(&h), "Tools open");
        h.key(Key::ArrowUp);
        h.frame(Vec::new());
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.options, "Enter on Options opened them");
        assert!(!open(&h) && !nav(&h.ctx).on, "the menu closed, the bar let go");
    }

    /// Alt alone, → five times to Tools, ↓, ↑ to Options, Enter: Options chosen from the keyboard.
    fn options_from_the_keys(h: &mut Harness) {
        alt_alone(h);
        for _ in 0..5 {
            h.key(Key::ArrowRight);
        }
        h.key(Key::ArrowDown);
        h.frame(Vec::new());
        h.key(Key::ArrowUp);
        h.frame(Vec::new());
        h.key(Key::Enter);
        h.frame(Vec::new());
    }

    /// The Options opened from the menu with the keys close at the first Esc, also with a screen reader,
    /// and just after an entry of a list is chosen with the keys. Over an open list Esc is the list's, as
    /// over a menu: the next one closes them.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn one_esc_closes_the_options() {
        use crate::options_tabs::OptTab;
        if own_folder("menu::keys_ui::tests::one_esc_closes_the_options") {
            return;
        }
        // As the window gives them: a key let go in a frame of its own.
        let press = |h: &mut Harness, key| {
            for pressed in [true, false] {
                h.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
            }
            h.frame(Vec::new());
        };
        let mut h = Harness::new(&folder("menu-keys-options-esc", &["a.png", "b.png"]));
        let mut wrong = Vec::new();
        for reader in [false, true] {
            if reader {
                h.ctx.enable_accesskit();
            }
            options_from_the_keys(&mut h);
            assert!(h.app.options, "Enter on Options opened them");
            press(&mut h, Key::Escape);
            if h.app.options {
                wrong.push(format!("reader {reader}: open after an Esc"));
            }
            h.app.options = false;
            h.frame(Vec::new());
        }
        // The lists are found by what the reader says of them: the name, then the entry chosen, the last
        // of its list for the unit (GB) in Thumbnails.
        for (tab, name, other) in [(OptTab::Thumbnails, "opt-copies-space", Key::ArrowUp), (OptTab::Resize, "batch-size", Key::ArrowDown)] {
            let name = format!("{}, ", h.app.i18n.t(name).trim_end_matches(':'));
            for choose in [false, true] {
                options_from_the_keys(&mut h);
                h.app.options_tab = tab;
                h.frame(Vec::new());
                let on = |h: &Harness| h.heard().filter(|n| n.starts_with(&name));
                for _ in 0..60 {
                    if on(&h).is_some() {
                        break;
                    }
                    press(&mut h, Key::Tab);
                }
                let before = on(&h).unwrap_or_else(|| panic!("{tab:?}: Tab did not reach the list {name:?}"));
                press(&mut h, Key::Space);
                assert!(open(&h), "{tab:?}: Space did not open the list");
                if choose {
                    press(&mut h, other);
                    press(&mut h, Key::Enter);
                    let now = on(&h);
                    if open(&h) || now.is_none() || now.as_ref() == Some(&before) {
                        wrong.push(format!("{tab:?}: chosen, list open {}, {before:?} then {now:?}", open(&h)));
                    }
                } else {
                    press(&mut h, Key::Escape);
                    if open(&h) || !h.app.options {
                        wrong.push(format!("{tab:?}: Esc over the list: list open {}, Options {}", open(&h), h.app.options));
                    }
                }
                press(&mut h, Key::Escape);
                if h.app.options {
                    wrong.push(format!("{tab:?}, chosen {choose}: open after an Esc, list open {}", open(&h)));
                }
                egui::Popup::close_all(&h.ctx);
                h.app.options = false;
                h.frame(Vec::new());
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// A1 (audit of 6/12): the Enter that chooses an entry reaches nothing else. With a file
    /// highlighted in the grid, Options opens and the file does not open in the viewer.
    #[test]
    fn enter_on_an_entry_leaves_the_file_of_the_grid() {
        if own_folder("menu::keys_ui::tests::enter_on_an_entry_leaves_the_file_of_the_grid") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-enter-grid", &["a.png", "b.png"]));
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        h.frame(Vec::new());
        options_from_the_keys(&mut h);
        assert!(h.app.options, "Enter on Options opened them");
        assert_eq!(h.app.viewing, None, "the Enter also opened the file highlighted in the grid");
    }

    /// A1: with the keyboard on a bookmark, the Enter that chooses an entry does not open it.
    #[test]
    fn enter_on_an_entry_leaves_the_bookmark() {
        if own_folder("menu::keys_ui::tests::enter_on_an_entry_leaves_the_bookmark") {
            return;
        }
        let dir = folder("menu-keys-enter-bookmark", &["a.png"]);
        std::fs::create_dir_all(dir.join("far")).unwrap();
        let mut h = Harness::new(&dir);
        let here = h.app.dir.clone();
        let far = format!("{}/far/", dir.display());
        h.app.settings.bookmarks = vec![crate::bookmarks::Bookmark { name: "Faraway".into(), address: far }];
        h.app.focus = crate::Focus::Bookmarks(0);
        h.frame(Vec::new());
        options_from_the_keys(&mut h);
        assert!(h.app.options, "Enter on Options opened them");
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert_eq!(h.app.dir, here, "the Enter also opened the bookmark");
    }

    /// Bookmarks opened with the keys: Add, lit and there to be chosen, does not say why it is greyed
    /// out; it does when the folder is a bookmark already.
    #[test]
    fn only_an_entry_greyed_out_says_why() {
        if own_folder("menu::keys_ui::tests::only_an_entry_greyed_out_says_why") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-greyed", &["a.png"]));
        // The texts of a frame are kept only when asked: without this nothing is ever found.
        h.keep_painted = true;
        let says = |h: &Harness, id: &str| h.painted.iter().any(|(t, _)| *t == h.app.i18n.t(id));
        let bookmarks = |h: &mut Harness| {
            alt_alone(h);
            for _ in 0..4 {
                h.key(Key::ArrowRight);
            }
            h.key(Key::ArrowDown);
            // The menu measured, drawn, and what it says measured and drawn.
            for _ in 0..3 {
                h.frame(Vec::new());
            }
        };
        bookmarks(&mut h);
        assert!(open(&h) && nav(&h.ctx).menu == 4, "Bookmarks open");
        assert!(!says(&h, "tb-off-no-folder"), "a folder is open: nothing to say");
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert_eq!(h.app.settings.bookmarks.len(), 1, "Enter on Add kept the folder");
        // The bookmark is the first entry now, Add the second one, greyed out.
        bookmarks(&mut h);
        assert!(!says(&h, "bm-already"), "on the bookmark: nothing to say");
        h.key(Key::ArrowDown);
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert_eq!(nav(&h.ctx).lit, Some(1), "Add lit");
        assert!(says(&h, "bm-already"), "greyed out: it says why");
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(open(&h) && h.app.settings.bookmarks.len() == 1, "Enter on it does nothing");
    }

    /// A1: New image chosen with its letter shows its window, and does not make the picture at once.
    #[test]
    fn new_image_from_the_keys_shows_its_window() {
        if own_folder("menu::keys_ui::tests::new_image_from_the_keys_shows_its_window") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-new-image", &["a.png"]));
        h.app.i18n = crate::i18n::I18n::new("en");
        h.frame(Vec::new());
        alt_letter(&mut h, Key::F, "f");
        h.frame(Vec::new());
        assert!(open(&h), "File open");
        h.key(Key::I);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.editor.is_none(), "the Enter made the picture at once");
        assert!(h.app.new_image.is_some(), "the window of New image is not open");
    }

    /// Alt + F opens File (its text "f" reaches nothing); F10 lights File, a second F10 lets go.
    #[test]
    fn alt_f_opens_file_and_f10_lights_it() {
        if own_folder("menu::keys_ui::tests::alt_f_opens_file_and_f10_lights_it") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-alt-f", &["a.png", "fb.png"]));
        h.frame(Vec::new());
        alt_letter(&mut h, Key::F, "f");
        h.frame(Vec::new());
        assert!(open(&h), "File open");
        assert_eq!((nav(&h.ctx).menu, nav(&h.ctx).lit), (0, Some(0)));
        assert!(h.app.names.jump.is_none(), "the text of Alt + F went to the jump to a name");
        h.key(Key::Escape);
        assert!(!open(&h) && nav(&h.ctx).on, "Esc: File closed, still lit");
        h.key(Key::Escape);
        assert!(!nav(&h.ctx).on, "a second Esc: out of the bar");
        h.key(Key::F10);
        assert_eq!(nav(&h.ctx), Nav { on: true, ..Nav::default() });
        h.key(Key::F10);
        assert!(!nav(&h.ctx).on);
    }

    /// Alt with a click, the wheel or another key does not touch the menus.
    #[test]
    fn alt_with_a_click_or_the_wheel_opens_nothing() {
        if own_folder("menu::keys_ui::tests::alt_with_a_click_or_the_wheel_opens_nothing") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-alt-click", &["a.png"]));
        h.frame(Vec::new());
        let at = egui::pos2(640.0, 790.0);
        for between in [
            vec![Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::ALT }, Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::ALT }],
            vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::ALT }],
            vec![Event::ModifiersChanged(Modifiers::ALT | Modifiers::CTRL), Event::ModifiersChanged(Modifiers::ALT)],
        ] {
            alt(&mut h, true);
            h.frame(between);
            alt(&mut h, false);
            assert!(!nav(&h.ctx).on && !open(&h), "Alt was part of something else");
        }
    }

    /// In a submenu too: Alt + V opens View, B its Sort by, S chooses Size, as a click on it.
    #[test]
    fn letters_choose_in_a_submenu() {
        if own_folder("menu::keys_ui::tests::letters_choose_in_a_submenu") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-sort", &["a.png", "b.png"]));
        h.app.i18n = crate::i18n::I18n::new("en");
        h.frame(Vec::new());
        alt_letter(&mut h, Key::V, "v");
        h.frame(Vec::new());
        h.key(Key::B);
        h.frame(Vec::new());
        h.key(Key::S);
        h.frame(Vec::new());
        assert_eq!(h.app.settings.sort_by, crate::settings::SortBy::Size);
        assert!(!open(&h) && !nav(&h.ctx).on, "the menus closed");
    }

    /// With the Options open (a window that asks), Alt and F10 do nothing.
    #[test]
    fn alt_does_nothing_over_a_window() {
        if own_folder("menu::keys_ui::tests::alt_does_nothing_over_a_window") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-over-window", &["a.png"]));
        h.app.options = true;
        h.frame(Vec::new());
        alt_alone(&mut h);
        h.key(Key::F10);
        assert!(!nav(&h.ctx).on && h.app.options);
    }

    /// Esc in the bar is the bar's: the files copied stay in the copy (Esc in the grid takes them out).
    #[test]
    fn esc_in_the_bar_keeps_the_copy() {
        if own_folder("menu::keys_ui::tests::esc_in_the_bar_keeps_the_copy") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-esc-copy", &["a.png", "b.png"]));
        // Alt + E: Edit in English (the language of the system otherwise).
        h.app.i18n = crate::i18n::I18n::new("en");
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 1, crate::Focus::Grid);
        h.app.act = Some(crate::actions::Act::Copy(None));
        h.frame(Vec::new());
        assert!(h.app.clip.is_some(), "a.png copied");
        alt_letter(&mut h, Key::E, "e");
        h.frame(Vec::new());
        assert!(open(&h), "Edit open");
        h.key(Key::Escape);
        h.key(Key::Escape);
        assert!(!nav(&h.ctx).on && h.app.clip.is_some(), "the copy is still there");
    }

    /// The letters, in each language: the menus of the bar and the entries of each menu (and of
    /// the submenus Sort by, Show and Metadata boxes) each have one, never the same twice.
    #[test]
    fn every_entry_has_its_own_letter() {
        if own_folder("menu::keys_ui::tests::every_entry_has_its_own_letter") {
            return;
        }
        let mut h = Harness::new(&folder("menu-keys-letters", &["a.png"]));
        for lang in ["en", "it"] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            h.frame(Vec::new());
            h.frame(Vec::new());
            for (menu, name) in MENUS[0].1.iter().map(|s| s[0]).enumerate() {
                h.key(Key::F10);
                for _ in 0..menu {
                    h.key(Key::ArrowRight);
                }
                h.key(Key::ArrowDown);
                h.frame(Vec::new());
                unique(&h, &format!("{lang}, menu {menu}"));
                in_its_menu(&h, name);
                if menu == 3 {
                    // View: its three submenus, each opened with its letter.
                    let subs = [("en", ['b', 'h', 'x']), ("it", ['d', 'r', 'q'])];
                    let (_, keys) = subs.iter().find(|s| s.0 == lang).unwrap();
                    for (c, sub) in keys.iter().zip(["sort-by", "show-menu", "menu-meta"]) {
                        let key = Key::from_name(&c.to_ascii_uppercase().to_string()).unwrap();
                        h.key(key);
                        h.frame(Vec::new());
                        assert!(nav(&h.ctx).sub.is_some(), "{lang}: {c} opened no submenu");
                        unique(&h, &format!("{lang}, submenu {c}"));
                        in_its_menu(&h, sub);
                        h.key(Key::Escape);
                    }
                }
                h.key(Key::Escape);
                h.key(Key::Escape);
                assert!(!nav(&h.ctx).on);
            }
        }
    }

    /// The open menu, `menu` in `keys::MENUS`, draws only entries of its own there and all of them
    /// but those shown now and then: so the table the letters are checked on is the menus' own.
    #[track_caller]
    fn in_its_menu(h: &Harness, menu: &str) {
        let slots = MENUS.iter().find(|m| m.0 == menu).unwrap().1;
        let texts: Vec<String> = open_texts(&h.ctx).iter().map(|t| t.strip_suffix(" *").unwrap_or(t).trim_start_matches("✔ ").to_owned()).collect();
        let of = |id: &str| ["yes", "no"].map(|cut| h.app.i18n.t_args(id, &[("cut", cut)]));
        for text in &texts {
            assert!(slots.iter().flat_map(|s| s.iter()).any(|id| of(id).contains(text)), "{menu}: {text} is not in keys::MENUS");
        }
        for slot in slots.iter().filter(|s| !NOW_AND_THEN.contains(&s[0])) {
            assert!(slot.iter().any(|id| of(id).iter().any(|t| texts.contains(t))), "{menu}: {} not drawn", slot[0]);
        }
    }

    #[track_caller]
    fn unique(h: &Harness, what: &str) {
        let letters = open_letters(&h.ctx);
        assert!(!letters.is_empty(), "{what}: no entries drawn");
        let none = crate::menu::keys::NO_LETTER.iter().map(|id| h.app.i18n.t(id)).collect::<Vec<_>>();
        for (text, letter) in open_texts(&h.ctx).iter().zip(&letters) {
            assert_eq!(letter.is_none(), none.contains(&text.trim_start_matches("✔ ").to_owned()), "{what}: the letter of {text}: {letter:?}");
        }
        let mut seen: Vec<char> = letters.iter().flatten().map(char::to_ascii_uppercase).collect();
        seen.sort_unstable();
        let n = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), n, "{what}: a letter twice: {letters:?}");
    }

    /// The same text never has two letters (the letter is found by the text), and every letter is
    /// in its text.
    #[test]
    fn a_text_has_one_letter_in_it() {
        for lang in ["en", "it"] {
            let letters = crate::i18n::I18n::new(lang).menu_letters();
            for (text, c) in &letters {
                assert!(letters.iter().all(|(t, d)| t != text || d == c), "{lang}: {text} has two letters");
                assert!(crate::menu::keys::underlined(text, *c).is_some(), "{lang}: {c} is not in {text}");
            }
        }
    }
}
