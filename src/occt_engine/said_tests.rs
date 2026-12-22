//! What the user reads of a model the CAD engine did not give, in both languages, on every system.

use super::*;
use crate::i18n::I18n;

/// The new messages, in the viewer, in the lists and on the thumbnail.
#[test]
fn said_to_the_user() {
    let (en, it) = (I18n::new("en"), I18n::new("it"));
    let late = timeout(Use::Viewer.wait());
    assert_eq!(en.load_error(&late), "The CAD engine took too long on this model and was stopped (after 120 seconds).");
    assert_eq!(it.load_error(&late), "Il motore CAD ci ha messo troppo con questo modello ed è stato fermato (dopo 120 secondi).");
    assert_eq!(en.brief_load(&late).as_deref(), Some("took too long to read"));
    assert_eq!(it.brief_load(&late).as_deref(), Some("lettura troppo lunga"));
    assert_eq!(en.load_error(&memory()), "The model needs more memory than the CAD engine may use.");
    assert_eq!(it.load_error(&memory()), "Il modello richiede più memoria di quella che il motore CAD può usare.");
    assert_eq!(en.brief_load(&memory()).as_deref(), Some("needs too much memory"));
    assert_eq!(it.brief_load(&memory()).as_deref(), Some("richiede troppa memoria"));
    assert_eq!(en.cannot_load("a.step", &late), "Cannot open a.step\nThe CAD engine took too long on this model and was stopped (after 120 seconds).");
    let (id, detail) = late.split_once('\u{1}').unwrap();
    assert_eq!(en.error_md(id, detail), crate::save_dialogs::md(&en.load_error(&late)));
    for e in [late.as_str(), &memory()] {
        assert_eq!(crate::grid::too_large_sign(e), Some(crate::icons::Icon::Model), "{e}");
    }
}

/// An engine that ended on the model, or did not start: in the user's language wherever a model that
/// does not open is said, never the English that goes to the log ("the CAD engine gave no answer: it
/// ended", 22/12); not taken for a model too large.
#[test]
fn an_engine_that_gave_no_answer() {
    for (lang, error, words) in [
        ("it", unreadable(), "il file è rovinato o non si legge"),
        ("en", unreadable(), "the file is damaged or cannot be read"),
        ("it", not_working("made up"), "errore imprevisto"),
        ("en", not_working("made up"), "unexpected error"),
    ] {
        let i18n = I18n::new(lang);
        let cannot = if lang == "it" { "Impossibile aprire a.step" } else { "Cannot open a.step" };
        // The viewer; the end of a conversion, with nothing apart for Copy; the list of an export.
        assert_eq!(i18n.cannot_load("a.step", &error), format!("{cannot}\n{words}"));
        assert_eq!(i18n.not_opened("a.step", &error), (format!("{cannot}\n{words}"), None));
        assert_eq!(i18n.brief_load(&error).as_deref(), Some(words));
        // An image not copied (`copy_image`), and a message window.
        assert_eq!(i18n.load_error(&error), words);
        let (id, detail) = error.split_once('\u{1}').unwrap();
        assert_eq!(i18n.error_md(id, detail), words);
        assert_eq!(crate::grid::too_large_sign(&error), None);
    }
}

/// Everything the engine may say after `error` (`tools/occt/`), and a newer one: why in the user's
/// language, never its English (INGMOT, 22/12).
#[test]
fn the_engines_words_are_not_shown() {
    let (en, it) = (I18n::new("en"), I18n::new("it"));
    let damaged = ("the file is damaged or cannot be read", "il file è rovinato o non si legge");
    let ours = ("unexpected error", "errore imprevisto");
    for (text, (in_en, in_it)) in [
        ("not a STEP file, or damaged", damaged),
        ("nothing could be read from the STEP file", damaged),
        ("not an IGES file, or damaged", damaged),
        ("nothing could be read from the IGES file", damaged),
        ("not a BREP file, or damaged", damaged),
        ("CAD engine: Standard_ConstructionError: made up", damaged),
        ("CAD engine: unknown error", damaged),
        ("made up by a newer engine (os error 13)", damaged),
        ("", damaged),
        ("no surfaces in the file", ("The model has no surfaces to show.", "Il modello non ha superfici da mostrare.")),
        ("out of memory", ("The model needs more memory than the CAD engine may use.", "Il modello richiede più memoria di quella che il motore CAD può usare.")),
        ("the CAD engine was started without a file", ours),
        ("the CAD engine was started with an unknown kind of file", ours),
    ] {
        let e = engine_error(text);
        assert_eq!((en.load_error(&e).as_str(), it.load_error(&e).as_str()), (in_en, in_it), "{text}");
        assert_eq!(it.cannot_load("a.step", &e), format!("Impossibile aprire a.step\n{in_it}"), "{text}");
        assert_eq!(it.not_opened("a.step", &e).1, None, "{text}");
        assert!(it.brief_load(&e).is_some() && en.brief_load(&e).is_some(), "{text}");
        let (id, detail) = e.split_once('\u{1}').unwrap();
        assert_eq!(crate::save_dialogs::plain(&it.error_md(id, detail)), in_it, "{text}");
    }
    assert_eq!(engine_error("too many triangles"), OTHER.error());
    assert_eq!(it.brief_load(&no_surfaces()).as_deref(), Some("nessuna superficie da mostrare"));
    assert_eq!(it.load_error(&endless()), "Il modello ha parti che vanno all'infinito: EyeCanSee non può mostrarlo.");
    assert_eq!(en.load_error(&endless()), "The model has parts that run to infinity: EyeCanSee cannot show it.");
    assert_eq!((en.brief_load(&endless()).unwrap().as_str(), it.brief_load(&endless()).unwrap().as_str()), ("parts that run to infinity", "parti che vanno all'infinito"));
}

/// The copy of a phone's or a server's model not written: the reason the user can act on, or none.
#[test]
fn a_copy_not_written() {
    use std::io::{Error, ErrorKind};
    let it = I18n::new("it");
    for (kind, words) in [(ErrorKind::StorageFull, "sul disco non c'è più spazio"), (ErrorKind::PermissionDenied, "accesso negato"), (ErrorKind::ReadOnlyFilesystem, "disco o cartella in sola lettura"), (ErrorKind::BrokenPipe, "errore imprevisto")] {
        let e = no_copy(&Error::new(kind, "made up"));
        assert_eq!((it.load_error(&e).as_str(), it.brief_load(&e).as_deref()), (words, Some(words)));
    }
}
