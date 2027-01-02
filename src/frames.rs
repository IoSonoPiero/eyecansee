//! The frames of an animated image (GIF, WebP, APNG), read for the viewer, which plays them
//! (`frames_view.rs`); the pages of a TIFF, which it turns, are in `pages.rs`. No egui here but
//! its image type.

use std::borrow::Cow;
use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::ColorImage;
use image::{AnimationDecoder, ColorType, DynamicImage, ImageDecoder, RgbaImage};

use crate::encode::Format;
use crate::tiff_file::{self, point_at};

pub(crate) mod pages;

pub use pages::{Page, Pages};

/// Most memory the frames of one image may take, as decoded (4 bytes a pixel): beyond it the
/// viewer shows only the first, with a note. Up to five images around the open one are read ahead.
/// Also of the pages of a TIFF held at once (`pages.rs`).
pub const MAX_BYTES: usize = 256 << 20;

/// A frame shorter than this is shown for `SLOW` instead, as the browsers do: GIFs saved with no
/// delay (0 or 10 ms) were meant to run at about ten frames a second.
const FAST: Duration = Duration::from_millis(20);
const SLOW: Duration = Duration::from_millis(100);

pub enum Sequence {
    /// The frames of an animation, each with how long it stays.
    Animation(Vec<(Arc<ColorImage>, Duration)>),
    /// The pages of a TIFF.
    Pages(Box<Pages>),
    /// An animation too large to keep in memory: the first frame only.
    TooLarge,
}

impl Sequence {
    /// How many pictures the viewer can show (0 for one too large).
    pub fn len(&self) -> usize {
        match self {
            Sequence::Animation(f) => f.len(),
            Sequence::Pages(p) => p.len(),
            Sequence::TooLarge => 0,
        }
    }

    /// The frame `at`, or the page when it is held (`Pages::get`).
    pub fn image(&self, at: usize) -> Option<Arc<ColorImage>> {
        match self {
            Sequence::Animation(f) => f.get(at).map(|f| f.0.clone()),
            Sequence::Pages(p) => p.get(at)?.ok().map(|p| p.image.clone()),
            Sequence::TooLarge => None,
        }
    }
}

/// The frames of an animation; `None` for a single picture, a TIFF (`Pages::new`) or a format the
/// viewer does not play.
pub fn read(bytes: &[u8], name: &str) -> Option<Sequence> {
    read_within(bytes, name, MAX_BYTES)
}

/// `read`, its frames in `most` bytes.
fn read_within(bytes: &[u8], name: &str, most: usize) -> Option<Sequence> {
    let Opened::Frames(frames, _, canvas) = opened(bytes, name)? else { return None };
    // Known from the header: the first frame, as large, is not made to find it out (audit N06.5).
    if canvas > most {
        return Some(Sequence::TooLarge);
    }
    match animation(frames, most) {
        Ok(Sequence::Animation(f)) if f.len() < 2 => None,
        Ok(s) => Some(s),
        Err(e) => {
            log!("frames of {name:?}: {e}");
            None
        }
    }
}

/// An image the viewer plays or turns the pages of.
enum Opened<'a> {
    /// The frames of an animation, the colour of the pixels in its file, and the bytes of one of them.
    Frames(image::Frames<'a>, ColorType, usize),
    Pages,
}

/// The bytes of a frame of `decoder`, as large as its canvas, four a pixel.
fn canvas(decoder: &impl image::ImageDecoder) -> usize {
    let (w, h) = decoder.dimensions();
    (w as usize).saturating_mul(h as usize).saturating_mul(4)
}

/// The decoder of an animation, or a TIFF (of one page too), whatever its name says
/// (`inside::real_name`).
fn opened<'a>(bytes: &'a [u8], name: &str) -> Option<Opened<'a>> {
    use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
    let cursor = || Cursor::new(bytes);
    match Format::of_file(&crate::inside::real_name(bytes, name))? {
        Format::Gif => GifDecoder::new(cursor()).ok().and_then(sized).map(|d| (d.color_type(), canvas(&d), d)).map(|(c, size, d)| Opened::Frames(d.into_frames(), c, size)),
        Format::Webp => WebPDecoder::new(cursor()).ok().filter(|d| d.has_animation()).and_then(sized).map(|d| (d.color_type(), canvas(&d), d)).map(|(c, size, d)| Opened::Frames(d.into_frames(), c, size)),
        Format::Png => {
            let d = PngDecoder::new(cursor()).ok().filter(|d| d.is_apng().unwrap_or(false)).and_then(sized)?;
            let (colour, size) = (d.color_type(), canvas(&d));
            d.apng().ok().map(|d| Opened::Frames(d.into_frames(), colour, size))
        }
        Format::Tiff => Some(Opened::Pages),
        _ => None,
    }
}

