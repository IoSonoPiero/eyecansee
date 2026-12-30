//! Printing on Linux (#385): the desktop's print portal (`org.freedesktop.portal.Print`), which
//! also works from the Flatpak. `PreparePrint` shows the desktop's print window and gives the
//! printer's settings, the paper and a token; EyeCanSee makes a PDF of the pages chosen there
//! (`pdf`), then `Print` with the token hands it over without showing the window again.
//!
//! What the window chooses and the portal does not do (verified on 8/12 with GNOME's portal 51 and
//! GTK 4.24 and in KDE's source, `rapporti/stampa-studio-2026-12-08.md`, 6): the file is passed on
//! as it is, so the pages not chosen are left out here (the window gives them counted from 0) and
//! each sheet is turned here, like its image; copies, odd or even pages and pages per sheet are
//! CUPS's, on the file as it is. The paper and its margins come in millimetres, of the paper upright
//! whatever the orientation chosen (GTK's `gtk_page_setup_get_page_width` takes the top and bottom
//! margins off the width of a landscape page): `print_layout` turns the sheet with them. Those
//! margins are GTK's for the paper, not the printer's (16/12): the printer's come from CUPS
//! (`cups`), and a file has none.

use std::collections::HashMap;

use zbus::{Fd, OwnedVariant, Variant};

use super::cups;
use super::pdf::Pdf;
use super::{Outcome, Picture, Stop};
use crate::portal_request;
use crate::print_layout::{Paper, Sheet, mm};

const PRINT: &str = "org.freedesktop.portal.Print";

/// The paper when the portal does not say: A4.
const A4: (f64, f64) = (210.0, 297.0);
/// A margin the portal does not give, in millimetres: as wide as most printers need.
const MARGIN: f64 = 5.0;

/// What the print window chose.
struct Chosen {
    settings: HashMap<String, OwnedVariant>,
    page_setup: HashMap<String, OwnedVariant>,
    token: u32,
}

/// The print window of the desktop for `count` images, then the chosen ones printed, one a sheet:
/// `chosen` with how many and `seen` with the paper, then `load(i)` for each (`i` counted from 0 among the `count`), `None`
/// for an image that cannot be read. With `stop` given up before the file is handed over, nothing
/// is. Blocking: called on a thread of its own, inside the runtime's (`spawn_blocking`).
pub(crate) fn print_pages(doc_name: &str, count: usize, chosen: impl FnOnce(usize), seen: impl FnOnce(Paper), load: impl FnMut(usize) -> Option<Picture>, stop: &Stop) -> Outcome {
    let own;
    let rt = match tokio::runtime::Handle::try_current() {
        Ok(h) => h,
        Err(_) => match tokio::runtime::Builder::new_current_thread().build() {
            Ok(r) => {
                own = r;
                own.handle().clone()
            }
            Err(e) => return Outcome::Failed(e.to_string()),
        },
    };
    let conn = match rt.block_on(zbus::Connection::session()) {
        Ok(c) => c,
        Err(e) => return said(&e),
    };
    let window = match rt.block_on(prepare(&conn, doc_name)) {
        Ok(Some(w)) => w,
        Ok(None) => return Outcome::Cancelled,
        Err(o) => return o,
    };
    let pages = chosen_pages(text(&window.settings, "print-pages"), text(&window.settings, "page-ranges"), count);
    log!("print: {} of {count} chosen, settings {:?}, paper {:?}", pages.len(), window.settings, window.page_setup);
    chosen(pages.len());
    let paper = paper(&window.settings, &window.page_setup, |queue| cups::ppd(cups::LOCAL, queue));
    seen(Paper::of(&paper));
    sheets(&pages, &paper, load, stop, |file| rt.block_on(print(&conn, doc_name, file, window.token)))
}

