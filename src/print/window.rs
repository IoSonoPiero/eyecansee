//! EyeCanSee's print window (#385, PS4), before the system's: the preview of a sheet on the paper
//! of the last print, how the pictures go on it, and which sheets print.

use eframe::egui;

use super::options::{Choices, Paper, Which};
use super::preview::Preview;
use crate::i18n::I18n;

/// The window while it is open.
pub(crate) struct Window {
    pub(crate) choices: Choices,
    pub(crate) which: Which,
    /// The sheet shown (from 0), and how many there are.
    pub(crate) sheet: usize,
    pub(crate) sheets: usize,
    /// `sheet`, once made (`preview::preview`).
    pub(crate) preview: Option<Preview>,
}

/// What was asked of the window in a pass.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Answer {
    None,
    /// Another sheet to show, from 0.
    Show(usize),
    Print,
    Cancel,
}

pub(super) fn draw(_ctx: &egui::Context, _w: &mut Window, _i18n: &I18n, _paper: &Paper) -> Answer {
    Answer::None
}
