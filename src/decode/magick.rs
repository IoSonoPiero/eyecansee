//! ImageMagick in the decoders: the universal fallback, the policy set at start-up, what it may
//! read, and the metadata it gives. Moved out of `decode.rs` (R21), no change.
//! Every call into ImageMagick passes `magick_init`, the one door: on Windows ImageMagick is an
//! add-on downloaded when needed (`component::MAGICK`, #389), and without it the door gives
//! `MISSING` instead of calling a library that is not there (`magick_win`). A file's bytes pass
//! `magick_door`, which also keeps from it the files it is never given (a Canon CR3).

use super::*;

/// The error without ImageMagick (the additional formats not downloaded, Windows): the viewer
/// offers the download (`magick_addon`), the grid shows the picture's sign waiting for it.
pub const MISSING: &str = "the additional formats are missing";

#[cfg(test)]
thread_local! {
    /// ImageMagick taken as missing on this thread (`pretend_missing`).
    static ABSENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// ImageMagick taken as missing on the test's thread until the guard is dropped: how a Windows
/// without the add-on is tried on Linux, where ImageMagick is always linked.
#[cfg(test)]
pub(crate) fn pretend_missing() -> Absent {
    Absent(ABSENT.replace(true))
}

/// The guard of `pretend_missing`: puts back what was there.
#[cfg(test)]
pub(crate) struct Absent(bool);

#[cfg(test)]
impl Drop for Absent {
    fn drop(&mut self) {
        ABSENT.set(self.0);
    }
}

/// ImageMagick is there to be used: on Linux it is linked with the program; on Windows the add-on
/// is on the disk (`magick_win::found`, looked for again until found: the download may arrive
/// while the program runs). Cheap, for the menu bar and the grid: nothing is loaded here, only by
/// `magick_init`, when a file needs it.
pub fn present() -> bool {
    #[cfg(test)]
    if ABSENT.get() {
        return false;
    }
    #[cfg(all(feature = "magick", windows))]
    return crate::magick_win::found();
    #[cfg(all(feature = "magick", not(windows)))]
    return true;
    #[cfg(not(feature = "magick"))]
    false
}

/// A Canon CR3 (or CRM) by its content, whatever its name: `crx ` as the main brand of its `ftyp`
/// box, whatever size the box says, or among the compatible ones, as rawler tells it.
pub(crate) fn is_cr3(bytes: &[u8]) -> bool {
    /// More than any `ftyp` box holds; a box without a plain size is looked at up to here.
    const MOST: usize = 4096;
    if bytes.get(4..8) != Some(b"ftyp") {
        return false;
    }
    let size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let end = if size < 16 { MOST } else { size.min(MOST) }.min(bytes.len());
    let brand = |at: usize| bytes.get(at..at + 4) == Some(b"crx ");
    brand(8) || (16..end).step_by(4).any(brand)
}

/// A Canon CR3 or CRM by its name: only rawler reads them, so ImageMagick is not offered for one.
pub(crate) fn is_cr3_name(name: &str) -> bool {
    ext(name).is_some_and(|e| CR3.contains(&e.as_str()))
}

/// The extensions of the files of `is_cr3`.
const CR3: [&str; 2] = ["cr3", "crm"];

/// Compressed whole, with gzip or bzip2: not given to ImageMagick. No picture EyeCanSee gives it
/// starts so.
#[cfg(feature = "magick")]
fn packed(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1F, 0x8B]) || bytes.starts_with(b"BZh")
}

