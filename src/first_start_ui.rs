//! The first-start window (#212), drawn: the welcome page (logo, language, colors) and the
//! add-ons page, with "1 of 2", Back, Next, Download and Skip, which is Done on the last page once
//! Download has been pressed (Piero, 21/11 and 6/12). On Windows the desktop icon page (#210,
//! `first_start_desktop.rs`) is between them; the default app (`first_start_default.rs`) is the
//! last. Closing with cards ticked and not downloaded asks first (Piero, 22/11). Which pages it shows, what closing it remembers and when it asks: `first_start.rs`.

use eframe::egui;

use crate::App;
use crate::component::{Addon, Have};
use crate::downloads::Downloads;
use crate::first_start::{After, Answer, Card, Desktop, Page, Plan};
use crate::settings::ThemeChoice;
use crate::confirm::FollowArea;
use crate::first_start_footer::{ASK_ID, PAGES_ID, Press, Question, ask, footer};

/// Width of the window.
const WIDTH: f32 = 560.0;
/// Space at the sides of the pages and of the buttons.
pub(crate) const SIDE: i8 = 24;
/// Height of the pages' body, the same on all: Back and Next do not move. The add-ons page
/// shown alone is as tall as its rows.
pub(crate) const BODY: f32 = 440.0;
/// Side of the logo on the welcome page: the size of its texture, so it is sharp.
const LOGO: f32 = 96.0;
/// Air on the welcome page, half above the logo and half under the cards.
const AIR: f32 = 42.0;
/// Height of a choice in a card of the welcome page, and the choices a card shows without
/// scrolling.
const CHOICE: f32 = 30.0;
const CHOICES: f32 = 3.0;

/// The window open.
pub(crate) struct Open {
    pub(crate) plan: Plan,
    pub(crate) page: usize,
    /// The add-ons of its page, where each one is, and whether it is ticked.
    rows: Vec<(Addon, Have, bool)>,
    /// The kinds downloading at the last frame: when one ends, where they are is read again.
    running: Vec<&'static str>,
    /// Closing was asked with ticked cards not downloaded: the question is open over the window.
    asking: bool,
    /// Download and close was answered: these downloads run on the add-ons page, and the window
    /// closes by itself once they have all arrived (`first_start::ended`).
    closing: Option<Vec<&'static str>>,
    /// Where the desktop icon page is (Windows, #210): Back and Next keep its answer.
    desktop: Desktop,
    /// Where the default app page is (Windows, #325).
    default: crate::first_start_default::State,
    /// The box "Open PDF documents with EyeCanSee" (Linux, #396), off until the user ticks it.
    pdf: bool,
    /// The window was closed with Done, on the page of that box or on the question of the count
    /// after it: the only way it counts. Skip and Esc leave the PDFs as they are.
    pdf_done: bool,
    /// The box of the count of the copies (#443), off until the user ticks it.
    count: bool,
    /// Done was pressed on the page of that box with it ticked: the only yes.
    count_done: bool,
    /// The page whose main button was given the keyboard (#311): a page shown anew gives it again.
    pub(crate) shown: Option<(usize, Press)>,
    /// Next was pressed on a page waiting for its answer: the page says to give one (D9).
    reminded: bool,
    /// Download, or Download and close, was pressed: the button that closes is Done from then on
    /// (`first_start::close_text`), also after a download has arrived and emptied its place.
    pressed: bool,
}

impl Open {
    fn new(plan: Plan) -> Self {
        let rows = crate::addons_ui::list().into_iter().filter(|(a, _)| plan.addons.contains(&a.component.kind)).map(|(a, h)| (a, h, false)).collect();
        // Debug only, for the screenshots of a later page: `EYECANSEE_FIRST_START_PAGE=2`.
        let page = std::env::var("EYECANSEE_FIRST_START_PAGE").ok().filter(|_| cfg!(debug_assertions)).and_then(|p| p.parse::<usize>().ok());
        let page = page.map_or(0, |p| p.saturating_sub(1).min(plan.pages.len() - 1));
        // Debug only, for the screenshots of the desktop icon page after an answer:
        // `EYECANSEE_DESKTOP_QUESTION=made|there|no|failed` (any other value: the question).
        let shown = std::env::var("EYECANSEE_DESKTOP_QUESTION").ok().filter(|_| cfg!(debug_assertions));
        let desktop = match shown.as_deref() {
            Some("made") => Desktop::Made("EyeCanSee".into()),
            Some("there") => Desktop::There,
            Some("no") => Desktop::No,
            Some("failed") => Desktop::Failed("debug".into()),
            _ => Desktop::Ask,
        };
        Open { plan, page, rows, running: Vec::new(), asking: false, closing: None, desktop, default: crate::first_start_default::State::Ask, pdf: false, pdf_done: false, count: false, count_done: false, shown: None, reminded: false, pressed: false }
    }

