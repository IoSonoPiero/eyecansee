//! Resize: sizes kept in the settings (a name and a `batch::Size`), chosen from the right-click
//! menu of the grid and from Tools; each one works at once on the pictures chosen
//! (`App::resize_now`), Custom… opens Convert and resize. The Options tab that edits them.

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::App;
use crate::actions::Act;
use crate::batch::Size;
use crate::browser::MenuItem;
use crate::i18n::I18n;
use crate::settings::Settings;
use crate::confirm::FollowList;
use crate::confirm::FollowArea;

/// A size of Resize; the name may be empty (the menu then shows only the size).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Preset {
    pub name: String,
    pub size: Size,
}

/// The first presets, named in the language of `i18n`.
pub fn defaults(i18n: &I18n) -> Vec<Preset> {
    [("preset-small", Size::Long(1280)), ("preset-medium", Size::Long(1920)), ("preset-large", Size::Long(2560)), ("preset-half", Size::Percent(50))]
        .map(|(id, size)| Preset { name: i18n.t(id), size })
        .to_vec()
}

/// The presets of the settings; the first ones until some are changed (`None` in the file), so
/// their names follow the language.
pub fn of(s: &Settings, i18n: &I18n) -> Vec<Preset> {
    s.resize_presets.clone().unwrap_or_else(|| defaults(i18n))
}

/// The size in words, as "long side 1920 px".
pub fn describe(size: Size, i18n: &I18n) -> String {
    let (a, b) = match size {
        Size::Same => return i18n.t("batch-size-same"),
        Size::Percent(n) | Size::Long(n) | Size::Short(n) | Size::Width(n) | Size::Height(n) => (n, 0),
        Size::Fit(w, h) | Size::Crop(w, h) | Size::Stretch(w, h) => (w, h),
    };
    let key = size.label().trim_start_matches("batch-size-");
    i18n.t_args(&format!("preset-desc-{key}"), &[("a", &a.to_string()), ("b", &b.to_string())])
}

impl Preset {
    /// Its menu entry: "Medium (long side 1920 px)", or the size alone.
    pub fn label(&self, i18n: &I18n) -> String {
        let size = describe(self.size, i18n);
        match self.name.trim() {
            "" => size,
            name => format!("{name} ({size})"),
        }
    }
}

impl App {
    /// Resize's submenu: the presets, then Custom….
    pub(crate) fn resize_items(&self, path: Option<String>) -> Vec<MenuItem> {
        let presets = of(&self.settings, &self.i18n);
        let mut items: Vec<MenuItem> = presets.iter().map(|p| Some((p.label(&self.i18n), String::new(), Act::Resize(p.size, path.clone())))).collect();
        items.extend([None, Some((self.i18n.t("menu-resize-custom"), String::new(), Act::ResizeCustom(path)))]);
        items
    }
}

/// The Resize tab: one row per preset (name, kind, measures, remove), then add and the first ones
/// back. A change is kept only when the list differs from what was there.
pub fn options_ui(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.label(t("opt-resize-intro"));
    ui.add_space(6.0);
    let before = of(s, i18n);
    let mut list = before.clone();
    let mut remove = None;
    egui::ScrollArea::vertical().max_height(200.0).show_follow(ui, |ui| {
        for (i, p) in list.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut p.name).id_salt(("preset-name", i)).desired_width(130.0).hint_text(t("opt-resize-name"))).accessible_name(t("opt-resize-name"));
                kind_combo(ui, &mut p.size, i, i18n);
                crate::batch_page::size_fields(ui, &mut p.size, true, i18n);
                // The second click of a double one falls on the ✕ of the row under it, come up in its place.
                let close = ui.add(crate::icons::small(ui, crate::icons::Line::Close)).on_hover_text(t("opt-resize-remove"));
                if crate::addons_ui::on_purpose(&close, "opt-resize-remove") {
                    remove = Some(i);
                }
            });
        }
    });
    if let Some(i) = remove {
        list.remove(i);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(t("opt-resize-add")).clicked() {
            list.push(Preset { name: String::new(), size: Size::Long(1920) });
        }
        if ui.add_enabled(s.resize_presets.is_some(), egui::Button::new(t("opt-resize-reset"))).clicked() {
            s.resize_presets = None;
            list = before.clone();
        }
    });
    if list != before {
        s.resize_presets = Some(list);
    }
}

