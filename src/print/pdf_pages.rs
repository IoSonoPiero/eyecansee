//! The pages of a PDF in a print (#385, PST; feature `pdf`): counted before the print window, so
//! that it offers them all, then each chosen page drawn by the PDF engine as an image, one at a
//! time, about `print::PRINT_DPI` on paper, and printed as an image is (`print::Picture`): the same
//! on Linux and Windows, and as the viewer shows it (the engine's drawing, without the search's
//! marks or the selection). Its density is that of its size in the PDF: a page prints at its own
//! size, or as last chosen (`print_layout::place_at`).

use std::sync::Arc;

use super::Picture;
use super::sheets::Counted;
use crate::encode::density::{Density, Unit};
use crate::pdf::{Doc, OnDisk};
use crate::print_layout::{Layout, POINTS_PER_INCH};
use crate::settings::PrintScaling;

/// The longest side of a page drawn for a print, in pixels: an A3 sheet's long side at 300 dpi
/// (4961). A larger page is drawn at less: it shrinks to fit the sheet anyway. One page at a time:
/// at most about 98 MB of pixels for a square page, 70 MB for an A3 one, 35 MB for an A4 one.
pub(crate) const MOST: u32 = 4961;

/// The long side of an A4 page in PDF points: the size of a page the engine does not say.
const A4_LONG: f32 = 842.0;

/// The long side in pixels a page of `size` (PDF points, 1/72 inch) is drawn at: its own size at
/// `PRINT_DPI`, at most `MOST`; a page with no size as an A4 one. With `Fit` or `Fill` a page
/// can end up larger than its own size, on a sheet not known yet: drawn at `MOST`, `PRINT_DPI` on
/// any sheet up to A3, then reduced to `PRINT_DPI` where it goes (`print::reduced`), so a small
/// page comes out as sharp as with the other choices.
pub(crate) fn side(size: [f32; 2], scaling: PrintScaling) -> u32 {
    if matches!(scaling, PrintScaling::Fit | PrintScaling::Fill) {
        return MOST;
    }
    let long = f64::from(size[0].max(size[1]));
    let long = if long.is_finite() && long > 0.0 { long } else { f64::from(A4_LONG) };
    ((long / POINTS_PER_INCH * super::PRINT_DPI).ceil() as u32).clamp(1, MOST)
}

/// The density of a page drawn `pixels` long on its longer side, `size` in PDF points: its pixels
/// at the page's own size. `None` for a page with no size.
pub(crate) fn density(pixels: u32, size: [f32; 2]) -> Option<Density> {
    let long = f64::from(size[0].max(size[1]));
    if !long.is_finite() || long <= 0.0 {
        return None;
    }
    let per_100_inches = (f64::from(pixels) / long * POINTS_PER_INCH * 100.0).round();
    let n = u32::try_from(per_100_inches as u64).ok()?;
    Density::new(Unit::Inch, (n, 100), (n, 100))
}

/// The PDF of `file` with its pages and their sizes (as the viewer has them, `pdf::Doc`), counted
/// for the print window; an error when the engine cannot open it (a password, a broken file).
pub(crate) fn counted(file: OnDisk) -> Result<Arc<Doc>, String> {
    let pages = file.pages()?;
    let got = file.sizes().unwrap_or_else(|e| {
        log!("print: no page sizes: {e}");
        None
    });
    // A size the engine cannot say (an engine before 1.1, a page it could not measure) is left
    // at 0 × 0 and guessed from the page drawn (`page`).
    let got = got.unwrap_or_default();
    let sizes: Vec<[f32; 2]> = (0..pages as usize).map(|i| got.get(i).copied().filter(|s| s[0] > 0.0 && s[1] > 0.0).unwrap_or([0.0; 2])).collect();
    let guessed = sizes.iter().map(|s| s[0] <= 0.0).collect();
    let print = file.print_allowed();
    Ok(Arc::new(Doc { file: Arc::new(file), pages, sizes, guessed, print }))
}

/// What a PDF gives the print: its pages, one sheet not read, or nothing when it has no pages, when
/// the engine does not start here, when its owner forbids printing and the rule is kept (`respect`,
/// Options > PDF), or when it asks a password.
pub(crate) fn sheets(doc: &Result<Arc<Doc>, String>, respect: bool) -> Counted {
    match doc {
        Ok(doc) if doc.pages == 0 => Counted::Empty,
        Ok(doc) if respect && !doc.print => Counted::Denied,
        Ok(doc) => Counted::Pages(doc.pages),
        Err(e) if crate::pdf::is_unsafe(e) => Counted::NoEngine,
        Err(e) if crate::pdf_password::locked(e) => Counted::Locked,
        Err(_) => Counted::Unreadable,
    }
}

