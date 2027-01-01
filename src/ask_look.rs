//! The look of the windows that ask something, and of the message windows (FD, 5/12: Fable's
//! proposal 2, "Icon and filled button", chosen by Piero). A sign at the left (the yellow triangle
//! where something can be lost, a blue question mark for the plain questions), at its right the
//! title in bold, the first paragraph in bold with the explanation under it; larger buttons at the
//! right, the one the window opens on (Enter) filled with blue, red only on the button that
//! deletes for good; one width for all. The keys are those of `confirm`: this file only draws.

use eframe::egui;

/// The width of the content, the same for every window (the window adds its margins).
pub(crate) const WIDTH: f32 = 420.0;
/// The width of the question of a new server (`Ask::wide`): its column 426 points, an SSH key's
/// fingerprint 421 (50 letters of the monospace font, 14 points).
const WIDE: f32 = 480.0;
/// The sign's side, and the room between it and the text.
const SIGN: f32 = 38.0;
const SIGN_GAP: f32 = 16.0;
/// The title's size, and the first paragraph's (the text is at the size of the program's text).
const TITLE: f32 = 17.0;
const LEAD: f32 = 14.0;
/// Inside a button, around its text; between two buttons; above the row.
const PADDING: egui::Vec2 = egui::vec2(14.0, 5.0);
const GAP: f32 = 10.0;
/// The height of the buttons, and so of their row.
pub(crate) const ROW: f32 = 28.0;
const ABOVE_ROW: f32 = 18.0;
/// The keyboard's ring: this far outside the button. Touching it, it would vanish into the blue of
/// the filled button in the light theme, where the accent and the fill are one colour.
const RING_GAP: f32 = 3.0;

/// The sign at the left of a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    /// A blue question mark: a plain question.
    Question,
    /// The yellow triangle: something can be lost, or something went wrong.
    Warning,
}

/// What a question shows: its title, its text (`**bold**`, paragraphs and lists as in the message
/// windows; the first paragraph is the question, drawn in bold), its sign, and whether its first
/// choice deletes for good (`red`).
pub(crate) struct Ask {
    pub(crate) title: String,
    pub(crate) text: String,
    pub(crate) sign: Sign,
    pub(crate) red: bool,
    /// The window's width: `WIDTH`, except where a line must not break (`wide`).
    pub(crate) width: f32,
}

impl Ask {
    /// A plain question: the blue question mark.
    pub(crate) fn question(title: String, text: String) -> Self {
        Ask { title, text, sign: Sign::Question, red: false, width: WIDTH }
    }

    /// A question where something can be lost: the yellow triangle.
    pub(crate) fn warning(title: String, text: String) -> Self {
        Ask { sign: Sign::Warning, ..Ask::question(title, text) }
    }

    /// The triangle when `warning`, the question mark otherwise.
    pub(crate) fn signed(warning: bool, title: String, text: String) -> Self {
        if warning { Ask::warning(title, text) } else { Ask::question(title, text) }
    }

    /// Its first choice deletes for good: drawn in red.
    pub(crate) fn red(self) -> Self {
        Ask { red: true, ..self }
    }

    /// The one exception to the one width: the question of a new server, whose key fingerprint is
    /// compared letter by letter and read badly broken in two (Piero, 5/12). An SSH key's
    /// (`SHA256:` and 43 letters) fits on one line; an FTPS certificate's (95 letters) cannot at
    /// any width of a window, and breaks as before.
    pub(crate) fn wide(self) -> Self {
        Ask { width: WIDE, ..self }
    }
}

/// How a button of a row is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The one the window opens on, which Enter presses: filled with blue.
    Full,
    /// The one that deletes for good: red text and edge. Never filled, also if the window opened
    /// on it.
    Red,
    Plain,
}