    /// The pages shown now (`first_start::visible`): an add-on is coming ticked, downloading or
    /// already here.
    fn pages(&self, downloads: &Downloads) -> Vec<Page> {
        crate::first_start::visible(&self.plan, |kind| self.coming(kind, downloads))
    }

    fn coming(&self, kind: &str, downloads: &Downloads) -> bool {
        self.rows.iter().any(|(a, have, ticked)| a.component.kind == kind && (*ticked || !crate::addons_ui::offers(have) || crate::addons_ui::started(downloads.get(kind))))
    }

    /// The box of the PDFs, ticked and confirmed.
    fn pdf_chosen(&self) -> bool {
        self.pdf && self.pdf_done
    }

    /// The box of the count, ticked and confirmed, and not unticked since.
    fn count_chosen(&self) -> bool {
        self.count && self.count_done
    }

    #[cfg(test)]
    pub(crate) fn count_ticked(&self) -> bool {
        self.count
    }

    #[cfg(test)]
    pub(crate) fn count_untick_for_test(&mut self) {
        self.count = false;
    }

    /// The card of `kind` ticked, its add-on neither here nor on the system.
    #[cfg(test)]
    pub(crate) fn tick_for_test(&mut self, kind: &str) {
        for r in self.rows.iter_mut().filter(|r| r.0.component.kind == kind) {
            (r.1, r.2) = (Have::Missing, true);
        }
    }

    /// Download and close answered and its downloads arrived, without the network.
    #[cfg(test)]
    pub(crate) fn arrived_for_test(&mut self) {
        (self.asking, self.closing) = (false, Some(Vec::new()));
    }

    /// The question on closing is open: Enter and Esc are its own (`App::asking`).
    pub(crate) fn asking(&self) -> bool {
        self.asking
    }

    /// The ticked cards that closing now would leave behind (`first_start::waiting`).
    fn waiting(&self, downloads: &Downloads) -> Vec<&'static str> {
        let card = |(a, have, ticked): &(Addon, Have, bool)| {
            let kind = a.component.kind;
            Card { kind, ticked: *ticked, offers: crate::addons_ui::offers(have), started: crate::addons_ui::started(downloads.get(kind)) }
        };
        crate::first_start::waiting(&self.rows.iter().map(card).collect::<Vec<_>>())
    }

    /// Download (`kinds` `None`: the cards ticked) or Download and close (`kinds`: those its
    /// question named): the add-ons to start. The window remembers it was pressed.
    fn download(&mut self, kinds: Option<&[&'static str]>) -> Vec<crate::component::Component> {
        self.pressed = true;
        self.rows.iter().filter(|r| kinds.map_or(r.2, |k| k.contains(&r.0.component.kind))).map(|r| r.0.component).collect()
    }

    /// The add-ons of the page downloading now.
    fn under_way(&self, downloads: &Downloads) -> Vec<&'static str> {
        self.rows.iter().map(|r| r.0.component.kind).filter(|k| crate::downloads::running(downloads.get(k))).collect()
    }

    /// The text of the button that closes the last page: Skip, or Done after Download or with
    /// nothing to download (`first_start::close_text`).
    pub(crate) fn close_text(&self) -> &'static str {
        crate::first_start::close_text(self.pressed, self.rows.iter().any(|r| crate::addons_ui::offers(&r.1)))
    }

    /// Done, Skip or Esc: true when the window closes now. With ticked cards not downloaded it
    /// stays, and the question opens, from either page (Piero, 22/11: Skip on the welcome page too,
    /// after Back); its Back leaves the page as it was.
    fn leave(&mut self, downloads: &Downloads, how: crate::first_start::How) -> bool {
        // Done is on the last page only.
        let (done, pages) = (how == crate::first_start::How::Done, self.pages(downloads));
        self.pdf_done = done && pages.contains(&Page::PdfDefault);
        self.count_done = done && self.count && pages.get(self.page) == Some(&Page::Count);
        self.asking = !self.waiting(downloads).is_empty();
        !self.asking
    }
}

