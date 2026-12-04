//! ImageMagick in the decoders: the universal fallback, the policy set at start-up, what it may
//! read, and the metadata it gives. Moved out of `decode.rs` (R21), no change.

use super::*;

/// ImageMagick started, once: on Windows with its coders beside the exe, then with the policy of
/// `magick_policy` (`MAGICK_POLICY` says whether it took).
#[cfg(feature = "magick")]
pub(crate) fn magick_init() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        // On Windows ImageMagick ships beside the exe (zip and installer): without these it looks
        // for its coders only where the registry of an installed ImageMagick says.
        #[cfg(windows)]
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) {
            for (var, sub) in [
                ("MAGICK_CODER_MODULE_PATH", "modules/coders"),
                ("MAGICK_CODER_FILTER_PATH", "modules/filters"),
                ("MAGICK_CONFIGURE_PATH", ""),
            ] {
                if std::env::var_os(var).is_none() && dir.join("modules").is_dir() {
                    // SAFETY: once, before ImageMagick starts; no other code of ours reads these.
                    unsafe { std::env::set_var(var, dir.join(sub)) };
                }
            }
        }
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
}

/// ImageMagick has the policy of `magick_policy`: without it, it is given no file by its content
/// (with no format named), whatever it is.
#[cfg(feature = "magick")]
pub(super) static MAGICK_POLICY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What ImageMagick may do here: read the formats of `magick_reads`, write those EyeCanSee asks
/// it for (a PSD saved again, the profiles `magick_meta` takes out, MIFF in the tests), start no
/// other program, apply no filter module, read no list of files named in a file. The same on every
/// system, whatever `policy.xml` the package brings.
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
  <policy domain="coder" rights="write" pattern="{{EXIF,XMP,8BIM,IPTC,ICC,ICM}}"/>
</policymap>"#
    )
}

/// The formats ImageMagick may read, by its names: the pictures EyeCanSee opens, by their
/// extensions (those handed to it, `MAGICK`; the RAW files it develops when rawler cannot; the
/// others, which may reach it by their content under a wrong extension, `decode_any`), never an
/// SVG (`resvg` draws those). Not ImageMagick's drawings, documents, scripts, texts or addresses
/// (MVG, MSL, PS, PDF, TEXT, URL…), which can read other files or start other programs.
#[cfg(feature = "magick")]
pub(super) fn magick_reads() -> Vec<String> {
    let image = image::ImageFormat::all().filter(|f| f.reading_enabled()).flat_map(|f| f.extensions_str().iter().copied());
    let raw = rawler::decoders::supported_extensions().iter().copied();
    let mut names: Vec<String> = MAGICK.iter().chain(EXTRA).chain(HEIF).chain(SONY_RAW).copied().chain(image).chain(raw).chain(["jxl", "jpeg", "tiff"]).map(str::to_uppercase).collect();
    names.retain(|n| kind(&format!("x.{}", n.to_lowercase())).is_some_and(|k| k != Kind::Svg));
    names.sort();
    names.dedup();
    names
}

/// Universal fallback. Recognises the format from the content: formats without a signature
/// (e.g. TGA) only get here if their dedicated decoder already exists.
#[cfg(feature = "magick")]
pub(super) fn magick(bytes: &[u8], format: Option<&str>) -> Result<DynamicImage> {
    magick_init();
    if format.is_none() && !MAGICK_POLICY.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("ImageMagick: not used by the content without its policy".into());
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
    let data = wand.export_image_pixels(0, 0, w, h, "RGBA").ok_or("ImageMagick: pixel export failed")?;
    Ok(DynamicImage::ImageRgba8(RgbaImage::from_raw(w as u32, h as u32, data).ok_or("ImageMagick: buffer")?))
}

/// The pictures of the file as ImageMagick reads them, after their size is checked (`magick_size`).
#[cfg(feature = "magick")]
pub(super) fn magick_read(bytes: &[u8], format: Option<&str>) -> Result<magick_rust::MagickWand> {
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
    use magick_rust::MagickWand;
    magick_init();
    let wand = MagickWand::new();
    let mut x = crate::meta_write::Extra::default();
    // Read by its content: not without the policy (`MAGICK_POLICY`).
    if !MAGICK_POLICY.load(std::sync::atomic::Ordering::Relaxed) || wand.ping_image_blob(bytes).is_err() {
        return x;
    }
    let profile = |p: &str| wand.write_image_blob(p).ok().filter(|b| !b.is_empty());
    // ImageMagick keeps the EXIF with the "Exif\0\0" of a JPEG segment in front.
    x.exif = profile("exif").map(|e| e.strip_prefix(b"Exif\0\0").map(<[u8]>::to_vec).unwrap_or(e));
    x.xmp = profile("xmp");
    x.irb = profile("8bim").or_else(|| profile("iptc").map(|i| crate::meta_write::irb_of_iim(&i)));
    x.icc = profile("icc").filter(|p| crate::encode::profile_fits(p, false));
    x
}

#[cfg(not(feature = "magick"))]
pub fn magick_meta(_: &[u8]) -> crate::meta_write::Extra {
    crate::meta_write::Extra::default()
}

// Builds without ImageMagick (feature `magick`): a file recognised from its content gives this error.
#[cfg(not(feature = "magick"))]
pub(super) fn magick(_: &[u8], _: Option<&str>) -> Result<DynamicImage> {
    Err("ImageMagick: not included in this build".into())
}
