//! What PDFium asks for the fonts that are not in a PDF: its own functions, with ours before two of
//! them. Which font is given in place of another is the system's (`map_font` of `fonts_windows` and
//! `fonts_linux`).

use std::ffi::{c_char, c_int, c_ulong, c_void};
use std::sync::OnceLock;

use pdfium_render::prelude::*;

#[cfg(target_os = "linux")]
use crate::fonts_linux::map_font;
#[cfg(windows)]
use crate::fonts_windows::map_font;

/// Windows' number of the Korean set of characters (HANGUL_CHARSET), PDFium's on every system.
pub const KOREAN: c_int = 129;

/// PDFium's own functions, which `map_font` and `face_name` stand before.
pub static PDFIUMS: OnceLock<FPDF_SYSFONTINFO> = OnceLock::new();

/// Puts `map_font` and `face_name` before PDFium's own: the fonts are PDFium's for the system, as it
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

/// Lets `font` go; nothing for none.
///
/// # Safety
/// `fonts` is PDFium's (`set`), `font` null or one it gave, not used any more.
pub unsafe fn let_go(fonts: *mut FPDF_SYSFONTINFO, font: *mut c_void) {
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
#[path = "fonts_tests.rs"]
pub mod tests;