impl App {
    /// At the start, before the tip of the day: true when the window opens (then no tip today).
    /// With an address the window waits for the grid (`first_start_later`).
    pub(crate) fn first_start_at_start(&mut self, opened_with_address: bool) -> bool {
        self.first_start_after.count = crate::copy_count::offered();
        self.first_start_opens(opened_with_address)
    }

    /// `first_start_at_start`, knowing whether this copy asks the question of the count.
    pub(crate) fn first_start_opens(&mut self, opened_with_address: bool) -> bool {
        self.first_start_after.grid = if opened_with_address { crate::first_start::Later::at_start() } else { Default::default() };
        let addons = crate::component::addons();
        let kinds: Vec<_> = addons.iter().map(|a| a.component.kind).collect();
        let updates = crate::component::updates(&addons);
        let read = crate::first_start::to_read(&self.settings, &kinds, &updates, opened_with_address);
        let offers: Vec<_> = addons.iter().filter(|a| read.contains(&a.component.kind)).map(|a| (a.component.kind, crate::addons_ui::offers(&crate::component::have(a)))).collect();
        let before = self.settings.clone();
        let plan = crate::first_start::at_start(&mut self.settings, (&offers, &updates), asked, opened_with_address, crate::tips::today());
        let plan = crate::first_start_count::plan(&mut self.settings, plan, self.first_start_after.count, opened_with_address, crate::tips::today());
        if self.settings != before {
            self.settings.save();
        }
        let Some(plan) = plan else { return false };
        log!("first start: pages {:?}, add-ons {:?}", plan.pages, plan.addons);
        self.first_start = Some(Open::new(plan));
        true
    }

    /// After a start with an address, at the end of every frame: the window opens the first
    /// time the grid is in front with nothing over it (`first_start::Later`), as at a normal start. The grid seen while the file to open is on its way does not count.
    pub(crate) fn first_start_later(&mut self, ctx: &egui::Context) {
        if self.first_start_after.grid == crate::first_start::Later::No {
            return;
        }
        let (grid, busy) = (self.grid_in_front(), self.over_the_grid(ctx));
        // The pages are chosen by where FFmpeg is: known first, or the window stood still while the
        // system's was looked for (audit 30/12 N03.1).
        let repaint = ctx.clone();
        if grid && !busy && !crate::ffmpeg::system_known(move || repaint.request_repaint()) {
            return;
        }
        if !self.first_start_after.grid.due(grid, !busy) {
            return;
        }
        log!("first start: the grid after a start with an address");
        // Another window may have shown it meanwhile.
        self.settings.read_first_start();
        self.settings.read_count();
        self.first_start_opens(false);
        ctx.request_repaint();
    }

    /// The grid is in front, not on its way to a file to open.
    pub(crate) fn grid_in_front(&self) -> bool {
        let covered = self.viewing.is_some() || self.editor.is_some() || self.convert.is_some() || self.show.is_some() || self.page_over();
        !covered && !self.opening() && self.start.is_none()
    }

    /// A window, a menu, the guide or a job is over the grid: not the moment for a window that
    /// comes by itself.
    pub(crate) fn over_the_grid(&self, ctx: &egui::Context) -> bool {
        self.asking() || self.transfer.is_some() || self.undoing_files() || self.help.open || self.duplicates.is_some() || self.batch.is_some() || self.batch_form.is_some() || egui::Popup::is_any_open(ctx)
    }

