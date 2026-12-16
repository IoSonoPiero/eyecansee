//! The sheets of a print (#385, PST), without the interface: which of the files chosen print, and
//! the sheets they make in their order, one an image and one a page of a TIFF or a PDF. The print
//! window counts these sheets, so a range written there ("2-5") is of sheets: a page of a file is a
//! page of the print, and with several files their sheets follow one another.

use crate::selection::{Kind, kind};

/// What the files chosen in the grid give a print.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Chosen {
    /// The images, and the PDFs where they print, in their order.
    pub(crate) files: Vec<String>,
    /// Files that do not print (videos, sounds, 3D models, CAD drawings; PDFs without the feature
    /// `pdf`): said at the end (`print-skipped`). Folders are not counted: they are not files.
    pub(crate) left_out: usize,
    /// PDFs left out because the PDF engine is not there: said at the end (`print-skipped-pdf`).
    pub(crate) no_engine: usize,
}

/// A PDF document, where PDFs print (the feature `pdf`; without it `decode::is_pdf` says no).
pub(crate) fn document(path: &str) -> bool {
    kind(path) == Kind::Document
}

/// The files of `files` that print and those left out: the PDFs only with the PDF engine (`engine`).
pub(crate) fn split(files: &[String], engine: bool) -> Chosen {
    let mut chosen = Chosen::default();
    for path in files.iter().filter(|p| kind(p) != Kind::Folder) {
        match (super::printable(path), document(path)) {
            (true, _) => chosen.files.push(path.clone()),
            (false, true) if engine => chosen.files.push(path.clone()),
            (false, true) => chosen.no_engine += 1,
            (false, false) => chosen.left_out += 1,
        }
    }
    chosen
}

/// What one file of a print gives once counted. Without the feature `pdf` only images and TIFFs.
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Counted {
    /// An image: one sheet.
    Image,
    /// A TIFF with several pages, or a PDF the engine opened: one sheet a page.
    Pages(u32),
    /// A TIFF cut short after these pages: one sheet each, and one that cannot be made for those
    /// missing, whose number nobody knows.
    Cut(u32),
    /// A PDF the engine cannot open (broken): one sheet that cannot be made, counted among those
    /// not read, as an image that cannot be read.
    Unreadable,
    /// A PDF, the engine found not to start here (`pdf_engine::UNSAFE`): no sheet, said.
    NoEngine,
    /// A PDF whose owner forbids printing it, with the rule kept (Options > PDF): no sheet, said.
    Denied,
    /// A PDF that asks a password not given for it: no sheet, said (Piero, 12/12).
    Locked,
    /// A PDF without pages (`/Kids []`, broken or made on purpose): no sheet, said (D5, 16/12).
    Empty,
}

/// One sheet of a print: of which file (its place among the files) and what.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Part {
    Image(usize),
    /// A page (from 0) of a TIFF (of those that print, `tiff_pages`) or of a PDF.
    Page(usize, u32),
    Unreadable(usize),
}

/// The sheets of the files `counted`, in their order, the pages of each TIFF and PDF in theirs.
pub(crate) fn parts(counted: &[Counted]) -> Vec<Part> {
    let mut out = Vec::new();
    for (file, c) in counted.iter().enumerate() {
        match *c {
            Counted::Image => out.push(Part::Image(file)),
            Counted::Pages(n) | Counted::Cut(n) => out.extend((0..n).map(|page| Part::Page(file, page))),
            Counted::Unreadable => out.push(Part::Unreadable(file)),
            Counted::NoEngine | Counted::Denied | Counted::Locked | Counted::Empty => {}
        }
        if let Counted::Cut(_) = c {
            out.push(Part::Unreadable(file));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|p| p.to_string()).collect()
    }

    /// Images print; PDFs too where they print (feature `pdf`) and with the engine, otherwise they
    /// are left out, counted apart without the engine; folders are not counted.
    #[test]
    fn what_the_grid_prints() {
        let files = s(&["a.jpg", "v.mp4", "folder/", "doc.PDF", "b.png", "m.obj", "c.pdf"]);
        let with = split(&files, true);
        let without = split(&files, false);
        if cfg!(feature = "pdf") {
            assert_eq!(with, Chosen { files: s(&["a.jpg", "doc.PDF", "b.png", "c.pdf"]), left_out: 2, no_engine: 0 });
            assert_eq!(without, Chosen { files: s(&["a.jpg", "b.png"]), left_out: 2, no_engine: 2 });
        } else {
            let images = Chosen { files: s(&["a.jpg", "b.png"]), left_out: 4, no_engine: 0 };
            assert_eq!(with, images, "a PDF does not print without the feature pdf");
            assert_eq!(without, images);
        }
        assert_eq!(split(&s(&["folder/", "other/"]), true), Chosen::default());
    }

    /// An image is a sheet, a PDF a sheet a page in their order, a PDF the engine cannot open one
    /// sheet not read; the files in their order.
    #[test]
    fn the_sheets_in_their_order() {
        let counted = [Counted::Image, Counted::Pages(3), Counted::Unreadable, Counted::Image, Counted::Pages(0), Counted::Pages(1)];
        assert_eq!(
            parts(&counted),
            [Part::Image(0), Part::Page(1, 0), Part::Page(1, 1), Part::Page(1, 2), Part::Unreadable(2), Part::Image(3), Part::Page(5, 0)]
        );
        assert_eq!(parts(&[]), []);
        // A TIFF cut short: its pages, then one sheet not read.
        assert_eq!(parts(&[Counted::Cut(2), Counted::Image]), [Part::Page(0, 0), Part::Page(0, 1), Part::Unreadable(0), Part::Image(1)]);
        // A PDF whose owner forbids printing, that asks a password, or that the engine does not
        // start for, gives no sheet.
        assert_eq!(parts(&[Counted::Denied, Counted::Image, Counted::Locked, Counted::NoEngine]), [Part::Image(1)]);
    }

    /// The range written in the print window is of sheets: of an image followed by a PDF of five
    /// pages and another image, "2-4" are the PDF's first three pages, "1, 6-7" the first image,
    /// the PDF's last page and the image after it. As each window gives the range back: from 1
    /// on Windows, from 0 on Linux.
    #[test]
    fn a_range_is_of_sheets() {
        let sheets = parts(&[Counted::Image, Counted::Pages(5), Counted::Image]);
        assert_eq!(sheets.len(), 7);
        let pick = |chosen: Vec<usize>| chosen.into_iter().map(|i| sheets[i]).collect::<Vec<_>>();
        let pages = [Part::Page(1, 0), Part::Page(1, 1), Part::Page(1, 2)];
        let ends = [Part::Image(0), Part::Page(1, 4), Part::Image(2)];
        assert_eq!(pick(crate::print_win_page::chosen(Some(&[(2, 4)]), sheets.len())), pages);
        assert_eq!(pick(crate::print_win_page::chosen(Some(&[(1, 1), (6, 7)]), sheets.len())), ends);
        #[cfg(target_os = "linux")]
        {
            let linux = |ranges: &str| super::super::linux::chosen_pages(Some("ranges"), Some(ranges), sheets.len());
            assert_eq!(pick(linux("1-3")), pages);
            assert_eq!(pick(linux("0,5-6")), ends);
        }
    }
}
