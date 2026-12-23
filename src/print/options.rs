//! What the print window chooses (#385, PS4), without the interface: how the images and the PDFs'
//! pages go on their sheets, kept in the settings for the next print, and which of the sheets
//! print. The paper is not among them: it is chosen in the system's print window, after this one.

use super::sheets::Part;
use crate::print_layout::{Layout, Position, mm};
use crate::settings::{PrintScaling, Settings};

pub(crate) use crate::print_layout::Paper;

/// How everything in a print goes on its sheets: the scaling is one for the images and one for
/// the PDFs' pages, the rest is the same for all.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Choices {
    pub(crate) images: PrintScaling,
    pub(crate) pdf: PrintScaling,
    pub(crate) position: Position,
    /// Beyond the printer's own margins, on each side.
    pub(crate) margin_mm: f32,
}

/// Those of the first time, as before the window: an image only made smaller to fit, a PDF's page
/// at its true size.
impl Default for Choices {
    fn default() -> Choices {
        Choices { images: PrintScaling::Shrink, pdf: PrintScaling::None, position: Position::Centre, margin_mm: 0.0 }
    }
}

impl Choices {
    /// How one sheet is laid out: a PDF's page (`pdf`), or an image or a page of a TIFF.
    pub(crate) fn layout(&self, pdf: bool) -> Layout {
        let scaling = if pdf { self.pdf } else { self.images };
        Layout { scaling, position: self.position, margin: mm(f64::from(self.margin_mm)) }
    }
}

impl Settings {
    /// The choices of the last print.
    pub(crate) fn print_choices(&self) -> Choices {
        // A number that makes no margin (a settings.json changed by hand): none.
        let margin_mm = if self.print_margin_mm.is_finite() { self.print_margin_mm.max(0.0) } else { 0.0 };
        Choices { images: self.print_scaling, pdf: self.pdf_print_scaling, position: self.print_position, margin_mm }
    }

    /// `choices` for the next print; not saved to the file yet.
    pub(crate) fn keep_print_choices(&mut self, choices: &Choices) {
        (self.print_scaling, self.pdf_print_scaling) = (choices.images, choices.pdf);
        (self.print_position, self.print_margin_mm) = (choices.position, choices.margin_mm);
    }
}

/// Which of the sheets print.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) enum Which {
    #[default]
    All,
    /// The one the viewer shows.
    Current,
    /// Those written by hand, as typed (`parse_ranges`).
    Ranges(String),
}

/// The sheets written in `text` ("1-3, 5"), among `sheets`: their numbers from 1, in the order of
/// the print, each once. "3-" goes to the last, "-4" starts from the first, "5-2" is "2-5".
/// `None` when it is not written so, names no sheet, or one that is not there.
pub(crate) fn parse_ranges(text: &str, sheets: usize) -> Option<Vec<usize>> {
    // Digits alone: `parse` would take "+3" too.
    let number = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<usize>().ok()).flatten().filter(|n| (1..=sheets).contains(n));
    let mut on = vec![false; sheets];
    // An empty place between commas is one still being written.
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (from, to) = match part.split_once('-').map(|(a, b)| (a.trim(), b.trim())) {
            None => (number(part)?, number(part)?),
            Some(("", "")) => return None,
            Some(("", b)) => (1, number(b)?),
            Some((a, "")) => (number(a)?, sheets),
            Some((a, b)) => (number(a)?, number(b)?),
        };
        on[from.min(to) - 1..from.max(to)].fill(true);
    }
    let chosen: Vec<usize> = (1..=sheets).filter(|n| on[n - 1]).collect();
    (!chosen.is_empty()).then_some(chosen)
}

/// The sheets of `parts` that print, in their order; `current`: the one the viewer shows. `None`
/// when there is nothing to choose: ranges `parse_ranges` does not take, no sheet shown.
pub(crate) fn pick(parts: &[Part], which: &Which, current: Option<Part>) -> Option<Vec<Part>> {
    match which {
        Which::All => Some(parts.to_vec()),
        Which::Current => current.filter(|c| parts.contains(c)).map(|c| vec![c]),
        Which::Ranges(text) => Some(parse_ranges(text, parts.len())?.into_iter().map(|n| parts[n - 1]).collect()),
    }
}