    /// The keys while the pages are open (#311), before egui reads them: the main button of the
    /// page has the keyboard and egui presses it with Enter or Space. Held down, they press it
    /// once, not at every repeat (Next would run through the pages); in a frame where nothing in
    /// the window has the keyboard yet (a page or the question just gone) the keys are dropped,
    /// not left to the grid under it. Esc and F1 stay: they close the window and open the guide;
    /// Esc held down does not: it left the picture the window came after (`first_start_later`).
    pub(crate) fn first_start_keys(&self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if self.first_start.is_none() {
            return;
        }
        let free = !ctx.egui_wants_keyboard_input();
        raw_input.events.retain(|e| match e {
            egui::Event::Key { key: egui::Key::Enter | egui::Key::Space | egui::Key::Escape, repeat: true, .. } => false,
            egui::Event::Key { key: egui::Key::Escape | egui::Key::F1, .. } => true,
            egui::Event::Key { .. } | egui::Event::Text(_) => !free,
            _ => true,
        });
    }

    /// Before the pages read the keys: Esc closes the window, as Skip and Done. With the question
    /// on closing open Esc is the question's (Back): it comes as `key_answer`, not here.
    pub(crate) fn first_start_esc(&mut self, ctx: &egui::Context) {
        if self.first_start.as_ref().is_some_and(|open| !open.asking) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            log!("first start: Esc");
            self.first_start_leave(crate::first_start::How::Other);
        }
    }

    /// Done, Skip or Esc: the window closes, and remembers (`first_start::closed_with_tip`). From
    /// the add-ons page with ticked cards not downloaded the question comes first
    /// (`first_start_ask`).
    pub(crate) fn first_start_leave(&mut self, how: crate::first_start::How) {
        let Some(open) = &mut self.first_start else { return };
        if !open.leave(&self.downloads, how) {
            log!("first start: closing asked with {:?} ticked and not downloaded", open.waiting(&self.downloads));
            return;
        }
        self.first_start_closed(how);
    }

    /// The window closed: remembered and saved first, so a crash during the tip does not bring the
    /// window back; then, after Done on the first start, the tip of the day (Piero, 22/11).
    fn first_start_closed(&mut self, how: crate::first_start::How) {
        let Some(open) = self.first_start.take() else { return };
        self.first_start_after.downloads = open.under_way(&self.downloads);
        let count = self.settings.count_answered(&open.plan, open.count_chosen());
        let tip = crate::first_start::closed_with_tip(&mut self.settings, &open.plan, how, crate::tips::today(), self.update.is_some() || self.kept_start.to_come());
        log!("first start: closed ({how:?}), tip {tip:?}");
        self.settings.save();
        if count {
            crate::copy_count::read_now(&self.settings);
        }
        if open.pdf_chosen() {
            self.pdf_default_chosen();
        }
        if let Some(i) = tip {
            self.tip_show(i);
        }
    }

    /// The question when closing would leave ticked cards not downloaded: Download and close
    /// (highlighted when it opens, #311), Close without downloading, or Back to the page with its
    /// ticks (Esc too). The
    /// downloads start as Download starts them, and go on after the window is closed.
    fn first_start_ask(&mut self, ctx: &egui::Context) {
        let Some(open) = self.first_start.as_mut().filter(|open| open.asking) else { return };
        let waiting = open.waiting(&self.downloads);
        let t = |id| self.i18n.t(id);
        let question = Question {
            icons: open.rows.iter().filter(|r| waiting.contains(&r.0.component.kind)).map(|r| r.0.icon).collect(),
            title: t("first-start-addons"),
            text: self.i18n.t_args("first-start-leave", &[("n", &waiting.len().to_string())]),
            buttons: [(t("first-start-back"), Answer::Back), (t("first-start-leave-close"), Answer::Close), (t("first-start-leave-download"), Answer::Download)],
        };
        // Esc is Back; Enter and Space press the highlighted button (`ask`).
        let keys = (crate::confirm::answer(ctx, &mut self.key_answer, ASK_ID) == Some(false)).then_some(Answer::Back);
        let Some(answer) = ask(ctx, &question).or(keys) else { return };
        open.asking = false;
        log!("first start: {answer:?} answered");
        match crate::first_start::answered(&mut self.settings, &open.plan, waiting, answer) {
            After::Stay => {}
            After::Closed => {
                let pdf = open.pdf_chosen();
                let count = self.settings.count_answered(&open.plan, open.count_chosen());
                self.settings.save();
                if count {
                    crate::copy_count::read_now(&self.settings);
                }
                self.first_start_after.downloads = open.under_way(&self.downloads);
                self.first_start = None;
                // The engine here already, another add-on left behind.
                if pdf {
                    self.pdf_default_chosen();
                }
            }
            // The window stays, on the add-ons page with their bars, and closes once they arrive.
            After::Downloading(kinds) => {
                open.page = open.pages(&self.downloads).iter().position(|p| *p == Page::Addons).unwrap_or(open.page);
                for c in open.download(Some(&kinds)) {
                    if self.downloads.start(c, ctx) {
                        log!("first start: downloading {} before closing", c.kind);
                    }
                }
                open.closing = Some(kinds);
            }
        }
    }

    /// After Download and close: all arrived, the window closes by itself as Done closes it; one
    /// failed, it stays open with the error, and Done closes it.
    fn first_start_closing(&mut self) {
        let Some(open) = &mut self.first_start else { return };
        let Some(kinds) = &open.closing else { return };
        let states: Vec<_> = kinds.iter().map(|k| crate::addons_ui::download(self.downloads.get(k))).collect();
        match crate::first_start::ended(&states) {
            None => {}
            Some(false) => {
                log!("first start: a download failed, the window stays");
                open.closing = None;
            }
            Some(true) => {
                log!("first start: downloads arrived, closed");
                self.first_start_closed(crate::first_start::How::Done);
            }
        }
    }

    /// At every frame: a download left under way by the window, now closed, that failed is said in
    /// the bar, once; with more than one, the message names them all.
    pub(crate) fn first_start_failed(&mut self, ctx: &egui::Context) {
        use crate::first_start::Download;
        let state = |kind: &str| crate::addons_ui::download(self.downloads.get(kind));
        let before = self.first_start_after.downloads.len();
        let failed = self.first_start_after.downloads.iter().any(|k| state(k) == Download::Failed);
        let names: Vec<_> = crate::component::addons().iter().filter(|a| failed && state(a.component.kind) == Download::Failed).map(|a| self.i18n.t(a.name)).collect();
        let left: Vec<_> = self.first_start_after.downloads.iter().copied().filter(|k| state(k) == Download::Running).collect();
        self.first_start_after.downloads = left;
        if failed {
            log!("first start: {} of {before} downloads failed after the window was closed", names.len());
            self.error = Some(self.i18n.t_args("first-start-failed", &[("names", &names.join(", "))]));
            ctx.request_repaint();
        }
    }

    /// The window, while open.
    pub(crate) fn first_start_window(&mut self, ctx: &egui::Context) {
        if self.first_start.is_none() {
            return;
        }
        self.first_start_reread();
        let before = self.settings.clone();
        let press = self.first_start_draw(ctx);
        // Language and colors change at once, the window too, and are saved as in Options.
        self.options_changed(ctx, &before);
        match press {
            Some(Press::Back) => self.first_start_turn(-1),
            Some(Press::Next) => self.first_start_next(),
            Some(Press::Download) => self.first_start_download(ctx),
            // Skip or Done: as Done on the last page, whatever it is called there (SF).
            Some(Press::Close) => {
                if let Some(how) = self.first_start.as_ref().map(|open| crate::first_start::how(open.page + 1, open.pages(&self.downloads).len())) {
                    self.first_start_leave(how);
                }
            }
            None => {}
        }
        self.first_start_ask(ctx);
        self.first_start_closing();
    }

    /// Next: the page after, unless this one waits for an answer (the desktop icon, Yes or No):
    /// then it stays, does nothing and says to choose (D9, Piero, 24/11: Enter means Next on
    /// every page, and the program never answers in place of the user).
    pub(crate) fn first_start_next(&mut self) {
        let Some(open) = &mut self.first_start else { return };
        if open.pages(&self.downloads).get(open.page).and_then(|p| crate::first_start::waits(*p, &open.desktop)).is_some() {
            open.reminded = true;
            log!("first start: Next before an answer, the page asks for one");
            return;
        }
        // The question of the count asked meanwhile in another window: not again, and with no page
        // after this one Next is Done.
        if open.pages(&self.downloads).get(open.page + 1) == Some(&Page::Count) && self.settings.count_copy.is_none() {
            self.settings.read_count();
            if self.settings.count_copy.is_some() {
                log!("first start: the question of the count answered in another window");
                open.plan.pages.retain(|p| *p != Page::Count);
                self.first_start_leave(crate::first_start::How::Done);
                return;
            }
        }
        self.first_start_turn(1);
    }

    fn first_start_turn(&mut self, by: isize) {
        if let Some(open) = &mut self.first_start {
            open.page = open.page.saturating_add_signed(by).min(open.pages(&self.downloads).len() - 1);
        }
    }

    /// Download: the ticked ones start, each in its place (`App::downloads`), as the red buttons
    /// would start them; the parts of EyeCanSee waiting for one see it arrive as they do today.
    fn first_start_download(&mut self, ctx: &egui::Context) {
        let Some(open) = &mut self.first_start else { return };
        // The ticks stay: a download that fails leaves its card ticked, for Download again.
        for c in open.download(None) {
            if self.downloads.start(c, ctx) {
                log!("first start: downloading {}", c.kind);
            }
        }
    }

    /// A download of the page ended: where the add-ons are is read again.
    fn first_start_reread(&mut self) {
        let Some(open) = &mut self.first_start else { return };
        let running = open.under_way(&self.downloads);
        if running.len() < open.running.len() {
            for (a, have, _) in &mut open.rows {
                *have = crate::component::have(a);
            }
        }
        open.running = running;
    }

    /// The page shown and the buttons; the button pressed.
    fn first_start_draw(&mut self, ctx: &egui::Context) -> Option<Press> {
        let icon = self.about_icon.get_or_insert_with(|| {
            let img = crate::decode::app_icon(96).unwrap_or_default();
            ctx.load_texture("about-icon", crate::decode::to_color_image(img.into()), egui::TextureOptions::LINEAR)
        });
        let logo = icon.id();
        let open = self.first_start.as_mut()?;
        let (i18n, languages, s, downloads) = (&self.i18n, &self.languages, &mut self.settings, &self.downloads);
        let (pages, pdfs) = (open.pages(downloads), open.coming("pdf-engine", downloads));
        open.page = open.page.min(pages.len() - 1);
        // The add-ons page that opens the window (who updates) stays as tall as its rows, also
        // with a page after it.
        let (page, paged) = (pages[open.page], pages[0] != Page::Addons);
        let mut press = None;
        // No margin of the window's: the band of the buttons reaches its edges.
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(0);
        egui::Modal::new(egui::Id::unique(PAGES_ID)).frame(frame).show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Frame::new().inner_margin(egui::Margin::symmetric(SIDE, 0)).show(ui, |ui| {
                if paged || page != Page::Addons {
                    ui.set_height(BODY);
                }
                match page {
                    Page::Welcome => welcome(ui, logo, s, i18n, languages),
                    Page::Desktop => {
                        let before = open.desktop.clone();
                        crate::first_start_desktop::page(ui, logo, &mut open.desktop, open.reminded, i18n);
                        // Answered: Next takes the keyboard back, as on a page shown anew (Piero, 24/11).
                        if open.desktop != before {
                            open.shown = None;
                        }
                    }
                    Page::Default => crate::first_start_default::page(ui, logo, &mut open.default, pdfs, i18n),
                    Page::PdfDefault if cfg!(windows) => crate::first_start_default::page(ui, logo, &mut open.default, true, i18n),
                    Page::PdfDefault => crate::first_start_default::pdf_page(ui, logo, &mut open.pdf, i18n),
                    Page::Count => {
                        s.count_shown();
                        crate::first_start_count::page(ui, logo, &mut open.count, i18n);
                    }
                    Page::Addons => addons(ui, &mut open.rows, downloads, i18n, (paged, crate::first_start::why(&open.plan))),
                }
            });
            press = footer(ui, open, (&pages, download_on(&open.rows, downloads)), i18n);
        });
        press
    }
}

