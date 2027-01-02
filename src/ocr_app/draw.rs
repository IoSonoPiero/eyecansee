//! The window of the OCR drawn (`window`): the page at the left, and at its right a card for each choice.
//! The small one has the languages and the quality only, with what is to be downloaded.

use eframe::egui;

use super::languages::Said;
use super::missing::State;
use super::window::{Answer, ID, Off, Window};
use crate::ask_look;
use crate::confirm::FollowList;
use crate::downloads::Downloads;
use crate::i18n::I18n;
use crate::ocr_langs::{Quality, names};
use crate::theme::{card_gap, titled_card};

/// What is above and under the cards: the title, the line of why or the bar, the buttons.
const AROUND: f32 = 200.0;

pub(super) fn window(ctx: &egui::Context, w: &mut Window, downloads: &Downloads, i18n: &I18n) -> Option<Answer> {
    let screen = ctx.content_rect().size();
    #[cfg(feature = "pdf")]
    let width = if w.pages.is_some() { page::width(screen.x) } else { ask_look::WIDTH };
    #[cfg(not(feature = "pdf"))]
    let width = ask_look::WIDTH;
    ask_look::modal_at(ctx, ID, width, |ui| {
        let title = if w.pdf { "ocr-win-title" } else { "ocr-copy-title" };
        ask_look::heading(ui, &i18n.t_plain(title, &[("name", crate::source::name(&w.target.path))]));
        ui.add_space(10.0);
        let room = (screen.y - AROUND).max(80.0);
        let asked = ask_look::scrolled(ui, "ocr-body", room, |ui| ui.add_enabled_ui(w.going.is_none(), |ui| body(ui, w, i18n, room)).inner);
        under(ui, w, downloads, i18n);
        buttons(ui, w, i18n).or(asked)
    })
}

/// The choices, with the page at their left when there is one.
fn body(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, room: f32) -> Option<Answer> {
    #[cfg(feature = "pdf")]
    if w.pages.is_some() {
        return page::body(ui, w, i18n, room);
    }
    let _ = room;
    let width = ui.available_width();
    // First what is to be chosen: in a low window the rest is further down.
    let asked = language_choices(ui, w, i18n, width);
    if !w.engines.is_empty() {
        card_gap(ui);
        titled_card(ui, width, &i18n.t("ocr-engines"), |ui| {
            for a in &w.engines {
                ui.horizontal_wrapped(|ui| {
                    ui.label(i18n.t(a.name));
                    to_download(ui, i18n, a.component.size);
                });
            }
        });
    }
    asked
}

/// "to download, 4 MB", beside a name.
fn to_download(ui: &mut egui::Ui, i18n: &I18n, bytes: u64) {
    ui.weak(i18n.t_args("ocr-to-download", &[("size", &crate::human::size(i18n, bytes))]));
}

/// The languages to tick, "Add languages…", and the quality.
fn language_choices(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, width: f32) -> Option<Answer> {
    let mut asked = None;
    titled_card(ui, width, &i18n.t("ocr-languages"), |ui| {
        if !w.list.ready() {
            ui.spinner();
        }
        let mut pressed = None;
        for (row, ticked, said) in w.list.shown(&w.choices) {
            ui.horizontal_wrapped(|ui| {
                let mut on = ticked;
                if ui.checkbox(&mut on, &row.name).changed() {
                    pressed = Some((row.code, on));
                }
                match said {
                    Said::Here => {}
                    Said::ToDownload(bytes) => to_download(ui, i18n, bytes),
                    Said::Coming => _ = ui.weak(i18n.t("ocr-coming")),
                }
            });
        }
        if let Some((code, on)) = pressed {
            w.failed = None;
            w.list.tick(&mut w.choices, code, on);
        }
        main_language(ui, w, i18n);
        ui.add_space(2.0);
        if ui.button(i18n.t("ocr-add")).clicked() {
            asked = Some(Answer::Add);
        }
    });
    card_gap(ui);
    titled_card(ui, width, &i18n.t("ocr-quality"), |ui| {
        ui.horizontal(|ui| {
            for (quality, name) in [(Quality::Fast, "opt-ocr-fast"), (Quality::Best, "opt-ocr-best")] {
                // Also on the one it was on already: chosen by hand, it stays.
                if ui.radio_value(&mut w.choices.quality, quality, i18n.t(name)).clicked() {
                    w.opened_with = None;
                }
            }
        });
    });
    asked
}

/// With more languages ticked, which one the engine has first: a letter that two alphabets have is its.
fn main_language(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) {
    let [main, _, ..] = w.choices.languages.as_slice() else { return };
    let (mut chosen, name) = (main.clone(), |code: &str| names::name_anywhere(i18n, code));
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(i18n.t("ocr-main-language"));
        let list = egui::ComboBox::from_id_salt("ocr-main-language").selected_text(name(main)).show_list(ui, |ui| {
            for code in &w.choices.languages {
                crate::confirm::choice(ui, &mut chosen, code.clone(), name(code));
            }
        });
        list.response.labelled_by(label.id);
    });
    w.choices.languages.sort_by_key(|code| *code != chosen);
}

