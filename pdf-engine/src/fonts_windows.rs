//! Japanese and Korean whose fonts are not in the PDF, on Windows (CJKW, #396). In place of a font it
//! does not find, PDFium 8206 asks Windows for MS PMincho, MS Mincho or Gulim and takes what comes
//! (`CFX_Win32FontInfo::MapFont`): from Windows 10 those come only with the optional Japanese and
//! Korean fonts, and without them Windows gives a font that says it has the letters and has not
//! (MingLiU-ExtB, Ebrima): the lines were blank. Here the answer is looked at, and a font every
//! Windows has is asked for in its place. Everything else is PDFium's own choice, as before.

use std::ffi::{CStr, c_char, c_int, c_ulong, c_void};
use std::sync::OnceLock;

use pdfium_render::prelude::*;

/// Windows' numbers of the two sets of characters (SHIFTJIS_CHARSET, HANGUL_CHARSET).
const JAPANESE: c_int = 128;
const KOREAN: c_int = 129;

/// Fonts that have the letters, when Windows gives one of them for a name it has not: those PDFium
/// asks for, and the others of Windows and of its optional fonts.
const HAVE_JAPANESE: [&str; 8] = ["MS PMincho", "MS Mincho", "MS PGothic", "MS Gothic", "MS UI Gothic", "Yu Mincho", "Yu Gothic", "Meiryo"];
const HAVE_KOREAN: [&str; 5] = ["Gulim", "Dotum", "Batang", "Gungsuh", "Malgun Gothic"];

/// The fonts to ask for, the first there is, when Windows gave `got` for the font `asked` of
/// `charset`; none when `got` is to be kept. Every Windows has them, none with serifs: it has no
/// Japanese nor Korean one with serifs of its own.
fn instead(charset: c_int, asked: &str, got: &str) -> &'static [&'static CStr] {
    let (have, instead): (&[&str], &'static [&'static CStr]) = match charset {
        // MS Mincho has all its letters as wide; so has MS Gothic.
        JAPANESE if asked.contains("Mincho") && !asked.contains("PMincho") => (&HAVE_JAPANESE, &[c"MS Gothic", c"MS PGothic", c"Yu Gothic"]),
        JAPANESE => (&HAVE_JAPANESE, &[c"MS PGothic", c"MS Gothic", c"Yu Gothic"]),
        KOREAN => (&HAVE_KOREAN, &[c"Malgun Gothic"]),
        _ => return &[],
    };
    let given = |name: &str| name.eq_ignore_ascii_case(got);
    if given(asked) || have.iter().any(|n| given(n)) { &[] } else { instead }
}

/// PDFium's own functions, which `map_font` and `face_name` stand before.
static PDFIUMS: OnceLock<FPDF_SYSFONTINFO> = OnceLock::new();

/// Puts `map_font` and `face_name` before PDFium's own: the fonts are PDFium's for Windows, as it
/// makes them at its start, all their other functions as they are.
pub fn set(pdfium: &Pdfium) {
    let bindings = pdfium.bindings();
    // SAFETY: PDFium is started (`Pdfium::new`). `fonts`, when there are any, is PDFium's, made now
    // and used by nobody yet: its fields are for its owner to write. PDFium keeps it from the last
    // call on, and it is never freed.
    unsafe {
        let fonts = bindings.FPDF_GetDefaultSystemFontInfo();
        let Some(theirs) = fonts.as_ref().filter(|f| f.MapFont.is_some() && f.GetFaceName.is_some()) else { return };
        PDFIUMS.get_or_init(|| *theirs);
        (*fonts).MapFont = Some(map_font);
        (*fonts).GetFaceName = Some(face_name);
        bindings.FPDF_SetSystemFontInfo(fonts);
    }
}

/// `FPDF_SYSFONTINFO::GetFaceName`: writes a font's name and says its length.
type FaceName = unsafe extern "C" fn(*mut FPDF_SYSFONTINFO, *mut c_void, *mut c_char, c_ulong) -> c_ulong;