/// How each button of a row is drawn: `on`, which can be used; `default`, the one the window opens
/// on (the first usable from there, as `confirm::step` takes it: Delete greyed while folders are
/// read opens on Cancel); `red`, the one that deletes for good. The blue stays where the window
/// opened: the keyboard moves the ring, not the fill.
pub(crate) fn kinds(on: &[bool], default: usize, red: Option<usize>) -> Vec<Kind> {
    let full = crate::confirm::step(on, default, None, None).map(|(i, _)| i);
    (0..on.len())
        .map(|i| match () {
            _ if Some(i) == red => Kind::Red,
            _ if Some(i) == full => Kind::Full,
            _ => Kind::Plain,
        })
        .collect()
}

/// A text's first paragraph (the question, or what happened) and the rest, its explanation.
pub(crate) fn lead(text: &str) -> (&str, &str) {
    text.split_once("\n\n").unwrap_or((text, ""))
}

/// A message's first paragraph is drawn in bold only when an explanation follows it, and it is one
/// line of text, not an item of a list: a message of one sentence ("Images saved: 2.") all in bold
/// would lose the bold of its names.
pub(crate) fn message_lead(text: &str) -> bool {
    let (first, rest) = lead(text);
    !rest.trim().is_empty() && !first.contains('\n') && !first.starts_with("- ")
}

/// The modal of a window that asks or tells, `id` as `confirm` knows it, at the one width, with
/// more room inside than egui's.
pub(crate) fn modal<R>(ctx: &egui::Context, id: &str, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    modal_at(ctx, id, WIDTH, content)
}

/// `modal` at the width `width`.
pub(crate) fn modal_at<R>(ctx: &egui::Context, id: &str, width: f32, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin { left: 20, right: 20, top: 20, bottom: 16 });
    egui::Modal::new(egui::Id::unique(id))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            content(ui)
        })
        .inner
}

/// The choices `id` of a tall window, which scroll past `room` points. Given that room before they are
/// drawn: a window has the height of its last frame, and it grew to its own for some frames.
pub(crate) fn scrolled<R>(ui: &mut egui::Ui, id: &str, room: f32, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    use crate::confirm::FollowArea;
    ui.scope(|ui| {
        ui.set_max_height(room);
        egui::ScrollArea::vertical().id_salt(id).max_height(room).auto_shrink([false, true]).show_follow(ui, contents).inner
    })
    .inner
}

/// The top of a window: `sign` at the left (none: the text from the left edge), and at its right
/// the title, the text (its first paragraph in bold when `bold_lead`), then what `extra` draws (a
/// list, a check box).
pub(crate) fn top(ui: &mut egui::Ui, sign: Option<Sign>, title: &str, text: &str, bold_lead: bool, extra: &mut dyn FnMut(&mut egui::Ui)) {
    ui.horizontal_top(|ui| {
        if let Some(sign) = sign {
            draw_sign(ui, sign);
            ui.add_space(SIGN_GAP - ui.spacing().item_spacing.x);
        }
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            heading(ui, title);
            ui.add_space(8.0);
            words(ui, text, bold_lead, false);
            extra(ui);
        });
    });
}

/// The text of a window, its first paragraph in bold when `bold_lead`; `apart`: an empty line
/// between the paragraphs, as in the messages (Piero, 23/12).
pub(crate) fn words(ui: &mut egui::Ui, text: &str, bold_lead: bool, apart: bool) {
    let (first, rest) = if bold_lead { lead(text) } else { ("", text) };
    let gaps = if apart { [crate::save_dialogs::empty_line(ui); 2] } else { [4.0, 6.0] };
    if !first.is_empty() {
        let font = egui::FontId::new(LEAD, egui::FontFamily::Name(crate::BOLD.into()));
        let strong = ui.visuals().strong_text_color();
        ui.add(egui::Label::new(egui::RichText::new(crate::save_dialogs::plain(first)).font(font).color(strong)).wrap());
        if !rest.is_empty() {
            ui.add_space(gaps[0]);
        }
    }
    if !rest.is_empty() {
        crate::save_dialogs::paragraphs(ui, rest, gaps[1], false);
    }
}