/// The frame or page `at` of an image, as the viewer shows it but read from the file `bytes` at
/// its full quality (the viewer's has 8 bits and no more pixels than a texture): for Save as….
/// With it the file its metadata are read from: of a page, with the header at that page. A page too
/// large for the memory is an error (`view_memory::error`), unless opened `anyway`.
pub fn picture<'a>(bytes: &'a [u8], name: &str, at: usize, anyway: bool) -> Result<(DynamicImage, Cow<'a, [u8]>), String> {
    let missing = || format!("no frame or page {}", at + 1);
    match opened(bytes, name).ok_or_else(missing)? {
        Opened::Frames(mut frames, colour, _) => {
            let frame = frames.nth(at).ok_or_else(missing)?.map_err(|e| e.to_string())?;
            Ok((in_colour(frame.into_buffer(), colour), Cow::Borrowed(bytes)))
        }
        Opened::Pages => {
            let offset = found(bytes)?.list.get(at).ok_or_else(missing)?.at;
            let mut page = bytes.to_vec();
            point_at(&mut page, offset).ok_or("not a TIFF header")?;
            // Each page has its own size: the memory was looked at for the first (`view_memory::read`).
            if !anyway && let Some(need) = pages::too_large(&page, name, crate::view_memory::Use::Whole) {
                return Err(crate::view_memory::error(need));
            }
            Ok((crate::decode::decode_full_noted(&page, name, &|_| None)?.0, Cow::Owned(page)))
        }
    }
}

/// A frame, always given as RGBA, in the colour of its file: without an alpha it does not use,
/// in greys if the file is.
fn in_colour(frame: RgbaImage, colour: ColorType) -> DynamicImage {
    let opaque = !colour.has_alpha() && frame.pixels().all(|p| p[3] == 255);
    let frame = DynamicImage::ImageRgba8(frame);
    match (colour.has_color(), opaque) {
        (true, true) => DynamicImage::ImageRgb8(frame.into_rgb8()),
        (true, false) => frame,
        (false, true) => DynamicImage::ImageLuma8(frame.into_luma8()),
        (false, false) => DynamicImage::ImageLumaA8(frame.into_luma_alpha8()),
    }
}

/// The decoder, when its canvas is within the ceiling (`pixel_limit`): the canvas is made before
/// the first frame.
fn sized<D: image::ImageDecoder>(mut decoder: D) -> Option<D> {
    crate::pixel_limit::checked(&mut decoder).inspect_err(|e| log!("frames: {e}")).ok()?;
    Some(decoder)
}

fn animation(frames: image::Frames<'_>, most: usize) -> Result<Sequence, String> {
    let mut out = Vec::new();
    let mut size = 0;
    for frame in frames {
        let frame = frame.map_err(|e| e.to_string())?;
        let (num, den) = frame.delay().numer_denom_ms();
        let buffer = frame.into_buffer();
        size += buffer.len();
        if size > most {
            return Ok(Sequence::TooLarge);
        }
        let image = ColorImage::from_rgba_unmultiplied([buffer.width() as usize, buffer.height() as usize], buffer.as_raw());
        out.push((Arc::new(image), delay(num, den)));
    }
    Ok(Sequence::Animation(out))
}

fn delay(num: u32, den: u32) -> Duration {
    let d = Duration::from_micros(num as u64 * 1000 / den.max(1) as u64);
    if d < FAST { SLOW } else { d }
}

/// The pages of the TIFF `bytes`, as the print and all that writes them count them.
fn found(bytes: &[u8]) -> Result<tiff_file::Pages, String> {
    tiff_file::pages(&mut Cursor::new(bytes)).map_err(|e| format!("{e:?}"))
}