/// The sheets `pages` on `paper` in a file, then `hand_over`, the only thing that prints: not once
/// `stop` is given up.
fn sheets(pages: &[usize], paper: &Sheet, mut load: impl FnMut(usize) -> Option<Picture>, stop: &Stop, hand_over: impl FnOnce(&std::fs::File) -> Result<bool, Outcome>) -> Outcome {
    let mut pdf = Pdf::new();
    let mut unreadable = 0;
    for &i in pages {
        if stop.stopped() {
            return Outcome::Cancelled;
        }
        let Some(picture) = load(i) else {
            unreadable += 1;
            continue;
        };
        if let Err(e) = pdf.add(picture, paper) {
            log!("print: image {i} left out: {e}");
            unreadable += 1;
        }
    }
    let pages = pdf.pages();
    if pages == 0 {
        return Outcome::Printed { pages, unreadable };
    }
    let file = match pdf.finish().and_then(unnamed) {
        Ok(f) => f,
        Err(e) => return Outcome::Failed(e),
    };
    if !stop.go() {
        return Outcome::Cancelled;
    }
    match hand_over(&file) {
        Ok(true) => Outcome::Printed { pages, unreadable },
        Ok(false) => Outcome::Cancelled,
        Err(o) => o,
    }
}

/// `PreparePrint`: the desktop's print window. `None` when cancelled there.
async fn prepare(conn: &zbus::Connection, title: &str) -> Result<Option<Chosen>, Outcome> {
    let token = portal_request::token();
    let Some((code, mut results)) = portal_request::ask(conn, PRINT, "PreparePrint", &token, &prepare_body(title, &token)).await.map_err(|e| said(&e))? else {
        return Err(Outcome::Failed("the print window gave no answer".into()));
    };
    if !window_answer(code)? {
        return Ok(None);
    }
    let dict = |v: Option<OwnedVariant>| v.and_then(|v| HashMap::<String, OwnedVariant>::try_from(v).ok()).unwrap_or_default();
    let token = results.get("token").and_then(|v| u32::try_from(v).ok()).ok_or_else(|| Outcome::Failed("the print window gave no token".into()))?;
    Ok(Some(Chosen { settings: dict(results.remove("settings")), page_setup: dict(results.remove("page-setup")), token }))
}

type Options<'a> = HashMap<&'a str, Variant<'a>>;

/// What `PreparePrint` is asked: our window first, or the print window opens under it on X11.
fn prepare_body<'a>(title: &'a str, token: &'a str) -> (String, &'a str, Options<'a>, Options<'a>, Options<'a>) {
    // "Print to file" offers a PDF: the file handed over is copied as it is.
    let options = HashMap::from([("handle_token", Variant::from(token)), ("modal", Variant::from(true)), ("supported_output_file_formats", Variant::from(vec!["pdf"]))]);
    (crate::window_parent::portal(), title, HashMap::new(), HashMap::new(), options)
}

/// The answer `code` of the print window: true to print, false when closed without printing.
/// 1 is Cancel; 2 is the window closed with Esc, its X or Alt + F4 on GNOME
/// (`xdg-desktop-portal-gnome`, `GTK_RESPONSE_DELETE_EVENT`), cancelled too, without a message.
fn window_answer(code: u32) -> Result<bool, Outcome> {
    match code {
        0 => Ok(true),
        1 => Ok(false),
        2 => {
            log!("print: the print window closed (2)");
            Ok(false)
        }
        _ => Err(Outcome::Failed(format!("the print window ended ({code})"))),
    }
}

/// `Print` with the token of the window: `file` to the printer. `false` when cancelled.
async fn print(conn: &zbus::Connection, title: &str, file: &std::fs::File, chosen: u32) -> Result<bool, Outcome> {
    let token = portal_request::token();
    let options: HashMap<&str, Variant> = HashMap::from([("handle_token", Variant::from(token.as_str())), ("token", Variant::from(chosen))]);
    let body = (crate::window_parent::portal(), title, Fd::from(file), options);
    match portal_request::ask(conn, PRINT, "Print", &token, &body).await.map_err(|e| said(&e))? {
        Some((0, _)) => Ok(true),
        Some((1, _)) => Ok(false),
        Some((code, _)) => Err(Outcome::Failed(format!("the print ended ({code})"))),
        None => Err(Outcome::Failed("the print gave no answer".into())),
    }
}

/// An error of D-Bus as the outcome: no portal, or the error itself (the raw text to the log).
fn said(e: &zbus::Error) -> Outcome {
    let text = e.to_string();
    log!("print: D-Bus {text}");
    if portal_request::missing(&text) { Outcome::NoPortal } else { Outcome::Failed(text) }
}