/// Whether a page that depends on this computer is asked at this start (`first_start::at_start`):
/// the desktop icon (#210) and the default app (#325) on Windows; the app of the PDF documents
/// (#396) where it can be chosen and is not EyeCanSee yet.
fn asked(page: Page) -> bool {
    match page {
        Page::Welcome | Page::Addons => true,
        Page::Desktop => crate::desktop_icon::ask_at_start(),
        Page::Default => crate::default_app::ask_at_start(),
        Page::PdfDefault if cfg!(windows) => crate::default_app::ask_at_start() && !crate::default_app::opens_pdfs(),
        Page::PdfDefault => crate::pdf_default::ask_at_start(),
        // Told apart by `first_start_count::plan`, not asked here.
        Page::Count => false,
    }
}

/// The title of a page: bold and larger than the windows' headings, centred by the caller.
pub(crate) fn title(text: String) -> egui::RichText {
    egui::RichText::new(text).font(egui::FontId::new(22.0, egui::FontFamily::Name(crate::BOLD.into())))
}

/// Logo and welcome, then language and colors in two cards side by side.
fn welcome(ui: &mut egui::Ui, logo: egui::TextureId, s: &mut crate::settings::Settings, i18n: &crate::i18n::I18n, languages: &[(&'static str, String)]) {
    ui.vertical_centered(|ui| {
        ui.add_space(20.0 + AIR / 2.0);
        ui.image((logo, egui::vec2(LOGO, LOGO)));
        ui.add_space(16.0);
        ui.label(title(i18n.t("first-start-welcome")));
        ui.add_space(6.0);
        ui.label(i18n.t("first-start-welcome-text"));
    });
    ui.add_space(22.0);
    let gap = 12.0;
    let width = (ui.available_width() - gap) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        card(ui, width, &i18n.t("opt-language"), |ui| {
            for (value, name) in crate::app_dialogs::language_choices(i18n, languages) {
                if choice(ui, s.language == value, &name, None) {
                    s.language = value;
                }
            }
        });
        card(ui, width, &i18n.t("opt-theme"), |ui| {
            for (value, name) in crate::app_dialogs::theme_choices(i18n) {
                if choice(ui, s.theme == value, &name, Some(value)) {
                    s.theme = value;
                }
            }
        });
    });
    // The last line in the middle of what is left.
    ui.centered_and_justified(|ui| ui.label(egui::RichText::new(i18n.t("first-start-welcome-later")).weak()));
}

