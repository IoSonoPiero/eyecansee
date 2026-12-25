//! Animated images and pages in the viewer (issues #121 and #122): the pictures read by
//! `frames::read` shown in turn in the open image's texture, and a small bar over the image to
//! play and pause an animation or to turn the pages. The pages of a TIFF are read a few at a time
//! (`frames::Pages`): what is seen while one is read, or cannot be, is in `page_view.rs`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Color32, Key, Modifiers};

use crate::App;
use crate::frames::Sequence;
use crate::icons::Line;

mod page_view;

pub(crate) use page_view::PageNow;
/// The page shown and the saves of a turn or of the editor.
mod saved;
#[cfg(test)]
pub(crate) use saved::tests as saved_tests;

#[derive(Default)]
pub(crate) struct State {
    /// The frames or pages of the images read for the viewer (and around it), by path.
    pub(crate) read: HashMap<String, Arc<Sequence>>,
    /// The picture shown of the open image; another image starts again from the first.
    shown: Option<Shown>,
    /// How many pages the TIFFs read have, by place and path (`Msg::Paged`): from the grid too,
    /// whose picture chosen is looked into.
    pages: HashMap<String, usize>,
    /// The frame or page the texture of a file holds (`App::full`), by path: not there, the first,
    /// as the loader gives it.
    drawn: HashMap<String, usize>,
    /// The pages (from 0) being taken out of a TIFF, by path, until it is written.
    removing: HashMap<String, Vec<usize>>,
    /// The TIFF whose pages were asked for as it came on screen (`App::pages_missing`).
    asked: Option<String>,
    /// The page to open a file on, once: the one the editor saved in it (`App::show_page_of`).
    open_on: Option<(String, usize)>,
}

/// In `State::drawn`, no page of the file as it is now: the one shown is to be drawn again.
const NONE: usize = usize::MAX;

impl State {
    /// The picture of `path` came from the loader: its first frame or page.
    pub(crate) fn first_drawn(&mut self, path: &str) {
        self.drawn.remove(path);
    }

    /// `old` of the place `base` renamed `new`: the viewer stays on its page.
    pub(crate) fn renamed(&mut self, base: &str, old: &str, new: &str) {
        if let Some(seq) = self.read.remove(old) {
            self.read.insert(new.to_string(), seq);
        }
        if let Some(at) = self.drawn.remove(old) {
            self.drawn.insert(new.to_string(), at);
        }
        if let Some(n) = self.pages.remove(&format!("{base}{old}")) {
            self.count(base, new, n);
        }
        if let Some(s) = self.shown.as_mut().filter(|s| s.path == old) {
            s.path = new.to_string();
        }
    }

    /// Another place opens, which may have the same paths: only the pages counted say of which place
    /// they are.
    pub(crate) fn place_left(&mut self) {
        *self = State { pages: std::mem::take(&mut self.pages), ..State::default() };
    }

    /// The pages `gone` are being taken out of `path` (`pages_page.rs`); `None`: they are still
    /// there, the file was not written.
    pub(crate) fn removing(&mut self, path: &str, gone: Option<Vec<usize>>) {
        match gone {
            Some(gone) => self.removing.insert(path.to_string(), gone),
            None => self.removing.remove(path),
        };
    }

    /// The pages of `path`, a TIFF with more than one, are here.
    pub(crate) fn has_pages(&self, path: &str) -> bool {
        self.read.get(path).is_some_and(|s| matches!(**s, Sequence::Pages(_)))
    }

    /// The TIFF `path` of the place `base` has `pages` pages.
    pub(crate) fn count(&mut self, base: &str, path: &str, pages: usize) {
        // One page left of several (Remove pages…, another program): a picture as any other.
        if pages < 2 {
            self.shown.take_if(|s| s.path == path);
            self.read.remove(path);
        }
        self.pages.insert(format!("{base}{path}"), pages);
    }
}

struct Shown {
    path: String,
    at: usize,
    playing: bool,
    /// When the next frame is due, in egui's time.
    next: f64,
    /// The file was written again: the same page, once its pages are read (`App::pages_reread`).
    again: bool,
}

/// What the bar was asked for.
enum Click {
    Toggle,
    Page(usize),
}

impl App {
    /// The frames or pages of the open image, and its path.
    fn sequence(&self) -> Option<(String, Arc<Sequence>)> {
        let path = &self.files().get(self.viewing?)?.path;
        Some((path.clone(), self.frames.read.get(path)?.clone()))
    }