/// The most of the screen's height that the lists of a summary or of a report take.
pub(crate) const LISTS: f32 = 0.55;
/// What is above and under the text of a window that tells, its title apart: the margins of
/// `modal_at`, the row of buttons, a line over it (the link of a phone that stalled), and some of
/// the screen left around the window.
const AROUND: f32 = 36.0 + ABOVE_ROW + ROW + 22.0 + 24.0;

/// `top` of a window that tells (a message, the summary of Convert…, the report of the jobs): the
/// sign, the title, and under it what `body` draws, which scrolls when the window would not fit
/// the screen, or when it takes more than `most` of its height; the title and the buttons stay
/// (FINOP: a message with two full lists left its buttons out of a small window). `text`: what it
/// says; another text, or the same in a window opened again, starts from its top. Page Down and
/// Page Up turn it (`confirm::turn_page`).
pub(crate) fn told(ui: &mut egui::Ui, sign: Option<Sign>, title: &str, text: &str, most: f32, body: &mut dyn FnMut(&mut egui::Ui)) {
    top(ui, sign, title, "", false, &mut |ui| {
        let screen = ui.ctx().content_rect().height();
        let max = (screen * most).min(screen - ui.min_rect().height() - AROUND);
        let (seen, now) = (ui.scope_id().with(("told", text)), ui.ctx().cumulative_frame_nr());
        let before = ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or(seen, now), now));
        let mut area = egui::ScrollArea::vertical().id_salt(text).max_height(max).auto_shrink([false, true]);
        if before + 1 < now {
            area = area.vertical_scroll_offset(0.0);
        }
        // The bar beside the text, seen as soon as there is more: egui's floating one is not drawn until
        // the pointer is over it, and then over the ends of the paths.
        crate::theme::solid_bars(ui, area, |ui| {
            body(ui);
            crate::confirm::follow_focus(ui);
            crate::confirm::turn_page(ui, max);
        });
    });
}

/// A window's title, at the left, large and bold.
pub(crate) fn heading(ui: &mut egui::Ui, title: &str) {
    let font = egui::FontId::new(TITLE, egui::FontFamily::Name(crate::BOLD.into()));
    let strong = ui.visuals().strong_text_color();
    ui.add(egui::Label::new(egui::RichText::new(title).font(font).color(strong)).wrap());
}

/// The sign: the warning triangle as everywhere in the program, or a question mark in a ring of
/// the accent colour.
pub(crate) fn draw_sign(ui: &mut egui::Ui, sign: Sign) {
    if sign == Sign::Warning {
        crate::theme::warning_icon(ui, SIGN);
        return;
    }
    let (rect, _) = ui.allocate_exact_size(egui::vec2(SIGN, SIGN), egui::Sense::hover());
    let accent = crate::theme::accent(ui.visuals());
    let p = ui.painter();
    p.circle_stroke(rect.center(), SIGN * 0.4, egui::Stroke::new(3.0, accent));
    let font = egui::FontId::new(SIGN * 0.55, egui::FontFamily::Name(crate::BOLD.into()));
    p.text(rect.center() + egui::vec2(0.0, 1.0), egui::Align2::CENTER_CENTER, "?", font, accent);
}

/// A button of a row, drawn as `kind` says.
fn button(ui: &egui::Ui, label: &str, kind: Kind) -> egui::Button<'static> {
    let bold = egui::FontFamily::Name(crate::BOLD.into());
    match kind {
        Kind::Full => egui::Button::new(egui::RichText::new(label).family(bold).color(egui::Color32::WHITE)).fill(crate::theme::solid(ui.visuals())),
        Kind::Red => {
            let red = crate::theme::danger(ui.visuals());
            egui::Button::new(egui::RichText::new(label).color(red)).stroke(egui::Stroke::new(1.0, red))
        }
        Kind::Plain => egui::Button::new(label.to_string()),
    }
}

