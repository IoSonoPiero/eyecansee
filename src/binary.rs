//! Reading and writing binary files: bytes searched for, and the numbers and directories of a
//! TIFF block (an EXIF, the MPF of a JPEG, a Canon CIFF) in its byte order. One copy of what
//! `motion`, `ultrahdr`, `xmp`, `raw_meta`, `pano`, `meta`, `exif_place` and `encode::density`
//! each wrote for themselves (audit 17/11, 3.17).

/// Where `needle` first is in `hay`.
pub(crate) fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Where `needle` last is in `hay`.
pub(crate) fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

/// The byte order of a TIFF block, by its header: little-endian ("II*\0"), big-endian ("MM\0*").
pub(crate) fn tiff_order(t: &[u8]) -> Option<bool> {
    match t.get(..4)? {
        b"II*\0" => Some(true),
        b"MM\0*" => Some(false),
        _ => None,
    }
}

/// The 16-bit number at `at`; `None` past the end.
pub(crate) fn u16_at(b: &[u8], at: usize, little: bool) -> Option<u16> {
    let v: [u8; 2] = b.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(if little { u16::from_le_bytes(v) } else { u16::from_be_bytes(v) })
}

/// The 32-bit number at `at`; `None` past the end.
pub(crate) fn u32_at(b: &[u8], at: usize, little: bool) -> Option<u32> {
    let v: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(if little { u32::from_le_bytes(v) } else { u32::from_be_bytes(v) })
}

/// A 16-bit number as written in the byte order.
pub(crate) fn short(v: u16, little: bool) -> [u8; 2] {
    if little { v.to_le_bytes() } else { v.to_be_bytes() }
}

/// Bytes of one value of a TIFF type; `None` for a type unknown.
pub(crate) fn type_size(ty: u16) -> Option<usize> {
    match ty {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

/// A 32-bit number as written in the byte order.
pub(crate) fn long(v: u32, little: bool) -> [u8; 4] {
    if little { v.to_le_bytes() } else { v.to_be_bytes() }
}

/// A TIFF directory entry, 12 bytes: tag, type, count, then the value or where it is.
pub(crate) fn entry(tag: u16, ty: u16, count: u32, value: [u8; 4], little: bool) -> Vec<u8> {
    [&short(tag, little)[..], &short(ty, little), &long(count, little), &value].concat()
}

/// The tag of a directory entry (12 bytes).
pub(crate) fn tag(entry: &[u8], little: bool) -> u16 {
    u16_at(entry, 0, little).unwrap_or_default()
}

/// `entries` (12 bytes each) as a directory at the end of `out`, sorted by tag as TIFF asks, then
/// `next` (where the next directory is, 4 bytes): where the directory starts.
pub(crate) fn push_directory(out: &mut Vec<u8>, mut entries: Vec<Vec<u8>>, next: &[u8], little: bool) -> u32 {
    entries.sort_by_key(|e| tag(e, little));
    let at = out.len() as u32;
    out.extend(short(entries.len() as u16, little));
    out.extend(entries.concat());
    out.extend_from_slice(next);
    at
}

/// `push_directory` as the new main directory of the block `out`: its header points to it, and
/// the old one stays behind, unused. Nothing else moves, so every offset (a maker note's too)
/// stays right.
pub(crate) fn push_main_directory(out: &mut Vec<u8>, entries: Vec<Vec<u8>>, next: &[u8], little: bool) {
    let at = push_directory(out, entries, next, little);
    out[4..8].copy_from_slice(&long(at, little));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `find` and `rfind`: the first and the last place of the bytes, at the edges too and
    /// overlapping; none when they are missing or longer than where they are looked for.
    #[test]
    fn find_first_and_last() {
        assert_eq!((find(b"abcabc", b"bc"), rfind(b"abcabc", b"bc")), (Some(1), Some(4)));
        assert_eq!((find(b"abc", b"abc"), rfind(b"abc", b"abc")), (Some(0), Some(0)));
        assert_eq!((find(b"aaa", b"aa"), rfind(b"aaa", b"aa")), (Some(0), Some(1)));
        assert_eq!((find(b"ab", b"abc"), rfind(b"ab", b"abc")), (None, None));
        assert_eq!((find(b"", b"a"), find(b"abc", b"x")), (None, None));
    }

    /// Numbers in both byte orders, none past the end (or past the last address); a directory
    /// sorted by tag, the header pointing to the new main one.
    #[test]
    fn tiff_numbers_and_directories() {
        assert_eq!((tiff_order(b"II*\0"), tiff_order(b"MM\0*"), tiff_order(b"II*"), tiff_order(b"MM*\0")), (Some(true), Some(false), None, None));
        let b = [1, 2, 3, 4, 5];
        assert_eq!((u16_at(&b, 3, true), u16_at(&b, 3, false), u16_at(&b, 4, true)), (Some(0x0504), Some(0x0405), None));
        assert_eq!((u32_at(&b, 1, true), u32_at(&b, 1, false), u32_at(&b, 2, true)), (Some(0x0504_0302), Some(0x0203_0405), None));
        assert_eq!((u16_at(&b, usize::MAX, true), u32_at(&b, usize::MAX - 2, true)), (None, None));
        assert_eq!((short(0x0102, true), short(0x0102, false), long(0x0102_0304, false)), ([2, 1], [1, 2], [1, 2, 3, 4]));
        for little in [true, false] {
            let mut out = [if little { *b"II*\0" } else { *b"MM\0*" }.as_slice(), &[0; 6]].concat();
            let entries = vec![entry(0x0110, 2, 4, *b"Cam\0", little), entry(0x010F, 2, 4, *b"Mak\0", little)];
            push_main_directory(&mut out, entries, &[0; 4], little);
            assert_eq!(u32_at(&out, 4, little), Some(10));
            assert_eq!(u16_at(&out, 10, little), Some(2));
            assert_eq!((tag(&out[12..24], little), tag(&out[24..36], little)), (0x010F, 0x0110), "sorted by tag");
            assert_eq!((&out[20..24], out.len()), (b"Mak\0".as_slice(), 40));
        }
    }
}
