//! The look of the windows that ask a password (Piero, 9/12): a PDF's (`pdf_password_view`) and
//! the master password of the saved servers (`vault_page`). The title with a padlock; the name of
//! what asks it on a line of its own, in bold, cut in the middle when long; one line that says what
//! to do; the field as wide as the window, with the keyboard in it and an eye that shows what was
//! typed; under it, small and grey, how long the password lasts, or in red that it was wrong; the
//! buttons at the right, Cancel then the one that opens, filled. Margins, title, buttons and the
//! room between them as the windows that ask something (`ask_look`). This file only draws: the
//! keys are those of `confirm`, Enter opens and Esc cancels.

use eframe::egui::{self, Key};

use crate::ask_look;
use crate::icons::{self, Icon, Line};

/// What the window says, prepared before it is drawn.
pub(crate) struct Texts {
    pub(crate) title: String,
    /// The name of what asks the password: a file's, on its own line.
    pub(crate) name: Option<String>,
    pub(crate) text: String,
    /// How long the password lasts, under the field; in its place `wrong`, in red.
    pub(crate) note: String,
    pub(crate) wrong: Option<String>,
    /// What a screen reader calls the field and the eye.
    pub(crate) field: String,
    pub(crate) eye: String,
    pub(crate) open: String,
    pub(crate) cancel: String,
}

/// The field and what the window keeps of it between frames.
pub(crate) struct Field<'a> {
    pub(crate) typed: &'a mut String,
    /// The eye: what is typed shown.
    pub(crate) shown: &'a mut bool,
    /// The field takes the keyboard, asked again until it has it.
    pub(crate) focus: &'a mut bool,
    /// The password being tried: the field and Open wait.
    pub(crate) busy: bool,
}

/// What the window's buttons and keys said in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Said {
    Open,
    Cancel,
}

/// The padlock's side (`Icon::Lock`, the grid's) and the name's size.
const LOCK: f32 = 20.0;
const NAME: f32 = 14.0;
/// The line under the field, smaller than the text (egui's `small` was too small to read).
const NOTE: f32 = 12.0;
/// The height of the field's row, as a button of the row under it (`ask_look::ROW`) and a little more.
const FIELD: f32 = 30.0;

/// Draws the window `id` (as `confirm` knows it); what was chosen. `keys`: Enter or Esc for the
/// window on top (`confirm::answer`).
pub(crate) fn draw(ctx: &egui::Context, id: &str, texts: &Texts, field: Field, keys: Option<bool>) -> Option<Said> {
    let mut said = ctx.input(|i| (i.key_pressed(Key::Escape) || keys == Some(false)).then_some(Said::Cancel));
    ask_look::modal(ctx, id, |ui| {
        ui.horizontal(|ui| {
            ui.add(icons::image(ui.ctx(), Icon::Lock, LOCK));
            ask_look::heading(ui, &texts.title);
        });
        ui.add_space(12.0);
        if let Some(name) = &texts.name {
            let font = egui::FontId::new(NAME, egui::FontFamily::Name(crate::BOLD.into()));
            let width = ui.available_width();
            let fits = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font.clone(), egui::Color32::WHITE).size().x <= width;
            let shown = cut_middle(name, fits);
            ui.add(egui::Label::new(egui::RichText::new(shown).font(font.clone()).color(ui.visuals().strong_text_color())).extend()).on_hover_text(name);
            ui.add_space(4.0);
        }
        ask_look::words(ui, &texts.text, false, false);
        ui.add_space(12.0);
        password_row(ui, field.typed, field.shown, field.focus, field.busy, (&texts.field, &texts.eye), false);
        ui.add_space(4.0);
        let under = match &texts.wrong {
            Some(w) => egui::RichText::new(w).size(NOTE).color(crate::theme::danger(ui.visuals())),
            None => egui::RichText::new(&texts.note).size(NOTE).weak(),
        };
        ui.add(egui::Label::new(under).wrap());
        let ready = !field.typed.is_empty() && !field.busy;
        let enter = keys == Some(true) || ui.input(|i| i.key_pressed(Key::Enter));
        let rows = ask_look::right(ui, |ui| {
            let open = ui.add_enabled(ready, ask_look::full_button(ui, texts.open.clone()));
            let cancel = ui.add(ask_look::plain_button(texts.cancel.clone()));
            [cancel, open]
        });
        ask_look::ring(ui, &rows);
        if rows[1].clicked() || (enter && ready) {
            said = Some(Said::Open);
        }
        if rows[0].clicked() {
            said = Some(Said::Cancel);
        }
    });
    said
}

