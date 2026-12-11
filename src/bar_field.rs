//! A text of a status bar that a click turns into a field to type another: the zoom's percentage
//! (#152, `zoom_bar`) and the page of a PDF (`pdf_page`). Enter gives what was typed, Esc, Tab or
//! a click elsewhere leave things as they were. The text takes as much room as the field, so what
//! stands beside it does not move when the field opens.

use eframe::egui;

/// The field open: what is typed, and whether it has just opened (focus and all selected).
#[derive(Clone, Default)]
struct Typing {
    text: String,
    new: bool,
}

/// How the text and its field are drawn.
pub(crate) struct Look<'a> {
    /// The width of the text and of the field, in points.
    pub(crate) width: f32,
    /// The most characters typed.
    pub(crate) limit: usize,
    /// What the pointer over it says, if anything.
    pub(crate) hint: Option<&'a str>,
    /// The text in a thin frame, that says it can be typed in.
    pub(crate) framed: bool,
}

/// The field of `id` is taking the keys: Esc is its.
pub(crate) fn typing(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.memory(|m| m.has_focus(id.with("edit")))
}

/// `shown`, or the field it turns into when clicked, which starts from `start` all selected: what
/// was typed, in the pass Enter ends it.
pub(crate) fn show(ui: &mut egui::Ui, id: egui::Id, shown: &str, start: &str, look: &Look) -> Option<String> {
    let hinted = |r: egui::Response| match look.hint {
        Some(hint) => r.on_hover_text(hint),
        None => r,
    };
    let Some(mut typing) = ui.data(|d| d.get_temp::<Typing>(id)) else {
        let mut text = egui::Button::new(shown).min_size(egui::vec2(look.width, 0.0));
        text = if look.framed { text.fill(egui::Color32::TRANSPARENT).stroke(egui::Stroke::new(1.0, ui.visuals().text_color().gamma_multiply(0.6))) } else { text.frame(false) };
        let r = hinted(ui.add(text).on_hover_cursor(egui::CursorIcon::Text));
        if r.clicked() {
            ui.data_mut(|d| d.insert_temp(id, Typing { text: start.to_string(), new: true }));
            ui.ctx().request_repaint();
        }
        return None;
    };
    // The field on the theme's background, its text in the theme's colour: the bar makes
    // every text white, and it was white on white in the light theme.
    let colour = ui.visuals().widgets.inactive.text_color();
    let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, escape: true, ..Default::default() };
    let edit = egui::TextEdit::singleline(&mut typing.text).id(id.with("edit")).desired_width(look.width).char_limit(look.limit).text_color(colour);
    let mut out = edit.event_filter(filter).show(ui);
    let r = hinted(out.response.response.clone());
    if std::mem::take(&mut typing.new) {
        // Just opened: the field takes the keys, its text all selected to be typed over.
        r.request_focus();
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(typing.text.chars().count()));
        out.state.cursor.set_char_range(Some(all));
        out.state.store(ui.ctx(), r.id);
        ui.data_mut(|d| d.insert_temp(id, typing));
        return None;
    }
    // Enter ends the typing (the field lets the focus go), Esc is kept by the field and taken
    // here, so that it does not also close the viewer or the editor.
    let esc = r.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    // Taken: left in the input, the viewer read it too and went back to the grid (#320).
    let enter = r.lost_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    if r.has_focus() && !esc {
        ui.data_mut(|d| d.insert_temp(id, typing));
        return None;
    }
    // Enter gives what was typed; Esc, a click elsewhere or Tab leave things as they were.
    r.surrender_focus();
    ui.data_mut(|d| d.remove::<Typing>(id));
    enter.then_some(typing.text)
}