/// PDFium's `GetFaceName`, through `name_into`.
unsafe extern "C" fn face_name(fonts: *mut FPDF_SYSFONTINFO, font: *mut c_void, buffer: *mut c_char, room: c_ulong) -> c_ulong {
    let Some(theirs) = PDFIUMS.get().and_then(|p| p.GetFaceName) else { return 0 };
    // SAFETY: what PDFium, or `name_of`, called this with, for PDFium's own function.
    unsafe { name_into(theirs, fonts, font, buffer, room) }
}

/// What `theirs` says, without the zero that ends a name it has written: PDFium 8206 keeps that zero
/// as a letter of the name, and draws Verdana, Calibri and others a little otherwise. The room a name
/// needs, asked without a buffer or with one too short, stays with its zero.
///
/// # Safety
/// `theirs` can be called with the rest: `buffer` null or of `room` bytes, written when the name and
/// its zero fit.
unsafe fn name_into(theirs: FaceName, fonts: *mut FPDF_SYSFONTINFO, font: *mut c_void, buffer: *mut c_char, room: c_ulong) -> c_ulong {
    // SAFETY: the caller's.
    let told = unsafe { theirs(fonts, font, buffer, room) };
    if told == 0 || told > room || buffer.is_null() {
        return told;
    }
    // SAFETY: `told` bytes were written, no more than `room`.
    let last = unsafe { *buffer.add(told as usize - 1) };
    if last == 0 { told - 1 } else { told }
}

/// PDFium's `MapFont`, its answer changed as `instead` says. It must not call `Pdfium::bindings`:
/// PDFium is drawing, and its lock is taken.
unsafe extern "C" fn map_font(fonts: *mut FPDF_SYSFONTINFO, weight: c_int, italic: c_int, charset: c_int, pitch: c_int, face: *const c_char, exact: *mut c_int) -> *mut c_void {
    let Some(theirs) = PDFIUMS.get().and_then(|p| p.MapFont) else { return std::ptr::null_mut() };
    // SAFETY: what PDFium called this with, for its own function; `face` its name or one of ours.
    let map = |face: *const c_char| unsafe { theirs(fonts, weight, italic, charset, pitch, face, exact) };
    let font = map(face);
    if font.is_null() || face.is_null() || !matches!(charset, JAPANESE | KOREAN) {
        return font;
    }
    // SAFETY: a name of PDFium's, ended by a zero, there until this returns.
    let asked = unsafe { CStr::from_ptr(face) }.to_string_lossy();
    // SAFETY: `fonts` is PDFium's and `font` was given by it just now.
    let got = unsafe { name_of(fonts, font) };
    for name in instead(charset, &asked, &got) {
        let other = map(name.as_ptr());
        // SAFETY: as above; of the two fonts one is given to PDFium, the other let go, once.
        unsafe {
            if !other.is_null() && name_of(fonts, other).as_bytes().eq_ignore_ascii_case(name.to_bytes()) {
                let_go(fonts, font);
                return other;
            }
            let_go(fonts, other);
        }
    }
    font
}

/// The name of `font`, empty when it is not told.
///
/// # Safety
/// `fonts` is PDFium's (`set`), `font` one it gave and not let go.
unsafe fn name_of(fonts: *mut FPDF_SYSFONTINFO, font: *mut c_void) -> String {
    // Longer than any name PDFium gives (100 at most).
    let mut name = [0u8; 128];
    // SAFETY: the caller's; `name` lives until the call returns, with its size.
    let written = unsafe { (*fonts).GetFaceName.map_or(0, |f| f(fonts, font, name.as_mut_ptr().cast(), name.len() as c_ulong)) };
    if written == 0 { String::new() } else { CStr::from_bytes_until_nul(&name).map_or_else(|_| String::new(), |n| n.to_string_lossy().into_owned()) }
}

/// Lets `font` go; nothing for none.
///
/// # Safety
/// `fonts` is PDFium's (`set`), `font` null or one it gave, not used any more.
unsafe fn let_go(fonts: *mut FPDF_SYSFONTINFO, font: *mut c_void) {
    if !font.is_null() {
        // SAFETY: the caller's.
        unsafe {
            if let Some(delete) = (*fonts).DeleteFont {
                delete(fonts, font);
            }
        }
    }
}

#[cfg(test)]
#[path = "fonts_windows_tests.rs"]
mod tests;