/// The row of buttons of the window `id`, at the right: `labels` with whether each can be used,
/// `hints[i]` over button `i` when it is greyed out, `red` the one that deletes for good. Drawn as
/// `kinds` says; the keys as `confirm::keys` takes them, `default` highlighted when the window
/// opens. The index pressed, by the mouse or the keys.
pub(crate) fn row(ui: &mut egui::Ui, id: &str, labels: &[(String, bool)], default: usize, hints: &[Option<String>], red: Option<usize>) -> Option<usize> {
    let on: Vec<bool> = labels.iter().map(|(_, on)| *on).collect();
    let kinds = kinds(&on, default, red);
    let rows = right(ui, |ui| {
        // Drawn from the right: the last first, then back in their order for the keys.
        let mut rows: Vec<egui::Response> = labels
            .iter()
            .zip(&kinds)
            .enumerate()
            .rev()
            .map(|(i, ((l, on), kind))| {
                let r = ui.add_enabled(*on, button(ui, l, *kind).min_size(egui::vec2(0.0, ROW)));
                match hints.get(i) {
                    Some(Some(h)) => r.on_disabled_hover_text(h),
                    _ => r,
                }
            })
            .collect();
        rows.reverse();
        rows
    });
    let pressed = crate::confirm::keys(ui, id, &rows, default);
    ring(ui, &rows);
    pressed
}

/// The place of a row of buttons, under the text: `add` draws them from the right (the last one
/// first), as large and as far apart as those of `row`. Only as tall as the row: in all the room
/// left the buttons were in its middle, and a window that got shorter stayed tall (Piero, 23/12).
pub(crate) fn right<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(ABOVE_ROW - ui.spacing().item_spacing.y);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        sized(ui);
        add(ui)
    })
    .inner
}

/// The buttons of `ui` as large and as far apart as those of `row`.
pub(crate) fn sized(ui: &mut egui::Ui) {
    ui.spacing_mut().button_padding = PADDING;
    ui.spacing_mut().item_spacing.x = GAP;
}

/// The filled button of a row drawn by hand (`right`): the one the window opens on.
pub(crate) fn full_button(ui: &egui::Ui, label: String) -> egui::Button<'static> {
    button(ui, &label, Kind::Full).min_size(egui::vec2(0.0, ROW))
}

/// The button that deletes for good, of a row drawn by hand (`right`): red, never filled.
pub(crate) fn red_button(ui: &egui::Ui, label: String) -> egui::Button<'static> {
    button(ui, &label, Kind::Red).min_size(egui::vec2(0.0, ROW))
}

/// A plain button as those of `row`, for a row drawn by hand (`right`).
pub(crate) fn plain_button(label: String) -> egui::Button<'static> {
    egui::Button::new(label).min_size(egui::vec2(0.0, ROW))
}

/// `row` of a message: no red, nothing at its left but the small Copy, put there after it.
pub(crate) fn buttons(ui: &mut egui::Ui, id: &str, labels: &[(String, bool)], default: usize, hints: &[Option<String>]) -> Option<usize> {
    row(ui, id, labels, default, hints, None)
}