/// The start of the name of the file of the sheets in the temporary folder, removed at start if a
/// copy of the app closed by force left it (`temp_file::old`). The test copy has its own.
pub(crate) fn temp_prefix() -> String {
    format!("{}-print-", crate::test_copy::NAME)
}

/// How much of the file of the sheets is written, and given back, at a time.
const PIECE: usize = 16 << 20;

/// `bytes` in a file with no name: written in a new file only the user can read, under a name
/// nobody can work out beforehand (`temp_file::create`, #176; audit 15/12, S.1), opened again to
/// be read, its name taken away, even when the writing failed. The portal reads it through the
/// descriptor; it goes when the last one is closed. Written from its end, a piece at a time given
/// back: the temporary folder is often in the memory too, and hundreds of photos are gigabytes
/// (N02.2, audit 30/12).
fn unnamed(mut bytes: Vec<u8>) -> Result<std::fs::File, String> {
    use std::os::unix::fs::FileExt;
    let (path, file) = crate::temp_file::create(&temp_prefix(), "pdf").map_err(|e| e.to_string())?;
    let mut write = || {
        while !bytes.is_empty() {
            let from = (bytes.len() - 1) / PIECE * PIECE;
            file.write_all_at(&bytes[from..], from as u64)?;
            bytes.truncate(from);
            bytes.shrink_to_fit();
        }
        std::fs::File::open(&path)
    };
    let read = write();
    let _ = std::fs::remove_file(&path);
    read.map_err(|e| e.to_string())
}

fn text<'a>(map: &'a HashMap<String, OwnedVariant>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(|v| <&str>::try_from(v).ok())
}

/// The paper of the window's page setup, upright, with the margins of what it prints on: none for
/// a file ("Print to file", TPF: a PDF has no edge a printer cannot reach), those of the printer's
/// PPD (`printer_ppd` of its queue) for the paper chosen (TPM), else the window's (`MARGIN` where it
/// gives none, A4 where it gives no size).
fn paper(settings: &HashMap<String, OwnedVariant>, setup: &HashMap<String, OwnedVariant>, printer_ppd: impl FnOnce(&str) -> Option<String>) -> Sheet {
    let number = |key: &str| setup.get(key).and_then(|v| f64::try_from(v).ok());
    let (width, height) = (number("Width"), number("Height"));
    let window = ["MarginTop", "MarginRight", "MarginBottom", "MarginLeft"].map(number);
    let margins = if text(settings, "output-uri").is_some_and(|uri| !uri.is_empty()) {
        log!("print: to a file, no margins");
        [Some(0.0); 4]
    } else {
        printer_margins(text(settings, "printer"), text(setup, "PPDName"), width.zip(height), printer_ppd).map_or(window, |m| m.map(Some))
    };
    paper_of(width, height, margins)
}

/// The margins of the printer `queue` for the paper `name` of `size` millimetres, from its PPD;
/// `None` when something is missing, and the window's margins stay.
fn printer_margins(queue: Option<&str>, name: Option<&str>, size: Option<(f64, f64)>, printer_ppd: impl FnOnce(&str) -> Option<String>) -> Option<[f64; 4]> {
    let (Some(queue), Some(name), Some((width, height))) = (queue, name, size) else { return None };
    let margins = cups::margins(&printer_ppd(queue)?, name, width, height);
    log!("print: margins of {queue} for {name} from CUPS: {margins:?}");
    margins
}

/// `paper` from its numbers, in millimetres.
fn paper_of(width: Option<f64>, height: Option<f64>, margins: [Option<f64>; 4]) -> Sheet {
    let fine = |v: &f64| v.is_finite() && *v > 0.0;
    let (w, h) = match (width.filter(fine), height.filter(fine)) {
        (Some(w), Some(h)) => (w, h),
        _ => A4,
    };
    let [top, right, bottom, left] = margins.map(|m| m.filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(MARGIN));
    Sheet::with_margins(mm(w), mm(h), mm(top), mm(right), mm(bottom), mm(left))
}

