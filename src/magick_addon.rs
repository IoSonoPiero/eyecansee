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

/// A file of a format only ImageMagick opens (`decode::is_magick`), while it is offered and not
/// there: its thumbnail is not read for nothing, whole, from a phone or a server.
pub(crate) fn needs(name: &str) -> bool {
    crate::decode::is_magick(name) && offered().is_some() && !crate::decode::magick_present()
}

/// Whether the menu bar offers the download: the open folder has a file that needs it, the
/// viewer's file failed for want of it, or a Save just said it is missing.
fn wanted(folder_needs: bool, viewer_error: Option<&str>, save_said: bool) -> bool {
    folder_needs || viewer_error == Some(MAGICK_MISSING) || save_said
}

impl App {
    fn magick_state(&mut self, ctx: &egui::Context) -> State {
        let (state, ended) = crate::cad_engine::download_state(&mut self.downloads.magick, ctx);
        if ended {
            self.magick_arrived();
        }
        state
    }

    /// There now: the thumbnails and the viewer's picture that failed without it are made again,
    /// only those.
    fn magick_arrived(&mut self) {
        self.downloads.magick_wanted = false;
        let files = self.files();
        let failed: Vec<String> = self.thumbs.iter().filter(|(_, t)| matches!(t, Err(e) if e == MAGICK_MISSING)).filter_map(|(i, _)| files.get(*i).map(|f| f.path.clone())).collect();
        self.on_forgotten(failed);
        crate::cad_engine::drop_missing(&mut self.full, MAGICK_MISSING);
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
        let folder = self.listings.get(&self.dir).and_then(|l| l.as_ref().ok()).is_some_and(|l| l.files.iter().any(|f| needs(&f.path)));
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
