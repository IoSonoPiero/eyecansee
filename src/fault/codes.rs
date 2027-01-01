//! The codes in the raw text of an error: the system's, the HRESULTs of Windows, and what the `trash`
//! crate writes. Moved out of `fault.rs` on 2026-12-28.

use super::{Kind, recognise};

/// The kind of a Windows error as the `trash` crate gives it: "Os { code: -2147024894,
/// description: "windows error: Impossibile trovare il file specificato. (0x80070002)" }". The
/// description is in the language of Windows: the code is read, the HRESULT of "file not found"
/// (0x80070002) or "path not found" (0x80070003) of an item gone meanwhile (#207), or of a file
/// held by another program: ERROR_SHARING_VIOLATION (0x80070020) and, from the Recycle Bin,
/// COPYENGINE_E_SHARING_VIOLATION_SRC (0x80270027; Windows 11, 27/12). On any system: the text is
/// Windows' whoever reads it.
pub(super) fn of_hresult(text: &str) -> Option<Kind> {
    match hresult(text)? {
        0x8007_0002 | 0x8007_0003 => Some(Kind::NotFound),
        0x8007_0020 | 0x8027_0027 => Some(Kind::InUse),
        _ => None,
    }
}

/// The HRESULT of a Windows error as the `trash` crate gives it: its `code`, or the last
/// "(0x…)" of its description.
fn hresult(text: &str) -> Option<u32> {
    let text = &*without_context(text);
    let code = text.split_once("Os { code: ").and_then(|(_, after)| after.split(|c: char| c != '-' && !c.is_ascii_digit()).next()?.parse::<i32>().ok());
    let hex = text.rsplit_once("(0x").and_then(|(_, after)| u32::from_str_radix(after.get(..8)?, 16).ok());
    code.map(|c| c as u32).or(hex)
}

/// `text` without what OpenDAL says of the file ("context: { service: …, path: … } => "): a code in
/// a name is not the error's (audit 30/12 N26.3). To the last " } => ", which a name may hold too.
fn without_context(text: &str) -> std::borrow::Cow<'_, str> {
    match text.split_once("context: { ") {
        Some((before, after)) => format!("{before}{}", after.rsplit_once(" } => ").map_or("", |(_, why)| why)).into(),
        None => text.into(),
    }
}

/// How the `trash` crate begins its errors.
const OF_TRASH: &str = "Error during a `trash` operation: ";

/// Whether an error of a deletion to the Recycle Bin says that it was cancelled: No to Windows'
/// own question, whether to delete for good a file too big for the Recycle Bin (#432; Windows 11,
/// 11/12): COPYENGINE_E_USER_CANCELLED (0x80270000) and COPYENGINE_E_CANCELLED (0x80270001). Or that
/// Cancel was pressed in the box of a deletion (`deletion_box`). The code only in Windows' own words:
/// elsewhere it may be in the name of the file.
pub(crate) fn cancelled(detail: &str) -> bool {
    let raw = detail.rsplit('\u{1}').next().unwrap_or(detail);
    let of_windows = raw.starts_with(OF_TRASH) || raw.starts_with("windows error: ");
    (of_windows && matches!(hresult(raw), Some(0x8027_0000 | 0x8027_0001))) || detail.contains(crate::trash::system::STOPPED)
}

/// Whether `raw` is an error of the `trash` crate, in its words, that `recognise` does not know: one
/// without a code of the system (`Unknown`, `CanonicalizePath`, a trash it cannot use), or with another
/// of Linux. Not an HRESULT: its description is Windows' own, in the user's language, and is shown.
pub(super) fn trash_unsaid(raw: &str) -> bool {
    raw.starts_with(OF_TRASH) &&recognise(raw).is_none() && (os_code(raw).is_some() || hresult(raw).is_none())
}

/// N in "(os error N)", or in "Os { code: N, kind: …": the system's error inside one of the `trash`
/// crate on Linux (D458). On Windows the crate writes an HRESULT, with no kind (`hresult`).
pub(crate) fn os_code(text: &str) -> Option<i32> {
    let text = &*without_context(text);
    let said = text.rsplit_once("(os error ").and_then(|(_, after)| after.split_once(')'));
    let inside = || text.rsplit_once("Os { code: ").and_then(|(_, after)| after.split_once(", kind: "));
    said.or_else(inside)?.0.trim().parse().ok()
}