/// The images printed, among `count`, as the window chose them: all, or the ranges written there
/// (`print-pages` "ranges", `page-ranges` such as "0-1,3", counted from 0, though the window shows
/// them from 1), in their order, each once, those past the last left out. The current page and the
/// selection are not offered (GNOME's window does not show them anyway): all.
pub(super) fn chosen_pages(print_pages: Option<&str>, ranges: Option<&str>, count: usize) -> Vec<usize> {
    let (Some("ranges"), Some(ranges)) = (print_pages, ranges) else { return (0..count).collect() };
    let mut on = vec![false; count];
    for part in ranges.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let number = |s: &str| s.trim().parse::<usize>().ok();
        let (from, to) = match part.split_once('-') {
            Some((a, b)) => (if a.trim().is_empty() { Some(0) } else { number(a) }, if b.trim().is_empty() { count.checked_sub(1) } else { number(b) }),
            None => (number(part), number(part)),
        };
        if let (Some(from), Some(to)) = (from, to) {
            for page in on.iter_mut().take(to.saturating_add(1)).skip(from) {
                *page = true;
            }
        }
    }
    (0..count).filter(|&i| on[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The print window is asked for with our window, to open in front of it: on X11 it opened
    /// under it (Kubuntu, 13/12).
    #[test]
    fn print_window_in_front_of_ours() {
        crate::window_parent::tests::remember_made_up();
        assert_eq!(prepare_body("prova.pdf", "token").0, crate::window_parent::tests::MADE_UP);
    }

    /// The print window closed with Esc, its X or Alt + F4 (2 on GNOME) is cancelled, as its
    /// Cancel: it said "the print window ended (2)" (Piero, 9/12).
    #[test]
    fn print_window_closed_is_cancelled() {
        assert_eq!(window_answer(0), Ok(true));
        assert_eq!(window_answer(1), Ok(false));
        assert_eq!(window_answer(2), Ok(false), "closed: cancelled");
        assert_eq!(window_answer(3), Err(Outcome::Failed("the print window ended (3)".into())));
    }

    /// Given up while a sheet is read, or with all of them ready: nothing is handed over, and the
    /// sheets left are not read; handed over, it is too late (#385, Piero, 12/12).
    #[test]
    fn print_given_up_hands_nothing_over() {
        let picture = || Picture { pixels: image::RgbaImage::new(20, 30), density: None, layout: crate::print_layout::Layout::plain(crate::settings::PrintScaling::Shrink) };
        let a4 = paper_of(None, None, [None; 4]);
        for (give_up_at, read) in [(0, 1), (2, 3), (4, 5)] {
            let (stop, mut loaded, mut handed) = (Stop::default(), 0, false);
            let load = |i| {
                loaded += 1;
                if i == give_up_at {
                    assert!(stop.give_up());
                }
                Some(picture())
            };
            let outcome = sheets(&[0, 1, 2, 3, 4], &a4, load, &stop, |_| {
                handed = true;
                Ok(true)
            });
            assert_eq!((outcome, loaded, handed), (Outcome::Cancelled, read, false), "given up at sheet {give_up_at}");
            assert!(!stop.go());
        }
        let stop = Stop::default();
        let outcome = sheets(&[0, 1], &a4, |_| Some(picture()), &stop, |_| {
            assert!(!stop.give_up(), "given up once handed over");
            Ok(true)
        });
        assert_eq!(outcome, Outcome::Printed { pages: 2, unreadable: 0 });
    }

    /// The pages written in the window come counted from 0: "1-2" are the second and the third.
    #[test]
    fn pages_chosen_counted_from_0() {
        assert_eq!(chosen_pages(Some("ranges"), Some("1-2"), 5), [1, 2]);
        assert_eq!(chosen_pages(Some("ranges"), Some("0,3"), 5), [0, 3]);
        assert_eq!(chosen_pages(Some("ranges"), Some("3,0-1"), 5), [0, 1, 3], "in their order");
        assert_eq!(chosen_pages(Some("ranges"), Some("1-3,2-4"), 5), [1, 2, 3, 4], "each once");
        assert_eq!(chosen_pages(Some("ranges"), Some("3-9"), 5), [3, 4], "past the last");
        assert_eq!(chosen_pages(Some("ranges"), Some("7"), 5), Vec::<usize>::new());
        assert_eq!(chosen_pages(Some("ranges"), Some("2-"), 5), [2, 3, 4]);
        assert_eq!(chosen_pages(Some("ranges"), Some(" 0 - 1 , x, 4"), 5), [0, 1, 4]);
    }

    #[test]
    fn all_pages_unless_ranges() {
        assert_eq!(chosen_pages(Some("all"), Some("1-2"), 3), [0, 1, 2]);
        assert_eq!(chosen_pages(None, None, 2), [0, 1]);
        assert_eq!(chosen_pages(Some("current"), None, 2), [0, 1]);
        assert_eq!(chosen_pages(Some("ranges"), None, 2), [0, 1]);
        assert_eq!(chosen_pages(None, None, 0), Vec::<usize>::new());
    }

    /// The paper of the window (A4 and the margins GNOME gave on 8/12), upright; A4 and 5 mm where
    /// it says nothing.
    #[test]
    fn the_paper() {
        let s = paper_of(Some(210.0), Some(297.0), [Some(6.35), Some(6.35), Some(14.224), Some(6.35)]);
        assert!((s.width - mm(210.0)).abs() < 1e-9 && (s.height - mm(297.0)).abs() < 1e-9);
        assert!((s.printable.x - mm(6.35)).abs() < 1e-9 && (s.printable.y - mm(6.35)).abs() < 1e-9);
        assert!((s.height - s.printable.y - s.printable.height - mm(14.224)).abs() < 1e-9);
        let none = paper_of(None, Some(f64::NAN), [None, Some(-1.0), None, None]);
        assert!((none.width - mm(210.0)).abs() < 1e-9 && (none.printable.x - mm(5.0)).abs() < 1e-9);
    }

    /// The window's answer as it came on 8/12: the settings and the paper read from it.
    #[test]
    fn the_window_answer() {
        let ov = |v: Variant| OwnedVariant::try_from(v).unwrap();
        let settings = HashMap::from([("print-pages".to_string(), ov(Variant::from("ranges"))), ("page-ranges".to_string(), ov(Variant::from("1-2")))]);
        assert_eq!(chosen_pages(text(&settings, "print-pages"), text(&settings, "page-ranges"), 5), [1, 2]);
        let setup = HashMap::from([("Width".to_string(), ov(Variant::from(210.0))), ("Height".to_string(), ov(Variant::from(297.0))), ("MarginBottom".to_string(), ov(Variant::from(14.224))), ("Orientation".to_string(), ov(Variant::from("landscape")))]);
        let s = paper(&settings, &setup, |_| None);
        assert!(s.width < s.height, "upright whatever the orientation");
        assert!((s.height - s.printable.y - s.printable.height - mm(14.224)).abs() < 1e-9);
    }

    /// The window's answer as it came on 16/12 from GNOME's portal 51 for a printer, `ov` of it:
    /// the margins are GTK's own for A4 paper (6.35 mm, 14.224 mm at the bottom), not the printer's;
    /// with `to_file`, as "Print to file" (an `output-uri`).
    fn window_for_a4(to_file: bool) -> (HashMap<String, OwnedVariant>, HashMap<String, OwnedVariant>) {
        let ov = |v: Variant| OwnedVariant::try_from(v).unwrap();
        let mut settings = HashMap::from([("printer".to_string(), ov(Variant::from("Made-up_printer")))]);
        if to_file {
            settings.insert("output-uri".into(), ov(Variant::from("file:///made-up/output.pdf")));
        }
        let mm = [("Width", 210.0), ("Height", 297.0), ("MarginTop", 6.35), ("MarginRight", 6.35), ("MarginBottom", 14.224), ("MarginLeft", 6.35)];
        let mut setup: HashMap<String, OwnedVariant> = mm.into_iter().map(|(k, v)| (k.to_string(), ov(Variant::from(v)))).collect();
        setup.insert("PPDName".into(), ov(Variant::from("A4")));
        (settings, setup)
    }

    /// The PPD of a made-up printer, not a real one: on A4, 5 mm on each side (14.17 points), as
    /// the printer of the 16/12 print says in its own.
    const FIVE_MM_PPD: &str = "*ImageableArea A4/A4: \"14.173228346457 14.173228346457 581.102362204724 827.716535433071\"\n*PaperDimension A4/A4: \"595.275590551181 841.889763779528\"\n";

    /// An A4 page at 300 dpi, `Shrink`, on `sheet`.
    fn a4_page_on(sheet: &Sheet) -> crate::print_layout::Rect {
        use crate::encode::density::{Density, Unit};
        let page = Picture { pixels: image::RgbaImage::new(2480, 3508), density: Some(Density { unit: Unit::Inch, x: (300, 1), y: (300, 1) }), layout: crate::print_layout::Layout::plain(crate::settings::PrintScaling::Shrink) };
        super::super::page_for(&page, sheet).unwrap().1.image
    }

    /// An A4 page with Shrink is reduced to the area the printer prints on, from its PPD (95 %),
    /// with as much white above as below; with the window's margins it was reduced to 93 % and
    /// pushed up, 18 points of white above and 40 below (16/12, Fable). The scale is the one of
    /// the same page printed by Evince; where Evince puts it upright is not known.
    #[test]
    fn shrink_to_the_printers_own_area() {
        let (settings, setup) = window_for_a4(false);
        let mut asked = None;
        let sheet = paper(&settings, &setup, |queue| {
            asked = Some(queue.to_string());
            Some(FIVE_MM_PPD.into())
        });
        let got = a4_page_on(&sheet);
        let (above, below) = (got.y, sheet.height - got.y - got.height);
        assert!((got.width / sheet.width - 0.9524).abs() < 0.001, "scale {:.4} instead of 0.9524; {above:.1} points of white above, {below:.1} below; {got:?}", got.width / sheet.width);
        assert!((above - below).abs() < 0.5, "{above:.1} points of white above, {below:.1} below");
        assert_eq!(asked.as_deref(), Some("Made-up_printer"), "the PPD of the queue chosen");
    }

    /// When CUPS gives nothing, or a PPD without the paper chosen, or the window names no printer,
    /// the window's margins stay, as before.
    #[test]
    fn the_windows_margins_unless_the_printers() {
        let (mut settings, setup) = window_for_a4(false);
        for ppd in [None, Some("*ImageableArea Letter: \"18 36 594 756\"\n*PaperDimension Letter: \"612 792\"\n".to_string())] {
            let sheet = paper(&settings, &setup, |_| ppd);
            assert!((sheet.height - sheet.printable.y - sheet.printable.height - mm(14.224)).abs() < 1e-9);
        }
        settings.remove("printer");
        let sheet = paper(&settings, &setup, |_| panic!("CUPS asked with no printer"));
        assert!((sheet.printable.x - mm(6.35)).abs() < 1e-9);
    }

    /// "Print to file" with Shrink: the whole page, an A4 at its size, since a PDF has no edge a
    /// printer cannot reach (TPF, Piero, 16/12); it was 93 %, inside GTK's margins for A4.
    #[test]
    fn print_to_file_on_the_whole_page() {
        let (settings, setup) = window_for_a4(true);
        let sheet = paper(&settings, &setup, |_| panic!("CUPS asked for a file"));
        assert_eq!(sheet.printable, crate::print_layout::Rect { x: 0.0, y: 0.0, width: sheet.width, height: sheet.height });
        let got = a4_page_on(&sheet);
        assert!((got.width / sheet.width - 1.0).abs() < 0.001 && got.y.abs() < 0.01, "{got:?}");
    }

    /// A file with no name still reads through its descriptor, whole and from its start, also one
    /// written in more than one piece.
    #[test]
    fn unnamed_file() {
        use std::io::Read;
        for len in [13, PIECE, 2 * PIECE + 7] {
            let bytes: Vec<u8> = b"%PDF-1.7 test".iter().copied().chain((0_u32..).map(|i| (i % 251) as u8)).take(len).collect();
            let mut read = Vec::new();
            unnamed(bytes.clone()).unwrap().read_to_end(&mut read).unwrap();
            assert!(read == bytes, "{len} bytes, {} read", read.len());
        }
    }

    /// The file of the sheets is one only the user can read, its name already gone: it was
    /// readable by every account of the computer while it was written (0644 with the usual
    /// umask), under a name anybody could work out (audit 15/12, S.1).
    #[test]
    fn unnamed_file_only_the_user_reads() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let meta = unnamed(b"%PDF-1.7 made up for the tests".to_vec()).unwrap().metadata().unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        assert_eq!(meta.nlink(), 0, "its name taken away");
    }
}
