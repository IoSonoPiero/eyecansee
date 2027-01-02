//! The additional formats (ImageMagick, `component::MAGICK`, on Windows only, #389) offered for
//! download: a card in the viewer on a file that could not be read without them, and a red button
//! in the menu bar while the open folder has files only they open, the viewer shows such a card,
//! or a Save just said they are missing (a PSD saved over itself). As the CAD engine's
//! (`cad_engine`). Once downloaded they are used straight away: the thumbnails and the viewer's
//! picture that failed without them are made again. A file that still does not open then shows
//! its real error (`decode::magick_after`), not the offer again.

use eframe::egui;

use crate::App;
use crate::cad_engine::State;
use crate::component::Component;
use crate::decode::MAGICK_MISSING;

/// The add-on offered on this system: on Windows the downloaded ImageMagick, elsewhere none
/// (ImageMagick comes with the program). In the tests, while ImageMagick is taken as missing on
/// the test's thread (`decode::pretend_magick_missing`), a stand-in, so the offer can be tried on
/// Linux.
pub(crate) fn offered() -> Option<Component> {
    #[cfg(test)]
    if !crate::decode::magick_present() {
        return crate::component::OCCT.map(|c| Component { kind: "magick", ..c });
    }
    crate::component::MAGICK
}

#[cfg(test)]
thread_local! {
    /// Calls of `needs` on this thread (audit 6/12 P.1: the menu bar asked it of every file of the
    /// folder at every frame).
    pub static NEEDS_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A file of a format only ImageMagick opens (`decode::is_magick`), while it is offered and not
/// there: its thumbnail is not read for nothing, whole, from a phone or a server.
pub(crate) fn needs(name: &str) -> bool {
    #[cfg(test)]
    NEEDS_ASKED.with(|n| n.set(n.get() + 1));
    crate::decode::is_magick(name) && offered().is_some() && !crate::decode::magick_present()
}

/// A picture with a reader of its own that could not open it (`e`), without the additional
/// formats: its true error stays, and the viewer offers them under it as a last try (Piero,
/// 6/12/2026); not for a picture too large, nor for models, drawings, videos, nor for a Canon CR3,
/// which they never read (`App::magick_may_help` for one under another name).
pub(crate) fn may_help(name: &str, e: &str) -> bool {
    reader_failed(name, e) && offered().is_some() && !crate::decode::magick_present()
}

/// `e` said by the reader of picture `name`, not by the way to it: a file that could not be read
/// (gone, refused, a phone or a server lost) comes as `id\u{1}detail` (`loader::with_id`), and
/// ImageMagick would not help there. A photo said damaged comes so too (VISROV), and is still tried; not
/// a RAW refused (D532).
fn reader_failed(name: &str, e: &str) -> bool {
    let damaged = e == crate::fault::said(crate::fault::JOB_UNREADABLE, "") && !crate::decode::is_raw(name);
    e != MAGICK_MISSING
        && e != crate::occt::MISSING
        && (damaged || !e.contains('\u{1}'))
        && !crate::pixel_limit::is_too_large(e)
        && crate::view_memory::need_of(e).is_none()
        && crate::decode::is_image(name)
        && !crate::decode::is_cr3_name(name)
        && !crate::model::is_model(name)
        && !crate::cad::is_cad(name)
}

/// Whether the menu bar offers the download: the open folder has a file that needs it, the
/// viewer's file failed for want of it, or a Save just said it is missing.
fn wanted(folder_needs: bool, viewer_error: Option<&str>, save_said: bool) -> bool {
    folder_needs || viewer_error == Some(MAGICK_MISSING) || save_said
}

impl App {
    /// `may_help` for the file at `path`, once read: a Canon CR3 under another name is not
    /// offered the additional formats either.
    pub(crate) fn magick_may_help(&self, path: &str, e: &str) -> bool {
        may_help(path, e) && !crate::decode::is_cr3_name(self.real_name(path))
    }

    fn magick_state(&mut self, ctx: &egui::Context) -> State {
        let (state, ended) = crate::cad_engine::download_state(&mut self.downloads.magick, ctx);
        if ended {
            self.magick_arrived();
        }
        state
    }

    /// There now: the thumbnails and the viewer's picture that failed without it are made again,
    /// only those; and the pictures the viewer could not open with their own reader, tried once
    /// more (`may_help`).
    fn magick_arrived(&mut self) {
        self.downloads.magick_wanted = false;
        let files = self.files();
        let again = |i: &usize, e: &String| e == MAGICK_MISSING || files.get(*i).is_some_and(|f| reader_failed(&f.path, e));
        let failed: Vec<String> = self.thumbs.iter().filter(|(i, t)| matches!(t, Err(e) if again(i, e))).filter_map(|(i, _)| files.get(*i).map(|f| f.path.clone())).collect();
        let tried: Vec<usize> = self.full.iter().filter(|(i, r)| matches!(r, Err(e) if again(i, e) && e != MAGICK_MISSING)).map(|(i, _)| *i).collect();
        self.on_forgotten(failed);
        crate::cad_engine::drop_missing(&mut self.full, MAGICK_MISSING);
        // The pages of a TIFF that could not be read.
        for seq in self.frames.read.values() {
            if let crate::frames::Sequence::Pages(pages) = &**seq {
                pages.try_again();
            }
        }
        for i in tried {
            self.full.remove(&i);
        }
    }

    fn magick_download(&mut self, ctx: &egui::Context) {
        let Some(c) = offered() else { return };
        let ctx = ctx.clone();
        self.downloads.magick = Some(crate::component::start(c, move || ctx.request_repaint()));
    }

    /// In the viewer, on a file that could not be read without the additional formats.
    pub(crate) fn magick_card(&mut self, ui: &mut egui::Ui) {
        let Some(c) = offered() else { return };
        let state = self.magick_state(ui.ctx());
        let ask = crate::component::button_id(&c, "magick-ask", "magick-ask-update");
        let button = crate::component::button_id(&c, "magick-button", "magick-update-button");
        if self.offer_card(ui, &c, &state, ["addon-magick", ask, button]) {
            self.magick_download(ui.ctx());
        }
    }

    /// In the viewer, on a picture its own reader could not open, without the additional formats
    /// (`may_help`): its true error as always, and under it their download, as a last try.
    pub(crate) fn magick_try(&mut self, ui: &mut egui::Ui, error: &str) {
        let Some(c) = offered() else { return };
        let state = self.magick_state(ui.ctx());
        let mut download = false;
        ui.scope(|ui| {
            crate::theme::on_dark(ui);
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() / 2.0 - 40.0).max(0.0));
                ui.add(egui::Label::new(crate::error_bar::short_text(ui, error).size(18.0)).truncate().selectable(false));
                ui.add_space(14.0);
                let id = crate::component::button_id(&c, "magick-button", "magick-update-button");
                download = self.offer_tail(ui, &c, &state, id, false);
            });
        });
        if download {
            self.magick_download(ui.ctx());
        }
    }

    /// In the menu bar, as the CAD engine's (`wanted`).
    pub(crate) fn magick_bar(&mut self, ui: &mut egui::Ui) {
        let Some(c) = offered() else { return };
        // Every frame: the end of the download makes the failed pictures again, also when nothing
        // on screen asks for it any more.
        if self.downloads.magick.is_some() {
            self.magick_state(ui.ctx());
        }
        if crate::decode::magick_present() {
            return;
        }
        // The folder's files looked at once, not at every frame (audit 6/12 P.1).
        let folder = self.listings.get(&self.dir).and_then(|l| l.as_ref().ok()).is_some_and(|l| l.kinds().magick);
        let viewer = self.viewing.and_then(|i| self.full.get(&i)).and_then(|r| r.as_ref().err()).map(String::as_str);
        if !wanted(folder, viewer, self.downloads.magick_wanted) {
            return;
        }
        let state = self.magick_state(ui.ctx());
        // Pointed at: what they are for. "To open this file" would say nothing of a folder or a Save.
        let button = crate::component::button_id(&c, "magick-button", "magick-update-button");
        if self.offer_bar(ui, &c, state, "addon-magick-about", button) {
            self.magick_download(ui.ctx());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offered_only_when_wanted() {
        assert!(!wanted(false, None, false));
        assert!(!wanted(false, Some("broken file"), false));
        assert!(wanted(false, Some(MAGICK_MISSING), false), "the viewer's file");
        assert!(wanted(true, None, false), "the folder's files");
        assert!(wanted(false, None, true), "a Save");
    }

    /// A file not read for want of the additional formats: the viewer shows the card with their
    /// download, the bar no error; once downloaded, the picture and the thumbnail that failed are
    /// made again (they are dropped, then read anew).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn card_then_download_reads_again() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("magick_addon::tests::card_then_download_reads_again") {
            return;
        }
        let dir = folder("magick-card", &["a.png"]);
        let mut h = Harness::new(&dir);
        h.app.i18n = crate::i18n::I18n::new("en");
        let _missing = crate::decode::pretend_magick_missing();
        h.app.activate(0);
        h.until(|app| app.zoom_of == Some(0), "a.png shown");
        h.app.full.insert(0, Err(MAGICK_MISSING.into()));
        h.app.thumbs.insert(0, Err(MAGICK_MISSING.into()));
        h.keep_painted = true;
        h.frame(Vec::new());
        let texts: Vec<&str> = h.painted.iter().map(|(t, _)| t.as_str()).collect();
        assert!(texts.iter().any(|t| t.contains("Opening this file needs the additional formats, downloaded once: ")), "the card: {texts:?}");
        assert!(texts.iter().any(|t| t.starts_with("Download the additional formats (")), "its button: {texts:?}");
        assert_eq!(h.app.viewer_error(), None, "the card says it, not the bar");
        let arrived = std::sync::Arc::new(crate::component::Download::default());
        *arrived.result.lock().unwrap() = Some(Ok(()));
        h.app.downloads.magick = Some(arrived);
        h.frame(Vec::new());
        assert!(h.app.downloads.magick.is_none());
        let missing = |r: Option<&Result<crate::mipmap::Picture, String>>| matches!(r, Some(Err(e)) if e == MAGICK_MISSING);
        assert!(!missing(h.app.full.get(&0)) && !missing(h.app.thumbs.get(&0)), "made again");
    }

    /// A picture its own reader could not open, without the additional formats: the true error
    /// in the bar and in the middle, not "Opening this file needs the additional formats", and
    /// their download under it; once downloaded, the picture is tried again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn true_error_with_the_download_under_it() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("magick_addon::tests::true_error_with_the_download_under_it") {
            return;
        }
        let dir = folder("magick-try", &["a.png"]);
        let mut h = Harness::new(&dir);
        h.app.i18n = crate::i18n::I18n::new("en");
        let _missing = crate::decode::pretend_magick_missing();
        h.app.activate(0);
        h.until(|app| app.zoom_of == Some(0), "a.png shown");
        let broken = "Format error decoding Png: CRC error: expected 0x1 have 0x2";
        h.app.full.insert(0, Err(broken.into()));
        h.app.thumbs.insert(0, Err(broken.into()));
        h.keep_painted = true;
        h.frame(Vec::new());
        let texts: Vec<&str> = h.painted.iter().map(|(t, _)| t.as_str()).collect();
        assert!(!texts.iter().any(|t| t.contains("needs the additional formats")), "not the offer's sentence: {texts:?}");
        assert!(texts.iter().any(|t| t.starts_with("Download the additional formats (")), "the download under it: {texts:?}");
        let bar = h.app.viewer_error().unwrap_or_default();
        assert!(bar.contains("CRC error"), "the true error in the bar: {bar}");
        let arrived = std::sync::Arc::new(crate::component::Download::default());
        *arrived.result.lock().unwrap() = Some(Ok(()));
        h.app.downloads.magick = Some(arrived);
        h.frame(Vec::new());
        assert!(!matches!(h.app.full.get(&0), Some(Err(e)) if e == broken), "tried again");
        assert!(!matches!(h.app.thumbs.get(&0), Some(Err(e)) if e == broken), "its thumbnail too");
    }

    /// A Canon CR3 its reader could not open, under its own name or another, without the additional
    /// formats: its error alone, not their download, which would not open it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_cr3_is_not_offered_the_download() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("magick_addon::tests::a_cr3_is_not_offered_the_download") {
            return;
        }
        let dir = folder("magick-cr3", &["a.cr3", "b.jpg"]);
        for name in ["a.cr3", "b.jpg"] {
            std::fs::write(dir.join(name), crate::decode::cr3_start()).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.app.i18n = crate::i18n::I18n::new("en");
        let _missing = crate::decode::pretend_magick_missing();
        h.keep_painted = true;
        for (i, name) in ["a.cr3", "b.jpg"].into_iter().enumerate() {
            h.app.activate(i);
            h.until(|app| app.full.contains_key(&i), "read");
            // Said by its reader on this thread's terms: the loader's threads have ImageMagick here.
            let e = crate::decode::decode(&crate::decode::cr3_start(), name).unwrap_err();
            h.app.full.insert(i, Err(e));
            h.frame(Vec::new());
            let texts: Vec<&str> = h.painted.iter().map(|(t, _)| t.as_str()).collect();
            assert!(!texts.iter().any(|t| t.contains("additional formats")), "{name}: {texts:?}");
            let said = h.app.viewer_error().unwrap_or_default();
            assert!(said.starts_with(&format!("Cannot open {name}")), "{said}");
        }
    }

    #[test]
    fn may_help_only_a_picture_with_a_reader_of_its_own() {
        assert!(!may_help("a.jpg", "broken"), "ImageMagick here");
        let _missing = crate::decode::pretend_magick_missing();
        assert!(may_help("a.jpg", "broken"));
        assert!(!may_help("a.xcf", MAGICK_MISSING), "the offer's card instead");
        assert!(!may_help("a.jpg", &crate::pixel_limit::check(60000, 60000).unwrap_err()));
        assert!(!may_help("a.stl", "broken") && !may_help("a.dxf", "broken") && !may_help("a.mp4", "broken"));
        // A photo said damaged (VISROV), as before it was; not a RAW refused (D532).
        let damaged = crate::fault::said(crate::fault::JOB_UNREADABLE, "");
        assert!(may_help("a.jpg", &damaged) && !may_help("a.nef", &damaged) && !may_help("a.step", &damaged));
        // Not read at all: gone, refused, a server lost.
        assert!(!may_help("a.jpg", "error-not-found\u{1}a.jpg") && !may_help("a.jpg", "error-detail\u{1}connection reset"));
    }

    /// Audit 6/12 P.1: the menu bar's buttons of the additional formats and of the CAD engine
    /// look at the folder's files once, not at every frame (300 files here; with 20,000 on Windows
    /// it was about 4 ms a frame).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn bar_looks_at_the_folder_once() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("magick_addon::tests::bar_looks_at_the_folder_once") {
            return;
        }
        const N: usize = 300;
        let names: Vec<String> = (0..N).map(|i| format!("p{i:03}.png")).collect();
        let mut h = Harness::new(&folder("bar-once", &names.iter().map(String::as_str).collect::<Vec<_>>()));
        let _missing = crate::decode::pretend_magick_missing();
        h.until(|app| app.files().len() == N && app.listing_pending.is_empty(), "the folder listed");
        h.frame(Vec::new());
        NEEDS_ASKED.with(|n| n.set(0));
        crate::occt::NEEDS_ASKED.with(|n| n.set(0));
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let asked = (NEEDS_ASKED.with(std::cell::Cell::get), crate::occt::NEEDS_ASKED.with(std::cell::Cell::get));
        assert_eq!(asked, (0, 0), "files of a folder of {N} asked in three frames (additional formats, CAD engine)");
    }

    /// Audit 6/12 P.1, the cost: the question of the menu bar's two buttons (additional formats,
    /// CAD engine) on a folder of 20,000 JPEG files, the worst case (no file ends the search), as
    /// before (every file asked at every frame) and now (looked at once, then kept with the
    /// listing). Only printed: `cargo test --release bar_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measure of time, printed with --nocapture"]
    fn bar_cost() {
        use crate::source::{File, Listing};
        use std::time::Instant;
        const FILES: usize = 20_000;
        const CALLS: u32 = 200;
        let _missing = crate::decode::pretend_magick_missing();
        let mut l = Listing::default();
        l.files.extend((0..FILES).map(|i| File { path: format!("/photos/photo {i:05}.jpg"), size: 1, modified: String::new() }));
        let per_call = |ask: &dyn Fn() -> bool| {
            let t = Instant::now();
            for _ in 0..CALLS {
                std::hint::black_box(ask());
            }
            t.elapsed() / CALLS
        };
        let before = per_call(&|| l.files.iter().any(|f| needs(&f.path)) | l.files.iter().any(|f| crate::occt::needs_engine(&f.path)));
        let t = Instant::now();
        let first = l.kinds();
        let once = t.elapsed();
        let after = per_call(&|| l.kinds().magick | (l.kinds().occt && !crate::occt::available()));
        println!("{FILES} files: before {before:?} a frame; now {once:?} once per listing, then {after:?} a frame");
        assert!(!first.magick && !first.occt);
    }

    /// The bar's buttons in the same cases as before they were worked out once: a folder with a
    /// file only the additional formats open, or a STEP, shows them; one without, not; another
    /// folder, or a file renamed into such a kind, is looked at again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn bar_shown_as_before() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("magick_addon::tests::bar_shown_as_before") {
            return;
        }
        let rare = folder("bar-cases/rare", &["a.png", "b.xcf", "c.step"]);
        let plain = folder("bar-cases/plain", &["a.png", "b.png"]);
        let mut h = Harness::new(&rare);
        h.app.i18n = crate::i18n::I18n::new("en");
        let _missing = crate::decode::pretend_magick_missing();
        h.keep_painted = true;
        let shown = |h: &mut Harness| {
            h.frame(Vec::new());
            let has = |p: &str| h.painted.iter().any(|(t, _)| t.starts_with(p));
            (has("Download the additional formats ("), has("Download the CAD engine ("))
        };
        assert_eq!(shown(&mut h), (true, true), "a folder with an XCF and a STEP");
        let rare_dir = h.app.dir.clone();
        let plain_dir = rare_dir.replace("/rare/", "/plain/");
        h.app.set_dir(plain_dir.clone());
        h.until(|app| app.dir == plain_dir && app.files().len() == 2 && app.listing_pending.is_empty(), "the plain folder listed");
        assert_eq!(shown(&mut h), (false, false), "a folder of PNG files");
        // Renamed as F2 does: on the disk, then in the listing, which is read again.
        let rename = |h: &mut Harness, old: &str, new: &str| {
            std::fs::rename(plain.join(old), plain.join(new)).unwrap();
            h.app.renamed(&format!("{plain_dir}{old}"), &format!("{plain_dir}{new}"));
            h.until(|app| app.listing_pending.is_empty(), "the folder read again");
            shown(h)
        };
        assert_eq!(rename(&mut h, "a.png", "a.xcf"), (true, false), "a PNG renamed into an XCF");
        assert_eq!(rename(&mut h, "b.png", "b.stp"), (true, true), "and another into a STEP");
        h.app.set_dir(rare_dir.clone());
        h.until(|app| app.dir == rare_dir && app.files().len() == 3 && app.listing_pending.is_empty(), "back in the first folder");
        assert_eq!(shown(&mut h), (true, true), "back in the first folder");
    }

    /// Where ImageMagick comes with the program (Linux) nothing is offered and no file waits for
    /// it; without it an XCF waits, a JPEG never.
    #[test]
    fn needs_only_without_it() {
        assert_eq!(offered().is_some(), cfg!(all(windows, feature = "magick")));
        if !cfg!(windows) {
            assert!(!needs("a.xcf"));
        }
        let _missing = crate::decode::pretend_magick_missing();
        assert!(offered().is_some());
        assert_eq!(needs("a.xcf"), cfg!(feature = "magick"));
        assert!(!needs("a.jpg"));
    }
}
