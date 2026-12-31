//! The layers of an XCF (GIMP), from its header only. ImageMagick reads every layer of an XCF to
//! flatten them (`magick`), so their pixels together are held to the ceiling of a picture
//! (`pixel_limit`) before it reads them (audit 27/11, R11, Q11). ImageMagick's own ping of every
//! layer could not tell them safely: it holds about 46 KB a layer (20000 layers of 100 x 100, a
//! file of 80 KB: 920 MB) and works through each layer's pixels (5 s for 200 layers of 4096 x
//! 4096). The header is walked the way ImageMagick 7.1.2 reads it (`coders/xcf.c`), so the layers
//! counted are those it would read. ImageMagick also holds about 48 KB for every layer whatever
//! its size (5000 layers of 100 x 100, a file of about 20 KB: 1 GB), so each layer counts at least
//! `LEAST` pixels, which holds the layers to 2048 (audit 27/11, R11, Q14, Q16).

/// The fewest pixels a layer counts for: 512 x 512, so 2048 layers at most.
const LEAST: u64 = 512 * 512;

/// The layers of `xcf`, refused when their pixels together go beyond the ceiling of `pixel_limit`;
/// each layer counts at least `LEAST` pixels; the error says the size of the canvas. Refused too
/// when its header cannot be read here: ImageMagick, which has just taken it as an XCF, may read it
/// otherwise, with more layers (audit 0.80.0, N06.1).
pub(super) fn check(xcf: &[u8]) -> Result<(), String> {
    let Some((w, h, mut at, wide)) = header(xcf) else { return Err("XCF: a header not known".into()) };
    let mut all = 0u64;
    // The offsets of the layers, ended by 0; each layer starts with its width and height.
    while let Some(layer) = offset(xcf, at, wide).filter(|&o| o != 0) {
        at += if wide { 8 } else { 4 };
        let pixels = match (word(xcf, layer), word(xcf, layer.saturating_add(4))) {
            (Some(lw), Some(lh)) => u64::from(lw) * u64::from(lh),
            _ => 0,
        };
        all = all.saturating_add(pixels.max(LEAST));
        crate::pixel_limit::check_all(all, w.into(), h.into())?;
    }
    Ok(())
}

/// The canvas of `xcf`, where its list of layers starts and whether its offsets take 8 bytes.
fn header(xcf: &[u8]) -> Option<(u32, u32, usize, bool)> {
    // "gimp xcf file\0" is version 0, "gimp xcf v011\0" version 11: written so by GIMP, and no other
    // way taken. ImageMagick takes more: the letters in either case, a blank or a sign before the digits.
    let version = match xcf.get(..14)?.strip_prefix(b"gimp xcf ")? {
        b"file\0" => 0,
        [b'v', digits @ .., 0] if digits.iter().all(u8::is_ascii_digit) => digits.iter().fold(0u32, |v, b| v * 10 + u32::from(b - b'0')),
        _ => return None,
    };
    let (w, h) = (word(xcf, 14)?, word(xcf, 18)?);
    // Then the colour model and, from version 4, the precision.
    let mut at = if version >= 4 { 30 } else { 26 };
    // The properties, ended by the one of type 0. ImageMagick takes the length of these few from
    // their content, not from the length written before them.
    loop {
        let (kind, size) = (word(xcf, at)?, word(xcf, at + 4)? as usize);
        at += 8;
        at = at.checked_add(match kind {
            0 => return Some((w, h, at, version >= 4)),
            1 => 4 + 3 * word(xcf, at)? as usize,
            17 => 1,
            19 => 8,
            20 | 22 => 4,
            24 => {
                let mut end = at + 8;
                for _ in 0..5 {
                    end = end.checked_add(4 + word(xcf, end)? as usize)?;
                }
                end - at
            }
            _ => size,
        })?;
    }
}

/// The offset at `at`: 8 bytes from version 4, as ImageMagick reads it, 4 before.
fn offset(xcf: &[u8], at: usize, wide: bool) -> Option<usize> {
    if wide {
        let b = xcf.get(at..at.checked_add(8)?)?;
        usize::try_from(u64::from_be_bytes(b.try_into().ok()?)).ok()
    } else {
        word(xcf, at).map(|w| w as usize)
    }
}

/// The big-endian number of 4 bytes at `at`.
fn word(xcf: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(xcf.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
