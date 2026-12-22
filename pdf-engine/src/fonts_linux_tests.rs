//! Korean whose font is not in the PDF, on Linux (CJKL): the choice of the font, with fonts made up
//! here, and PDFs made here drawn with PDFium.

use super::*;
use crate::fonts::tests::blank;

/// A font of the tests: its name and the syllables it has, from one to another.
struct Font(&'static CStr, &'static [(char, char)]);

/// As Droid Sans Fallback: it has the first syllable and the last two.
static WITHOUT: Font = Font(c"No Letters Of The Tests", &[('가', '가'), ('힢', '힣')]);
static ALL: &[(char, char)] = &[('가', '힣')];

/// The `cmap` of a font: format 12, a group for each range.
fn cmap(ranges: &[(char, char)]) -> Vec<u8> {
    let n = ranges.len() as u32;
    let mut t: Vec<u8> = [0u16, 1, 3, 10].iter().flat_map(|v| v.to_be_bytes()).collect();
    t.extend(12u32.to_be_bytes());
    t.extend([0, 12, 0, 0]);
    t.extend([16 + 12 * n, 0, n].iter().flat_map(|v| v.to_be_bytes()));
    t.extend(ranges.iter().flat_map(|&(from, to)| [from as u32, to as u32, 1]).flat_map(u32::to_be_bytes));
    t
}

/// PDFium's functions as `korean` uses them, for the fonts of `INSTALLED`.
#[repr(C)]
struct Fonts {
    theirs: FPDF_SYSFONTINFO,
    installed: Vec<Font>,
    let_go: Vec<&'static CStr>,
}

unsafe extern "C" fn get_font(fonts: *mut FPDF_SYSFONTINFO, face: *const c_char) -> *mut c_void {
    // SAFETY: `fonts` is the first field of a `Fonts` of the tests, `face` a name ended by a zero.
    unsafe {
        let found = (*fonts.cast::<Fonts>()).installed.iter().find(|f| f.0 == CStr::from_ptr(face));
        found.map_or(std::ptr::null_mut(), |f| std::ptr::from_ref(f).cast_mut().cast())
    }
}

unsafe extern "C" fn get_font_data(_: *mut FPDF_SYSFONTINFO, font: *mut c_void, table: c_uint, buffer: *mut u8, room: c_ulong) -> c_ulong {
    assert_eq!(table, 0x636d_6170, "cmap");
    // SAFETY: a `Font` of the tests, and a buffer of `room` bytes.
    unsafe {
        let data = cmap((*font.cast::<Font>()).1);
        if data.len() <= room as usize {
            buffer.copy_from_nonoverlapping(data.as_ptr(), data.len());
        }
        data.len() as c_ulong
    }
}

unsafe extern "C" fn delete_font(fonts: *mut FPDF_SYSFONTINFO, font: *mut c_void) {
    // SAFETY: as `get_font`; `font` a `Font` of the tests.
    unsafe { (*fonts.cast::<Fonts>()).let_go.push((*font.cast::<Font>()).0) }
}

/// The font given for `asked` when PDFium gave `got` and there are `installed`, and those let go.
fn given(got: &'static Font, asked: &CStr, installed: Vec<Font>) -> (&'static CStr, Vec<&'static CStr>) {
    let theirs = FPDF_SYSFONTINFO {
        version: 1,
        Release: None,
        EnumFonts: None,
        MapFont: None,
        GetFont: Some(get_font),
        GetFontData: Some(get_font_data),
        GetFaceName: None,
        GetFontCharset: None,
        DeleteFont: Some(delete_font),
    };
    let mut fonts = Fonts { theirs, installed, let_go: Vec::new() };
    // SAFETY: `fonts` and the fonts it gives live until here, and are what its functions expect.
    let name = unsafe { (*korean((&raw mut fonts).cast(), std::ptr::from_ref(got).cast_mut().cast(), asked).cast::<Font>()).0 };
    (name, fonts.let_go)
}

#[test]
fn a_font_without_the_korean_letters_is_changed_for_one_that_has_them() {
    static UNKNOWN: Font = Font(c"Has Letters Of The Tests", &[('가', '힣')]);
    let without = |name| Font(name, WITHOUT.1);
    // The first of ours there is, and that has them.
    let both = || vec![Font(c"UnBatang", ALL), Font(c"NanumGothic", ALL)];
    assert_eq!(given(&WITHOUT, c"Gulim", both()), (c"NanumGothic", vec![WITHOUT.0]));
    assert_eq!(given(&WITHOUT, c"Gulim", vec![Font(c"UnBatang", ALL), without(c"NanumGothic")]), (c"UnBatang", vec![c"NanumGothic", WITHOUT.0]));
    // The one asked for before them, when it is there.
    let asked = || Font(c"Asked Of The Tests", ALL);
    assert_eq!(given(&WITHOUT, c"Asked Of The Tests", vec![Font(c"NanumGothic", ALL), asked()]).0, c"Asked Of The Tests");
    // A font that has them stays, whatever it is; so does the one without when there is no other.
    assert_eq!(given(&UNKNOWN, c"Gulim", both()), (UNKNOWN.0, vec![]));
    assert_eq!(given(&WITHOUT, c"Gulim", vec![]), (WITHOUT.0, vec![]));
}

#[test]
fn a_table_of_characters_cut_or_empty_has_no_korean() {
    let whole = cmap(ALL);
    assert!(has_korean(&whole));
    for to in 0..whole.len() {
        assert!(!has_korean(&whole[..to]), "{to}");
    }
}

/// Three letters in Korean fonts Linux has not are drawn, and Japanese and Chinese still are.
#[test]
#[ignore = "needs PDFium and a Korean font, as Noto Sans CJK: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn korean_not_in_the_pdf_is_drawn() {
    let korean = ("Korea1", "UniKS-UCS2-H", "한국어");
    let fonts = [
        ("HYSMyeongJo-Medium", korean),
        ("Gulim", korean),
        ("KozMinPr6N-Regular", ("Japan1", "UniJIS-UCS2-H", "日本語")),
        ("STSong-Light", ("GB1", "UniGB-UCS2-H", "中文字")),
    ];
    let blank = blank(&fonts);
    assert!(blank.is_empty(), "blank: {blank:?}");
}