    /// Before the open image is drawn: its frame or page of the moment in its texture, and the
    /// next frame of a playing animation asked for in time. Nothing plays once the viewer shows
    /// something else: the frames move only while this runs.
    pub(crate) fn frames_tick(&mut self, ctx: &egui::Context, current: usize) {
        let Some((path, seq)) = self.sequence() else {
            let again = self.frames.shown.as_ref().is_some_and(|s| s.again && self.viewed(&s.path));
            self.frames.shown.take_if(|_| !again);
            return;
        };
        let now = ctx.input(|i| i.time);
        // Written by another program with fewer pages: the last one, without the turn of the one that
        // was on screen. After a save (`again`) there was none.
        let last = seq.len().saturating_sub(1);
        if self.frames.shown.as_ref().is_some_and(|s| s.path == path && !s.again && s.at > last) {
            self.turn_to_page(ctx, last);
        }
        let shown = match &mut self.frames.shown {
            Some(s) if s.path == path => s,
            slot => slot.insert(Shown { at: saved::open_on(&mut self.frames.open_on, &path, seq.len()), path: path.clone(), playing: true, next: now + delay(&seq, 0), again: false }),
        };
        if std::mem::take(&mut shown.again) {
            shown.at = shown.at.min(last);
        }
        if let Sequence::Animation(frames) = &*seq
            && shown.playing
        {
            if now >= shown.next {
                shown.at = (shown.at + 1) % frames.len();
                // Late by more than a second (the window was hidden): from now, not a rush of frames.
                let from = if now - shown.next > 1.0 { now } else { shown.next };
                shown.next = from + frames[shown.at].1.as_secs_f64();
            }
            ctx.request_repaint_after(Duration::from_secs_f64((shown.next - now).max(0.0)));
        }
        let at = shown.at;
        if let Sequence::Pages(_) = &*seq {
            return self.page_tick(ctx, current, &path, &seq, at);
        }
        if self.frames.drawn.get(&path) != Some(&at)
            && let Some(Ok(tex)) = self.full.get_mut(&current)
            && let Some(image) = seq.image(at)
        {
            tex.set(ctx, image);
            self.frames.drawn.insert(path, at);
        }
    }

    /// Space plays and pauses an animation; Page Up and Page Down turn the pages, and past the
    /// last or before the first go to the next or previous file as without pages. Taken from the
    /// input, so that `viewer_keys` does not see them.
    pub(crate) fn frames_keys(&mut self, ctx: &egui::Context) {
        let Some((path, seq)) = self.sequence() else { return };
        let Some(at) = self.frames.shown.as_ref().filter(|s| s.path == path).map(|s| s.at) else { return };
        let click = ctx.input_mut(|i| match &*seq {
            Sequence::Animation(_) => i.consume_key(Modifiers::NONE, Key::Space).then_some(Click::Toggle),
            Sequence::Pages(p) if at + 1 < p.len() && i.consume_key(Modifiers::NONE, Key::PageDown) => Some(Click::Page(at + 1)),
            Sequence::Pages(_) if at > 0 && i.consume_key(Modifiers::NONE, Key::PageUp) => Some(Click::Page(at - 1)),
            _ => None,
        });
        if let Some(click) = click {
            self.frames_click(ctx, click);
        }
    }

    fn frames_click(&mut self, ctx: &egui::Context, click: Click) {
        let Some((_, seq)) = self.sequence() else { return };
        let Some(shown) = &mut self.frames.shown else { return };
        match click {
            Click::Toggle => {
                shown.playing = !shown.playing;
                shown.next = ctx.input(|i| i.time) + delay(&seq, shown.at);
            }
            Click::Page(n) => self.go_to_page(ctx, n),
        }
        ctx.request_repaint();
    }

    /// The page `n` (from 0) of the TIFF open, the last when it has fewer. With a turn not saved,
    /// first the question of what leaves an image (`save_dialogs::After`): the turn is of the page
    /// shown.
    pub(crate) fn go_to_page(&mut self, ctx: &egui::Context, n: usize) {
        if !self.hold_for_turn(crate::save_dialogs::After::Page(n)) {
            self.turn_to_page(ctx, n);
        }
    }

    /// `go_to_page`, nothing asked.
    pub(crate) fn turn_to_page(&mut self, ctx: &egui::Context, n: usize) {
        let Some((path, seq)) = self.sequence() else { return };
        let Some(shown) = self.frames.shown.as_mut().filter(|s| s.path == path) else { return };
        shown.at = n.min(seq.len().saturating_sub(1));
        // Another page may have another size: fitted again. The turn of the page left is not its
        // own (a save of it still under way, or not saved), nor the steps back of it.
        self.zoom = None;
        self.turn = Default::default();
        self.turn_steps = Default::default();
        self.held.take_if(|h| h.path == path);
        ctx.request_repaint();
    }

    /// `Msg::Paged`: the TIFF `path` just read has `pages` pages. With one, nothing more of it is to
    /// be said, though a read of the file before, with several, ended after it was written.
    pub(crate) fn on_paged(&mut self, path: &str, pages: usize) {
        self.frames.count(&self.base, path, pages);
        if pages < 2 {
            self.animated.one_picture(path);
        }
    }