#[cfg(all(test, feature = "magick"))]
thread_local! {
    /// Files `magick_door` let through on this thread.
    pub(super) static LET_IN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The door for a file's bytes, in front of every call that hands them to ImageMagick: a Canon
/// CR3 never passes, whatever its name and the format asked for, only rawler reads it; nor does a
/// compressed file (`packed`). Then `magick_init`: after, so that such a file is not said to need
/// the additional formats, which would not open it.
#[cfg(feature = "magick")]
pub(super) fn magick_door(bytes: &[u8]) -> std::result::Result<(), String> {
    if is_cr3(bytes) {
        return Err("a Canon CR3 file is not given to ImageMagick".into());
    }
    if packed(bytes) {
        return Err("a compressed file is not given to ImageMagick".into());
    }
    magick_init()?;
    #[cfg(test)]
    LET_IN.set(LET_IN.get() + 1);
    Ok(())
}

/// ImageMagick after another reader failed with `e` (a RAW rawler does not know, a file its own
/// reader cannot open): its own error is not shown, the first reader's is. Without ImageMagick,
/// with `missing_said` (a RAW rawler does not know, which only ImageMagick can develop) the user
/// is told it is missing and offered it, the first error in the log; a file with a reader of its
/// own keeps that reader's error, the true one, and the viewer offers the download under it as a
/// last try (`magick_addon::may_help`; Piero, 6/12/2026). A picture too large never goes to it, nor
/// a RAW refused for what it declares (`last_word`).
pub(super) fn magick_after(e: Box<dyn Error + Send + Sync>, bytes: &[u8], format: Option<&str>, missing_said: bool) -> Result<DynamicImage> {
    if last_word(&*e) {
        return Err(e);
    }
    magick(bytes, format).map_err(|m| {
        if missing_said && m.to_string() == MISSING {
            log!("decode: {e}; ImageMagick, which might read it, is missing");
            m
        } else {
            e
        }
    })
}

/// ImageMagick started, once, with the policy of `magick_policy` (`MAGICK_POLICY` says whether it
/// took). The door to it: `MISSING` without it, and nothing of it called.
#[cfg(feature = "magick")]
pub(crate) fn magick_init() -> std::result::Result<(), String> {
    if !present() {
        return Err(MISSING.into());
    }
    // On Windows its libraries, loaded now that a file needs them (a failure is said as it is).
    #[cfg(windows)]
    crate::magick_win::load()?;
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        magick_rust::magick_wand_genesis();
        let policy = std::ffi::CString::new(magick_policy()).expect("no zero in the policy");
        // SAFETY: ImageMagick started above; the policy and the exception live through the call.
        let set = unsafe {
            let e = magick_rust::bindings::AcquireExceptionInfo();
            let set = magick_rust::bindings::SetMagickSecurityPolicy(policy.as_ptr(), e);
            magick_rust::bindings::DestroyExceptionInfo(e);
            set == magick_rust::bindings::MagickBooleanType::MagickTrue
        };
        if set {
            MAGICK_POLICY.store(true, std::sync::atomic::Ordering::Relaxed);
        } else {
            log!("ImageMagick: its policy was not set: no file is given to it by its content");
        }
    });
    Ok(())
}

/// ImageMagick has the policy of `magick_policy`: without it, it is given no file by its content
/// (with no format named), whatever it is.
#[cfg(feature = "magick")]
pub(super) static MAGICK_POLICY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What ImageMagick may do here: read the formats of `magick_reads`, write those EyeCanSee asks
/// it for (a PSD saved again, the profiles `magick_meta` takes out, MIFF in the tests), start no
/// other program, apply no filter module, read no list of files named in a file. Up to ImageMagick
/// 7.1.2-37 the same on every system, whatever `policy.xml` the package brings; from 7.1.2-38 (its
/// commit d9f82b0) what that file forbids stays forbidden, and this can only forbid more (the
/// `policy.xml` of our packages, ImageMagick's own, forbids nothing). From 7.1.2-38 too (d6324a1,
/// `IsCoderAuthorized`) a coder is used only if the name of its module is allowed: the profiles are
/// coders of the module META, which no coder is named after.
#[cfg(feature = "magick")]
pub(super) fn magick_policy() -> String {
    let read = magick_reads().join(",");
    format!(
        r#"<policymap>
  <policy domain="delegate" rights="none" pattern="*"/>
  <policy domain="filter" rights="none" pattern="*"/>
  <policy domain="path" rights="none" pattern="@*"/>
  <policy domain="coder" rights="none" pattern="*"/>
  <policy domain="coder" rights="read" pattern="{{{read}}}"/>
  <policy domain="coder" rights="read|write" pattern="{{PSD,MIFF}}"/>
  <policy domain="coder" rights="write" pattern="{{EXIF,XMP,8BIM,IPTC,ICC,ICM,META}}"/>
</policymap>"#
    )
}

