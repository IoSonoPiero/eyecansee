//! PDFs in the viewer (#396): their pages one under the other (PDF35, `pdf_column_view`, logic in
//! `pdf_column`); here what the viewer keeps of each PDF, the pages the loader brings, the keys,
//! the page for the status bar (drawn by `pdf_page`, with its arrows and its field) and the PDF
//! engine's card. The engine is in `pdf.rs` and `pdf_engine.rs`.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use eframe::egui::{self, Key, Modifiers};

use crate::App;
use crate::pdf::{Doc, Got};
use crate::pdf_column::{Column, Move, Place};

#[derive(Default)]
pub(crate) struct State {
    /// The PDFs read for the viewer (and around it), by path.
    pub(crate) docs: HashMap<String, Open>,
    /// Where the viewer was in each PDF seen, by path: kept while EyeCanSee stays open, nothing
    /// on disk (choice 11); not dropped with the PDFs (`clear`, `keep_only`).
    pub(crate) places: HashMap<String, Place>,
    /// Ctrl+F's search (`pdf_find`, #425).
    pub(crate) find: crate::pdf_find::Find,
    /// The layers panel is open (PDF38), on the PDFs that have layers.
    pub(crate) layers_panel: bool,
    /// The layers chosen in the panel, by folder address and path, as the passwords (V15.1, audit
    /// 15/12: two servers or phones with a PDF at the same path): kept while EyeCanSee stays open,
    /// also when the PDF is read again (`Got::Layers`); nothing on disk.
    pub(crate) layers_chosen: HashMap<crate::pdf_password::Place, crate::pdf_layers::Layers>,
    /// The PDFs whose layers kept the engine past its time (S15.5, audit 15/12: a file made on
    /// purpose can, 20 s each time): not asked again while EyeCanSee stays open, shown without them.
    pub(crate) layers_too_slow: std::collections::HashSet<crate::pdf_password::Place>,
    /// The window that asks the password of the PDF shown (`pdf_password_view`, PDFPW).
    pub(crate) password: Option<crate::pdf_password_view::Ask>,
    /// The PDF shown whose password was not given (Cancel): not asked again while it is shown.
    pub(crate) password_declined: Option<String>,
}

impl State {
    /// Only those of `paths` (the file shown, then the viewer's neighbours): the copies of the others go. The pages
    /// drawn of the neighbours go too, whatever file is shown (audit 30/12 E.25): only the PDF on
    /// screen keeps its pages, and its thumbnails (PDF36).
    pub(crate) fn keep_only(&mut self, paths: &[&String]) {
        self.docs.retain(|p, _| paths.contains(&p));
        for (p, open) in self.docs.iter_mut().filter(|(p, _)| paths.first() != Some(p)) {
            // One read ahead, not shown yet, has only what was asked for it.
            if open.pages.values().any(|d| d.picture.is_some() || d.small.is_some()) {
                log!("pdf: the pages of {p:?} let go");
                open.pages.clear();
            }
            open.strip.let_go();
        }
    }

    pub(crate) fn clear(&mut self) {
        self.docs.clear();
    }

    /// The item at `path` is there no more, or is another one: a PDF there, or in it if a folder, opens
    /// as any other, not where the viewer was in the old one (PDFZOOM).
    pub(crate) fn forget_place(&mut self, path: &str) {
        self.places.retain(|p, _| p != path && !(path.ends_with('/') && p.starts_with(path)));
    }

    /// `forget_place` of what a paste `made`, maybe in place of others; one `stopped` in a folder does
    /// not say which files it had replaced there.
    pub(crate) fn pasted(&mut self, made: &[String], stopped: Option<&str>) {
        made.iter().map(String::as_str).chain(stopped).for_each(|p| self.forget_place(p));
    }
}

/// A PDF read for the viewer: its file and pages, the pages drawn and what the column asks.
pub(crate) struct Open {
    pub(crate) doc: Arc<Doc>,
    pub(crate) column: Column,
    pub(crate) pages: HashMap<usize, Drawn>,
    /// The page asked of the engine and not come yet, with its side: one at a time, as the engine
    /// answers one request at a time and one waiting cannot be taken back.
    pub(crate) asking: Option<(usize, u32)>,
    /// The keys and the status bar's arrows and field, for the next pass of the column.
    pub(crate) moves: Vec<Move>,
    /// The page shown in the last pass (`Place::shown`), for the number.
    pub(crate) shown: usize,
    /// A page on screen still being drawn in the last pass: the status bar's spinner.
    pub(crate) drawing: bool,
    /// When the zoom last changed (egui's time): the pages are drawn again sharp once it stops.
    pub(crate) zoomed: f64,
    /// The pages on screen in the last pass with where they were drawn, top first: for the
    /// pointer over the text and what is painted over the pages (#425).
    pub(crate) on_screen: Vec<(usize, egui::Rect)>,
    /// The text of the pages and the requests about it (#425).
    pub(crate) text: crate::pdf_text::Texts,
    /// The text selected (`pdf_select`, #425).
    pub(crate) select: crate::pdf_select::Selection,
    /// The strip of page thumbnails at the left (`pdf_strip_view`, PDF36).
    pub(crate) strip: crate::pdf_strip_view::Strip,
    /// Its layers as chosen (PDF38): `None` for a PDF without, or not asked yet (`layers_asked`).
    pub(crate) layers: Option<crate::pdf_layers::Known>,
    pub(crate) layers_asked: bool,
}

/// A page of the column: drawn, still being drawn, or not drawn.
#[derive(Default)]
pub(crate) struct Drawn {
    pub(crate) picture: Option<crate::mipmap::Picture>,
    /// The long side asked for, in pixels (`pdf_column::next_ask`).
    pub(crate) asked: u32,
    pub(crate) failed: Option<String>,
    /// What its picture and its copies take in memory.
    pub(crate) bytes: usize,
    /// A small copy of the page as last drawn (`pdf_column::small_copy`), kept with its own memory
    /// (`SMALL_MEMORY`) when the picture goes: shown, blurred, until the page is drawn again.
    pub(crate) small: Option<egui::TextureHandle>,
    pub(crate) small_bytes: usize,
}