/// Under the choices: the bar of the download, why it failed, or why the first button is off.
fn under(ui: &mut egui::Ui, w: &Window, downloads: &Downloads, i18n: &I18n) {
    ui.add_space(8.0);
    if let Some(going) = &w.going {
        if let State::Coming(done, total) = going.state(downloads) {
            ui.label(crate::addons_ui::progress_text(i18n, done.min(total), total));
            ui.add(egui::ProgressBar::new(done as f32 / total.max(1) as f32));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
    } else if let Some(e) = &w.failed {
        crate::error_bar::inline(ui, &crate::addons_ui::failed_text(i18n, e));
    } else if let Some(Off::Why(id)) = w.off() {
        ui.add(egui::Label::new(i18n.t(id)).wrap());
    }
}

/// "Recognize", or in the small window "Download" and "Copy the text", and Cancel.
fn buttons(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) -> Option<Answer> {
    let off = w.off();
    // On again: Enter is the first button's, not of Cancel, which took the highlight meanwhile.
    if std::mem::replace(&mut w.was_off, off.is_some()) && off.is_none() {
        crate::confirm::keyboard_off_buttons(ui.ctx());
    }
    #[cfg(feature = "pdf")]
    let pages = w.pages.is_some();
    #[cfg(not(feature = "pdf"))]
    let pages = false;
    let start = match w.to_download() {
        _ if pages => i18n.t("ocr-start"),
        0 => i18n.t("menu-copy-text"),
        bytes => i18n.t_args("ocr-download", &[("size", &crate::human::size(i18n, bytes))]),
    };
    let why = if let Some(Off::Why(id)) = &off { Some(i18n.t(id)) } else { None };
    let labels = [(start, off.is_none()), (i18n.t("delete-no"), true)];
    ask_look::buttons(ui, ID, &labels, 0, &[why]).map(|i| if i == 0 { Answer::Start } else { Answer::Cancel })
}

#[cfg(feature = "pdf")]
mod page {
    use eframe::egui::{Color32, Rect, vec2};

    use super::*;
    use crate::ocr_job::Save;

    /// The width of the choices, at the right of the page, and the room between the two.
    const CHOICES: f32 = 330.0;
    const GAP: f32 = 20.0;

    pub(super) fn width(screen: f32) -> f32 {
        (screen - 56.0).clamp(CHOICES + GAP + 200.0, CHOICES + GAP + 480.0)
    }

    pub(super) fn body(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, room: f32) -> Option<Answer> {
        let wide = ui.available_width() - CHOICES - GAP;
        let both = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.set_width(wide);
                ui.spacing_mut().item_spacing.x = 8.0;
                w.pages.iter_mut().for_each(|pages| preview(ui, pages, i18n, vec2(wide, (room - 40.0).clamp(150.0, 620.0))));
            });
            ui.add_space(GAP);
            let choices = ui.vertical(|ui| {
                ui.set_width(CHOICES);
                ui.spacing_mut().item_spacing.x = 8.0;
                let asked = language_choices(ui, w, i18n, CHOICES);
                page_choices(ui, w, i18n);
                asked
            });
            choices.inner
        });
        both.inner
    }

    /// What is done with the pages, and where the new PDF goes: for a picture always in a new file.
    fn page_choices(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) {
        let pdf = crate::decode::is_pdf(&w.target.path);
        let c = &mut w.choices;
        card_gap(ui);
        titled_card(ui, CHOICES, &i18n.t("ocr-pages"), |ui| {
            ui.checkbox(&mut c.turn, i18n.t("ocr-turn"));
            if pdf {
                ui.checkbox(&mut c.skip, i18n.t("ocr-skip"));
            }
        });
        card_gap(ui);
        titled_card(ui, CHOICES, &i18n.t("ocr-save"), |ui| {
            if pdf {
                ui.radio_value(&mut c.save, Save::Beside, i18n.t("ocr-save-beside"));
                ui.radio_value(&mut c.save, Save::Replace, i18n.t(if w.to_trash { "ocr-save-replace" } else { "ocr-save-replace-gone" }));
            } else {
                ui.label(i18n.t("ocr-save-picture"));
            }
        });
    }

    /// The page shown, and under it "‹ Page 1 / 12 ›".
    fn preview(ui: &mut egui::Ui, pages: &mut super::super::pages::Pages, i18n: &I18n, size: egui::Vec2) {
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::hover());
        let total = pages.document.as_ref().map_or(0, |d| d.pages);
        let n = i18n.t_args("frames-page", &[("n", &(pages.shown + 1).to_string()), ("total", &total.to_string())]);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &n));
        ui.painter().rect_filled(rect, 4.0, crate::theme::stage(ui.visuals()));
        match pages.pictures.get(&pages.shown) {
            Some(Ok(picture)) => {
                let (room, of) = (rect.shrink(10.0), picture.resolution_vec2());
                let on = Rect::from_center_size(room.center(), of * (room.width() / of.x).min(room.height() / of.y));
                ui.painter().image(picture.id(), on, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
            }
            Some(Err(())) => {
                let (text, font) = (i18n.t("pages-unreadable"), egui::TextStyle::Body.resolve(ui.style()));
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, font, ui.visuals().text_color());
            }
            None => egui::Spinner::new().paint_at(ui, Rect::from_center_size(rect.center(), vec2(28.0, 28.0))),
        }
        ui.add_space(4.0);
        // Its line is there while the document is read too: the window does not change height.
        let height = crate::icons::BUTTON.y;
        ui.allocate_ui_with_layout(vec2(size.x, height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_height(height);
            if total < 2 {
                return;
            }
            let mut to = None;
            let mut arrow = |ui: &mut egui::Ui, icon, name: &str, target: Option<usize>| {
                let button = crate::icons::button(ui, icon);
                let r = ui.add_enabled(target.is_some(), button).on_hover_text(i18n.t(name));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, target.is_some(), i18n.t(name)));
                to = target.filter(|_| r.clicked()).or(to);
            };
            arrow(ui, crate::icons::Line::Back, "ocr-page-previous", pages.shown.checked_sub(1));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                arrow(ui, crate::icons::Line::Forward, "ocr-page-next", Some(pages.shown + 1).filter(|n| *n < total));
                ui.add_sized(vec2(ui.available_width(), height), egui::Label::new(n).truncate());
            });
            pages.shown = to.unwrap_or(pages.shown);
        });
    }
}