/// The formats ImageMagick may read, by its names: the pictures EyeCanSee opens, by their
/// extensions (those handed to it, `MAGICK`; the RAW files it develops when rawler cannot; the
/// others, which may reach it by their content under a wrong extension, `decode_any`), never an
/// SVG (`resvg` draws those) nor a Canon CR3 (only rawler reads it: `magick_door` stops it first). Not ImageMagick's drawings, documents, scripts, texts or addresses
/// (MVG, MSL, PS, PDF, TEXT, URL…), which can read other files or start other programs.
#[cfg(feature = "magick")]
pub(super) fn magick_reads() -> Vec<String> {
    let image = image::ImageFormat::all().filter(|f| f.reading_enabled()).flat_map(|f| f.extensions_str().iter().copied());
    let raw = rawler::decoders::supported_extensions().iter().copied();
    let mut names: Vec<String> = MAGICK.iter().chain(EXTRA).chain(HEIF).chain(SONY_RAW).copied().chain(image).chain(raw).chain(["jxl", "jpeg", "tiff"]).map(str::to_uppercase).collect();
    names.retain(|n| kind(&format!("x.{}", n.to_lowercase())).is_some_and(|k| k != Kind::Svg));
    names.retain(|n| !CR3.contains(&n.to_lowercase().as_str()));
    names.sort();
    names.dedup();
    names
}

/// Universal fallback. Recognises the format from the content: formats without a signature
/// (e.g. TGA) only get here if their dedicated decoder already exists.
pub(super) fn magick(bytes: &[u8], format: Option<&str>) -> Result<DynamicImage> {
    values(bytes, format).map(|(img, light)| if light { super::light::shown(img) } else { img })
}

/// The picture of `magick`, and whether its values are amounts of light, not yet as shown (`light`).
#[cfg(feature = "magick")]
pub(super) fn values(bytes: &[u8], format: Option<&str>) -> Result<(DynamicImage, bool)> {
    magick_door(bytes)?;
    if format.is_none() && !MAGICK_POLICY.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("ImageMagick: not used by the content without its policy".into());
    }
    if let Some((flat, orientation)) = crate::tiff_file::without_orientation(bytes) {
        let mut img = magick(&flat, format)?;
        img.apply_orientation(orientation);
        return Ok((img, false));
    }
    let mut wand = magick_read(bytes, format)?;
    // Files with several images (GIF, MNG, layered PSD): the first is shown. An XCF gives one
    // image per layer and no merged one: its layers are flattened, keeping the transparency.
    wand.set_first_iterator();
    if wand.get_image_format().is_ok_and(|f| f == "XCF") {
        let mut none = magick_rust::PixelWand::new();
        none.set_color("none")?;
        wand.set_image_background_color(&none)?;
        wand = wand.merge_image_layers(magick_rust::LayerMethod::Flatten)?;
    }
    wand.auto_orient();
    let (w, h) = (wand.get_image_width(), wand.get_image_height());
    // Of these its 8 bits, cut at white, are not what is shown; a row at a time, in numbers twice as long.
    if wand.get_image_format().is_ok_and(|f| matches!(&*f, "EXR" | "HDR" | "PFM")) {
        let mut data = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let row = wand.export_image_pixels_double(0, y as isize, w, 1, "RGBA").ok_or("ImageMagick: pixel export failed")?;
            data.extend(row.iter().map(|v| *v as f32));
        }
        return Ok((DynamicImage::ImageRgba32F(image::ImageBuffer::from_raw(w as u32, h as u32, data).ok_or("ImageMagick: buffer")?), true));
    }
    let data = wand.export_image_pixels(0, 0, w, h, "RGBA").ok_or("ImageMagick: pixel export failed")?;
    Ok((DynamicImage::ImageRgba8(RgbaImage::from_raw(w as u32, h as u32, data).ok_or("ImageMagick: buffer")?), false))
}

/// The pictures of the file as ImageMagick reads them, after their size is checked (`magick_size`).
#[cfg(feature = "magick")]
pub(super) fn magick_read(bytes: &[u8], format: Option<&str>) -> Result<magick_rust::MagickWand> {
    magick_door(bytes)?;
    let mut wand = magick_rust::MagickWand::new();
    // The extension as a hint: some formats cannot be told from the content (PICT starts with
    // 512 empty bytes). A wrong one fails here and the caller tries again without it.
    if let Some(f) = format {
        wand.set_format(f)?;
    }
    if !magick_size(bytes, format)? {
        wand.set_filename(FIRST)?;
    }
    wand.read_image_blob(bytes)?;
    Ok(wand)
}