impl Drawn {
    /// Asked of the engine, or said it could not be drawn: not to ask for again.
    pub(crate) fn is_asked(&self) -> bool {
        self.asked > 0 || self.failed.is_some()
    }

    /// To be drawn again (other layers, `Open::layers_changed`): asked for again, its picture shown
    /// until the new one replaces it.
    pub(crate) fn redraw(&mut self) {
        (self.asked, self.failed) = (0, None);
    }

    /// The picture let go (past `MEMORY` or far): the small copy stays, the page will be asked again.
    pub(crate) fn let_go(&mut self) {
        (self.picture, self.asked, self.bytes) = (None, 0, 0);
    }
}

impl Open {
    fn new(doc: Arc<Doc>) -> Self {
        let column = Column::new(doc.sizes.clone(), doc.guessed.clone());
        // The first page is the viewer's picture of the file (`Loader::load_full`), as large.
        let first = Drawn { asked: crate::pdf::PAGE_SIDE, ..Drawn::default() };
        Open {
            doc,
            column,
            pages: HashMap::from([(0, first)]),
            asking: None,
            moves: Vec::new(),
            shown: 0,
            drawing: false,
            zoomed: f64::NEG_INFINITY,
            on_screen: Vec::new(),
            text: Default::default(),
            select: Default::default(),
            strip: Default::default(),
            layers: None,
            layers_asked: false,
        }
    }

    /// Other layers hidden (PDF38): its pages and the strip's thumbnails drawn again, those drawn
    /// staying on screen until the new ones come (P70: no flash, as the CAD drawings).
    pub(crate) fn layers_changed(&mut self) {
        self.pages.values_mut().for_each(Drawn::redraw);
        self.asking = None;
        self.strip.redraw();
    }

