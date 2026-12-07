//! PDFs in the viewer (#396): the first page comes as a picture (`Loader::load_full`), the
//! others are drawn when turned to, one at a time, in the same texture. Page Down and Page Up
//! turn them, as the pages of a TIFF (`frames_view`), and past the last or before the first go to
//! the next or previous file; a small bar over the page has the arrows and "Page 3 / 12". The
//! logic is in `pdf.rs`.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Color32, Key, Modifiers};

use crate::App;
use crate::icons::Line;
use crate::pdf::{Doc, Got, Place, Turn};

#[derive(Default)]
pub(crate) struct State {
    /// The PDFs read for the viewer (and around it), by path, with the page shown of each.
    docs: HashMap<String, (Arc<Doc>, Place)>,
}

impl State {
    /// Only those of `paths` (the viewer's neighbours): the copies of the others go.
    pub(crate) fn keep_only(&mut self, paths: &[&String]) {
        self.docs.retain(|p, _| paths.contains(&p));
    }

    pub(crate) fn clear(&mut self) {
        self.docs.clear();
    }
}

impl App {
    /// Where the PDF engine's download is (the first-start window, Options > Add-ons, the card in
    /// the viewer). Once it has ended well, the PDFs of the folder are made again, only those,
    /// and the viewer reads again the one it could not show: without the engine they were in the
    /// grid with no preview (`pdf::missing`), as `cad_engine_state` does for the CAD engine.
    fn pdf_engine_state(&mut self, ctx: &egui::Context) -> crate::cad_engine::State {
        let (state, ended) = crate::cad_engine::download_state(&mut self.downloads.pdf, ctx);
        if ended {
            log!("pdf engine downloaded: the PDFs made again");
            let pdfs = self.files().iter().filter(|f| crate::decode::is_pdf(&f.path)).map(|f| f.path.clone()).collect();
            self.on_forgotten(pdfs);
            crate::cad_engine::drop_missing(&mut self.full, &crate::pdf::missing());
        }
        state
    }

    /// From the menu bar at every frame, only while a download is there: its end.
    pub(crate) fn pdf_engine_arrived(&mut self, ctx: &egui::Context) {
        if self.downloads.pdf.is_some() {
            self.pdf_engine_state(ctx);
        }
    }

    /// In the viewer, on a PDF without the engine: the card in the CAD engine's form, with Update
    /// over an older engine (Fable, 7/12: it said "Download … once" there before).
    pub(crate) fn pdf_engine_card(&mut self, ui: &mut egui::Ui) {
        let Some(c) = crate::component::PDF else { return };
        let state = self.pdf_engine_state(ui.ctx());
        let ask = crate::component::button_id(&c, "pdf-engine-ask", "pdf-engine-ask-update");
        let button = crate::component::button_id(&c, "pdf-engine-button", "pdf-engine-update-button");
        if self.offer_card(ui, &c, &state, ["pdf-engine-title", ask, button]) {
            self.downloads.start(c, ui.ctx());
        }
    }

    /// The path of the file open in the viewer, when it is a PDF read with its pages.
    fn pdf_open(&self) -> Option<String> {
        let path = &self.files().get(self.viewing?)?.path;
        self.pdf.docs.contains_key(path).then(|| path.clone())
    }

    pub(crate) fn on_pdf(&mut self, ctx: &egui::Context, got: Got) {
        match got {
            // Read again (another time in the viewer): from the first page, which `Loaded` brings.
            Got::Doc(path, doc) => {
                self.pdf.docs.insert(path, (doc, Place::default()));
            }
            Got::Page { path, page, image } => self.pdf_page_arrived(ctx, &path, page, image),
        }
    }

    /// A page drawn: in the texture of its file when it is still the one asked last, fitted to
    /// the window, as another page of a TIFF. One that could not be drawn is said in the bar.
    fn pdf_page_arrived(&mut self, ctx: &egui::Context, path: &str, page: u32, image: Result<egui::ColorImage, String>) {
        let Some((_, place)) = self.pdf.docs.get_mut(path) else { return };
        if !place.arrived(page, image.as_ref().map(|_| ()).map_err(Clone::clone)) {
            return;
        }
        match image {
            Ok(image) => {
                let index = self.files().iter().position(|f| f.path == path);
                if let Some(Ok(tex)) = index.and_then(|i| self.full.get_mut(&i)) {
                    tex.set(ctx, Arc::new(image));
                }
                if index.is_some() && index == self.viewing {
                    self.zoom = None;
                }
            }
            Err(e) => log!("page {page} of {path:?}: {e}"),
        }
        ctx.request_repaint();
    }