/// The kind of a preset's size; another kind starts from its first measures (`Size::KINDS`).
fn kind_combo(ui: &mut egui::Ui, size: &mut Size, i: usize, i18n: &I18n) {
    egui::ComboBox::from_id_salt(("preset-kind", i)).width(170.0).selected_text(i18n.t(size.label())).show_list(ui, |ui| {
        for kind in &Size::KINDS[1..] {
            let selected = size.same_kind(*kind);
            let r = ui.selectable_label(selected, i18n.t(kind.label()));
            crate::confirm::list_entry(ui, &r, selected);
            if r.clicked() && !selected {
                *size = *kind;
            }
        }
    })
    .response
    .accessible_name(i18n.t("batch-size"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guide (Options, Resize) names the buttons under the sizes with their words, in every
    /// language (audit 8/12 G8.6).
    #[test]
    fn guide_names_the_buttons() {
        for (code, _) in crate::i18n::languages() {
            let i18n = I18n::new(code);
            let page = crate::help::PAGES.iter().find(|p| p.0 == code && p.1 == "options").map(|p| p.2).unwrap_or_default();
            for id in ["opt-resize-add", "opt-resize-reset"] {
                let label = format!("**{}**", i18n.t(id));
                assert!(page.contains(&label), "{code}: the guide does not name {label}");
            }
        }
    }

    /// A double click on the ✕ of a size removes that one only: the one under it comes up under the pointer.
    /// A click later on removes that one too.
    #[test]
    fn a_double_click_removes_one() {
        use crate::addons_ui::tests::headless;
        let (ctx, _) = headless();
        let (i18n, mut s) = (I18n::new("en"), Settings::default());
        let button = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        ctx.enable_accesskit();
        // Where the first button is, the ✕ of the first size, and how many sizes there are.
        let mut frame = |time: f64, events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), events, time: Some(time), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| options_ui(ui, &mut s, &i18n));
            out.textures_delta.clear();
            let told = out.platform_output.accesskit_update.take().expect("no accessibility tree").nodes;
            let buttons = told.iter().filter(|(_, n)| n.role() == egui::accesskit::Role::Button).filter_map(|(_, n)| n.bounds());
            let first = buttons.min_by(|a, b| a.y0.total_cmp(&b.y0)).map(|b| egui::pos2((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0));
            (first, of(&s, &i18n).len())
        };
        frame(1.0, Vec::new());
        let at = frame(1.1, Vec::new()).0.expect("no ✕");
        frame(1.2, vec![egui::Event::PointerMoved(at)]);
        for (n, pressed) in [true, false, true, false].into_iter().enumerate() {
            frame(1.3 + n as f64 / 50.0, vec![button(at, pressed)]);
        }
        assert_eq!(frame(1.5, Vec::new()).1, 3, "a double click");
        frame(5.0, vec![button(at, true)]);
        frame(5.1, vec![button(at, false)]);
        assert_eq!(frame(5.2, Vec::new()).1, 2, "a click later");
    }

    /// Every kind is said in words in both languages, and the menu shows the name with it.
    #[test]
    fn presets_in_words() {
        for code in ["en", "it"] {
            let i18n = I18n::new(code);
            for kind in Size::KINDS {
                let words = describe(kind, &i18n);
                assert!(!words.contains("preset-desc") && !words.is_empty(), "{code}: {kind:?}");
            }
        }
        let en = I18n::new("en");
        let first = defaults(&en);
        assert_eq!(first.iter().map(|p| p.label(&en)).collect::<Vec<_>>(), ["Small (long side 1280 px)", "Medium (long side 1920 px)", "Large (long side 2560 px)", "Half (50%)"]);
        let it = I18n::new("it");
        assert_eq!(defaults(&it)[1].label(&it), "Media (lato lungo 1920 px)");
        assert_eq!(defaults(&it)[3].label(&it), "Metà (50%)");
        assert_eq!(Preset { name: " ".into(), size: Size::Crop(800, 600) }.label(&en), "exactly 800 × 600 px, cropped");
    }

    /// settings.json without presets (written before Resize): the first ones, in the language;
    /// presets changed are read back as written.
    #[test]
    fn presets_kept_in_the_settings() {
        let it = I18n::new("it");
        let old: Settings = serde_json::from_str(r#"{"thumb_cache_mb": 50}"#).unwrap();
        assert_eq!(old.resize_presets, None);
        assert_eq!(of(&old, &it), defaults(&it));
        let mine = Settings { resize_presets: Some(vec![Preset { name: "Web".into(), size: Size::Width(1200) }, Preset { name: String::new(), size: Size::Stretch(64, 64) }]), ..Settings::default() };
        let text = serde_json::to_string(&mine).unwrap();
        assert!(text.contains(r#"{"name":"Web","size":{"width":1200}}"#), "{text}");
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(of(&back, &it), mine.resize_presets.unwrap());
    }
}
