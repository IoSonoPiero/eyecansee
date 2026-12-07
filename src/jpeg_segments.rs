//! The segments of a JPEG before its coded data (APPn, COM, DQT…), read in one place for the
//! metadata read and written, the turns, the qualities and Ultra HDR (audit 17/11, 3.17; it was
//! `ultrahdr::segments`). `save_back::jpeg_end` (through the coded data, to EOI) and
//! `meta_read::jpeg::head` (reads in pieces) do another job and walk on their own.

/// The segments before the coded data: marker, start (at the 0xFF just before the marker) and
/// end. Fill bytes (0xFF before a marker, JPEG B.1.1.2) are passed over.
pub(crate) fn segments(b: &[u8]) -> Vec<(u8, usize, usize)> {
    let mut v = Vec::new();
    let mut i = 2;
    while i + 4 <= b.len() && b[i] == 0xFF {
        if b[i + 1] == 0xFF {
            i += 1;
            continue;
        }
        let marker = b[i + 1];
        // The length counts its own two bytes: less is not a segment, and who reads its content
        // from the fourth byte on would find the end before the start.
        let length = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        let end = i + 2 + length;
        if marker == 0xDA || length < 2 || end > b.len() {
            break;
        }
        v.push((marker, i, end));
        i = end;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A segment that says it is shorter than its own length field ends the list: its content
    /// cannot be read.
    #[test]
    fn a_segment_shorter_than_its_length_ends_the_list() {
        let good = [0xFF, 0xD8, 0xFF, 0xE1, 0, 4, 1, 2, 0xFF, 0xE2, 0, 2, 0xFF, 0xDA];
        assert_eq!(segments(&good), [(0xE1, 2, 8), (0xE2, 8, 12)]);
        for length in [0u8, 1] {
            let bad = [0xFF, 0xD8, 0xFF, 0xE1, 0, 4, 1, 2, 0xFF, 0xE1, 0, length, 9, 9, 9, 9];
            assert_eq!(segments(&bad), [(0xE1, 2, 8)]);
        }
    }

    /// What `segments` gives on cut and odd files, fixed before the other readers of JPEG
    /// segments were made to use it (audit 3.17). It reads from the third byte on without looking
    /// at the first two, stops at the first byte that is not 0xFF, and reads every marker as one
    /// with a length: an EOI or a restart marker followed by two bytes that fit is taken as a
    /// segment. A fill byte (0xFF before a marker) is passed over since Q31.
    #[test]
    fn segments_of_cut_and_odd_files() {
        for n in 0..=4 {
            assert_eq!(segments(&[0xFF, 0xD8, 0xFF, 0xE1][..n]), [], "{n} bytes");
        }
        let two = [0xFF, 0xD8, 0xFF, 0xE1, 0, 2, 0xFF, 0xE1, 0, 2];
        // The file and the segments listed.
        type Case<'a> = (&'a [u8], &'a [(u8, usize, usize)]);
        let cases: [Case; 10] = [
            // No SOI: not looked at.
            (&[0, 0, 0xFF, 0xE1, 0, 2], &[(0xE1, 2, 6)]),
            // The next segment ends past the file, or the file ends in its marker or length.
            (&[0xFF, 0xD8, 0xFF, 0xE1, 0, 2, 0xFF, 0xE2, 0, 9, 1], &[(0xE1, 2, 6)]),
            (&[0xFF, 0xD8, 0xFF, 0xE1, 0, 2, 0xFF, 0xE2, 0], &[(0xE1, 2, 6)]),
            (&[0xFF, 0xD8, 0xFF, 0xE1, 0, 2, 0xFF], &[(0xE1, 2, 6)]),
            // A byte that is not 0xFF between segments.
            (&[0xFF, 0xD8, 0xFF, 0xE1, 0, 2, 0, 0xFF, 0xE2, 0, 2], &[(0xE1, 2, 6)]),
            // A fill byte: passed over, the segment starts at the 0xFF before its marker.
            (&[0xFF, 0xD8, 0xFF, 0xFF, 0xE1, 0, 2, 0xFF, 0xE2, 0, 2], &[(0xE1, 3, 7), (0xE2, 7, 11)]),
            // EOI and a restart marker before the scan, followed by bytes that fit as a length.
            (&[0xFF, 0xD8, 0xFF, 0xD9, 0, 2, 0xFF, 0xE1, 0, 2], &[(0xD9, 2, 6), (0xE1, 6, 10)]),
            (&[0xFF, 0xD8, 0xFF, 0xD0, 0, 2, 0xFF, 0xE1, 0, 2], &[(0xD0, 2, 6), (0xE1, 6, 10)]),
            // The scan header ends the list, whatever follows.
            (&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2, 0xFF, 0xE1, 0, 2], &[]),
            // Segments of length 2 have no content and are listed.
            (&two, &[(0xE1, 2, 6), (0xE1, 6, 10)]),
        ];
        for (k, (bytes, want)) in cases.iter().enumerate() {
            assert_eq!(segments(bytes), *want, "case {k}");
        }
    }

    /// Fill bytes after SOI, between two segments and before the scan are passed over: each
    /// segment starts at the 0xFF just before its marker. A file that ends in fill bytes ends the
    /// list there (Q31).
    #[test]
    fn segments_pass_over_fill_bytes() {
        let filled = [0xFF, 0xD8, 0xFF, 0xFF, 0xFF, 0xE1, 0, 4, 1, 2, 0xFF, 0xFF, 0xE2, 0, 2, 0xFF, 0xFF, 0xFF, 0xDA, 0, 2];
        assert_eq!(segments(&filled), [(0xE1, 4, 10), (0xE2, 11, 15)]);
        // Long enough that the first fill byte and the marker after it would fit as a length.
        let long = [&filled[..], &[0; 70_000]].concat();
        assert_eq!(segments(&long), [(0xE1, 4, 10), (0xE2, 11, 15)]);
        for n in 1..=5 {
            let cut = [&[0xFF, 0xD8, 0xFF, 0xE1, 0, 2][..], &[0xFF; 5][..n]].concat();
            assert_eq!(segments(&cut), [(0xE1, 2, 6)], "{n} fill bytes at the end");
        }
        assert_eq!(segments(&[0xFF, 0xD8, 0xFF, 0xFF, 0xE1, 0]), []);
    }
}
