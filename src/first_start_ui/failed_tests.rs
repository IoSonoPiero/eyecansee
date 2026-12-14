//! The whole app, without a screen: a download still under way when the first-start window is
//! closed, which then fails, is said in the bar at the bottom. Nothing said it before: the card
//! with its error had gone with the window.

use super::tests::{at_page, pages};
use super::*;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::component::Download;
use crate::first_start::How;

/// The add-ons page alone, FFmpeg and the PDF engine in it, `ticked` as said.
fn opened(h: &mut Harness, ticked: bool) {
    h.app.error = None;
    h.app.downloads = Downloads::default();
    let rows: Vec<_> = crate::component::addons().into_iter().filter(|a| ["ffmpeg", "pdf-engine"].contains(&a.component.kind)).map(|a| (a, Have::Missing, ticked)).collect();
    assert_eq!(rows.len(), 2);
    h.app.first_start = Some(at_page(pages(&[Page::Addons], &rows), 0, rows));
    h.frame(Vec::new());
}

/// The download of `kind`, under way until `end` is called with it.
fn under_way(h: &mut Harness, kind: &str) -> std::sync::Arc<Download> {
    let d = std::sync::Arc::new(Download::default());
    *h.app.downloads.slot(kind).unwrap() = Some(d.clone());
    h.frame(Vec::new());
    d
}

fn end(h: &mut Harness, d: &Download, result: Result<(), String>) {
    *d.result.lock().unwrap() = Some(result);
    h.frame(Vec::new());
}

#[test]
fn a_download_that_fails_after_the_window_is_closed_is_said() {
    if own_folder("first_start_ui::failed_tests::a_download_that_fails_after_the_window_is_closed_is_said") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-failed", &["a.png"]));
    h.frame(Vec::new());
    let failed = || Err("made up".to_string());
    for (lang, one, both) in [
        ("en", "The download failed: PDF engine. You can try again from Tools > Options… > Add-ons.", "The download failed: FFmpeg, PDF engine. You can try again from Tools > Options… > Add-ons."),
        ("it", "Scaricamento non riuscito: Motore PDF. Puoi riprovare da Strumenti > Opzioni… > Componenti aggiuntivi.", "Scaricamento non riuscito: FFmpeg, Motore PDF. Puoi riprovare da Strumenti > Opzioni… > Componenti aggiuntivi."),
    ] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        // Closed with one under way, which fails later.
        opened(&mut h, false);
        let pdf = under_way(&mut h, "pdf-engine");
        h.app.first_start_leave(How::Done);
        h.frame(Vec::new());
        assert!(h.app.first_start.is_none() && h.app.error.is_none(), "{lang}: still under way");
        end(&mut h, &pdf, failed());
        assert_eq!(h.app.error.as_deref(), Some(one), "{lang}");
        // Said once: closed with the ✕ it does not come back.
        h.app.error = None;
        h.frame(Vec::new());
        assert_eq!(h.app.error, None, "{lang}: said again");
        // Two that fail one after the other: the second message names both.
        opened(&mut h, false);
        let (ffmpeg, pdf) = (under_way(&mut h, "ffmpeg"), under_way(&mut h, "pdf-engine"));
        h.app.first_start_leave(How::Other);
        end(&mut h, &pdf, failed());
        assert_eq!(h.app.error.as_deref(), Some(one), "{lang}: the first");
        end(&mut h, &ffmpeg, failed());
        assert_eq!(h.app.error.as_deref(), Some(both), "{lang}: both");
    }
}

/// Close without downloading leaves the ticked ones behind, not the one already under way.
#[test]
fn also_after_close_without_downloading() {
    if own_folder("first_start_ui::failed_tests::also_after_close_without_downloading") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-left", &["a.png"]));
    h.app.i18n = crate::i18n::I18n::new("en");
    h.frame(Vec::new());
    opened(&mut h, true);
    let pdf = under_way(&mut h, "pdf-engine");
    h.app.first_start_leave(How::Done);
    assert!(h.app.first_start.as_ref().is_some_and(Open::asking), "FFmpeg ticked and not downloaded: asks");
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.key(egui::Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.first_start.is_none(), "Close without downloading");
    end(&mut h, &pdf, Err("made up".into()));
    assert!(h.app.error.as_deref().is_some_and(|e| e.starts_with("The download failed: PDF engine. ")), "{:?}", h.app.error);
}

/// Nothing in the bar for a download that arrives, nor for one that failed with the window open:
/// its card said it.
#[test]
fn arrived_or_already_said_is_not_said() {
    if own_folder("first_start_ui::failed_tests::arrived_or_already_said_is_not_said") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-arrived", &["a.png"]));
    h.frame(Vec::new());
    opened(&mut h, false);
    let pdf = under_way(&mut h, "pdf-engine");
    h.app.first_start_leave(How::Done);
    end(&mut h, &pdf, Ok(()));
    assert_eq!(h.app.error, None, "arrived");
    opened(&mut h, false);
    let pdf = under_way(&mut h, "pdf-engine");
    end(&mut h, &pdf, Err("made up".into()));
    assert!(h.app.first_start.is_some() && h.app.error.is_none(), "its card says it");
    h.app.first_start_leave(How::Done);
    h.frame(Vec::new());
    assert!(h.app.first_start.is_none() && h.app.error.is_none(), "already said");
}