    /// The layers to hide when its pages are drawn: `None` while none was changed (PDF38).
    pub(crate) fn hidden(&self) -> Option<Vec<u32>> {
        match &self.layers {
            Some(crate::pdf_layers::Known::Some(l)) => l.hidden(),
            _ => None,
        }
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

    /// In the menu bar, as the CAD engine's (Piero, 12/12): the red button while the open folder
    /// has PDFs and the engine is missing. The end of a download is seen here, at every frame, also
    /// when nothing on screen asks for the engine any more.
    pub(crate) fn pdf_engine_bar(&mut self, ui: &mut egui::Ui) {
        let Some(c) = crate::component::PDF else { return };
        if self.downloads.pdf.is_some() {
            self.pdf_engine_state(ui.ctx());
        }
        let pdfs = self.listings.get(&self.dir).and_then(|l| l.as_ref().ok()).is_some_and(|l| l.kinds().pdfs > 0);
        if !pdfs || crate::pdf::engine_there() {
            return;
        }
        let state = self.pdf_engine_state(ui.ctx());
        let ask = crate::component::button_id(&c, "pdf-engine-ask", "pdf-engine-ask-update");
        let button = crate::component::button_id(&c, "pdf-engine-button", "pdf-engine-update-button");
        if self.offer_bar(ui, &c, state, ask, button) {
            self.downloads.start(c, ui.ctx());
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
    pub(crate) fn pdf_open(&self) -> Option<String> {
        let path = &self.files().get(self.viewing?)?.path;
        self.pdf.docs.contains_key(path).then(|| path.clone())
    }

    pub(crate) fn on_pdf(&mut self, ctx: &egui::Context, got: Got) {
        match got {
            // Read again (another time in the viewer): its place is kept apart (`places`); what
            // was looked for in it with Ctrl+F looked for again (D4).
            Got::Doc(path, doc) => {
                self.pdf.find.read_again(&path, doc.pages);
                self.pdf.docs.insert(path, Open::new(doc));
            }
            // Drawn with other layers than those chosen now (PDF38): not kept.
            Got::Page { path, from, page, side, hidden, image } => {
                if self.pdf_from(&path, &from).is_some_and(|o| o.hidden() == hidden) {
                    self.pdf_page_arrived(ctx, &path, page as usize, side, image);
                }
            }
            Got::Layers { path, from, known } => {
                if self.pdf_from(&path, &from).is_none() {
                    return;
                }
                let known = known.unwrap_or_else(|e| {
                    log!("pdf: the layers of {path:?} not read: {e}");
                    if e.starts_with("pdf-error-timeout\u{1}") {
                        self.pdf.layers_too_slow.insert((self.base.clone(), path.clone()));
                    }
                    None
                });
                // As chosen before, when the file still has the same layers.
                let known = match known {
                    Some(crate::pdf_layers::Known::Some(l)) => Some(crate::pdf_layers::Known::Some(crate::pdf_layers::as_chosen(l, self.pdf.layers_chosen.get(&(self.base.clone(), path.clone()))))),
                    k => k,
                };
                if let Some(open) = self.pdf.docs.get_mut(&path) {
                    open.layers = known;
                    // The pages drawn before the layers came, with the file's.
                    if open.hidden().is_some() {
                        open.layers_changed();
                    }
                }
            }
            Got::Thumb { path, from, page, hidden, image } => {
                if self.pdf_from(&path, &from).is_some_and(|o| o.hidden() == hidden) {
                    self.pdf_thumb_arrived(ctx, &path, page as usize, image);
                }
            }
            Got::Text { path, from, ask, answer } => {
                if self.pdf_from(&path, &from).is_some() {
                    self.pdf_text_arrived(&path, &ask, answer);
                }
            }
        }
    }

    /// The PDF open at `path`, when it is the one `from` which an answer of the engine comes (D3,
    /// 16/12): not one read again since, whose pages may be others.
    fn pdf_from(&self, path: &str, from: &Weak<Doc>) -> Option<&Open> {
        self.pdf.docs.get(path).filter(|o| std::ptr::eq(Arc::as_ptr(&o.doc), from.as_ptr()))
    }

    /// The answer about the text of the PDF at `path` (#425): the characters of a page kept, an
    /// older engine taken note of; then to selecting and to finding, each takes what it asked.
    fn pdf_text_arrived(&mut self, path: &str, ask: &crate::pdf_text::TextAsk, answer: Result<crate::pdf_text::TextAnswer, String>) {
        let Some(open) = self.pdf.docs.get_mut(path) else { return };
        match &answer {
            Ok(a) => {
                let shown: Vec<u32> = open.on_screen.iter().map(|(p, _)| *p as u32).collect();
                open.text.arrived(ask, a, &shown);
            }
            Err(e) => {
                log!("pdf: {ask:?} of {path:?} not answered: {e}");
                open.text.not_answered(ask);
            }
        }
        self.pdf_select_got(path, ask, &answer);
        self.pdf_find_got(path, ask, &answer);
    }

    /// A page drawn for the column, or why it could not be: kept for its place in the column.
    fn pdf_page_arrived(&mut self, ctx: &egui::Context, path: &str, page: usize, side: u32, image: Result<crate::mipmap::Halved, String>) {
        let Some(open) = self.pdf.docs.get_mut(path) else { return };
        if open.asking == Some((page, side)) {
            open.asking = None;
        }
        let drawn = open.pages.entry(page).or_default();
        drawn.asked = drawn.asked.max(side);
        match image {
            Ok(h) => {
                let [w, ht] = h.image.resolution();
                if open.column.drawn(page, [w as u32, ht as u32]) {
                    open.strip.sizes_changed();
                }
                drawn.bytes = (w * ht * 4) + h.halves.iter().map(|c| c.resolution()[0] * c.resolution()[1] * 4).sum::<usize>();
                let picture = crate::mipmap::Picture::halved(ctx, "pdf page", h);
                let copies: Vec<&egui::TextureHandle> = picture.copies().collect();
                let small = copies[crate::pdf_column::small_copy(&copies.iter().map(|t| t.resolution()).collect::<Vec<_>>())].clone();
                drawn.small_bytes = small.resolution()[0] * small.resolution()[1] * 4;
                drawn.small = Some(small);
                drawn.picture = Some(picture);
                drawn.failed = None;
            }
            Err(e) => {
                log!("page {page} of {path:?}: {e}");
                drawn.failed = Some(e);
            }
        }
        ctx.request_repaint();
    }

    /// The keys of the column on the PDF open (choices 5, 6, 7), taken from the input so that
    /// `viewer_keys` does not see them: Page Down and Page Up, also past the last and the first
    /// page (choice 1); Home and End without Ctrl (with it, the first and the last file); Up and
    /// Down. Left, right, Space and Backspace stay to the files (choice 8). F9: the strip of the
    /// thumbnails shown and hidden (PDF36), not at full screen, where nothing would show it.
    pub(crate) fn pdf_keys(&mut self, ctx: &egui::Context) {
        if self.pdf_open().is_none() {
            return;
        }
        // Ctrl+F, and Ctrl+A on the text (#425); Ctrl+L the layers (PDF38).
        self.pdf_find_keys(ctx);
        self.pdf_layers_keys(ctx);
        self.pdf_select_keys(ctx);
        if self.pdf_strip_offered() && !crate::viewer::bare(ctx) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F9)) {
            self.pdf_strip_toggle(ctx);
        }
        let keys = [(Key::PageDown, Move::Page(1)), (Key::PageUp, Move::Page(-1)), (Key::Home, Move::First), (Key::End, Move::Last), (Key::ArrowDown, Move::Arrow(1)), (Key::ArrowUp, Move::Arrow(-1))];
        let moves: Vec<Move> = ctx.input_mut(|i| keys.iter().flat_map(|&(key, mv)| std::iter::repeat_n(mv, i.count_and_consume_key(Modifiers::NONE, key))).collect());
        self.pdf_move(ctx, moves);
    }

    /// The View menu's entries of a PDF: its first and last page (`Act::Page`, PDF35), its strip
    /// of thumbnails (`Act::PdfStrip`, PDF36). And "Edit pages…" of the menus (`Act::PdfPages`).
    pub(crate) fn pdf_act(&mut self, ctx: &egui::Context, act: crate::actions::Act) {
        match act {
            crate::actions::Act::Page(mv) => self.pdf_move(ctx, vec![mv]),
            crate::actions::Act::PdfStrip => self.pdf_strip_toggle(ctx),
            crate::actions::Act::PdfPages(path) => self.open_pdf_pages(ctx, path),
            crate::actions::Act::PdfSelectAll => {
                self.pdf_select_all();
                crate::pdf_select_view::keys_to_the_page(ctx);
            }
            _ => {}
        }
    }

    /// `moves` for the next pass of the column of the PDF open: from its keys (`pdf_keys`), from
    /// the View menu's first and last page (`Act::Page`) and from the status bar (`pdf_page`).
    pub(crate) fn pdf_move(&mut self, ctx: &egui::Context, moves: Vec<Move>) {
        let Some(path) = self.pdf_open() else { return };
        if let Some(open) = self.pdf.docs.get_mut(&path).filter(|_| !moves.is_empty()) {
            open.moves.extend(moves);
            ctx.request_repaint();
        }
    }

    /// The page of the PDF open, for the status bar (`pdf_page`): the page shown (from 1, choice 4)
    /// and how many there are, also of a PDF of one page (D325); none until it is read.
    pub(crate) fn pdf_status(&self, path: &str) -> Option<(&'static str, (usize, usize))> {
        let open = self.pdf.docs.get(path).filter(|_| self.pdf_open().as_deref() == Some(path))?;
        Some(("frames-page", (open.shown + 1, open.doc.pages as usize)))
    }

    /// The size of the page shown (the one of the number) of the PDF at `path` open in the viewer,
    /// in millimetres: the status bar's, in place of the pixels its first page was drawn at.
    pub(crate) fn pdf_page_mm(&self, path: &str) -> Option<[u32; 2]> {
        let open = self.pdf.docs.get(path).filter(|_| self.pdf_open().as_deref() == Some(path))?;
        open.column.page_mm(open.shown)
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Key, Modifiers};

    use crate::App;
    use crate::audit_family_1::{Harness, folder, own_folder, own_folder_with};
    use crate::pdf::fake;
    use crate::pdf_column::Move;

    /// P70 (PDF38): other layers chosen keep the pages and the strip's thumbnails on screen until
    /// those with the new layers come, as the CAD drawings since 476331ae (no flash); they are
    /// asked for again.
    #[test]
    fn other_layers_keep_what_is_drawn_until_it_is_drawn_again() {
        let ctx = egui::Context::default();
        let file = std::sync::Arc::new(crate::pdf::OnDisk::local("p70.pdf".into()));
        let doc = crate::pdf::Doc { file, pages: 2, sizes: vec![[300.0, 400.0]; 2], guessed: vec![false; 2], print: true };
        let mut open = super::Open::new(std::sync::Arc::new(doc));
        let img = || egui::ColorImage::new([4, 4], vec![egui::Color32::RED; 16]);
        let page = open.pages.entry(1).or_default();
        page.picture = Some(crate::mipmap::Picture::halved(&ctx, "page", crate::mipmap::Halved::of(img())));
        page.asked = 800;
        open.strip.thumbs.entry(1).or_default().picture = Some(ctx.load_texture("thumb", img(), Default::default()));
        open.layers_changed();
        let page = open.pages.get(&1);
        assert!(page.is_some_and(|d| d.picture.is_some()), "the page let go before the new one came");
        assert!(page.is_some_and(|d| !d.is_asked()), "the page not asked for again");
        assert!(open.strip.thumbs.get(&1).is_some_and(|t| t.picture.is_some()), "the thumbnail let go before the new one came");
        assert!(open.strip.wants(1), "the thumbnail not asked for again");
    }

    /// The PDF open in the viewer ending in `name`: the page shown (from 1) and the place kept.
    fn at(a: &App, name: &str) -> Option<(usize, crate::pdf_column::Place)> {
        let (path, open) = a.pdf.docs.iter().find(|(p, _)| p.ends_with(name))?;
        Some((open.shown + 1, a.pdf.places.get(path).copied().unwrap_or_default()))
    }

    /// The View menu's entries of the first and the last (`first_last_items`).
    fn first_last(a: &App) -> Vec<&'static str> {
        a.first_last_items().into_iter().map(|e| e.0).collect()
    }

