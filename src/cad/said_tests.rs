//! What the user reads of a drawing that does not open, in both languages (ERR2D): never the
//! English of `acadrust` nor ours, which go to the log. Every file here is made up.

use acadrust::DxfError;

use crate::batch::{Drawn, Job};
use crate::cad_convert::Target;
use crate::i18n::I18n;
use crate::model::said_tests::said_everywhere;

const DAMAGED: (&str, &str) = ("the file is damaged or cannot be read", "il file è rovinato o non si legge");
const VERSION: (&str, &str) = ("The file is in a version of its format that EyeCanSee cannot read.", "Il file è in una versione del formato che EyeCanSee non sa leggere.");
const EMPTY: (&str, &str) = ("The drawing has nothing that EyeCanSee can show.", "Nel disegno non c'è niente che EyeCanSee possa mostrare.");
const PROTECTED: (&str, &str) = ("The drawing is protected by a password: EyeCanSee cannot open it.", "Il disegno è protetto da una password: EyeCanSee non può aprirlo.");

/// The drawing `bytes` named `name` does not open, and `words` say why wherever it is shown: as a
/// model (`said_everywhere`), and Export drawing, Save as…, the comparison of two drawings.
fn refused(name: &str, bytes: &[u8], words: (&str, &str)) {
    let e = super::read(bytes, name).map(|d| d.items.len()).unwrap_err();
    assert_eq!(crate::decode::thumbnail(bytes, name, 256).map(|_| ()), Err(e.clone()), "{name}: the thumbnail");
    assert_eq!(crate::decode::decode_full_noted(bytes, name, &|_| None).map(|_| ()), Err(e.clone()), "{name}: Save as…");
    said_everywhere(name, bytes, &e, words);
    let autocad = crate::cad_convert::can_convert(name).then_some([Drawn::Cad(Target::Dwg), Drawn::Cad(Target::Dxf)]);
    for drawn in [Drawn::Svg, Drawn::Side(300)].into_iter().chain(autocad.into_iter().flatten()) {
        let (id, detail) = crate::batch::convert(bytes, name, &Job { drawing: Some(drawn), ..Default::default() }).unwrap_err();
        assert_eq!((id, detail.as_str()), (crate::fault::NOT_OPENED, format!("{name}\u{1}{e}").as_str()));
        let (line, copied) = crate::batch_summary::item(&I18n::new("it"), id, &detail, false);
        assert_eq!(crate::save_dialogs::plain(&line), format!("Impossibile aprire {name}: {}", words.1));
        assert_eq!(line, copied, "{name}: more in Copy");
    }
    for (lang, lead, cannot, words) in [("en", "The drawings could not be compared", "Cannot open", words.0), ("it", "Non è stato possibile confrontare i disegni", "Impossibile aprire", words.1)] {
        assert_eq!(I18n::new(lang).compare_failed(&format!("{name}\u{1}{e}")), format!("{lead}\n{cannot} {name}\n{words}"));
    }
}

fn dxf(entities: &str) -> Vec<u8> {
    format!("0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n").into_bytes()
}

const LINE: &str = "0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n";

#[test]
fn dxf_not_opened() {
    refused("a.dxf", b"", DAMAGED);
    refused("a.dxf", b"made up, not a drawing\n", DAMAGED);
    refused("a.dxf", &dxf(LINE)[..60], DAMAGED);
    refused("a.dxf", b"AutoCAD Binary DXF\r\n\x1a\0", DAMAGED);
    // Bytes the library's words quote, the one that marks our errors (`\u{1}`) among them.
    refused("a.dxf", &(0..=255).collect::<Vec<u8>>(), DAMAGED);
    refused("a.dxf", &dxf(""), EMPTY);
    refused("a.dxf", &dxf(&LINE.replace("10\n0\n", "10\nnan\n").replace("11\n100\n", "11\nnan\n")), EMPTY);
}

/// A DWG in a version left out is not damaged; a file that is not a DWG is.
#[test]
fn dwg_not_opened() {
    let (_, dwg) = crate::batch::convert(&dxf(LINE), "a.dxf", &Job { drawing: Some(Drawn::Cad(Target::Dwg)), ..Default::default() }).unwrap();
    assert!(super::read(&dwg, "a.dwg").is_ok());
    let marked = |mark: &[u8; 6]| [mark, &dwg[6..]].concat();
    refused("a.dwg", b"", DAMAGED);
    refused("a.dwg", b"made up, not a drawing\n", DAMAGED);
    refused("a.dwg", &dwg[..dwg.len() / 2], DAMAGED);
    refused("a.dwg", &marked(b"ACme's"), DAMAGED);
    for version in [b"AC1099", b"AC2.10", b"MC0.0\0"] {
        refused("a.dwg", &marked(version), VERSION);
    }
}

#[test]
fn hpgl_not_opened() {
    refused("a.plt", b"", DAMAGED);
    refused("a.plt", b"1234", DAMAGED);
    refused("a.plt", b"made up, not a plot\n", DAMAGED);
    refused("a.plt", b"IN;", EMPTY);
    refused("a.hpgl", b"IN;SP1;PU0,0;PU10,10;", EMPTY);
}

/// A DWG with a password: `acadrust` writes none to try, so its error as it gives it.
#[test]
fn a_protected_dwg_not_opened() {
    let e = super::not_read("a.dwg", DxfError::Decryption("made up; please provide a password".into()));
    for (lang, cannot, words, brief) in [("en", "Cannot open", PROTECTED.0, "protected by a password"), ("it", "Impossibile aprire", PROTECTED.1, "protetto da una password")] {
        let i18n = I18n::new(lang);
        assert_eq!(i18n.not_opened("a.dwg", &e), (format!("{cannot} a.dwg\n{words}"), None));
        assert_eq!(i18n.brief_load(&e).as_deref(), Some(brief));
    }
    let empty = crate::occt_engine::empty_drawing();
    assert_eq!((I18n::new("en").brief_load(&empty).as_deref(), I18n::new("it").brief_load(&empty).as_deref()), (Some("nothing to show"), Some("niente da mostrare")));
}

/// A drawing whose items reach no point cannot be drawn: ours too, not "nothing to draw".
#[test]
fn a_drawing_not_drawn() {
    let e = crate::decode::cad_render(&super::Drawing::default(), 100, None).unwrap_err();
    assert_eq!(I18n::new("it").cannot_load("a.dxf", &e), format!("Impossibile aprire a.dxf\n{}", EMPTY.1));
}
