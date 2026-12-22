//! Korean whose font is not in the PDF, on Linux (CJKL, #396). PDFium 8206 looks for UnDotum alone,
//! and without it takes the first font that says it has the Korean set of characters
//! (`CFX_LinuxFontInfo::MapFont`): with Droid Sans Fallback, which says so and has three of its
//! syllables, the lines were blank also next to a font that has them all. Here a font without the
//! letters is changed for one that has them, when there is one. Everything else is PDFium's own
//! choice, as before.

use std::ffi::{CStr, c_char, c_int, c_uint, c_ulong, c_void};

use pdfium_render::prelude::*;
use read_fonts::tables::cmap::Cmap;
use read_fonts::{FontData, FontRead};

use crate::fonts::{KOREAN, PDFIUMS, let_go};

/// The fonts of the distributions that have the letters, by the names PDFium keeps them with
/// (`CFX_FolderFontInfo::ReportFace`), the first there is; without serifs before the others. Noto's Mono
/// first: the same letters, never thin, as PDFium draws the others where one file has all the weights
/// (Fedora).
const HAVE_KOREAN: [&CStr; 18] = [
    c"Noto Sans Mono CJK KR",
    c"Noto Sans CJK KR",
    c"Noto Sans KR",
    c"Source Han Sans KR",
    c"Source Han Sans K",
    c"NanumGothic",
    c"Nanum Gothic",
    c"NanumBarunGothic",
    c"Baekmuk Dotum",
    c"Baekmuk Gulim",
    c"Noto Serif CJK KR",
    c"Noto Serif KR",
    c"Source Han Serif KR",
    c"Source Han Serif K",
    c"NanumMyeongjo",
    c"Nanum Myeongjo",
    c"UnBatang",
    c"Baekmuk Batang",
];

/// PDFium's `MapFont`, its answer for Korean changed by `korean`. It must not call
/// `Pdfium::bindings`: PDFium is drawing, and its lock is taken.
pub unsafe extern "C" fn map_font(fonts: *mut FPDF_SYSFONTINFO, weight: c_int, italic: c_int, charset: c_int, pitch: c_int, face: *const c_char, exact: *mut c_int) -> *mut c_void {
    let Some(theirs) = PDFIUMS.get().and_then(|p| p.MapFont) else { return std::ptr::null_mut() };
    // SAFETY: what PDFium called this with, for its own function; `font` is then its answer.
    unsafe {
        let font = theirs(fonts, weight, italic, charset, pitch, face, exact);
        if font.is_null() || face.is_null() || charset != KOREAN { font } else { korean(fonts, font, CStr::from_ptr(face)) }
    }
}

/// `font`, given for the Korean font `asked`; when it has not the letters, the first that has them of
/// `asked` itself, which PDFium does not look for, and `HAVE_KOREAN`. Without any, `font`.
///
/// # Safety
/// `fonts` is PDFium's (`fonts::set`), `font` one it gave and not let go: let go here when changed.
unsafe fn korean(fonts: *mut FPDF_SYSFONTINFO, font: *mut c_void, asked: &CStr) -> *mut c_void {
    // SAFETY: the caller's; a font found by its name is given back or let go, once.
    unsafe {
        let Some(find) = (*fonts).GetFont.filter(|_| !has_korean(&characters(fonts, font))) else { return font };
        for name in std::iter::once(asked).chain(HAVE_KOREAN) {
            let other = find(fonts, name.as_ptr());
            if has_korean(&characters(fonts, other)) {
                let_go(fonts, font);
                return other;
            }
            let_go(fonts, other);
        }
    }
    font
}

/// The table of the characters `font` has (`cmap`), empty for none.
///
/// # Safety
/// `fonts` is PDFium's (`fonts::set`), `font` null or one it gave and not let go.
unsafe fn characters(fonts: *mut FPDF_SYSFONTINFO, font: *mut c_void) -> Vec<u8> {
    const CMAP: c_uint = u32::from_be_bytes(*b"cmap");
    // SAFETY: the caller's; without a buffer it says the length, then `table` is given with its own.
    unsafe {
        let Some(read) = (*fonts).GetFontData.filter(|_| !font.is_null()) else { return Vec::new() };
        let mut table = vec![0; read(fonts, font, CMAP, std::ptr::null_mut(), 0) as usize];
        let written = read(fonts, font, CMAP, table.as_mut_ptr(), table.len() as c_ulong);
        table.truncate(written as usize);
        table
    }
}

/// Whether a font has the Korean syllables, from its `cmap`: two in the midst of them, as Droid Sans
/// Fallback has the first and the last. What it says of itself (its `OS/2`) is not to be trusted.
fn has_korean(cmap: &[u8]) -> bool {
    let has = |c: char| Cmap::read(FontData::new(cmap)).ok().and_then(|t| t.map_codepoint(c)).is_some_and(|g| g.to_u32() != 0);
    has('한') && has('글')
}

#[cfg(test)]
#[path = "fonts_linux_tests.rs"]
mod tests;