/// A card of the welcome page, `width` wide: its name in bold and its choices, which scroll when
/// they are more than `CHOICES` (a language more).
fn card(ui: &mut egui::Ui, width: f32, name: &str, choices: impl FnOnce(&mut egui::Ui)) {
    crate::theme::titled_card(ui, width, name, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let height = CHOICES * CHOICE + (CHOICES - 1.0) * 2.0;
        egui::ScrollArea::vertical().id_salt(name).max_height(height).auto_shrink([false, false]).show_follow(ui, choices);
    });
}

/// One choice of a card, the whole row to click: the round mark, its name and, for the colors,
/// their picture. True when it is clicked.
fn choice(ui: &mut egui::Ui, selected: bool, name: &str, sample: Option<ThemeChoice>) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CHOICE), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, name));
    if !ui.is_rect_visible(rect) {
        return response.clicked();
    }
    let v = ui.visuals();
    let (accent, painter) = (crate::theme::accent(v), ui.painter());
    if selected {
        painter.rect(rect, 6, crate::theme::tile_selected(v), egui::Stroke::new(1.0, accent), egui::StrokeKind::Inside);
    } else if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 6, v.widgets.hovered.weak_bg_fill);
    }
    let mark = egui::pos2(rect.left() + 17.0, rect.center().y);
    let ring = if selected { accent } else { crate::theme::tile(v).1 };
    painter.circle(mark, 7.0, v.extreme_bg_color, egui::Stroke::new(1.5, ring));
    if selected {
        painter.circle_filled(mark, 3.5, accent);
    }
    let picture = egui::Rect::from_center_size(egui::pos2(rect.right() - 28.0, rect.center().y), egui::vec2(34.0, 22.0));
    let room = if sample.is_some() { picture.left() - 8.0 } else { rect.right() - 8.0 } - (mark.x + 17.0);
    let text = egui::RichText::new(name).color(if selected { v.strong_text_color() } else { v.text_color() });
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Truncate), room, egui::TextStyle::Body);
    painter.galley(egui::pos2(mark.x + 17.0, rect.center().y - galley.size().y / 2.0), galley, v.text_color());
    match sample {
        Some(ThemeChoice::System) => {
            theme_sample(painter, picture, false);
            theme_sample(&painter.with_clip_rect(picture.with_min_x(picture.center().x)), picture, true);
        }
        Some(theme) => theme_sample(painter, picture, theme == ThemeChoice::Dark),
        None => {}
    }
    response.clicked()
}