    /// Turns the page of the PDF open (`down`: Page Down); false past the first or the last.
    fn pdf_turn(&mut self, down: bool) -> bool {
        let Some(path) = self.pdf_open() else { return false };
        let Some((doc, place)) = self.pdf.docs.get_mut(&path) else { return false };
        match place.turn(doc.pages, down) {
            Some(Turn::Draw(page)) => {
                let doc = doc.clone();
                if let Some(loader) = &self.loader {
                    loader.pdf_page(path, doc, page);
                }
                true
            }
            Some(Turn::Back) => true,
            None => false,
        }
    }

    /// Page Down and Page Up on a PDF of several pages: its pages, taken from the input so that
    /// `viewer_keys` does not see them, only while there is a page to go to.
    pub(crate) fn pdf_keys(&mut self, ctx: &egui::Context) {
        let Some(path) = self.pdf_open() else { return };
        let Some((doc, place)) = self.pdf.docs.get(&path) else { return };
        let (going, pages) = (place.going(), doc.pages);
        let down = ctx.input_mut(|i| match () {
            _ if going + 1 < pages && i.consume_key(Modifiers::NONE, Key::PageDown) => Some(true),
            _ if going > 0 && i.consume_key(Modifiers::NONE, Key::PageUp) => Some(false),
            _ => None,
        });
        if let Some(down) = down {
            self.pdf_turn(down);
            ctx.request_repaint();
        }
    }

    /// The page of the PDF open, for the status bar and the bar over it: the page the viewer is
    /// going to (from 1) and how many there are; none for a PDF of one page.
    pub(crate) fn pdf_status(&self, path: &str) -> Option<(&'static str, (usize, usize))> {
        let (doc, place) = self.pdf.docs.get(path).filter(|_| self.pdf_open().as_deref() == Some(path))?;
        (doc.pages > 1).then_some(("frames-page", (place.going() as usize + 1, doc.pages as usize)))
    }