    /// `Msg::Frames`: the frames or pages of `path` read. Of a file read again, written by another
    /// program: its page on screen was drawn from those of before, and stays until it is made anew.
    pub(crate) fn on_frames(&mut self, path: String, seq: Arc<Sequence>) {
        if self.frames.has_pages(&path) {
            self.hold_page(&path);
            self.frames.drawn.insert(path.clone(), NONE);
        }
        self.frames.read.insert(path, seq);
    }

    /// How many pages the TIFF `path` has, one too, once it was read or looked into, from the grid
    /// too; `None` for any other file, and for a TIFF not read yet.
    pub(crate) fn page_count(&self, path: &str) -> Option<usize> {
        self.frames.pages.get(&format!("{}{path}", self.base)).copied()
    }

    /// Whether `path` is known to be a TIFF of several pages (`page_count`).
    pub(crate) fn has_pages(&self, path: &str) -> bool {
        self.page_count(path).is_some_and(|n| n > 1)
    }

    /// The file `path` was written again, with other pages or with one changed: what was read of
    /// it goes, and the viewer stays on the page it shows, drawn from the new file once read. To
    /// call after every writing over a TIFF, before its picture is asked for again.
    pub(crate) fn pages_reread(&mut self, path: &str) {
        self.frames.read.remove(path);
        let count = self.frames.pages.remove(&format!("{}{path}", self.base));
        self.animated.forget(&self.base, path);
        self.frames.first_drawn(path);
        let gone = self.frames.removing.remove(path).unwrap_or_default();
        if let Some(shown) = self.frames.shown.as_mut().filter(|s| s.path == path) {
            shown.again = true;
            // The same page, with fewer before it; itself taken out, the one that has its place.
            shown.at -= gone.iter().filter(|n| **n < shown.at).count();
            // Or the last left: the editor may be waiting for it (`App::editor_waits`).
            if let Some(left) = count.map(|n| n.saturating_sub(gone.len())).filter(|n| *n > 0) {
                shown.at = shown.at.min(left - 1);
            }
        }
    }