    /// On the PDF `b` (fake pages of 300 × 400 points, on its first page, the second drawn): the
    /// second has its small copy (Piero, 7/12); the status bar says the page's size in millimetres, not the pixels its first page was drawn at; the View menu has
    /// its first and last page, which go there as End and Home, then the first and last file.
    fn status_and_view_menu(h: &mut Harness, b: &str) {
        assert!(h.app.pdf.docs[b].pages[&1].small.is_some(), "page 2 drawn without its small copy");
        assert_eq!(h.app.pdf_page_mm(b), Some([106, 141]));
        assert_eq!(first_last(&h.app), ["menu-first-page", "menu-last-page", "menu-first-file", "menu-last-file"], "View on a PDF");
        for (mv, page) in [(Move::Last, 3), (Move::First, 1)] {
            let ctx = h.ctx.clone();
            h.app.run(&ctx, crate::actions::Act::Page(mv));
            h.frame(Vec::new());
            assert_eq!(h.app.pdf_status(b), Some(("frames-page", (page, 3))), "View > {mv:?}");
            assert_eq!(h.app.viewing, Some(1), "View > {mv:?} went to another file");
        }
    }

    /// On the PDF `b.pdf`: Ctrl with +, - and 0 zooms the pages, and leaves the size of the interface as it was.
    fn ctrl_plus_zooms_the_pages(h: &mut Harness) {
        let mut shown = vec![h.app.zoom_shown];
        for key in [Key::Plus, Key::Plus, Key::Minus, Key::Num0] {
            h.key_with(key, Modifiers::COMMAND);
            (0..2).for_each(|_| h.frame(Vec::new()));
            assert_eq!(h.ctx.zoom_factor(), 1.0, "Ctrl and {key:?}: the size of the interface");
            shown.push(h.app.zoom_shown);
        }
        assert!(shown[1] > shown[0] && shown[2] > shown[1] && shown[3] < shown[2] && shown[4] == shown[0], "{shown:?}");
        assert_eq!(at(&h.app, "b.pdf").unwrap().1.zoom, None, "Ctrl and 0");
    }

