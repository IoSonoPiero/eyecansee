//! What the preview of the print window shows (#385, PS4), one sheet at a time, without the
//! interface: a small picture of it, and the size it is laid out with.

use eframe::egui;
use tokio::runtime::Handle;

use super::app::Job;
use crate::print_layout;
use crate::source::{File, Store};

/// One sheet of a print, for the print window.
pub(crate) struct Preview {
    /// Which one, from 0 among `Job::parts`.
    pub(crate) sheet: usize,
    pub(crate) thumb: egui::ColorImage,
    /// The pixels and the density it is printed with, never the small picture's, whose size on
    /// paper would come out wrong (`print_layout::natural_dpi`).
    pub(crate) item: print_layout::Item,
    /// A PDF's page: laid out with the PDFs' scaling (`Choices::layout`).
    pub(crate) pdf: bool,
}

/// Sheet `sheet` (from 0) of `job` for the print window; `None` when it cannot be read. On a
/// thread of its own, blocking.
pub(super) fn preview(_rt: &Handle, _store: &Store, _job: &Job, _listed: &[Option<File>], _sheet: usize) -> Option<Preview> {
    None
}