    /// The bar over the bottom of the open image: play/pause and the frame of an animation, the
    /// arrows and the page of a TIFF; for one too large to play, why only the first picture shows.
    pub(crate) fn frames_bar(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        let Some((_, seq)) = self.sequence() else { return };
        let Some(shown) = &self.frames.shown else { return };
        let (at, playing) = (shown.at, shown.playing);
        let light = Color32::from_gray(225);
        let area = egui::Area::new(egui::Id::unique("frames-bar")).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(egui::pos2(rect.center().x, rect.bottom() - 12.0));
        let frame = egui::Frame::new().fill(Color32::from_black_alpha(170)).corner_radius(6.0).inner_margin(6.0);
        let i18n = &self.i18n;
        let click = area
            .show(ui.ctx(), |ui| {
                frame
                    .show(ui, |ui| {
                        crate::theme::on_dark(ui);
                        ui.horizontal(|ui| {
                            let button = |ui: &mut egui::Ui, icon, tip: &str, on: bool| ui.add_enabled(on, egui::Button::image(crate::icons::line_in(ui.ctx(), icon, 18.0, light)).fill(Color32::TRANSPARENT)).on_hover_text(i18n.t(tip)).clicked();
                            let text = |s: String| egui::RichText::new(s).color(light).monospace();
                            let place = (at + 1, seq.len());
                            match &*seq {
                                Sequence::Animation(_) => {
                                    let (icon, tip) = if playing { (Line::Pause, "video-pause") } else { (Line::Play, "video-play") };
                                    let toggle = button(ui, icon, tip, true);
                                    counter(ui, i18n, "frames-frame", place, text);
                                    toggle.then_some(Click::Toggle)
                                }
                                Sequence::Pages(p) => {
                                    let back = button(ui, Line::Back, "frames-page-prev", at > 0);
                                    counter(ui, i18n, "frames-page", place, text);
                                    let on = button(ui, Line::Forward, "frames-page-next", at + 1 < p.len());
                                    if p.cut {
                                        ui.label(egui::RichText::new(i18n.t("frames-pages-cut")).color(light));
                                    }
                                    if back { Some(Click::Page(at - 1)) } else { on.then_some(Click::Page(at + 1)) }
                                }
                                Sequence::TooLarge => {
                                    ui.label(egui::RichText::new(i18n.t("frames-too-large")).color(light));
                                    None
                                }
                            }
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        if let Some(click) = click {
            self.frames_click(ui.ctx(), click);
        }
    }

    /// The frame or page the viewer shows of `path`, when it has more than one and it is read: the
    /// frame is what File > Print… prints (#385) and Ctrl + C copies (#430), of a page `frame_at`
    /// is, read again from the file.
    pub(crate) fn frame_shown(&self, path: &str) -> Option<Arc<eframe::egui::ColorImage>> {
        self.frames.read.get(path)?.image(self.frame_at(path)?)
    }

    /// Which frame or page (from 0) the viewer shows of `path`, when it has more than one that it
    /// shows: what Save as… saves (#440). `None` for one too large, of which it shows the first.
    pub(crate) fn frame_at(&self, path: &str) -> Option<usize> {
        let at = self.viewing.and(self.frames.shown.as_ref()).filter(|s| s.path == path)?.at;
        self.frames.read.get(path).filter(|seq| at < seq.len()).map(|_| at)
    }

    /// The page (from 0) the viewer shows of `path`, a TIFF of several, or showed when it was
    /// closed on it; otherwise the first.
    pub(crate) fn page_last_shown(&self, path: &str) -> usize {
        self.frames.shown.as_ref().filter(|s| s.path == path).map_or(0, |s| s.at.min(self.page_count(path).unwrap_or(1).saturating_sub(1)))
    }

    /// The page (from 0) the viewer shows of `path`, a TIFF with more than one: File > Print…
    /// reads it from the file, with its own density (#385).
    #[cfg(feature = "print")]
    pub(crate) fn page_shown(&self, path: &str) -> Option<usize> {
        let shown = self.frames.shown.as_ref().filter(|s| s.path == path)?;
        matches!(**self.frames.read.get(path)?, Sequence::Pages(_)).then_some(shown.at)
    }

    /// "Page 2 / 5" or "Frame 3 / 20" for the status bar, when `path` is the open image.
    /// For the status bar: the text ("frames-frame" or "frames-page"), the frame or page shown
    /// (from 1) and how many there are, to draw with `counter`.
    pub(crate) fn frames_status(&self, path: &str) -> Option<(&'static str, (usize, usize))> {
        let (open, seq) = self.sequence()?;
        let shown = self.frames.shown.as_ref().filter(|s| s.path == path && open == path)?;
        let id = match &*seq {
            Sequence::Animation(_) => "frames-frame",
            Sequence::Pages(_) => "frames-page",
            Sequence::TooLarge => return None,
        };
        Some((id, (shown.at + 1, seq.len())))
    }
}

/// "Frame n / total" (the text `id`), in a place as wide as its widest value: the bar over the
/// picture and what follows in the status bar moved every time `n` gained a digit, at frame 10 of
/// 20 (Piero, 2026-11-18). The widest value: `n` with as many digits as `total`, all the widest one.
pub(crate) fn counter(ui: &mut egui::Ui, i18n: &crate::i18n::I18n, id: &str, (n, total): (usize, usize), look: impl Fn(String) -> egui::RichText) {
    let total = total.to_string();
    let text = |n: &str| look(i18n.t_args(id, &[("n", n), ("total", &total)]));
    let width = |t: egui::RichText| egui::WidgetText::from(t).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x;
    let widest = (0..=9).map(|d| width(text(&d.to_string().repeat(total.len())))).fold(0.0, f32::max);
    ui.horizontal(|ui| {
        ui.set_min_width(widest);
        ui.label(text(&n.to_string()));
    });
}

fn delay(seq: &Sequence, at: usize) -> f64 {
    match seq {
        Sequence::Animation(f) => f.get(at).map_or(0.1, |f| f.1.as_secs_f64()),
        _ => 0.0,
    }
}

#[cfg(test)]
mod app_tests;
#[cfg(test)]
mod page_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// The counter takes the same room at frame 9 and at frame 10 of 20, and at 1 and 111 of 111,
    /// in the font of the status bar and in the monospace one of the bar over the picture.
    #[test]
    fn counter_keeps_its_width() {
        let i18n = crate::i18n::I18n::detect(Some("en"));
        for mono in [false, true] {
            let look = move |s: String| if mono { egui::RichText::new(s).monospace() } else { egui::RichText::new(s) };
            let mut widths = Vec::new();
            egui::__run_test_ui(|ui| {
                for place in [(9, 20), (10, 20), (20, 20), (1, 111), (111, 111)] {
                    let r = ui.horizontal(|ui| counter(ui, &i18n, "frames-frame", place, look)).response;
                    widths.push(r.rect.width());
                }
            });
            assert_eq!(widths[0], widths[1], "9 and 10 of 20, monospace {mono}");
            assert_eq!(widths[1], widths[2], "10 and 20 of 20, monospace {mono}");
            assert_eq!(widths[3], widths[4], "1 and 111 of 111, monospace {mono}");
            assert!(widths[3] > widths[0], "three digits take more room than two");
        }
    }
}
