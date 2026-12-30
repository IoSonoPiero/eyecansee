//! A picture enlarged by Convert and Resize, held to what this computer can make.

/// Whether the picture `image` of the file `name` can be made `w` × `h` pixels on a computer with `ram`,
/// or why it is left out (audit 0.80.0, N22.1): not larger than the largest one EyeCanSee opens, nor
/// made with more than half the memory, as one too large to be decoded (`too_large`). One that no
/// side grows of is not looked at: it takes less than what was decoded.
pub(super) fn can_grow(image: &image::DynamicImage, (w, h): (u32, u32), name: &str, ram: u64) -> Result<(), (&'static str, String)> {
    if w <= image.width() && h <= image.height() {
        return Ok(());
    }
    crate::pixel_limit::check(w.into(), h.into()).map_err(|_| (crate::pixel_limit::TOO_LARGE, format!("{name}, {w} × {h}")))?;
    // image-rs makes it first of the new height only, in floats, 16 bytes a pixel.
    let (new, between) = (u64::from(w) * u64::from(h) * u64::from(image.color().bytes_per_pixel()), u64::from(image.width()) * u64::from(h) * 16);
    match crate::thumb_memory::over_half(image.as_bytes().len() as u64 + new + between, ram) {
        true => Err((super::SKIP_TOO_LARGE, name.to_string())),
        false => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::can_grow;

    /// Audit 0.80.0, N22.1: a picture enlarged beyond the largest one EyeCanSee opens, or beyond
    /// half the computer's memory, is left out and said, not made: 65535 × 65535 asked for 17 GB.
    /// Only the count here, nothing so large is made; one not enlarged is never left out.
    #[test]
    fn n22_1_enlarged_beyond_the_memory_left_out() {
        let small = image::DynamicImage::new_rgb8(8, 8);
        let gib = 1 << 30;
        assert_eq!(can_grow(&small, (65535, 65535), "a.png", 1024 * gib), Err((crate::pixel_limit::TOO_LARGE, "a.png, 65535 × 65535".into())));
        // 400 megapixels in RGB: 1.2 GB, more than half of 2 GB and not of 8.
        assert_eq!(can_grow(&small, (20000, 20000), "a.png", 2 * gib), Err((crate::batch::SKIP_TOO_LARGE, "a.png".into())));
        assert_eq!(can_grow(&small, (20000, 20000), "a.png", 8 * gib), Ok(()));
        assert_eq!(can_grow(&small, (4, 8), "a.png", 1), Ok(()));
    }
}