    /// The bar over the bottom of the open PDF, as the one of a TIFF's pages: the arrows, the page,
    /// while it is drawn a spinner, and why a page could not be drawn.
    pub(crate) fn pdf_bar(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        let Some(path) = self.pdf_open() else { return };
        let Some((id, (n, pages))) = self.pdf_status(&path) else { return };
        let Some((_, place)) = self.pdf.docs.get(&path) else { return };
        let (drawing, failed) = (place.wanted.is_some(), place.failed.as_ref().map(|e| self.i18n.load_error(e)));
        let light = Color32::from_gray(225);
        let area = egui::Area::new(egui::Id::unique("pdf-bar")).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(egui::pos2(rect.center().x, rect.bottom() - 12.0));
        let frame = egui::Frame::new().fill(Color32::from_black_alpha(170)).corner_radius(6.0).inner_margin(6.0);
        let i18n = &self.i18n;
        let turn = area
            .show(ui.ctx(), |ui| {
                frame
                    .show(ui, |ui| {
                        crate::theme::on_dark(ui);
                        ui.horizontal(|ui| {
                            let button = |ui: &mut egui::Ui, icon, tip: &str, on: bool| ui.add_enabled(on, egui::Button::image(crate::icons::line_in(ui.ctx(), icon, 18.0, light)).fill(Color32::TRANSPARENT)).on_hover_text(i18n.t(tip)).clicked();
                            let back = button(ui, Line::Back, "frames-page-prev", n > 1);
                            crate::frames_view::counter(ui, i18n, id, (n, pages), |s| egui::RichText::new(s).color(light).monospace());
                            let on = button(ui, Line::Forward, "frames-page-next", n < pages);
                            if drawing {
                                ui.add(egui::Spinner::new().color(light));
                            }
                            if let Some(e) = &failed {
                                ui.label(egui::RichText::new(e).color(light));
                            }
                            if back { Some(false) } else { on.then_some(true) }
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        if let Some(down) = turn {
            self.pdf_turn(down);
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Key;

    use crate::App;
    use crate::audit_family_1::{Harness, folder, own_folder, own_folder_with};
    use crate::pdf::fake;

    /// Where the viewer is in `path`: the page shown, the one being drawn, whether one failed.
    fn place(a: &App, path: &str) -> Option<(u32, Option<u32>, bool)> {
        a.pdf.docs.iter().find(|(p, _)| p.ends_with(path)).map(|(_, (_, p))| (p.at, p.wanted, p.failed.is_some()))
    }

    /// #396: with the engine a PDF is in the grid with its thumbnail, and opens in the viewer on
    /// its first page; Page Down and Page Up turn its pages, a page that cannot be drawn is said,
    /// past the last page Page Down goes to the next file and Page Up comes back. Out of the
    /// slideshow, of Save as… and of the editor.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_pdf_in_the_grid_and_its_pages_in_the_viewer() {
        if own_folder_with("pdf_view::tests::a_pdf_in_the_grid_and_its_pages_in_the_viewer", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("pdf-396", &["a.png", "c.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(3, Some(2))).unwrap();
        let mut h = Harness::new(&dir);
        let names: Vec<String> = h.app.files().iter().map(|f| f.path.rsplit('/').next().unwrap().to_string()).collect();
        assert_eq!(names, ["a.png", "b.pdf", "c.png"]);
        h.until(|a| matches!(a.thumbs.get(&1), Some(Ok(_))), "the PDF's thumbnail");
        let b = h.app.files()[1].path.clone();
        assert!(!crate::slideshow::in_show(&b), "a PDF in the slideshow");
        assert_eq!(crate::selection::kind(&b), crate::selection::Kind::Document);

        h.app.activate(1);
        h.until(|a| a.zoom_of == a.viewing && place(a, "b.pdf").is_some(), "the PDF shown");
        assert_eq!(h.app.pdf_status(&b), Some(("frames-page", (1, 3))));
        assert!(h.app.save_as_off().is_some() && h.app.edit_off(None).is_some(), "Save as… or the editor on a PDF");
        assert!(h.app.turn_fits(crate::transform::Op::Cw).is_none(), "Ctrl + R on a PDF");
        assert_eq!(h.app.keys_hint(1), Some("hint-pdf"));

        h.key(Key::PageDown);
        h.until(|a| place(a, "b.pdf") == Some((1, None, false)), "page 2 drawn");
        assert_eq!(h.app.pdf_status(&b), Some(("frames-page", (2, 3))));
        h.key(Key::PageDown);
        h.until(|a| place(a, "b.pdf") == Some((2, None, true)), "page 3 said not drawn");
        h.key(Key::PageDown);
        h.until(|a| a.viewing == Some(2), "past the last page: the next file");
        h.key(Key::PageUp);
        h.until(|a| a.viewing == Some(1), "back to the PDF");
        h.key(Key::PageUp);
        h.until(|a| place(a, "b.pdf") == Some((1, None, false)), "page 2 again");
        assert_eq!(h.app.viewing, Some(1));
    }

    /// #396: without the PDF engine a PDF is in the grid all the same, with the sign and the
    /// download badge in place of its thumbnail (nothing kept in the cache), and the viewer says
    /// the engine is missing. Once the engine is downloaded (the first-start window, Options >
    /// Add-ons or the viewer's card) its thumbnail and the viewer's page are asked for again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn without_the_engine_a_pdf_with_no_preview_then_read_again() {
        if own_folder("pdf_view::tests::without_the_engine_a_pdf_with_no_preview_then_read_again") {
            return;
        }
        let Some(c) = crate::component::PDF else { return };
        let dir = folder("pdf-arrived", &["a.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(1, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 2, "the PDF in the grid without the engine");
        h.until(|a| matches!(a.thumbs.get(&1), Some(Err(e)) if crate::pdf::is_missing(e)), "the PDF with no preview");
        let b = h.app.files()[1].clone();
        assert!(crate::thumbcache::load(&h.app.base, &b).is_none(), "a thumbnail cached without the engine");
        h.app.activate(1);
        h.until(|a| matches!(a.full.get(&1), Some(Err(e)) if crate::pdf::is_missing(e)), "the viewer: the engine missing");
        assert_eq!(h.app.i18n.load_error(&crate::pdf::missing()), h.app.i18n.t("pdf-engine-missing"));
        assert_eq!(h.app.viewer_error(), None, "said in the bar as well as in the card");

        crate::component::pretend_installed(&c);
        let download = crate::component::Download::default();
        *download.result.lock().unwrap() = Some(Ok(()));
        h.app.downloads.pdf = Some(std::sync::Arc::new(download));
        h.frame(Vec::new());
        assert!(h.app.downloads.pdf.is_none(), "the ended download forgotten");
        // The stand-in file is not a working engine: another error, no longer "missing".
        h.until(|a| a.full.get(&1).is_some_and(|r| !matches!(r, Err(e) if crate::pdf::is_missing(e))), "the viewer's page asked for again");
        h.app.close_viewer();
        h.until(|a| a.thumbs.get(&1).is_some_and(|r| !matches!(r, Err(e) if crate::pdf::is_missing(e))), "the thumbnail asked for again");
        assert_eq!(h.app.files().len(), 2);
    }
}