/// The field, as wide as the window, with the eye at its right; `field` and `eye`: their names for
/// a screen reader, the eye's also said on hover with `tip`. Whether what is typed has changed.
pub(crate) fn password_row(ui: &mut egui::Ui, typed: &mut String, shown: &mut bool, focus: &mut bool, busy: bool, (field, eye): (&str, &str), tip: bool) -> bool {
    let size = egui::vec2(ui.available_width(), FIELD);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let mut r = ui.add(icons::toggle(ui, *shown, Line::Eye)).accessible_name(eye);
        if tip {
            r = r.on_hover_text(eye);
        }
        if r.clicked() {
            *shown = !*shown;
        }
        let edit = egui::TextEdit::singleline(typed).password(!*shown).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0));
        let field = secret_field(ui, !busy, edit).accessible_name(field);
        // Asked again until the field has it: not in the pass that only measures a new window,
        // where the field is disabled, nor taken by the ← or → that showed a PDF (egui moves the
        // keyboard that way at the end of the frame, to a button of the toolbar under the window).
        if *focus && !ui.is_sizing_pass() {
            if field.has_focus() {
                *focus = false;
            } else {
                field.request_focus();
            }
        }
        field.changed()
    })
    .inner
}

/// The field `edit` of a password, without the undo egui keeps by the field's id until the program
/// closes (as `edit_page::typing::fresh_fields`): with it Ctrl+Z gave the password back in the same
/// window opened later, and the eye showed it. Emptied in every frame: however the window closes,
/// nothing of it is left there.
pub(crate) fn secret_field(ui: &mut egui::Ui, enabled: bool, edit: egui::TextEdit) -> egui::Response {
    let r = ui.add_enabled(enabled, edit);
    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), r.id) {
        state.clear_undoer();
        state.store(ui.ctx(), r.id);
    }
    r
}

/// `name` as it fits (`fits`), cut in the middle with "…": the start and the end of a file's name
/// say which it is (its extension at the end).
fn cut_middle(name: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(name) {
        return name.to_string();
    }
    let chars: Vec<char> = name.chars().collect();
    let cut = |keep: usize| -> String {
        let (head, tail) = (keep.div_ceil(2), keep / 2);
        chars[..head].iter().chain(['…'].iter()).chain(chars[chars.len() - tail..].iter()).collect()
    };
    // The most letters kept that fit.
    let (mut lo, mut hi) = (0, chars.len().saturating_sub(1));
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(&cut(mid)) { lo = mid } else { hi = mid - 1 }
    }
    cut(lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The windows of a PDF, of the master password and of Decrypt: a password typed and left there
    /// for a while is not given back by Ctrl+Z in the same window opened later, empty.
    #[test]
    fn ctrl_z_does_not_give_a_password_back() {
        const TYPED: &str = "made-up test password";
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        let texts = Texts { title: "T".into(), name: None, text: "t".into(), note: "n".into(), wrong: None, field: "F".into(), eye: "E".into(), open: "O".into(), cancel: "C".into() };
        let mut time = 0.0;
        for id in ["pdf-password", "unlock", "decrypt"] {
            let (mut typed, mut shown, mut focus) = (String::new(), false, true);
            let mut frame = |typed: &mut String, focus: &mut bool, events: Vec<egui::Event>| {
                time += 1.0;
                let input = egui::RawInput { time: Some(time), events, focused: true, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| _ = draw(ui.ctx(), id, &texts, Field { typed, shown: &mut shown, focus, busy: false }, None));
                out.textures_delta.clear();
            };
            (0..3).for_each(|_| frame(&mut typed, &mut focus, Vec::new()));
            frame(&mut typed, &mut focus, vec![egui::Event::Text(TYPED.into())]);
            (0..3).for_each(|_| frame(&mut typed, &mut focus, Vec::new()));
            assert_eq!(typed, TYPED, "{id}: not typed");
            (typed, focus) = (String::new(), true);
            (0..3).for_each(|_| frame(&mut typed, &mut focus, Vec::new()));
            let z = egui::Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
            frame(&mut typed, &mut focus, vec![z]);
            assert_eq!(typed, "", "{id}: the password is back");
        }
    }

    /// A long name keeps its start and its end (the extension), cut in the middle; a short one stays.
    #[test]
    fn a_long_name_is_cut_in_the_middle() {
        let ten = |s: &str| s.chars().count() <= 10;
        assert_eq!(cut_middle("short.pdf", ten), "short.pdf");
        assert_eq!(cut_middle("a-very-long-name.pdf", ten), "a-ver….pdf");
        assert_eq!(cut_middle("àèìòù-long-ùòìèà.pdf", ten), "àèìòù….pdf");
        assert_eq!(cut_middle("abc", |_| false), "…");
    }
}