/// Page `page` (from 0) of `doc` as an image to print, the layers `hidden` off as in the viewer
/// (PDF38; `None`: as the file has them); `None` when the engine cannot draw it.
pub(crate) fn page(doc: &Doc, page: u32, hidden: Option<&[u32]>, layout: Layout) -> Option<Picture> {
    let size = doc.sizes.get(page as usize).copied().unwrap_or([0.0, 0.0]);
    let pixels = match doc.file.page_hiding(page, side(size, layout.scaling), hidden) {
        Ok(p) => p,
        Err(e) => {
            log!("print: PDF page {page} not drawn: {e}");
            return None;
        }
    };
    // A size not known: the shape of the page drawn, as long as an A4 page.
    let size = if size[0] > 0.0 && size[1] > 0.0 {
        size
    } else {
        let (w, h) = (pixels.width() as f32, pixels.height() as f32);
        let long = w.max(h).max(1.0);
        [w / long * A4_LONG, h / long * A4_LONG]
    };
    let density = density(pixels.width().max(pixels.height()), size);
    Some(Picture { pixels, density, layout })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::{fake, pretend_engine};
    use crate::print_layout::{Item, Orientation, Sheet, mm, natural_dpi, pages};

    fn a4() -> Sheet {
        Sheet::with_margins(mm(210.0), mm(297.0), mm(5.0), mm(5.0), mm(5.0), mm(5.0))
    }

    /// An A4 page is drawn about 300 dpi on its own size (3508 pixels); a small page at its own
    /// 300 dpi; a poster at `MOST`, no more: memory for one page stays bounded.
    #[test]
    fn the_side_a_page_is_drawn_at() {
        assert_eq!(side([595.0, 842.0], PrintScaling::None), 3509);
        assert_eq!(side([842.0, 595.0], PrintScaling::None), 3509, "landscape");
        assert_eq!(side([144.0, 72.0], PrintScaling::None), 600, "2 × 1 inches");
        assert_eq!(side([2384.0, 3370.0], PrintScaling::None), MOST, "A0");
        assert_eq!(side([0.0, 0.0], PrintScaling::None), 3509, "no size: as A4");
        assert_eq!(side([f32::NAN, f32::NAN], PrintScaling::None), 3509);
    }

    /// With Fit (Options > PDF, Piero 11/12) a small page is drawn already at its printed size, about
    /// 300 dpi on the sheet as the other choices are, not at its own size and then enlarged: an
    /// A6 page on A4 paper (about 200 × 282 mm printed) gets at least 300 dpi there; at most
    /// `MOST`, which is 300 dpi up to an A3 sheet. With None and Shrink it stays at its own size.
    #[test]
    fn with_fit_a_small_page_is_drawn_at_its_printed_size() {
        use crate::print_layout::place_scaled;
        let a6 = [297.64_f32, 419.53];
        for (scaling, small) in [(PrintScaling::None, true), (PrintScaling::Shrink, true), (PrintScaling::Fit, false)] {
            let px = side(a6, scaling);
            let d = density(px, a6);
            let dpi = natural_dpi(d.as_ref());
            let r = place_scaled((f64::from(px) * 297.64 / 419.53).round() as u32, px, dpi, &a4(), scaling).unwrap();
            let printed_dpi = f64::from(px) / (r.height / POINTS_PER_INCH);
            assert!(printed_dpi >= 299.0, "{scaling:?}: {printed_dpi} dpi on paper, {r:?}");
            assert_eq!(px == side(a6, PrintScaling::None), small, "{scaling:?}: {px}");
            assert!(px <= MOST);
        }
        assert_eq!(side([2384.0, 3370.0], PrintScaling::Fit), MOST, "A0: no more than `MOST`");
        assert_eq!(side(a6, PrintScaling::Fill), MOST, "larger still than with Fit");
    }

    /// A page prints at its own size: the density of its pixels over its size in points; a page
    /// drawn smaller than asked (a poster at `MOST`) has a lower one, still its own size.
    #[test]
    fn a_page_keeps_its_own_size() {
        let d = density(3508, [595.0, 842.0]).unwrap();
        assert!((natural_dpi(Some(&d)) - 299.97).abs() < 0.05, "{d:?}");
        // On an A4 sheet with 5 mm margins an A4 page prints at its true size, as wide as the
        // paper (Print scaling None, at first: Piero, 11/12); with Shrink it is reduced just enough
        // to fit the printable area (its width, the narrower side for its shape), centred.
        let a4_page = Picture { pixels: image::RgbaImage::new(2481, 3508), density: Some(d), layout: Layout::plain(PrintScaling::None) };
        let (sheet, page) = super::super::page_for(&a4_page, &a4()).unwrap();
        assert!((page.image.width - mm(210.0)).abs() < 0.2, "{:?}", page.image);
        assert!((page.image.y + page.image.height / 2.0 - sheet.height / 2.0).abs() < 1e-6);
        let (sheet, page) = super::super::page_for(&Picture { layout: Layout::plain(PrintScaling::Shrink), ..a4_page }, &a4()).unwrap();
        assert!((page.image.width - mm(200.0)).abs() < 1e-6, "{:?}", page.image);
        assert!((page.image.y + page.image.height / 2.0 - sheet.height / 2.0).abs() < 1e-6);
        // A small page (2 × 1 inches) is not enlarged to the sheet.
        let small = pages(&[Item { width: 600, height: 300, density: density(600, [144.0, 72.0]) }], &a4()).unwrap();
        assert!((small[0].image.width - 144.0).abs() < 0.5, "{:?}", small[0].image);
        assert_eq!(small[0].sheet.orientation(), Some(Orientation::Landscape));
        // An A0 poster drawn at `MOST`: about 106 dpi, its pixels still as long as the page.
        let poster = natural_dpi(density(MOST, [2384.0, 3370.0]).as_ref());
        assert!((f64::from(MOST) / poster * POINTS_PER_INCH - 3370.0).abs() < 1.0, "{poster}");
        assert_eq!(density(100, [0.0, 0.0]), None);
    }

    /// A PDF is counted with its pages; each chosen page is drawn by the engine as an image, with
    /// the shape and colour of that page; a page the engine cannot draw gives none; a file the
    /// engine cannot open is one sheet not read.
    #[test]
    fn pages_drawn_for_the_print() {
        let _engine = pretend_engine();
        let dir = std::env::temp_dir().join(format!("eyecansee-print-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mixed.pdf");
        std::fs::write(&path, fake::file_sized(3, Some(2), "600x800,800x600")).unwrap();
        let doc = counted(OnDisk::local(path));
        assert_eq!(sheets(&doc, true), Counted::Pages(3));
        let doc = doc.unwrap();
        let first = page(&doc, 0, None, Layout::plain(PrintScaling::None)).unwrap();
        assert_eq!(first.layout.scaling, PrintScaling::None);
        assert_eq!(page(&doc, 0, None, Layout::plain(PrintScaling::Fit)).unwrap().layout.scaling, PrintScaling::Fit, "as chosen in Options > PDF");
        assert_eq!(first.pixels.get_pixel(0, 0).0, fake::colour(0));
        assert!(first.pixels.height() > first.pixels.width());
        let second = page(&doc, 1, None, Layout::plain(PrintScaling::None)).unwrap();
        assert!(second.pixels.width() > second.pixels.height(), "landscape page");
        // The fake engine draws 80 pixels at most: 80 over 800 points is 7.2 dpi, its own size.
        assert_eq!(second.density, Density::new(Unit::Inch, (720, 100), (720, 100)));
        assert!(page(&doc, 2, None, Layout::plain(PrintScaling::None)).is_none(), "broken page");
        // With layers hidden as in the viewer (PDF38): the stand-in's green less by 10 for each.
        assert_eq!(page(&doc, 0, Some(&[0, 3]), Layout::plain(PrintScaling::None)).unwrap().pixels.get_pixel(0, 0).0[1], fake::colour(0)[1] - 20);
        assert!(page(&doc, 9, None, Layout::plain(PrintScaling::None)).is_none(), "past the last");

        let broken = dir.join("broken.pdf");
        std::fs::write(&broken, b"not a PDF").unwrap();
        assert_eq!(sheets(&counted(OnDisk::local(broken)), true), Counted::Unreadable);

        // Its owner forbids printing (PST): no sheet while the rule is kept, its pages without it.
        let denied = dir.join("denied.pdf");
        std::fs::write(&denied, fake::no_print(fake::file(2, None))).unwrap();
        let doc = counted(OnDisk::local(denied));
        assert!(!doc.as_ref().unwrap().print);
        assert_eq!((sheets(&doc, true), sheets(&doc, false)), (Counted::Denied, Counted::Pages(2)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A page whose size the engine could not say (an engine before 1.1), the first too, takes
    /// the shape of its drawing, as long as an A4 page.
    #[test]
    fn a_guessed_size() {
        let _engine = pretend_engine();
        let dir = std::env::temp_dir().join(format!("eyecansee-print-pdf-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.pdf");
        std::fs::write(&path, fake::file_sized(2, None, "old")).unwrap();
        let doc = counted(OnDisk::local(path)).unwrap();
        assert_eq!(doc.guessed, [true, true]);
        for i in 0..2 {
            let p = page(&doc, i, None, Layout::plain(PrintScaling::None)).unwrap();
            // 60 × 80 pixels as 631.5 × 842 points: 80 / 842 × 72 dpi.
            assert_eq!(p.pixels.dimensions(), (60, 80));
            assert_eq!(p.density, density(80, [631.5, 842.0]));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
