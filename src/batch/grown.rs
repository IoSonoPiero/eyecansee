//! A picture of another size made by Convert and Resize, held to what this computer can make.

/// Whether the picture `image` of the file `name` can be made `w` × `h` pixels on a computer with `ram`,
/// or why it is left out (audit 0.80.0, N22.1): not larger than the largest one EyeCanSee opens, nor
/// made with more than half the memory, as one too large to be decoded (`too_large`). Also one made
/// smaller, unless it was opened `anyway` (`Job::anyway`): what is between the two may take more than
/// what was decoded (R13.1).
pub(super) fn can_be_made(image: &image::DynamicImage, (w, h): (u32, u32), name: &str, ram: u64, anyway: bool) -> Result<(), (&'static str, String)> {
    if anyway && w <= image.width() && h <= image.height() {
        return Ok(());
    }
    crate::pixel_limit::check(w.into(), h.into()).map_err(|_| (super::COPY_TOO_LARGE, format!("{name}\u{1}{w} × {h}")))?;
    // image-rs makes it first of the new height only, in floats, 16 bytes a pixel.
    let (new, between) = (u64::from(w) * u64::from(h) * u64::from(image.color().bytes_per_pixel()), u64::from(image.width()) * u64::from(h) * 16);
    match crate::thumb_memory::over_half(image.as_bytes().len() as u64 + new + between, ram) {
        true => Err((super::SKIP_TOO_LARGE, name.to_string())),
        false => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::can_be_made;

    /// Audit 0.80.0, N22.1: a picture enlarged beyond the largest one EyeCanSee opens, or beyond
    /// half the computer's memory, is left out and said, not made: 65535 × 65535 asked for 17 GB.
    /// Only the count here, nothing so large is made.
    #[test]
    fn n22_1_enlarged_beyond_the_memory_left_out() {
        let small = image::DynamicImage::new_rgb8(8, 8);
        let gib = 1 << 30;
        assert_eq!(can_be_made(&small, (65535, 65535), "a.png", 1024 * gib, false), Err((crate::batch::COPY_TOO_LARGE, "a.png\u{1}65535 × 65535".into())));
        // 400 megapixels in RGB: 1.2 GB, more than half of 2 GB and not of 8.
        for anyway in [false, true] {
            assert_eq!(can_be_made(&small, (20000, 20000), "a.png", 2 * gib, anyway), Err((crate::batch::SKIP_TOO_LARGE, "a.png".into())));
        }
        assert_eq!(can_be_made(&small, (20000, 20000), "a.png", 8 * gib, false), Ok(()));
    }

    /// R13.1: one made a little smaller asks for more than it takes: 2000 × 1900 in floats, 61 MB, for
    /// a grey one of 4 MB; not left out once opened anyway. Half as large, a photo is made with
    /// little memory.
    #[test]
    fn r13_1_reduced_beyond_the_memory_left_out() {
        let grey = image::DynamicImage::new_luma8(2000, 2000);
        let made = |side, ram, anyway| can_be_made(&grey, (side, side), "a.png", ram, anyway);
        assert_eq!(made(1900, 32 << 20, false), Err((crate::batch::SKIP_TOO_LARGE, "a.png".into())));
        assert_eq!([made(1900, 32 << 20, true), made(1900, 256 << 20, false), made(1000, 128 << 20, false)], [Ok(()), Ok(()), Ok(())]);
    }

    /// R13.3: Convert asks before it makes it. One row of pixels past the largest, in grey and from a
    /// small picture: were it made all the same, half a GB and not 17.
    #[test]
    fn r13_3_convert_leaves_out_one_enlarged_too_much() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_luma8(8, 8).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let job = crate::batch::Job { size: crate::batch::Size::Stretch(65535, 8193), enlarge: true, ..Default::default() };
        let made = crate::batch::convert(png.get_ref(), "a.png", &job).map(|(name, data)| (name, data.len()));
        assert_eq!(made, Err((crate::batch::COPY_TOO_LARGE, "a.png\u{1}65535 × 8193".into())));
        // R13.2: it said that the original is too large to be opened.
        for (lang, words) in [
            ("en", "a.png: the copy would be 65535 × 8193 pixels, more than the maximum of about 537 million; left out."),
            ("it", "a.png: la copia sarebbe di 65535 × 8193 pixel, più del massimo di circa 537 milioni; esclusa."),
        ] {
            let (id, detail) = made.as_ref().unwrap_err();
            let (_, copied) = crate::batch_summary::item(&crate::i18n::I18n::new(lang), id, detail, false);
            assert_eq!(crate::save_dialogs::plain(&copied), words);
        }
    }
}