/// EyeCanSee in small with a theme's colours: the grid, the panel at its left and the blue bar at
/// the bottom.
fn theme_sample(painter: &egui::Painter, rect: egui::Rect, dark: bool) {
    let [grid, panel, bar, edge] = crate::theme::sample(dark);
    let r = 4;
    painter.rect_filled(rect, r, grid);
    let left = rect.with_max_x(rect.left() + 11.0);
    painter.rect_filled(left, egui::CornerRadius { nw: r, sw: r, ne: 0, se: 0 }, panel);
    let bottom = rect.with_min_y(rect.bottom() - 5.0);
    painter.rect_filled(bottom, egui::CornerRadius { sw: r, se: r, nw: 0, ne: 0 }, bar);
    painter.rect_stroke(rect, r, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
}

/// The sentence under the title and the last lines of the add-ons page: on the first start what
/// the add-ons are; shown alone, why it opened, for `n` cards (CU2).
fn addons_texts(i18n: &crate::i18n::I18n, why: Option<crate::first_start::Why>, n: usize) -> (String, String) {
    match why {
        Some(why) => (i18n.t_args("first-start-addons-why", &[("what", why.what()), ("n", &n.to_string())]), i18n.t("first-start-addons-alone-later")),
        None => (i18n.t("first-start-addons-text"), i18n.t("first-start-addons-later")),
    }
}

/// The add-ons, one card each, with a box to tick; `paged`: after the welcome page, as tall as
/// that one, the last lines at the bottom; `why`: why the page shown alone opened.
fn addons(ui: &mut egui::Ui, rows: &mut [(Addon, Have, bool)], downloads: &crate::downloads::Downloads, i18n: &crate::i18n::I18n, (paged, why): (bool, Option<crate::first_start::Why>)) {
    let (text, later) = addons_texts(i18n, why, rows.len());
    ui.vertical_centered(|ui| {
        ui.add_space(24.0);
        ui.label(title(i18n.t("first-start-addons")));
        ui.add_space(6.0);
        // Centred with even lines, as the last lines and the question (CAC).
        crate::balanced::label(ui, text);
    });
    ui.add_space(18.0);
    let later = egui::RichText::new(later).weak();
    // Rows past the room (four on Windows after the welcome page, #389) are reached by
    // scrolling, with a bar that shows it without the pointer over it, as in Options.
    let mut list = |ui: &mut egui::Ui| {
        let area = egui::ScrollArea::vertical().max_height(ui.available_height().min(BODY)).auto_shrink([false, true]);
        crate::theme::solid_bars(ui, area, |ui| {
            for (i, (a, have, ticked)) in rows.iter_mut().enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                let slot = downloads.get(a.component.kind);
                crate::addons_ui::row(ui, (a, have), slot, i18n, crate::addons_ui::Control::Tick(ticked));
            }
            crate::confirm::follow_focus(ui);
        });
    };
    if paged {
        // From the bottom: the last lines, then the rows in what is left above them.
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.add_space(16.0);
            crate::balanced::label(ui, later);
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), list);
        });
    } else {
        list(ui);
        ui.add_space(14.0);
        ui.vertical_centered(|ui| crate::balanced::label(ui, later));
        ui.add_space(16.0);
    }
}

/// Download is on with a ticked card that can go now: off while it downloads, on again when a
/// download failed (Piero, 5/12).
fn download_on(rows: &[(Addon, Have, bool)], downloads: &Downloads) -> bool {
    rows.iter().any(|r| r.2 && crate::addons_ui::can_download(&r.1, downloads.get(r.0.component.kind)))
}

#[cfg(test)]
mod tests;
#[cfg(all(test, not(windows), feature = "pdf"))]
mod pdf_tests;
#[cfg(all(test, not(windows), feature = "pdf"))]
mod failed_tests;
