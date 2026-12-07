//! Reading binary files: bytes searched for. One copy of what `motion`, `ultrahdr`, `xmp`,
//! `raw_meta` and `pano` each wrote for themselves (audit 17/11, 3.17).

/// Where `needle` first is in `hay`.
pub(crate) fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Where `needle` last is in `hay`.
pub(crate) fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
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
}
