//! The page of a TIFF in the viewer (#439): read with those near it on a thread of its own
//! (`frames::Pages`), put in the open file's texture once it is there; meanwhile the wait, and for
//! a page that cannot be read why, in its place, the other pages going on. Never another page's
//! picture under its number.

use std::sync::Arc;

use eframe::egui;

use crate::App;
use crate::frames::{Page, Sequence};
use crate::mipmap::Picture;
use crate::view_memory;

/// What the viewer has of the page of the open TIFF it is on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PageNow {
    /// It is in the file's texture; so it is for any other file.
    Drawn,
    Waiting,
    /// Why it cannot be read.
    Broken(String),
}

impl App {
    /// `frames_tick` on a TIFF, at its page `at`: the page in the texture once it is read, and
    /// those near it asked for.
    pub(super) fn page_tick(&mut self, ctx: &egui::Context, current: usize, path: &str, seq: &Arc<Sequence>, at: usize) {
        let Sequence::Pages(pages) = &**seq else { return };
        pages.show(at);
        if pages.start() {
            let (seq, ctx) = (seq.clone(), ctx.clone());
            // The only one that holds them when the viewer let them go.
            self.rt.spawn_blocking(move || {
                if let Sequence::Pages(pages) = &*seq {
                    pages.read_near(|| Arc::strong_count(&seq) > 1, || ctx.request_repaint());
                }
            });
        }
        if self.page_drawn(current, path) != Some(at)
            && let Some(Ok(page)) = pages.get(at)
        {
            self.draw_page(ctx, current, path, &page);
            self.frames.drawn.insert(path.to_string(), at);
            // In the very picture held (`on_frames`), which is this page now.
            let now = self.full.get(&current).and_then(|p| p.as_ref().ok()).map(|t| t.id());
            self.held.take_if(|h| h.path == path && Some(h.tex.id()) == now);
        }
    }

    /// Which page the texture of the file `current` holds; `None` when it has none.
    fn page_drawn(&self, current: usize, path: &str) -> Option<usize> {
        matches!(self.full.get(&current), Some(Ok(_))).then(|| self.frames.drawn.get(path).copied().unwrap_or(0))
    }

    /// `page` in the texture of the file `current`, made for it when its first page gave none.
    fn draw_page(&mut self, ctx: &egui::Context, current: usize, path: &str, page: &Page) {
        match crate::decode::own_size(&page.image) {
            Some(size) => self.own_sizes.insert(path.to_string(), size),
            None => self.own_sizes.remove(path),
        };
        match self.full.get_mut(&current) {
            Some(Ok(tex)) => tex.set_made(ctx, page.image.clone(), page.halves.clone()),
            _ => {
                let tex = Picture::new(ctx, path, page.image.clone(), page.halves.clone());
                self.full.insert(current, Ok(tex));
            }
        }
    }

    /// What there is of the page the viewer is on, of the file `current`.
    pub(crate) fn page_now(&self, current: usize) -> PageNow {
        let open = self.files().get(current).map(|f| &f.path);
        let shown = self.frames.shown.as_ref().filter(|s| open == Some(&s.path));
        let (Some(shown), Some(Sequence::Pages(pages))) = (shown, open.and_then(|p| self.frames.read.get(p)).map(|s| &**s)) else { return PageNow::Drawn };
        match pages.get(shown.at) {
            _ if self.page_drawn(current, &shown.path) == Some(shown.at) => PageNow::Drawn,
            Some(Err(e)) => PageNow::Broken(e),
            _ => PageNow::Waiting,
        }
    }

    /// In place of a page not drawn (`now`): the wait, or why it cannot be read; one too large for
    /// the memory with Open anyway, as a picture. The wheel, the bar of the pages and the menu are
    /// as over a page.
    pub(crate) fn page_card(&mut self, ui: &mut egui::Ui, current: usize, now: &PageNow) {
        self.card_wheel(ui);
        let rect = ui.available_rect_before_wrap();
        let under = ui.allocate_rect(rect, egui::Sense::click());
        self.name_shown(&under, current, egui::Role::Image);
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.centered_and_justified(|ui| match now {
                PageNow::Broken(e) if let Some(need) = view_memory::need_of(e) => {
                    if self.too_large_card(ui, need)
                        && let Some(path) = self.files().get(current).map(|f| &f.path)
                    {
                        // Read again at the next pass (`Pages::show`).
                        view_memory::anyway(&self.base, path, true);
                        ui.ctx().request_repaint();
                    }
                }
                PageNow::Broken(e) => {
                    let n = self.frames.shown.as_ref().map_or(0, |s| s.at + 1).to_string();
                    let why = self.i18n.t_args("frames-page-broken", &[("n", &n)]);
                    let path = self.files().get(current).map(|f| f.path.clone()).unwrap_or_default();
                    if *e == crate::decode::MAGICK_MISSING || self.magick_may_help(&path, e) {
                        return self.magick_try(ui, &why);
                    }
                    ui.label(egui::RichText::new(why).size(16.0).color(egui::Color32::from_gray(220)));
                }
                _ => self.loading_view(ui, current),
            })
        });
        self.frames_bar(ui, rect);
        if under.double_clicked() {
            self.viewer_double_click(ui.ctx(), false);
        }
        let mut chosen = None;
        under.context_menu(|ui| chosen = crate::browser::context_menu(ui, self.viewer_menu(crate::viewer::full_screen(ui.ctx()))));
        if chosen.is_some() {
            self.act = chosen;
        }
    }

    /// Whether the pages of the TIFF `path`, now on screen, are to be read with it once more: a
    /// neighbour with a large file came without them (`loader::paged`), or they were let go since.
    /// Asked once each time it comes on screen.
    pub(crate) fn pages_missing(&mut self, path: &str) -> bool {
        self.frames.asked.take_if(|p| p != path);
        let missing = self.frames.asked.is_none() && self.has_pages(path) && !self.frames.read.contains_key(path);
        if missing {
            self.frames.asked = Some(path.to_string());
        }
        missing
    }

    /// Only the pages of the files near the one shown, `open`, are kept (`near`); of the others
    /// than `open` not those decoded, nor a file so large (`view_memory::ONCE`).
    pub(crate) fn keep_pages(&mut self, near: &[String], open: &str) {
        self.frames.read.retain(|path, seq| {
            let rest = |pages: &crate::frames::Pages| {
                pages.rest();
                pages.file_size() as u64 <= view_memory::ONCE
            };
            path == open || near.contains(path) && if let Sequence::Pages(p) = &**seq { rest(p) } else { true }
        });
    }
}