/// The ring around the button the keyboard is on (Tab moves it; the blue fill stays).
pub(crate) fn ring(ui: &egui::Ui, rows: &[egui::Response]) {
    let accent = crate::theme::accent(ui.visuals());
    let radius = ui.visuals().widgets.inactive.corner_radius;
    for r in rows.iter().filter(|r| r.has_focus()) {
        let radius = egui::CornerRadius::from(f32::from(radius.nw) + RING_GAP);
        ui.painter().rect_stroke(r.rect.expand(RING_GAP), radius, egui::Stroke::new(1.5, accent), egui::StrokeKind::Outside);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The filled button is the one the window opens on, also when that one is greyed out (the
    /// next usable); red only where asked, never filled; the others plain.
    #[test]
    fn which_button_is_filled_and_which_red() {
        use Kind::{Full, Plain, Red};
        // "Close EyeCanSee" | "Keep copying", opening on the second.
        assert_eq!(kinds(&[true, true], 1, None), [Plain, Full]);
        // "Move to the trash" | "Cancel", opening on the first.
        assert_eq!(kinds(&[true, true], 0, None), [Full, Plain]);
        // "Delete" (for good) | "Cancel", opening on Cancel.
        assert_eq!(kinds(&[true, true], 1, Some(0)), [Red, Full]);
        // Delete greyed while folders are read: Cancel filled, as the window opens on it.
        assert_eq!(kinds(&[false, true], 0, Some(0)), [Red, Full]);
        // "Save" greyed in Unsaved changes: Save as… filled.
        assert_eq!(kinds(&[false, true, true, true], 0, None), [Plain, Full, Plain, Plain]);
        // A red one the window opened on stays red, not filled: Enter is not invited to delete.
        assert_eq!(kinds(&[true, true], 0, Some(0)), [Red, Plain]);
    }

    /// The first paragraph is the question; a message gets it in bold only with an explanation.
    #[test]
    fn the_lead_is_the_first_paragraph() {
        assert_eq!(lead("Delete \"a.jpg\"?\n\n**Cannot be undone.**"), ("Delete \"a.jpg\"?", "**Cannot be undone.**"));
        assert_eq!(lead("Move \"a.jpg\" to the trash?"), ("Move \"a.jpg\" to the trash?", ""));
        assert!(message_lead("**host** opened with an RSA key.\n\nIt works. …"));
        assert!(!message_lead("Images saved: **2**."), "one sentence: not all in bold");
        assert!(!message_lead("One line\nand another\n\nthen more"), "a first paragraph of two lines");
        assert!(!message_lead("- an item\n\nthen more"), "a list first");
    }

    /// Each window that asks has its sign and its red (FD): the triangle where something can be
    /// lost, the question mark for the plain questions; red only on deleting for good.
    #[test]
    fn signs_of_the_questions() {
        let ask = |a: Ask| (a.sign, a.red);
        assert_eq!(ask(Ask::question(String::new(), String::new())), (Sign::Question, false));
        assert_eq!(ask(Ask::warning(String::new(), String::new())), (Sign::Warning, false));
        assert_eq!(ask(Ask::signed(true, String::new(), String::new()).red()), (Sign::Warning, true));
        assert_eq!(ask(Ask::signed(false, String::new(), String::new())), (Sign::Question, false));
    }

    use crate::audit_family_1::{Harness, folder, own_folder};

    /// The frame of the button whose label is `label`, painted in the last frame (`keep_painted`):
    /// the smallest rectangle drawn around its text.
    pub(crate) fn frame_of(h: &Harness, label: &str) -> egui::epaint::RectShape {
        // Every place `label` is painted: a title can have the words of a button (it: "Sposta nel cestino").
        let texts: Vec<egui::Rect> = h.painted.iter().filter(|(t, _)| t == label).map(|(_, r)| *r).collect();
        assert!(!texts.is_empty(), "{label:?} not painted: {:?}", h.painted);
        let frames = h.shapes.iter().filter_map(|s| if let egui::Shape::Rect(b) = s { Some(b.clone()) } else { None });
        frames.filter(|b| texts.iter().any(|t| b.rect.contains_rect(*t)) && b.rect.width() < 300.0).min_by(|a, b| a.rect.area().total_cmp(&b.rect.area())).unwrap_or_else(|| panic!("no frame around {label:?}"))
    }

    /// The warning triangle painted at the left of `title`, on its row.
    pub(crate) fn triangle_left_of(h: &Harness, title: &str) -> bool {
        let t = h.painted.iter().find(|(s, _)| s == title).map(|(_, r)| *r).unwrap_or_else(|| panic!("{title:?} not painted"));
        h.shapes.iter().any(|s| matches!(s, egui::Shape::Path(p) if p.points.len() == 3 && p.fill == egui::Color32::from_rgb(0xFF, 0xD5, 0x4F) && p.visual_bounding_rect().right() < t.left() && p.visual_bounding_rect().top() < t.bottom()))
    }

    /// FD: Delete for good (Shift + Delete) as Piero chose it: the triangle at the left of the
    /// title, Delete in red and not filled, Cancel filled with blue, at the right of Delete, the
    /// window opening on it (Enter cancels, the file stays).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn delete_for_good_red_and_opening_on_cancel() {
        if own_folder("ask_look::tests::delete_for_good_red_and_opening_on_cancel") {
            return;
        }
        let dir = folder("fd-delete", &["a.png"]);
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.ask_delete(Some(a.clone()), true);
        h.keep_painted = true;
        // Until the window has faded in: its colours whole.
        for _ in 0..30 {
            h.frame(Vec::new());
        }
        let t = |id: &str| h.app.i18n.t(id);
        let (title, delete, cancel) = (t("delete-title-permanent"), t("delete-yes"), t("delete-no"));
        assert!(triangle_left_of(&h, &title), "no triangle at the left of {title:?}");
        let v = h.ctx.global_style().visuals.clone();
        let (red, blue) = (crate::theme::danger(&v), crate::theme::solid(&v));
        let (d, c) = (frame_of(&h, &delete), frame_of(&h, &cancel));
        assert_eq!(d.stroke.color, red, "Delete's edge not red");
        assert_ne!(d.fill, blue, "Delete filled");
        assert_eq!(c.fill, blue, "Cancel not filled");
        assert!(d.rect.right() < c.rect.left(), "Delete not at the left of Cancel");
        h.key(egui::Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.delete_restore.delete_confirm.is_none(), "Enter did not answer");
        assert!(dir.join("a.png").exists(), "Enter deleted the file");
    }

    /// FD: Move to the trash (Delete), a plain question: the question mark at the left of the
    /// title, no triangle, "Move to the trash" filled with blue, nothing red.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn move_to_the_trash_a_plain_question() {
        if own_folder("ask_look::tests::move_to_the_trash_a_plain_question") {
            return;
        }
        let dir = folder("fd-trash", &["a.png"]);
        let mut h = Harness::new(&dir);
        h.app.settings.local_permanent = false;
        let a = h.app.files()[0].path.clone();
        h.app.ask_delete(Some(a), false);
        h.keep_painted = true;
        for _ in 0..30 {
            h.frame(Vec::new());
        }
        let t = |id: &str| h.app.i18n.t(id);
        let (title, trash, cancel) = (t("delete-title-trash"), t("delete-move-to-trash"), t("delete-no"));
        let at = h.painted.iter().filter(|(s, _)| *s == title).map(|(_, r)| *r).min_by(|a, b| a.top().total_cmp(&b.top())).unwrap_or_else(|| panic!("{title:?} not painted"));
        assert!(h.painted.iter().any(|(s, r)| s == "?" && r.right() < at.left()), "no question mark at the left of {title:?}");
        assert!(!triangle_left_of(&h, &title), "a triangle at the left of {title:?}");
        let v = h.ctx.global_style().visuals.clone();
        let (red, blue) = (crate::theme::danger(&v), crate::theme::solid(&v));
        let (m, c) = (frame_of(&h, &trash), frame_of(&h, &cancel));
        assert_eq!(m.fill, blue, "Move to the trash not filled");
        assert_ne!(c.fill, blue, "Cancel filled");
        assert!(m.stroke.color != red && c.stroke.color != red, "something red");
    }

    /// The texts drawn by `draw` in a bare context with the app's fonts, each with its rectangle and
    /// its number of rows; and the rectangles (frames) drawn.
    fn drawn(draw: impl Fn(&egui::Context)) -> (Vec<(String, egui::Rect, usize)>, Vec<egui::Rect>) {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
        let (mut texts, mut frames) = (Vec::new(), Vec::new());
        for _ in 0..30 {
            let mut out = ctx.run_ui(input.clone(), |ui| draw(ui.ctx()));
            out.textures_delta.clear();
            let mut flat = Vec::new();
            fn open(s: &egui::Shape, out: &mut Vec<egui::Shape>) {
                match s {
                    egui::Shape::Vec(v) => v.iter().for_each(|s| open(s, out)),
                    s => out.push(s.clone()),
                }
            }
            out.shapes.iter().for_each(|c| open(&c.shape, &mut flat));
            texts = flat.iter().filter_map(|s| if let egui::Shape::Text(t) = s { Some((t.galley.text().to_string(), t.visual_bounding_rect(), t.galley.rows.len())) } else { None }).collect();
            frames = flat.iter().filter_map(|s| if let egui::Shape::Rect(r) = s { Some(r.rect) } else { None }).collect();
        }
        (texts, frames)
    }

    /// FD: at the one width, in Italian, the widest row of buttons of a message (Picture not saved:
    /// Try again, Save as…, Open the folder, Close) stays inside the window and clear of the small
    /// Copy at its left.
    #[test]
    fn four_buttons_and_copy_fit_in_italian() {
        let i18n = crate::i18n::I18n::new("it");
        let labels: Vec<(String, bool)> = ["kept-retry", "menu-save-copy", "kept-open-folder", "notice-close"].iter().map(|id| (i18n.t(id), true)).collect();
        let head = crate::save_dialogs::Head { title: &i18n.t("kept-title"), warning: true };
        let (texts, frames) = drawn(|ctx| {
            crate::save_dialogs::message(ctx, "fd-fit", head, "x", "Copy", |ui| {
                buttons(ui, "fd-fit", &labels, 0, &[]);
            })
        });
        let window = frames.iter().copied().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
        let first = texts.iter().find(|(t, ..)| *t == labels[0].0).unwrap_or_else(|| panic!("{texts:?}")).1;
        let last = texts.iter().find(|(t, ..)| *t == labels[3].0).unwrap().1;
        let content = window.left() + 20.0;
        assert!(first.left() - PADDING.x >= content + 22.0 + 4.0, "the first button over the small Copy: {first:?}, window {window:?}");
        assert!(last.right() + PADDING.x <= window.right() - 19.0, "the last button out of the window: {last:?}, window {window:?}");
    }

    /// FD: the question of a new SSH server, wider than the others (`Ask::wide`): its key's
    /// fingerprint, compared letter by letter, on one line, in both languages.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_fingerprint_stays_on_one_line() {
        if own_folder("ask_look::tests::the_fingerprint_stays_on_one_line") {
            return;
        }
        let dir = folder("fd-host", &["a.png"]);
        for lang in ["en", "it"] {
            let mut h = Harness::new(&dir);
            h.app.i18n = crate::i18n::I18n::new(lang);
            let unknown = crate::sftp::Unknown::made_up("nas.example.com");
            let fingerprint = unknown.fingerprint();
            h.app.host_question = Some(crate::host_question::Question::Key(unknown));
            h.app.host_ask = true;
            h.keep_painted = true;
            for _ in 0..30 {
                h.frame(Vec::new());
            }
            let found = h.shapes.iter().find_map(|s| match s {
                egui::Shape::Text(t) if t.galley.text() == fingerprint => Some(t.galley.clone()),
                _ => None,
            });
            let g = found.unwrap_or_else(|| panic!("{lang}: {fingerprint} not drawn"));
            let font = g.job.sections[0].format.font_id.clone();
            let whole = h.ctx.fonts_mut(|f| f.layout_no_wrap(fingerprint.clone(), font.clone(), egui::Color32::WHITE)).size().x;
            assert_eq!(g.rows.len(), 1, "{lang}: the fingerprint {fingerprint} not on one line: wrap at {}, whole {whole}, font {font:?}", g.job.wrap.max_width);
        }
    }
}