/// The pixels of a picture of the viewer (egui's, with the colour multiplied by the alpha) as an
/// image: a frame or page shown, printed (#385) or copied (#430), or an image pasted in the editor.
pub fn unmultiplied(frame: &ColorImage) -> image::RgbaImage {
    let [w, h] = frame.resolution();
    let raw = frame.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    image::RgbaImage::from_raw(w as u32, h as u32, raw).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    /// A frame of the viewer back to its own colours: half transparent red stays red.
    #[test]
    fn frame_pixels_unmultiplied() {
        let frame = super::ColorImage::new([2, 1], vec![eframe::egui::Color32::from_rgba_unmultiplied(200, 0, 0, 128), eframe::egui::Color32::from_rgb(1, 2, 3)]);
        let px = super::unmultiplied(&frame);
        assert_eq!(px.dimensions(), (2, 1));
        let red = px.get_pixel(0, 0);
        assert!(red[0] >= 198 && red[1] == 0 && red[3] == 128, "{red:?}");
        assert_eq!(px.get_pixel(1, 0).0, [1, 2, 3, 255]);
    }

    use super::*;
    use image::{Delay, Frame, ImageEncoder, Rgba, RgbaImage};

    fn frame(colour: [u8; 4], ms: u32) -> Frame {
        Frame::from_parts(RgbaImage::from_pixel(8, 6, Rgba(colour)), 0, 0, Delay::from_numer_denom_ms(ms, 1))
    }

    fn gif(frames: Vec<Frame>) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut out);
            enc.encode_frames(frames).unwrap();
        }
        out
    }

    #[test]
    fn gif_frames_and_delays() {
        let bytes = gif(vec![frame([255, 0, 0, 255], 200), frame([0, 255, 0, 255], 0), frame([0, 0, 255, 255], 50)]);
        let Some(Sequence::Animation(f)) = read(&bytes, "a.gif") else { panic!("not an animation") };
        assert_eq!(f.len(), 3);
        assert_eq!(f[0].1, Duration::from_millis(200));
        // No delay: shown as the browsers show it.
        assert_eq!(f[1].1, SLOW);
        assert_eq!(f[2].1, Duration::from_millis(50));
        assert_eq!(f[1].0.resolution(), [8, 6]);
        assert_eq!(f[1].0.pixels()[0], eframe::egui::Color32::from_rgb(0, 255, 0));
    }

    #[test]
    fn single_gif_is_not_a_sequence() {
        let bytes = gif(vec![frame([255, 0, 0, 255], 100)]);
        assert!(read(&bytes, "a.gif").is_none());
    }

    #[test]
    fn plain_png_is_not_a_sequence() {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes).write_image(&[0u8; 4 * 4 * 3], 4, 4, image::ExtendedColorType::Rgb8).unwrap();
        assert!(read(&bytes, "a.png").is_none());
    }

    #[test]
    fn huge_animation_is_too_large() {
        // 2048×2048 RGBA is 16 MB a frame: past MAX_BYTES before the last.
        let n = MAX_BYTES / (2048 * 2048 * 4) + 1;
        let big = (0..n).map(|i| Frame::from_parts(RgbaImage::from_pixel(2048, 2048, Rgba([i as u8, 0, 0, 255])), 0, 0, Delay::from_numer_denom_ms(100, 1)));
        let bytes = gif(big.collect());
        assert!(matches!(read(&bytes, "big.gif"), Some(Sequence::TooLarge)));
    }

    /// Audit N06.5: an animation whose canvas alone is past the ceiling is too large from its header,
    /// with no frame made to find it out. Two frames of 8 × 6, made up, on a screen of 1000 × 1000
    /// (4 MB), and a ceiling of 1 MB; one whose canvas is within it is read as ever.
    #[test]
    fn a_canvas_too_large_is_not_made() {
        let mut bytes = gif(vec![frame([255, 0, 0, 255], 100), frame([0, 255, 0, 255], 100)]);
        assert!(matches!(read_within(&bytes, "a.gif", 1 << 20), Some(Sequence::Animation(f)) if f.len() == 2));
        bytes[6..10].copy_from_slice(&[0xE8, 3, 0xE8, 3]);
        let (read, held) = crate::test_alloc::peak(|| read_within(&bytes, "a.gif", 1 << 20));
        assert!(matches!(read, Some(Sequence::TooLarge)) && held < 1 << 20, "{held} bytes held");
    }

    /// The pages of a TIFF are not read here, all at once, but as they are shown (`Pages`).
    #[test]
    fn a_tiff_is_not_an_animation() {
        assert!(read(&pages::tests::tiff_pages(&[(4, 3, 10), (4, 3, 20)]), "a.tif").is_none());
    }

    /// Audit 3.4: a GIF of 86 bytes whose screen is 65535 x 65535 does not have its first canvas
    /// (17 GB) made before the size is looked at.
    #[test]
    fn audit_3_4_gif_screen() {
        let mut bytes = gif(vec![frame([255, 0, 0, 255], 100), frame([0, 255, 0, 255], 100)]);
        // Logical screen: width and height, little endian, after "GIF89a".
        bytes[6..10].copy_from_slice(&[0xFF; 4]);
        let (refused, most) = crate::test_alloc::peak(|| matches!(read(&bytes, "a.gif"), None | Some(Sequence::TooLarge)));
        assert!(refused && most < 64 << 20, "refused: {refused}, {most} bytes held");
    }
}