/// The name given to ImageMagick for a file read by `magick_read`: its `[0]` makes it read only
/// the first picture, the one shown. A file of a few KB can hold thousands of frames, each as
/// large as `pixel_limit` allows, and ImageMagick read them all (audit 27/11, R11).
#[cfg(feature = "magick")]
const FIRST: &str = "picture[0]";

/// The size of the pictures `magick_read` reads (and of their canvas), from the headers only,
/// checked before ImageMagick reads the pixels: the first, or every layer of an XCF, which are
/// flattened (`magick`), each and all together (`xcf::check`); then it says that every picture is
/// to be read. A file it cannot ping is
/// left to `read_image_blob`.
#[cfg(feature = "magick")]
pub(super) fn magick_size(bytes: &[u8], format: Option<&str>) -> Result<bool> {
    magick_door(bytes)?;
    let pinged = |name: &str| -> Result<Option<magick_rust::MagickWand>> {
        let mut ping = magick_rust::MagickWand::new();
        if let Some(f) = format {
            ping.set_format(f)?;
        }
        ping.set_filename(name)?;
        Ok(ping.ping_image_blob(bytes).is_ok().then_some(ping))
    };
    let Some(mut ping) = pinged(FIRST)? else { return Ok(false) };
    let layers = ping.get_image_format().is_ok_and(|f| f == "XCF");
    if layers {
        // Their pixels together first, from the header: ImageMagick's ping of every layer holds
        // memory for each (`xcf`).
        super::xcf::check(bytes)?;
        let Some(all) = pinged("")? else { return Ok(false) };
        ping = all;
    }
    ping.set_first_iterator();
    loop {
        let (pw, ph, ..) = ping.get_image_page();
        crate::pixel_limit::check(ping.get_image_width() as u64, ping.get_image_height() as u64)?;
        crate::pixel_limit::check(pw as u64, ph as u64)?;
        if !ping.next_image() {
            return Ok(layers);
        }
    }
}

/// Is `name` one of the formats handed to ImageMagick (`MAGICK`)?
pub fn is_magick(name: &str) -> bool {
    kind(name) == Some(Kind::Magick)
}

/// The metadata of a file ImageMagick reads, as it hands out its profiles: EXIF, XMP, the
/// Photoshop block (or the bare IPTC) and the colour profile. The profile only when it is RGB:
/// the pixels are exported as RGB (`magick`), so a CMYK or grey profile would not describe them.
#[cfg(feature = "magick")]
pub fn magick_meta(bytes: &[u8]) -> crate::meta_write::Extra {
    let mut x = crate::meta_write::Extra::default();
    let Some(wand) = meta_ping(bytes) else { return x };
    let profile = |p: &str| wand.write_image_blob(p).ok().filter(|b| !b.is_empty());
    // ImageMagick keeps the EXIF with the "Exif\0\0" of a JPEG segment in front.
    x.exif = profile("exif").map(|e| e.strip_prefix(b"Exif\0\0").map(<[u8]>::to_vec).unwrap_or(e));
    x.xmp = profile("xmp");
    x.irb = profile("8bim").or_else(|| profile("iptc").map(|i| crate::meta_write::irb_of_iim(&i)));
    x.icc = profile("icc").filter(|p| crate::encode::profile_fits(p, false));
    x
}

/// The file's first picture pinged for its profiles (`magick_meta`): nothing without ImageMagick (the picture
/// itself is not read either, `MISSING`), without the policy (it is read by its content,
/// `MAGICK_POLICY`) or when ImageMagick cannot ping it.
#[cfg(feature = "magick")]
pub(super) fn meta_ping(bytes: &[u8]) -> Option<magick_rust::MagickWand> {
    if magick_door(bytes).is_err() || !MAGICK_POLICY.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    // Only the first picture, the one shown and saved, as `magick_read` reads it: a file of a
    // few KB can hold thousands (R11N).
    let mut wand = magick_rust::MagickWand::new();
    wand.set_filename(FIRST).ok()?;
    wand.ping_image_blob(bytes).is_ok().then_some(wand)
}

#[cfg(not(feature = "magick"))]
pub fn magick_meta(_: &[u8]) -> crate::meta_write::Extra {
    crate::meta_write::Extra::default()
}

// Builds without ImageMagick (feature `magick`): a file recognised from its content gives this error.
#[cfg(not(feature = "magick"))]
pub(super) fn values(_: &[u8], _: Option<&str>) -> Result<(DynamicImage, bool)> {
    Err("ImageMagick: not included in this build".into())
}