    fn wheel(h: &mut Harness, y: f32, modifiers: Modifiers) {
        let over = egui::Event::PointerMoved(egui::pos2(500.0, 400.0));
        h.frame(vec![over.clone()]);
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, y), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers };
        h.frame(vec![over, wheel]);
    }

    /// #396, PDF35: with the engine a PDF is in the grid with its thumbnail and opens in the viewer
    /// with its pages one under the other: Page Down and Page Up go from page to page and stop at
    /// the ends (choices 1 and 5), Home and End go to the first and the last page, with Ctrl to
    /// the first and the last file (choice 6); the arrows up and down scroll a little, left and
    /// right and Space go to the files (choices 7 and 8); the wheel scrolls also when it is set to
    /// change image, Ctrl and the wheel zoom (choice 9); a page that cannot be drawn is said; back
    /// on the PDF, the viewer is where it was (choice 11). Out of the slideshow, of Save as… and of
    /// the editor.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_pdf_in_the_grid_and_its_pages_in_the_viewer() {
        if own_folder_with("pdf_view::tests::a_pdf_in_the_grid_and_its_pages_in_the_viewer", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("pdf-396", &["a.png", "c.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(3, Some(2))).unwrap();
        let mut h = Harness::new(&dir);
        h.app.settings.wheel_zoom = false;
        let names: Vec<String> = h.app.files().iter().map(|f| f.path.rsplit('/').next().unwrap().to_string()).collect();
        assert_eq!(names, ["a.png", "b.pdf", "c.png"]);
        h.until(|a| matches!(a.thumbs.get(&1), Some(Ok(_))), "the PDF's thumbnail");
        let b = h.app.files()[1].path.clone();
        assert!(!crate::slideshow::in_show(&b), "a PDF in the slideshow");
        assert_eq!(crate::selection::kind(&b), crate::selection::Kind::Document);
        assert_eq!(first_last(&h.app), ["menu-first", "menu-last"], "View in the grid");

        h.app.activate(1);
        h.until(|a| a.zoom_of == a.viewing && at(a, "b.pdf").is_some(), "the PDF shown");
        assert_eq!(h.app.pdf_status(&b), Some(("frames-page", (1, 3))));
        assert!(h.app.save_as_off().is_some() && h.app.edit_off(None).is_some(), "Save as… or the editor on a PDF");
        assert!(h.app.turn_fits(crate::transform::Op::Cw).is_none(), "Ctrl + R on a PDF");
        assert_eq!(h.app.keys_hint(1), Some("hint-pdf"));
        assert!(h.app.zoom_shown > 1.0, "a whole page of 300 × 400 points in the window: {}", h.app.zoom_shown);
        h.until(|a| a.pdf.docs[&b].pages.get(&1).is_some_and(|d| d.picture.is_some()), "page 2 drawn, on screen");
        status_and_view_menu(&mut h, &b);

        for (key, page) in [(Key::PageDown, 2), (Key::PageDown, 3), (Key::PageDown, 3), (Key::PageUp, 2), (Key::End, 3), (Key::Home, 1), (Key::PageDown, 2)] {
            h.key(key);
            h.frame(Vec::new());
            assert_eq!(h.app.pdf_status(&b), Some(("frames-page", (page, 3))), "after {key:?}");
            assert_eq!(h.app.viewing, Some(1), "{key:?} on a PDF goes to another file");
        }
        h.until(|a| a.pdf.docs[&b].pages.get(&2).is_some_and(|d| d.failed.is_some()), "page 3 said not drawn");

        // The window's top in the column, at the zoom it opens at (the fake pages: 300 × 400 points).
        let y = |a: &App| {
            let p = at(a, "b.pdf").unwrap().1;
            let scale = a.zoom_shown * crate::pdf_column::REAL;
            crate::pdf_column::GAP + p.page as f32 * (400.0 * scale + crate::pdf_column::GAP) + p.into * scale
        };
        let before = y(&h.app);
        h.key(Key::ArrowDown);
        h.frame(Vec::new());
        let after = y(&h.app);
        assert!(after - before > 60.0, "{before} {after}");
        wheel(&mut h, -1.0, Modifiers::NONE);
        assert_eq!(h.app.viewing, Some(1), "the wheel set to change image scrolls a PDF");
        assert!((y(&h.app) - after - crate::pdf_column::LINE).abs() < 0.5, "{after} {}", y(&h.app));
        wheel(&mut h, 1.0, Modifiers::COMMAND);
        assert!(at(&h.app, "b.pdf").unwrap().1.zoom.is_some_and(|z| z > 1.0), "Ctrl and the wheel zoom");
        h.key(Key::Num0);
        h.frame(Vec::new());
        assert_eq!(at(&h.app, "b.pdf").unwrap().1.zoom, None, "0: the zoom it opens at");
        h.key(Key::Num1);
        assert_eq!((at(&h.app, "b.pdf").unwrap().1.zoom, h.app.zoom_shown), (Some(1.0), 1.0), "1: 100%");
        h.key(Key::Num0);
        assert_eq!(at(&h.app, "b.pdf").unwrap().1.zoom, None, "0 after it");
        ctrl_plus_zooms_the_pages(&mut h);

        h.key(Key::PageDown);
        h.frame(Vec::new());
        assert_eq!(h.app.pdf_status(&b), Some(("frames-page", (3, 3))));
        h.key_with(Key::End, Modifiers::COMMAND);
        h.until(|a| a.viewing == Some(2), "Ctrl + End: the last file");
        h.key_with(Key::Home, Modifiers::COMMAND);
        h.until(|a| a.viewing == Some(0), "Ctrl + Home: the first file");
        h.key(Key::ArrowRight);
        h.until(|a| a.viewing == Some(1), "right: the next file, the PDF");
        h.until(|a| a.zoom_of == a.viewing && at(a, "b.pdf").is_some(), "the PDF shown");
        // Zoomed in, left and right still change file (choice 7) and the zoom is kept (choice 11).
        wheel(&mut h, 1.0, Modifiers::COMMAND);
        assert!(at(&h.app, "b.pdf").unwrap().1.zoom.is_some_and(|z| z > 1.0), "Ctrl and the wheel zoom");
        h.key(Key::ArrowLeft);
        h.until(|a| a.viewing == Some(0), "left on a zoomed PDF: the previous file");
        h.key(Key::ArrowRight);
        h.until(|a| a.viewing == Some(1), "right: the PDF again");
        assert!(at(&h.app, "b.pdf").unwrap().1.zoom.is_some_and(|z| z > 1.0), "the zoom kept");
        h.key(Key::Space);
        h.until(|a| a.viewing == Some(2), "Space: the next file");
        h.app.close_viewer();
        h.frame(Vec::new());
        assert!(h.app.pdf.docs.is_empty());
        h.app.activate(1);
        h.until(|a| a.zoom_of == a.viewing && at(a, "b.pdf").is_some(), "the PDF shown again");
        h.frame(Vec::new());
        assert_eq!(h.app.pdf_status(&b), Some(("frames-page", (3, 3))), "back where it was");
    }

    /// Piero, 7/12: the pages let go (here for being far from the one shown, past `FAR`) keep
    /// their small copy, to be asked again; back on them it is there at once, until they are
    /// drawn again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn pages_let_go_keep_their_small_copy() {
        if own_folder_with("pdf_view::tests::pages_let_go_keep_their_small_copy", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("pdf-small", &["a.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(14, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(1);
        h.until(|a| a.zoom_of == a.viewing && at(a, "b.pdf").is_some(), "the PDF shown");
        let b = h.app.files()[1].path.clone();
        let page = |a: &App, p: usize| a.pdf.docs.get(&b).and_then(|o| o.pages.get(&p)).map(|d| (d.picture.is_some(), d.small.is_some(), d.asked));
        h.until(|a| page(a, 1).is_some_and(|(drawn, small, _)| drawn && small), "page 2 drawn with its small copy");
        h.key(Key::End);
        h.until(|a| page(a, 1) == Some((false, true, 0)), "page 2 let go, its small copy kept");
        h.key(Key::Home);
        h.frame(Vec::new());
        assert!(page(&h.app, 1).is_some_and(|(_, small, _)| small), "back on page 2: its small copy");
        h.until(|a| page(a, 1).is_some_and(|(drawn, _, _)| drawn), "page 2 drawn again");
    }

    /// PDFZOOM (2/1): a PDF zoomed in and deleted, and a new one saved with its name: this opens at the zoom
    /// a PDF opens at, not at the one of the other.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_new_pdf_does_not_take_the_zoom_of_an_old_one() {
        if own_folder_with("pdf_view::tests::a_new_pdf_does_not_take_the_zoom_of_an_old_one", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("pdf-same-name", &["a.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(1, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(1);
        h.until(|a| a.zoom_of == a.viewing && at(a, "b.pdf").is_some(), "the PDF shown");
        let b = h.app.files()[1].path.clone();
        h.app.pdf.places.get_mut(&b).unwrap().zoom = Some(4.0);
        h.app.close_viewer();
        h.app.tx.send(crate::loader::Msg::Saved(h.app.base.clone(), b.clone(), Ok(b.clone()))).unwrap();
        h.until(|a| a.listing_pending.is_empty() && !a.pdf.places.contains_key(&b), "the new file listed");
        h.app.activate(1);
        h.until(|a| a.zoom_of == a.viewing && a.pdf.places.contains_key(&b), "the new PDF shown");
        assert_eq!(h.app.pdf.places[&b].zoom, None);
    }

    /// PDFZOOM: the same when the new PDF comes by a paste or a rename, and when its folder was deleted,
    /// the trash gave it back or another place has the same path. A PDF renamed keeps its own zoom.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_pdf_gone_leaves_its_zoom_to_no_other() {
        if own_folder("pdf_view::tests::a_pdf_gone_leaves_its_zoom_to_no_other") {
            return;
        }
        let mut h = Harness::new(&folder("pdf-gone", &["a.png"]));
        h.until(|a| a.files().len() == 1, "the folder listed");
        let path = |h: &Harness, name: &str| format!("{}{name}", h.app.dir);
        let (b, c, sub) = (path(&h, "b.pdf"), path(&h, "c.pdf"), path(&h, "sub/"));
        let inside = format!("{sub}b.pdf");
        let zoomed = |h: &mut Harness, paths: &[&String]| {
            h.app.pdf.places.clear();
            for p in paths {
                h.app.pdf.places.insert(p.to_string(), crate::pdf_column::Place { zoom: Some(4.0), ..Default::default() });
            }
        };
        let kept = |h: &Harness| {
            let mut kept: Vec<String> = h.app.pdf.places.keys().cloned().collect();
            kept.sort();
            kept
        };

        zoomed(&mut h, &[&b, &c, &inside]);
        h.app.remove_item(&b, true);
        assert_eq!(kept(&h), [c.clone(), inside.clone()], "deleted or moved away");
        h.app.remove_item(&sub, true);
        assert_eq!(kept(&h), [c.as_str()], "its folder deleted");

        zoomed(&mut h, &[&b, &inside]);
        h.app.renamed(&b, &c);
        assert_eq!(kept(&h), [c.clone(), inside.clone()], "renamed: with its zoom");
        h.app.renamed(&b, &c);
        assert_eq!(kept(&h), [inside.as_str()], "another one renamed to that name");
        h.app.renamed(&sub, &path(&h, "other/"));
        assert!(kept(&h).is_empty(), "its folder renamed: {:?}", kept(&h));

        for (made, r, left) in [(&b, Ok(()), vec![c.clone(), inside.clone()]), (&sub, Ok(()), vec![b.clone(), c.clone()]), (&b, Err(("error-cancelled", String::new())), vec![])] {
            zoomed(&mut h, &[&b, &c, &inside]);
            let p = std::sync::Arc::new(crate::transfer::Progress::default());
            p.made.lock().unwrap().push(made.clone());
            h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
            h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), r)).unwrap();
            h.until(|a| a.transfer.is_none(), "the paste ended");
            assert_eq!(kept(&h), left, "pasted: {made}");
        }

        zoomed(&mut h, &[&b, &c]);
        h.app.tx.send(crate::loader::Msg::Restored(format!("{}b.pdf", path(&h, ".EyeCanSee-trash/")), Ok(b.clone()))).unwrap();
        h.until(|a| a.pdf.places.len() < 2, "put back from the trash");
        assert_eq!(kept(&h), [c.as_str()]);

        h.app.open_source(&h.ctx.clone(), "ftp://127.0.0.1:1/made-up/");
        h.until(|a| a.base.starts_with("ftp://"), "another place");
        assert!(kept(&h).is_empty(), "another place, with the same paths");
    }

    /// Audit 30/12 E.25: from a PDF to the photo before it, the pages drawn go, as they do going to
    /// another PDF: they stayed in memory for as long as the PDF was near. Back on it they are drawn again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_pages_go_on_a_photo_too() {
        if own_folder_with("pdf_view::tests::the_pages_go_on_a_photo_too", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("pdf-to-photo", &["a.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(3, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(1);
        let b = h.app.files()[1].path.clone();
        let drawn = |a: &App| a.pdf.docs.get(&b).map(|o| o.pages.values().filter(|d| d.picture.is_some() || d.small.is_some()).count());
        h.until(|a| a.pdf.docs.get(&b).and_then(|o| o.pages.get(&1)).is_some_and(|d| d.picture.is_some()), "page 2 drawn");
        h.key(Key::ArrowLeft);
        h.until(|a| a.viewing == Some(0) && a.zoom_of == a.viewing, "the photo shown");
        (0..2).for_each(|_| h.frame(Vec::new()));
        assert_eq!(drawn(&h.app), Some(0), "pages of the PDF still in memory");
        h.key(Key::ArrowRight);
        h.until(|a| a.pdf.docs.get(&b).and_then(|o| o.pages.get(&1)).is_some_and(|d| d.picture.is_some()), "page 2 drawn again");
    }

    /// PDF-P5, step 6 (Piero, 7/12): zoomed in past the window's width, the scroll bar at the
    /// bottom is seen, not covered by the pages painted after it, and at the end of the column the
    /// last page stops above it, not under it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_bar_at_the_bottom_over_wide_pages() {
        if own_folder_with("pdf_view::tests::the_bar_at_the_bottom_over_wide_pages", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("pdf-hbar", &["a.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(3, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(1);
        h.until(|a| a.zoom_of == a.viewing && at(a, "b.pdf").is_some(), "the PDF shown");
        let b = h.app.files()[1].path.clone();
        h.app.pdf.places.get_mut(&b).unwrap().zoom = Some(4.0);
        // End: the start of the last page; Page Down there: the end of the column (choices 1 and 6).
        h.key(Key::End);
        h.key(Key::PageDown);
        h.until(|a| a.pdf.docs[&b].pages.get(&2).is_some_and(|d| d.picture.is_some()), "the last page drawn, zoomed in");
        h.keep_painted = true;
        h.frame(Vec::new());
        let fill = crate::theme::viewer_bar()[0];
        let track = h.shapes.iter().enumerate().find_map(|(i, s)| match s {
            egui::Shape::Rect(r) if r.fill == fill && r.rect.height() == crate::pdf_column::BAR && r.rect.width() > 200.0 => Some((i, r.rect)),
            _ => None,
        });
        let (i, track) = track.expect("no scroll bar at the bottom: the pages not wider than the window");
        let page = |s: &egui::Shape| match s {
            egui::Shape::Mesh(m) => m.texture_id != egui::TextureId::default(),
            egui::Shape::Rect(r) => r.fill == egui::Color32::from_gray(205),
            _ => false,
        };
        let over = h.shapes.iter().zip(&h.shapes_clip).skip(i + 1).filter(|(s, clip)| page(s) && s.visual_bounding_rect().intersect(**clip).intersects(track.shrink(1.0))).count();
        assert_eq!(over, 0, "pages painted over the bar at the bottom {track:?}");
        let last = h.app.pdf.docs[&b].on_screen.last().copied();
        assert!(last.is_some_and(|(p, dest)| p == 2 && dest.bottom() <= track.top() + 0.5), "the end of the last page under the bar {track:?}: {last:?}");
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

    /// #396 (Piero, 12/12): the red button in the menu bar, as the CAD engine's: only while the
    /// open folder has PDFs and the engine is missing. With a STEP too, both buttons, the CAD
    /// engine's first.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_button_in_the_menu_bar() {
        if own_folder("pdf_view::tests::the_button_in_the_menu_bar") {
            return;
        }
        let Some(c) = crate::component::PDF else { return };
        let both = folder("pdf-bar/both", &["a.png", "c.step"]);
        std::fs::write(both.join("b.pdf"), fake::file(1, None)).unwrap();
        folder("pdf-bar/plain", &["a.png", "b.png"]);
        let mut h = Harness::new(&both);
        h.app.i18n = crate::i18n::I18n::new("en");
        h.keep_painted = true;
        let shown = |h: &mut Harness| -> Vec<String> {
            h.frame(Vec::new());
            h.painted.iter().map(|(t, _)| t.clone()).filter(|t| t.starts_with("Download the ")).collect()
        };
        h.until(|a| a.files().len() == 3 && a.listing_pending.is_empty(), "the folder listed");
        let buttons = shown(&mut h);
        assert!(buttons.len() == 2 && buttons[0].starts_with("Download the CAD engine (") && buttons[1].starts_with("Download the PDF engine ("), "{buttons:?}");
        let both_dir = h.app.dir.clone();
        let plain = both_dir.replace("/both/", "/plain/");
        h.app.set_dir(plain.clone());
        h.until(|a| a.dir == plain && a.files().len() == 2 && a.listing_pending.is_empty(), "the plain folder listed");
        assert!(shown(&mut h).is_empty(), "a folder of PNG files");
        h.app.set_dir(both_dir.clone());
        h.until(|a| a.dir == both_dir && a.files().len() == 3 && a.listing_pending.is_empty(), "back in the first folder");
        crate::component::pretend_installed(&c);
        let buttons = shown(&mut h);
        assert!(buttons.len() == 1 && buttons[0].starts_with("Download the CAD engine ("), "the PDF engine is there: {buttons:?}");
    }

    /// #396 (Piero, 12/12): a PDF opened with EyeCanSee from another program ("Open with") without
    /// the engine shows the card that offers it, as one opened from the grid.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn opened_from_outside_without_the_engine() {
        if own_folder("pdf_view::tests::opened_from_outside_without_the_engine") {
            return;
        }
        let dir = folder("pdf-outside", &["a.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(1, None)).unwrap();
        let mut h = Harness::new(&folder("pdf-outside-start", &["z.png"]));
        h.app.i18n = crate::i18n::I18n::new("en");
        h.keep_painted = true;
        let ctx = h.ctx.clone();
        h.app.open_outside(&ctx, &dir.join("b.pdf").to_string_lossy());
        h.until(|a| a.viewing.is_some_and(|i| matches!(a.full.get(&i), Some(Err(e)) if crate::pdf::is_missing(e))), "the PDF in the viewer, the engine missing");
        h.frame(Vec::new());
        assert!(h.painted.iter().any(|(t, _)| t.starts_with("Viewing PDF documents needs the PDF engine")), "no card: {:?}", h.painted.iter().map(|(t, _)| t).collect::<Vec<_>>());
    }

    /// S8.4: an engine that does not start because the system lacks the protection it needs says so,
    /// in the same words, in the viewer, in the grid (the file's tooltip) and in the print: not an
    /// empty page nor an engine that broke, and it is started once for all the PDFs of the folder.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_engine_without_protection_says_why() {
        const NAME: &str = "pdf_view::tests::an_engine_without_protection_says_why";
        if std::env::var_os("AUDIT_ENV").is_none() {
            let own = crate::test_folders::Scratch::new("ecs-unsafe-engine");
            let engine = own.join("engine");
            std::fs::write(&engine, "#!/bin/sh\necho x >> \"$0.starts\"\nexit 20\n").unwrap();
            assert!(std::process::Command::new("chmod").arg("+x").arg(&engine).status().unwrap().success());
            own_folder_with(NAME, &[("EYECANSEE_PDF_ENGINE", engine.as_os_str())]);
            assert_eq!(std::fs::read_to_string(own.join("engine.starts")).unwrap().lines().count(), 1, "the engine started again and again");
            return;
        }
        let dir = folder("pdf-unsafe", &["a.png"]);
        for name in ["b.pdf", "c.pdf", "d.pdf"] {
            std::fs::write(dir.join(name), fake::file(1, None)).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.app.i18n = crate::i18n::I18n::new("en");
        h.until(|a| (1..4).all(|i| matches!(a.thumbs.get(&i), Some(Err(e)) if crate::pdf::is_unsafe(e))), "the three PDFs, why in the grid");
        let why = "EyeCanSee cannot open PDFs safely on this computer, so it does not open them. The system lacks a protection that the PDF engine needs.";
        let tooltip = |h: &mut Harness| {
            let mut out = h.ctx.clone().run_ui(egui::RawInput::default(), |ui| h.app.file_tooltip(ui, 1));
            out.textures_delta.clear();
            let texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None });
            texts.collect::<Vec<_>>()
        };
        let said = tooltip(&mut h);
        assert!(said.iter().any(|t| t == why), "{said:?}");
        h.app.activate(1);
        h.until(|a| matches!(a.full.get(&1), Some(Err(e)) if crate::pdf::is_unsafe(e)), "the viewer");
        let Some(Err(e)) = h.app.full.get(&1) else { unreachable!() };
        assert_eq!(h.app.i18n.cannot_load("b.pdf", e), format!("Cannot open b.pdf\n{why}"));
        assert_eq!(crate::i18n::I18n::new("it").load_error(e), "Su questo computer EyeCanSee non può aprire i PDF in modo sicuro, quindi non li apre. Al sistema manca una protezione che serve al motore PDF.");
        assert!(h.app.viewer_error().is_some(), "nothing said in the bar");
        #[cfg(feature = "print")]
        crate::print::prints_say_why(&mut h, why);
    }

    /// #425: the characters of the pages on screen are read once they are drawn, one request at a
    /// time; a search asked goes after them; an engine before 1.2 (here 1.0) has no text and is
    /// not asked again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_text_of_the_pages_on_screen() {
        if own_folder_with("pdf_view::tests::the_text_of_the_pages_on_screen", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("pdf-425", &[]);
        std::fs::write(dir.join("a.pdf"), fake::file(3, None)).unwrap();
        std::fs::write(dir.join("b.pdf"), fake::file_sized(2, None, "old")).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(0);
        let a = h.app.files()[0].path.clone();
        h.until(|app| app.pdf.docs.get(&a).is_some_and(|o| o.text.pages.contains_key(&0)), "the text of page 1");
        // It opens with one whole page: smaller, page 2 is on screen too.
        h.key(Key::Minus);
        h.until(|app| app.pdf.docs[&a].text.pages.contains_key(&1), "the text of page 2");
        let open = &h.app.pdf.docs[&a];
        let first = &open.text.pages[&0];
        assert_eq!(first.text(0..first.chars.len()), "Page 1 of a fake international text\nSecond line, café");
        assert_eq!(open.text.copy, Some(true));
        let find = crate::pdf_text::TextAsk::Find { first: 0, count: 3, query: String::new() };
        h.app.pdf.docs.get_mut(&a).unwrap().text.ask(find);
        h.until(|app| app.pdf.docs[&a].text.asking.is_none() && app.pdf.docs[&a].text.queue.is_empty(), "the search answered");

        h.app.close_viewer();
        h.app.activate(1);
        let b = h.app.files()[1].path.clone();
        h.until(|app| app.pdf.docs.get(&b).is_some_and(|o| o.text.old_engine), "an engine without text");
        assert!(h.app.pdf.docs[&b].text.pages.is_empty());
    }

    /// D3 (16/12): the PDF read again while the viewer was asking for its pages (F5 on a PDF of a
    /// phone or a server that changed): a page, a strip's thumbnail, its layers or an answer about
    /// its text asked of the PDF as it was, come after, are left out; the page is asked again. Those
    /// of the PDF read again are kept.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn what_comes_from_the_pdf_before_it_was_read_again_is_left_out() {
        if own_folder_with("pdf_view::tests::what_comes_from_the_pdf_before_it_was_read_again_is_left_out", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        use crate::pdf::Got;
        use std::sync::Arc;
        let dir = folder("pdf-d3", &[]);
        std::fs::write(dir.join("b.pdf"), fake::file(3, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(0);
        let b = h.app.files()[0].path.clone();
        h.until(|a| a.pdf.docs.contains_key(&b), "the PDF shown");
        let before = h.app.pdf.docs[&b].doc.clone();
        let again = Arc::new(crate::pdf::Doc { file: before.file.clone(), pages: before.pages, sizes: before.sizes.clone(), guessed: before.guessed.clone(), print: before.print });
        let ctx = h.ctx.clone();
        h.app.on_pdf(&ctx, Got::Doc(b.clone(), again.clone()));
        let red = || egui::ColorImage::new([4, 4], vec![egui::Color32::RED; 16]);
        let answers = |from: &Arc<crate::pdf::Doc>| {
            let from = Arc::downgrade(from);
            let (path, chars) = (b.clone(), crate::pdf_text::TextAsk::Chars(2));
            [
                Got::Page { path: path.clone(), from: from.clone(), page: 2, side: 800, hidden: None, image: Ok(crate::mipmap::Halved::of(red())) },
                Got::Thumb { path: path.clone(), from: from.clone(), page: 2, hidden: None, image: Ok(red()) },
                Got::Layers { path: path.clone(), from: from.clone(), known: Ok(Some(crate::pdf_layers::Known::Some(crate::pdf_layers::sample()))) },
                // An engine before 1.2: the text of the PDF stopped for good, were it taken.
                Got::Text { path, from, ask: chars, answer: Ok(crate::pdf_text::TextAnswer::Chars(None)) },
            ]
        };
        for got in answers(&before) {
            h.app.on_pdf(&ctx, got);
        }
        let open = &h.app.pdf.docs[&b];
        assert!(open.pages.get(&2).is_none_or(|d| d.picture.is_none() && !d.is_asked()), "the page of the PDF before kept, or not asked again");
        assert!(!open.strip.thumbs.get(&2).is_some_and(|t| t.picture.is_some()), "the thumbnail of the PDF before kept");
        assert!(open.layers.is_none(), "the layers of the PDF before kept");
        assert!(!open.text.old_engine, "the answer about the text of the PDF before taken");
        // Those of the PDF as read now: kept.
        for got in answers(&again) {
            h.app.on_pdf(&ctx, got);
        }
        let open = &h.app.pdf.docs[&b];
        assert!(open.pages.get(&2).is_some_and(|d| d.picture.is_some()), "the page");
        assert!(open.strip.thumbs.get(&2).is_some_and(|t| t.picture.is_some()), "the thumbnail");
        assert!(open.layers.is_some() && open.text.old_engine, "the layers and the text");
    }
}
