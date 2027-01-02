//! The window at the end of Convert… and of the commands that share its work (Resize, Copy with
//! the metadata, Copy without audio, Save the audio, Export drawing): one line per outcome with
//! its count, the time it took and the size before and after, the files left out grouped by
//! reason, then Close and Open the folder, the latter only when saved in another folder (issue #134),
//! and Copy, with every file left out, also those of the groups folded (`notice_list`).

use std::time::Duration;

use eframe::egui;

use crate::App;
use crate::audio_convert::SKIP_AUDIO;
use crate::batch::{END_MISSING, META_TOO_LARGE, META_UNREAD, SKIP_FORMAT, SKIP_INSIDE, SKIP_NOT_AUTOCAD, SKIP_SAME_SIZE, SKIP_TOO_LARGE, SKIP_VIDEO, SKIP_WOULD_LOSE};
use crate::fault::NOT_OPENED;
use crate::i18n::I18n;
use crate::save_dialogs::{Head, copy_button, empty_line, ended_text, headed, md};

/// What the work did, as it ends.
pub(crate) struct Outcome<'a> {
    pub(crate) saved: usize,
    /// Files worked on, and those there were: fewer done when it was stopped.
    pub(crate) done: usize,
    pub(crate) total: usize,
    /// Files left out: Fluent id of the reason, and detail (the name, or the error).
    pub(crate) failed: &'a [(&'static str, String)],
    /// Copies without audio saved without the camera's preview, which could not be written into
    /// them: their names (#216).
    pub(crate) no_preview: &'a [String],
    /// Videos saved without the audio tracks FFmpeg cannot read (CST, 19/12).
    pub(crate) no_audio_tracks: &'a [String],
    /// Videos saved without the subtitles their container cannot hold (#442).
    pub(crate) no_subtitles: &'a [String],
    /// Those of them with subtitles that MKV cannot hold either: said without "MKV can hold them".
    pub(crate) no_subtitles_not_mkv: &'a [String],
    /// Videos saved without the camera's data tracks (VTR): their container cannot hold them, or
    /// they could not be written into them.
    pub(crate) no_data_tracks: &'a [String],
    pub(crate) data_not_written: &'a [String],
    /// Files saved as JPEG without a part of their metadata, too large for it (#217), as `failed`.
    pub(crate) left_out_meta: &'a [(&'static str, String)],
    /// Drawings saved with some of their pictures drawn as their frame only, too many to draw:
    /// their names (audit 15/12 M.3).
    pub(crate) frames_only: &'a [String],
    /// Files made of the single pages of TIFFs (#439), whose originals alone `saved` counts; and
    /// the pages left out of TIFFs of which others were saved, as `failed`.
    pub(crate) pages: usize,
    pub(crate) pages_left_out: &'a [(&'static str, String)],
    /// The one PDF of the pictures (#22), that `saved` does not count: its name, or why it was not
    /// made; how many pictures are in it, and how many pages (a TIFF may have several).
    pub(crate) one_pdf: Option<&'a Result<String, crate::source::Error>>,
    pub(crate) in_pdf: usize,
    pub(crate) pdf_pages: usize,
    /// Resize with a preset: its own words for a format not written (it has no format to choose).
    pub(crate) preset: bool,
    /// The destination: its name for the window, and as the address bar shows it, for Copy.
    pub(crate) folder: [&'a str; 2],
    pub(crate) took: Duration,
    /// Size of the originals of the files saved, and of the new files; `None` when one of them
    /// could not be read.
    pub(crate) sizes: Option<(u64, u64)>,
}

/// The window, ready to draw.
#[derive(Clone)]
pub(crate) struct Summary {
    pub(crate) title: String,
    /// What was saved, the time and the sizes, what was not done: paragraphs of a message
    /// (`ended_text`).
    pub(crate) text: String,
    /// Something was left out, or nothing was saved: the triangle. Not for a work the user stopped.
    pub(crate) warning: bool,
    pub(crate) groups: Vec<Group>,
    /// Where Open the folder goes (an address); `None` when nothing was saved.
    pub(crate) open: Option<String>,
    /// What Copy takes: the text, then every group with all its files.
    pub(crate) copy: String,
}

/// Files left out for the same reason.
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Group {
    pub(crate) heading: String,
    /// The names, or for errors the error of each file, as a message line (`md`).
    pub(crate) items: Vec<String>,
    /// The items as Copy takes them: a file that could not be decoded with the library's text
    /// too, in brackets, for a report.
    pub(crate) copied: Vec<String>,
}

/// A group with more files than this is shown folded.
const FOLD: usize = 5;

/// The heading of the group of a reason: the Fluent id, and whether its items are the names
/// (`false`: an error, said whole).
fn group_of(id: &str, preset: bool) -> (&'static str, bool) {
    match id {
        "skip-folder" | "skip-not-picture" | "skip-not-video" | "skip-not-drawing" | "skip-not-played" | "skip-not-converted" => ("summary-kind", true),
        SKIP_FORMAT if preset => ("summary-format-preset", true),
        SKIP_FORMAT => ("summary-format", true),
        SKIP_SAME_SIZE => ("summary-same-size", true),
        SKIP_INSIDE => ("summary-inside", true),
        SKIP_VIDEO | SKIP_AUDIO => ("summary-no-ffmpeg", true),
        SKIP_NOT_AUTOCAD => ("summary-not-autocad", true),
        SKIP_WOULD_LOSE => ("summary-would-lose", true),
        SKIP_TOO_LARGE => ("summary-too-large", true),
        META_TOO_LARGE => ("summary-meta-group", true),
        META_UNREAD => ("summary-unread-group", true),
        END_MISSING => ("summary-cut-group", true),
        _ => ("summary-errors", false),
    }
}

/// A file left out: the name it is ordered by, its line in the list, and the line Copy takes.
type Left<'a> = (&'a str, String, String);

/// The files left out by reason, in the order the reasons first came; in each group in the
/// order of their names (`source::natural`, as the grid; an error without a name by its words).
fn groups(i18n: &I18n, failed: &[(&'static str, String)], preset: bool) -> Vec<Group> {
    let mut out: Vec<(&'static str, Vec<Left>)> = Vec::new();
    // A phone gone is said once, on top (`told`).
    for (id, detail) in failed.iter().filter(|e| !crate::mtp::unanswering(e)) {
        let (heading, names) = group_of(id, preset);
        let (item, copied) = item(i18n, id, detail, names);
        let file = (detail.split('\u{1}').next().unwrap_or_default(), item, copied);
        match out.iter_mut().find(|(h, _)| *h == heading) {
            Some((_, files)) => files.push(file),
            None => out.push((heading, vec![file])),
        }
    }
    let group = |(id, mut files): (&str, Vec<Left>)| {
        files.sort_by(|a, b| crate::source::natural(a.0, b.0));
        let (items, copied): (Vec<String>, Vec<String>) = files.into_iter().map(|(_, item, copied)| (item, copied)).unzip();
        Group { heading: i18n.t_args(id, &[("n", &items.len().to_string())]), items, copied }
    };
    out.into_iter().map(group).collect()
}

/// A file left out as a line of its group (`md`), and as Copy takes it: the name, or the error
/// said plainly; a file that could not be decoded as the viewer says it ("Cannot open x"), the
/// library's text only in Copy (and in the log, `batch_done`).
pub(crate) fn item(i18n: &I18n, id: &str, detail: &str, names: bool) -> (String, String) {
    // One line each in the list: a reason said on several lines is joined again.
    let line = |text: &str| md(text).replace('\n', " ");
    // "EXIF and XMP" in the language of the summary (#217).
    let detail = &detail.replace(crate::encoders::AND, &i18n.t("list-and"));
    // What a drawing would lose in the other format, in the language of the summary (#340).
    let detail = &if id == SKIP_WOULD_LOSE { crate::cad_convert::said(i18n, detail) } else { detail.clone() };
    match detail.split_once('\u{1}').filter(|_| id == NOT_OPENED) {
        _ if names => (md(detail), md(detail)),
        Some((name, raw)) => {
            let (sentence, apart) = i18n.not_opened(name, raw);
            // "Cannot open x" and the reason said under it: one sentence on one line.
            let sentence = match sentence.split_once('\n') {
                Some((open, why)) if !open.ends_with(['.', ':', '!', '?']) => format!("{open}: {why}"),
                _ => sentence,
            };
            let copied = apart.map_or_else(|| line(&sentence), |raw| line(&format!("{sentence} ({raw})")));
            (line(&sentence), copied)
        }
        None => {
            let item = i18n.error_md(id, detail).replace('\n', " ");
            (item.clone(), item)
        }
    }
}

/// Nothing was saved, and no other line says why.
fn nothing(o: &Outcome) -> bool {
    o.one_pdf.is_none() && o.saved == 0 && o.pages == 0 && o.pages_left_out.is_empty() && o.left_out_meta.is_empty() && o.frames_only.is_empty() && o.done >= o.total
}

/// The error of a phone gone or answering nothing, which stopped the work (`batch::Progress::phone_gone`).
fn gone<'a>(o: &Outcome<'a>) -> Option<&'a crate::source::Error> {
    o.failed.iter().find(|e| crate::mtp::unanswering(e))
}

/// The title of the command `title` when a phone gone stopped it, as "Copy stopped" (D405, D406).
fn stopped_title(title: &str) -> &str {
    match title {
        "batch-title" => "batch-title-stopped",
        "batch-title-resize" => "batch-title-resize-stopped",
        "batch-title-copy-meta" | "batch-title-strip" => "transfer-copy-stopped",
        "batch-title-extract" => "batch-done-stopped",
        "drawing-title" => "model-export-stopped",
        other => other,
    }
}

/// What the window for `o` says over its groups, the destination said as `folder`.
fn told(i18n: &I18n, o: &Outcome, folder: &str) -> String {
    let n = |n: usize| n.to_string();
    // What was done, then (`left`) what was not: the time and the sizes go between them (FINOP).
    // The files left out are counted by their groups alone, below: "1 file left out" over
    // "1 error" read as two (PDF3N, CONVE).
    let mut lines: Vec<String> = o.one_pdf.map(|r| one_pdf(i18n, r, o, folder)).into_iter().collect();
    let mut left: Vec<String> = Vec::new();
    let pdf = matches!(o.one_pdf, Some(Ok(_)));
    if o.saved > 0 {
        lines.push(i18n.t_args("summary-saved", &[("n", &n(o.saved)), ("folder", &md(folder))]));
    }
    if o.pages > 0 {
        lines.push(i18n.t_args("summary-pages", &[("n", &n(o.pages))]));
    }
    if !o.pages_left_out.is_empty() {
        left.push(i18n.t_args("summary-pages-left-out", &[("n", &n(o.pages_left_out.len()))]));
    }
    // The others of the list are said by their groups alone, below.
    let too_large = o.left_out_meta.iter().filter(|(id, _)| *id == META_TOO_LARGE).count();
    if too_large > 0 {
        left.push(i18n.t_args("summary-meta-left-out", &[("n", &n(too_large))]));
    }
    if !o.frames_only.is_empty() {
        left.push(i18n.t_args("summary-frames-left-out", &[("n", &n(o.frames_only.len()))]));
    }
    if o.done < o.total {
        left.push(i18n.t_args("summary-not-done", &[("n", &n(o.total - o.done))]));
    }
    if lines.is_empty() {
        lines.push(if nothing(o) { headed(&i18n.t("summary-nothing")) } else { left.remove(0) });
    }
    let mut after = vec![match o.took.as_secs() {
        0 => i18n.t("summary-took-moment"),
        secs => i18n.t_args("summary-took", &[("n", &secs.to_string()), ("time", &crate::human::human_time(i18n, secs))]),
    }];
    if let Some((before, now)) = o.sizes.filter(|&(before, _)| (o.saved > 0 || pdf) && before > 0) {
        let size = |b| crate::human::size(i18n, b);
        let percent = (now as f64 * 100.0 / before as f64).round().to_string();
        after.push(i18n.t_args("summary-sizes", &[("before", &size(before)), ("after", &size(now)), ("percent", &percent)]));
    }
    [gone(o).map(|(id, detail)| headed(&i18n.error_md(id, detail))).into_iter().collect(), lines, after, left].iter().filter(|b| !b.is_empty()).map(|b| b.join("\n")).collect::<Vec<_>>().join("\n\n")
}

/// The window for `o`, titled with the Fluent id `title` (that of the command, or `stopped_title` when
/// a phone gone stopped it); `open` the
/// destination's address.
pub(crate) fn summary(i18n: &I18n, title: &str, o: &Outcome, open: String) -> Summary {
    let [text, whole] = o.folder.map(|folder| told(i18n, o, folder));
    // The files saved first, then those left out, then the copies without the preview.
    let mut all: Vec<Group> = groups(i18n, o.left_out_meta, o.preset);
    all.extend(named(i18n, "summary-frames-group", o.frames_only));
    all.extend(pages_group(i18n, o.pages_left_out));
    all.extend(groups(i18n, o.failed, o.preset));
    all.extend(named(i18n, "summary-no-preview", o.no_preview));
    all.extend(named(i18n, "summary-no-audio-tracks", o.no_audio_tracks));
    all.extend(named(i18n, "summary-no-subtitles", o.no_subtitles));
    all.extend(named(i18n, "summary-no-subtitles-not-mkv", o.no_subtitles_not_mkv));
    all.extend(named(i18n, "summary-no-data-tracks", o.no_data_tracks));
    all.extend(named(i18n, "summary-data-tracks-not-written", o.data_not_written));
    let lists: Vec<(&str, &[String])> = all.iter().map(|g| (g.heading.as_str(), g.copied.as_slice())).collect();
    let copy = crate::notice_list::copied(&whole, &lists);
    let warning = nothing(o) || gone(o).is_some() || !all.is_empty() || matches!(o.one_pdf, Some(Err(_)));
    let title = if gone(o).is_some() { stopped_title(title) } else { title };
    Summary { title: i18n.t(title), text, warning, groups: all, open: (o.saved + o.pages > 0 || matches!(o.one_pdf, Some(Ok(_)))).then_some(open), copy }
}

/// The line of the one PDF of the pictures: how many it has, its pages when they are more, and
/// where it is (`folder`); or, in bold, why there is none.
fn one_pdf(i18n: &I18n, made: &Result<String, crate::source::Error>, o: &Outcome, folder: &str) -> String {
    use crate::batch::pdf::{NOT_MADE, NOTHING, TOO_LARGE};
    match made {
        Ok(name) => {
            let id = if o.pdf_pages > o.in_pdf { "summary-pdf-pages" } else { "summary-pdf" };
            i18n.t_args(id, &[("n", &o.in_pdf.to_string()), ("pages", &o.pdf_pages.to_string()), ("name", &md(name)), ("folder", &md(folder))])
        }
        Err((id @ (TOO_LARGE | NOTHING), name)) => headed(&i18n.error_md(id, name)),
        Err((id, detail)) => headed(&i18n.t_args(NOT_MADE, &[("detail", &i18n.error_md(id, detail))])),
    }
}

/// The pages left out of TIFFs of which others were saved, each with why, in their order.
fn pages_group(i18n: &I18n, pages: &[(&'static str, String)]) -> Option<Group> {
    let (items, copied): (Vec<_>, Vec<_>) = pages.iter().map(|(id, detail)| item(i18n, id, detail, false)).unzip();
    (!items.is_empty()).then(|| Group { heading: i18n.t_args("summary-pages-group", &[("n", &items.len().to_string())]), items, copied })
}

/// Files saved that the user should know about, by name, as a group under the Fluent id
/// `heading`: the copies saved without the camera's preview, whose thumbnail is a frame of the
/// video (#216), and the drawings with frames in place of some pictures (audit 15/12 M.3).
fn named(i18n: &I18n, heading: &str, names: &[String]) -> Option<Group> {
    let mut names: Vec<&String> = names.iter().collect();
    names.sort_by(|a, b| crate::source::natural(a, b));
    let items: Vec<String> = names.iter().map(|n| md(n)).collect();
    (!items.is_empty()).then(|| Group { heading: i18n.t_args(heading, &[("n", &items.len().to_string())]), copied: items.clone(), items })
}

impl App {
    /// The summary at the end of the work, until closed (Close, Enter or Esc).
    pub(crate) fn batch_summary_window(&mut self, ctx: &egui::Context) {
        let Some(s) = self.batch_summary.take() else { return };
        let t = |id| self.i18n.t(id);
        // Enter and Esc arrive as `answer` (`raw_input_hook`).
        let id = "batch-summary";
        let mut close = crate::confirm::answer(ctx, &mut self.key_answer, id) == Some(false);
        let mut go = None;
        let covered = self.folder_covered();
        let (open_label, covered_hint, close_label) = (t("summary-open-folder"), t("summary-open-covered"), t("notice-close"));
        let tip = t("notice-copy");
        // As every message window (`save_dialogs::message`).
        let sign = Head { title: &s.title, warning: s.warning }.sign();
        crate::ask_look::modal(ctx, id, |ui| {
            // Hundreds of files left out: the window stays within the screen.
            crate::ask_look::told(ui, sign, &s.title, &s.text, crate::ask_look::LISTS, &mut |ui| {
                ended_text(ui, &s.text);
                s.groups.iter().for_each(|g| group_ui(ui, g, None));
            });
            // Close highlighted, then Open the folder when there is one (#311).
            let mut labels = vec![(close_label.clone(), true)];
            if s.open.is_some() {
                labels.push((open_label.clone(), !covered));
            }
            match crate::ask_look::buttons(ui, id, &labels, 0, &[None, Some(covered_hint.clone())]) {
                Some(0) => close = true,
                Some(_) => go = s.open.clone(),
                None => {}
            }
            copy_button(ui, id, &tip, || s.copy.clone());
        });
        if let Some(address) = go {
            log!("batch summary: Open the folder {:?}", crate::address::without_password(&address));
            self.open_folder_after_batch(ctx, address);
            close = true;
        }
        if close {
            self.next_waiting();
        } else {
            self.batch_summary = Some(s);
        }
    }

    /// A page covers the thumbnails (editor, Save as, slideshow, duplicates): Open the folder
    /// would open it under them, so it is greyed out (`summary-open-covered`).
    pub(crate) fn folder_covered(&self) -> bool {
        self.show.is_some() || self.convert.is_some() || self.editor.is_some() || self.page_over()
    }

    /// The thumbnails of the destination, after asking about turns not saved in the viewer.
    pub(crate) fn open_folder_after_batch(&mut self, ctx: &egui::Context, address: String) {
        // The destination the user chose: its share comes back if removed (R4 of 9/12).
        self.choose_share(&address);
        if self.viewing.is_some() && self.hold_for_turn(crate::save_dialogs::After::Open(address.clone())) {
            return;
        }
        self.open_source(ctx, &address);
    }
}

/// A group: its heading in bold, as the headings of the other messages (`notice_list`), and the
/// files; folded when long, its files then in line with those of the other groups. `open`: a
/// folded group held open or closed, whatever was clicked (`None` in the window: as clicked). An empty
/// line from what is above it, as the parts of the messages (`ended_text`).
pub(crate) fn group_ui(ui: &mut egui::Ui, g: &Group, open: Option<bool>) {
    ui.add_space(empty_line(ui));
    let items: String = g.items.iter().map(|i| format!("- {i}\n")).collect();
    let heading = egui::RichText::new(&g.heading).family(egui::FontFamily::Name(crate::BOLD.into()));
    if g.items.len() > FOLD {
        egui::CollapsingHeader::new(heading).default_open(false).open(open).show_unindented(ui, |ui| ended_text(ui, &items));
    } else {
        ui.add(egui::Label::new(heading).wrap());
        ended_text(ui, &items);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn outcome<'a>(failed: &'a [(&'static str, String)], saved: usize, done: usize, total: usize) -> Outcome<'a> {
        Outcome { saved, done, total, failed, no_preview: &[], no_audio_tracks: &[], no_subtitles: &[], no_subtitles_not_mkv: &[], no_data_tracks: &[], data_not_written: &[], left_out_meta: &[], frames_only: &[], pages: 0, pages_left_out: &[], one_pdf: None, in_pdf: 0, pdf_pages: 0, preset: false, folder: ["converted", "/p/converted"], took: Duration::from_secs(75), sizes: Some((4 << 20, 1 << 20)) }
    }

    /// D405, D406: each command stopped by a phone gone or answering nothing says so in its title;
    /// after any other error, as that of a server, its title is the command.
    #[test]
    fn a_work_stopped_by_the_phone_says_so_in_its_title() {
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        for (command, stopped) in [
            ("batch-title", ["Conversion stopped", "Conversione interrotta"]),
            ("batch-title-resize", ["Resize stopped", "Ridimensionamento interrotto"]),
            ("batch-title-copy-meta", ["Copy stopped", "Copia interrotta"]),
            ("batch-title-strip", ["Copy stopped", "Copia interrotta"]),
            ("batch-title-extract", ["Save stopped", "Salvataggio interrotto"]),
            ("drawing-title", ["Export stopped", "Esportazione interrotta"]),
        ] {
            let titles = |id| [&en, &it].map(|i18n| summary(i18n, command, &outcome(&[(id, "made up".to_string())], 1, 1, 3), String::new()).title);
            for id in [crate::mtp::DISCONNECTED, "error-phone-timeout"] {
                assert_eq!(titles(id), stopped, "{command}, {id}");
            }
            assert_eq!(titles(crate::source::SILENT), [en.t(command), it.t(command)], "{command}: a server");
        }
    }

    /// The one PDF of the pictures (#22): how many are in it, its name and where, before the other
    /// files saved; or why it was not made, and then no folder to open.
    #[test]
    fn the_one_pdf() {
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        let made = Ok("Flowers (2).pdf".to_string());
        let left = [(NOT_OPENED, "a.png\u{1}made up".to_string())];
        let o = Outcome { one_pdf: Some(&made), in_pdf: 12, pdf_pages: 12, ..outcome(&left, 0, 13, 13) };
        let s = summary(&en, "batch-title", &o, "/p/converted".into());
        assert!(s.text.starts_with("12 images in the PDF **Flowers \\(2\\)\\.pdf**, saved in **converted**.\n\nIt took"), "{}", s.text);
        assert!(s.open.is_some() && s.text.contains("File size:") && s.copy.contains("a.png"), "{}", s.copy);
        // A video beside it.
        let s = summary(&it, "batch-title", &Outcome { one_pdf: Some(&made), in_pdf: 1, pdf_pages: 1, ..outcome(&[], 1, 2, 2) }, String::new());
        assert!(s.text.starts_with("1 immagine nel PDF **Flowers \\(2\\)\\.pdf**, salvato in **converted**.\n1 file salvato in **converted**.\n\nCi sono voluti") && !s.warning, "{}", s.text);
        // Not made: why, in both languages, never an id nor the library's text.
        #[cfg(unix)]
        let full = ("error-detail", "Unexpected (permanent) at write, context: { path: Flowers.pdf } => No space left on device (os error 28)".to_string());
        let cases = [
            ((crate::batch::pdf::TOO_LARGE, "Flowers.pdf".to_string()), ["1 GB", "Flowers"]),
            ((crate::batch::pdf::NOTHING, "Flowers.pdf".to_string()), ["PDF", "Flowers"]),
            ((crate::fault::NAME_NOT_HERE, "a:b.pdf".to_string()), ["PDF", "a:b"]),
            #[cfg(unix)]
            (full, ["PDF", "Flowers"]),
        ];
        for i18n in [&en, &it] {
            for (e, words) in &cases {
                let r = Err(e.clone());
                let s = summary(i18n, "batch-title", &Outcome { one_pdf: Some(&r), ..outcome(&[], 0, 3, 3) }, "/p".into());
                assert!(words.iter().all(|w| s.copy.contains(w)) && !s.copy.contains("batch-pdf") && !s.copy.contains("os error"), "{}", s.copy);
                assert!(s.open.is_none() && s.warning && s.text.starts_with("**"), "why, in bold: {}", s.text);
                println!("{}", s.copy.lines().next().unwrap());
            }
        }
    }

    /// The pages of a TIFF count each (Piero's album, 23/12: "3 images" in a PDF of 5 pages); a
    /// file left out is counted once, by the group of its reason, also when the work was stopped.
    #[test]
    fn the_one_pdf_counts_true() {
        let made = Ok("Album.pdf".to_string());
        let left = [(NOT_OPENED, "a.png\u{1}made up".to_string()), (SKIP_INSIDE, "b.gif".to_string())];
        let texts = [
            ("en", "3 images in the PDF Album.pdf (5 pages), saved in /p/converted.\n\n", "1 image in the PDF Album.pdf (3 pages), saved", "1 error", "left out"),
            ("it", "3 immagini nel PDF Album.pdf (5 pagine), salvato in /p/converted.\n\n", "1 immagine nel PDF Album.pdf (3 pagine), salvato", "1 errore", "esclus"),
        ];
        for (lang, three, alone, error, left_out) in texts {
            let i18n = I18n::new(lang);
            let said = |o: &Outcome| summary(&i18n, "batch-title", o, "/p/converted".into());
            let s = said(&Outcome { one_pdf: Some(&made), in_pdf: 3, pdf_pages: 5, ..outcome(&left, 0, 5, 5) });
            assert!(s.copy.starts_with(three) && !s.copy.contains(left_out), "{}", s.copy);
            assert_eq!((s.copy.matches(error).count(), s.copy.matches("a.png").count(), s.groups.len()), (1, 1, 2), "{}", s.copy);
            let s = said(&Outcome { one_pdf: Some(&made), in_pdf: 1, pdf_pages: 3, ..outcome(&[], 0, 1, 1) });
            assert!(s.copy.starts_with(alone), "{}", s.copy);
            // Not in one PDF (CONVE): the same, with files saved, with none, and stopped.
            let s = said(&outcome(&left, 3, 5, 5));
            assert_eq!((s.copy.contains(left_out), s.copy.matches(error).count(), s.groups.len(), s.warning), (false, 1, 2, true), "{}", s.copy);
            let s = said(&outcome(&left, 0, 2, 2));
            assert!(s.text.starts_with(&headed(&i18n.t("summary-nothing"))) && !s.copy.contains(left_out) && s.groups.len() == 2 && s.open.is_none(), "{}", s.copy);
            // Stopped: one PDF or not, the two files looked at and left out counted once.
            let s = said(&outcome(&left, 0, 2, 5));
            assert!(s.copy.starts_with("3 file") && !s.copy.contains(left_out) && s.groups.len() == 2, "{}", s.copy);
        }
    }

    /// One line per outcome with its count, none for a count of zero: what was saved, the time and
    /// the sizes, then what was not done. The triangle when files were left out or none was saved,
    /// not when the user stopped the work (FINOP).
    #[test]
    fn a_line_per_outcome() {
        let i18n = I18n::new("en");
        let s = summary(&i18n, "batch-title", &outcome(&[], 3, 3, 3), "/p/converted".into());
        assert_eq!((s.title.as_str(), s.warning), ("Convert", false));
        assert_eq!(s.text, "3 files saved in **converted**.\n\nIt took 1 min 15 s.\nFile size: 4.0\u{a0}MB before, 1.0\u{a0}MB after (25%).");
        assert_eq!(s.open.as_deref(), Some("/p/converted"));
        let failed = [("skip-not-picture", "a.txt".to_string())];
        let s = summary(&i18n, "batch-title", &outcome(&failed, 1, 5, 9), String::new());
        assert_eq!(s.text, "1 file saved in **converted**.\n\nIt took 1 min 15 s.\nFile size: 4.0\u{a0}MB before, 1.0\u{a0}MB after (25%).\n\n4 files not done: the work was stopped.");
        assert!(s.warning);
        let stopped = summary(&i18n, "batch-title", &outcome(&[], 1, 5, 9), String::new());
        assert!(!stopped.warning && stopped.text.ends_with("\n\n4 files not done: the work was stopped."), "{}", stopped.text);
        // Nothing saved: no folder to open, no sizes.
        let s = summary(&i18n, "batch-title-resize", &outcome(&failed, 0, 1, 1), String::new());
        assert_eq!((s.open, s.text.as_str()), (None, "**No file was saved\\.**\n\nIt took 1 min 15 s."));
        let s = summary(&i18n, "batch-title", &outcome(&[], 0, 0, 0), String::new());
        assert!(s.warning && s.text.starts_with("**No file was saved\\.**\n\n"), "{}", s.text);
        // Nothing left out: Copy takes the text as it reads.
        assert_eq!(summary(&i18n, "batch-title", &outcome(&[], 3, 3, 3), String::new()).copy, "3 files saved in /p/converted.\n\nIt took 1 min 15 s.\nFile size: 4.0\u{a0}MB before, 1.0\u{a0}MB after (25%).");
        let it = summary(&I18n::new("it"), "batch-title", &outcome(&[], 2, 2, 2), String::new());
        assert!(it.text.starts_with("2 file salvati in **converted**.\n\nCi sono voluti 1 min 15 s.\nPeso dei file: 4,0\u{a0}MB prima, 1,0\u{a0}MB dopo (25%)."), "{}", it.text);
        // Under a second (audit 30/12 N38.d1): never "0 s". One is singular (RILDUB R14.3).
        for (lang, short, one, two) in [("en", "It took less than a second.", "It took 1 s.", "It took 2 s."), ("it", "Ci è voluto meno di un secondo.", "Ci è voluto 1 s.", "Ci sono voluti 2 s.")] {
            for (ms, took) in [(0, short), (999, short), (1000, one), (2000, two)] {
                let s = summary(&I18n::new(lang), "batch-title", &Outcome { took: Duration::from_millis(ms), ..outcome(&[], 1, 1, 1) }, String::new());
                assert_eq!(s.text.lines().nth(2), Some(took), "{ms} ms");
            }
        }
    }

    /// The files that do not decode, as Convert… leaves them out, in the order of their names: a
    /// text called .png, with a name to escape, and a RAW photo full of zeros. One damaged for
    /// certain is said so (`batch::damaged`).
    fn not_decoded() -> Vec<(&'static str, String)> {
        let job = crate::batch::Job { format: Some(crate::encode::Format::Jpeg), ..Default::default() };
        [(b"made up".to_vec(), "a_b*.png"), (vec![0; 4096], "huge.cr3")].iter().map(|(bytes, name)| crate::batch::convert(bytes, name, &job).unwrap_err()).collect()
    }

    /// A file that does not decode is said as the viewer says it (`cannot_load`, the same words):
    /// "Cannot open x" in the list, the library's text only in Copy; in both languages.
    #[test]
    fn not_opened_as_the_viewer() {
        let failed = not_decoded();
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            let s = summary(&i18n, "batch-title", &outcome(&failed, 0, 2, 2), String::new());
            assert_eq!((s.groups.len(), s.groups[0].heading.as_str()), (1, if lang == "en" { "2 errors" } else { "2 errori" }));
            for ((id, detail), (item, copied)) in failed.iter().zip(s.groups[0].items.iter().zip(&s.groups[0].copied)) {
                assert_eq!(*id, NOT_OPENED);
                let (name, raw) = detail.split_once('\u{1}').unwrap();
                let (sentence, apart) = i18n.not_opened(name, raw);
                assert_eq!(i18n.cannot_load(name, raw), format!("{sentence}\n({})", apart.as_deref().unwrap()), "the viewer's words");
                assert_eq!(crate::save_dialogs::plain(item), sentence);
                assert!(sentence.contains(name) && !sentence.contains(raw.trim()), "{sentence}");
                assert_eq!(crate::save_dialogs::plain(copied), format!("{sentence} ({})", raw.trim()));
                assert!(s.copy.contains(&format!("- {sentence} ({})", raw.trim())), "{}", s.copy);
            }
        }
        assert_eq!(I18n::new("it").not_opened("huge.cr3", "Error: x").0, "Impossibile aprire huge.cr3");
        assert_eq!(I18n::new("en").not_opened("huge.cr3", "Error: x").0, "Cannot open huge.cr3");
    }

    /// What the system said is said plainly, as before (`fault`), with the file's name; a reason
    /// the program translates (the CAD engine missing) stays in the sentence.
    #[test]
    fn not_opened_said_plainly() {
        let en = I18n::new("en");
        #[cfg(unix)]
        assert_eq!(en.not_opened("a.png", "Permission denied (os error 13)"), (en.fault(crate::fault::Kind::Denied, Some("a.png")), None));
        let (sentence, apart) = en.not_opened("p.dwg", crate::occt::MISSING);
        assert_eq!((sentence.as_str(), apart), ("Cannot open p.dwg\nThe CAD engine is missing.", None));
        let g = groups(&en, &[crate::fault::not_opened("p.dwg", crate::occt::MISSING)], false);
        assert_eq!((g[0].items[0].as_str(), g[0].copied[0].as_str()), ("Cannot open p\\.dwg\\: The CAD engine is missing\\.", "Cannot open p\\.dwg\\: The CAD engine is missing\\."));
    }

    /// Two groups drawn through egui with the app's fonts, one folded (more than five files) and
    /// opened: the files of both in line, bullets and names, as in the other messages; the
    /// headings in the bold of the messages.
    #[test]
    fn groups_drawn_alike() {
        let group = |heading: &str, n: usize| Group { heading: heading.into(), items: (1..=n).map(|i| md(&format!("{heading}-{i}.jpg"))).collect(), copied: Vec::new() };
        let (short, long) = (group("short", 2), group("long", FOLD + 2));
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        let mut lines = Vec::new();
        for frame in 0..6 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), time: Some(frame as f64), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                group_ui(ui, &short, None);
                group_ui(ui, &long, Some(true));
            });
            out.textures_delta.clear();
            lines.clear();
            crate::save_dialogs::tests::drawn(&out.shapes.iter().map(|c| c.shape.clone()).collect::<Vec<_>>(), &mut lines);
        }
        let at = |words: &str| lines.iter().find(|(t, ..)| t == words).unwrap_or_else(|| panic!("{words:?} not drawn: {lines:?}")).1;
        let bullets: Vec<f32> = lines.iter().filter(|(t, ..)| t == "•").map(|(_, x, _)| *x).collect();
        assert_eq!(bullets.len(), FOLD + 4, "{lines:?}");
        assert!(bullets.iter().all(|x| *x == bullets[0]), "bullets not in line: {bullets:?}");
        assert!(at("short-1.jpg") == at("long-1.jpg") && at("long-7.jpg") == at("short-2.jpg") && at("short-1.jpg") > bullets[0], "{lines:?}");
        assert!(at("short") < bullets[0], "{lines:?}");
    }

    /// Copy takes every file left out, also those of a group shown folded, under their headings.
    #[test]
    fn copy_takes_every_file() {
        let i18n = I18n::new("it");
        let mut failed: Vec<(&'static str, String)> = (1..=15).map(|i| (SKIP_FORMAT, format!("foto_{i}.heic"))).collect();
        failed.push(("skip-not-picture", "nota.txt".into()));
        let s = summary(&i18n, "batch-title", &outcome(&failed, 2, 18, 18), String::new());
        assert!(s.groups[0].items.len() > FOLD);
        let files: Vec<String> = (1..=15).map(|i| format!("- foto_{i}.heic")).collect();
        let want = format!("\n\n15 file in un formato che EyeCanSee non sa scrivere; scegli un altro formato\n{}\n\n1 file di un tipo su cui questa voce non lavora\n- nota.txt", files.join("\n"));
        assert!(s.copy.starts_with("2 file salvati in /p/converted.\n\nCi sono voluti 1 min 15 s.") && !s.copy.contains("16 file"), "{}", s.copy);
        assert!(s.copy.ends_with(&want), "{}", s.copy);
    }

    /// The files left out by reason, in the order the reasons came; errors said whole; Resize
    /// with a preset says a format not written its own way.
    #[test]
    fn left_out_by_reason() {
        let i18n = I18n::new("en");
        let failed = [
            ("skip-not-picture", "a.txt".to_string()),
            (SKIP_SAME_SIZE, "b.jpg".to_string()),
            ("skip-folder", "c_d".to_string()),
            ("batch-failed", "e.png: broken".to_string()),
            (SKIP_FORMAT, "f.heic".to_string()),
        ];
        let g = groups(&i18n, &failed, false);
        let headings: Vec<_> = g.iter().map(|g| g.heading.as_str()).collect();
        assert_eq!(headings, ["2 files of a kind this entry does not work on", "1 file already of this size, or smaller and not enlarged", "1 error", "1 file in a format EyeCanSee cannot write; choose another format"]);
        assert_eq!(g[0].items, ["a\\.txt", "c\\_d"]);
        // In each group in the order of the names, as the grid has them; Copy too.
        let mixed = [("skip-not-picture", "img10.txt".to_string()), (SKIP_SAME_SIZE, "z.jpg".to_string()), ("skip-folder", "Img2".to_string()), ("skip-not-picture", "a.txt".to_string()), crate::fault::not_opened("b.png", "cut"), crate::fault::not_opened("A.png", "cut")];
        let m = groups(&i18n, &mixed, false);
        assert_eq!(m.iter().map(|g| g.items.len()).collect::<Vec<_>>(), [3, 1, 2]);
        assert_eq!((&m[0].items, &m[0].copied), (&vec!["a\\.txt".to_string(), "Img2".into(), "img10\\.txt".into()], &m[0].items));
        assert_eq!(m[2].copied, ["Cannot open A\\.png \\(cut\\)", "Cannot open b\\.png \\(cut\\)"]);
        assert_eq!(g[2].items, ["e\\.png\\: broken"]);
        // A reason said on several lines stays one item of the list.
        let trash = groups(&i18n, &[("error-trash-failed", "PermissionDenied (permanent) at delete, context: { service: fs, path: f.jpg } => permission denied".to_string())], false);
        assert!(!trash[0].items[0].contains('\n') && trash[0].items[0].contains("unchanged. (Access denied"), "{:?}", trash[0].items);
        assert_eq!(groups(&i18n, &failed[4..], true)[0].heading, "1 file in a format EyeCanSee cannot write; Resize > Custom… can save it in another one");
        let large = [(SKIP_TOO_LARGE, "a.cr3".to_string()), (SKIP_TOO_LARGE, "b.tif".to_string())];
        assert_eq!(groups(&i18n, &large, false)[0].heading, "2 images too large for the memory of this computer, left out");
        assert_eq!(groups(&I18n::new("it"), &large[..1], true)[0].heading, "1 immagine troppo grande per la memoria di questo computer, esclusa");
        for (id, _) in failed.iter().chain(&[(SKIP_INSIDE, String::new()), (SKIP_VIDEO, String::new()), (SKIP_AUDIO, String::new()), (SKIP_NOT_AUTOCAD, String::new()), (SKIP_WOULD_LOSE, String::new()), (SKIP_TOO_LARGE, String::new())]) {
            for lang in ["en", "it"] {
                let g = groups(&I18n::new(lang), &[(id, "x".into())], false);
                assert!(!g[0].heading.contains("summary-"), "{lang} {id}: {}", g[0].heading);
            }
        }
    }

    /// Copies without audio saved without the camera's preview (#216): a group of their own after
    /// those left out, in the order of their names, and in what Copy takes; none without them.
    #[test]
    fn copies_without_the_preview() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            let names = ["v10 (2).mp4".to_string(), "v9 (2).mp4".to_string()];
            let failed = [("skip-not-video", "p.jpg".to_string())];
            let s = summary(&i18n, "batch-title", &Outcome { no_preview: &names, ..outcome(&failed, 2, 3, 3) }, String::new());
            assert_eq!(s.groups.len(), 2);
            let g = &s.groups[1];
            assert_eq!(g.items, [md("v9 (2).mp4"), md("v10 (2).mp4")], "{lang}");
            assert!(!g.heading.contains("summary-") && g.heading.starts_with('2'), "{lang}: {}", g.heading);
            assert!(s.copy.contains(&g.heading) && s.copy.contains("v10 (2).mp4"), "{lang}: {}", s.copy);
            assert_eq!(summary(&i18n, "batch-title", &outcome(&failed, 2, 3, 3), String::new()).groups.len(), 1);
        }
        let one = summary(&I18n::new("en"), "batch-title", &Outcome { no_preview: &["v (2).mp4".into()], ..outcome(&[], 1, 1, 1) }, String::new());
        assert_eq!(one.groups[0].heading, "1 copy saved without the preview made by the camera (its thumbnail will be a frame of the video)");
        let two = summary(&I18n::new("it"), "batch-title", &Outcome { no_preview: &["a.mp4".into(), "b.mp4".into()], ..outcome(&[], 2, 2, 2) }, String::new());
        assert_eq!(two.groups[0].heading, "2 copie salvate senza l'anteprima fatta dalla fotocamera (le loro miniature saranno fotogrammi dei video)");
        // #442: the videos saved without the subtitles their container cannot hold, after them.
        let s = summary(&I18n::new("en"), "batch-title", &Outcome { no_preview: &["a.mp4".into()], no_subtitles: &["b.avi".into()], ..outcome(&[], 2, 2, 2) }, String::new());
        assert_eq!(s.groups[1].heading, "1 video saved without the subtitles that the chosen format cannot hold (MKV can hold them)");
        assert_eq!(s.groups[1].items, [md("b.avi")]);
        let it = summary(&I18n::new("it"), "batch-title", &Outcome { no_subtitles: &["a.gif".into(), "b.avi".into()], ..outcome(&[], 2, 2, 2) }, String::new());
        assert_eq!(it.groups[0].heading, "2 video salvati senza i sottotitoli che il formato scelto non può contenere (in MKV passano)");
        // The reviewer, 19/12: subtitles that not even MKV holds (EIA-608), after them, without the brackets.
        let s = summary(&I18n::new("en"), "batch-title", &Outcome { no_subtitles: &["b.avi".into()], no_subtitles_not_mkv: &["c.mkv".into()], ..outcome(&[], 2, 2, 2) }, String::new());
        assert_eq!((s.groups[1].heading.as_str(), &s.groups[1].items), ("1 video saved without the subtitles that the chosen format cannot hold", &vec![md("c.mkv")]));
        let it = summary(&I18n::new("it"), "batch-title", &Outcome { no_subtitles_not_mkv: &["a.mkv".into(), "b.mp4".into()], ..outcome(&[], 2, 2, 2) }, String::new());
        assert_eq!(it.groups[0].heading, "2 video salvati senza i sottotitoli che il formato scelto non può contenere");
        // An audio track FFmpeg cannot read (CST, 19/12): before the subtitles.
        let s = summary(&I18n::new("en"), "batch-title", &Outcome { no_audio_tracks: &["b.mp4".into()], no_subtitles: &["b.mp4".into()], ..outcome(&[], 1, 1, 1) }, String::new());
        assert_eq!((s.groups[0].heading.as_str(), &s.groups[0].items), ("1 video saved without the audio tracks that FFmpeg cannot read", &vec![md("b.mp4")]));
        let it = summary(&I18n::new("it"), "batch-title", &Outcome { no_audio_tracks: &["a.mov".into(), "b.mp4".into()], ..outcome(&[], 2, 2, 2) }, String::new());
        assert_eq!(it.groups[0].heading, "2 video salvati senza le tracce audio che FFmpeg non sa leggere");
    }

    /// VTR (19/12): the videos saved without the camera's data tracks, in a group of their own
    /// for each reason, after those without the subtitles, with the words approved by Piero.
    #[test]
    fn videos_without_the_data_tracks() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (held, written) = (names(&["b.mkv", "a.webm"]), names(&["c.mp4"]));
        let o = Outcome { no_subtitles: &["d.avi".into()], no_data_tracks: &held, data_not_written: &written, ..outcome(&[], 4, 4, 4) };
        let s = summary(&I18n::new("en"), "batch-title", &o, String::new());
        let headings: Vec<&str> = s.groups.iter().map(|g| g.heading.as_str()).collect();
        assert_eq!(
            headings[1..],
            ["2 videos saved without the camera's data tracks, which the chosen format cannot hold (MP4 and MOV can hold them)", "1 video saved without the camera's data tracks, which could not be written"]
        );
        assert_eq!((&s.groups[1].items, &s.groups[2].items), (&vec![md("a.webm"), md("b.mkv")], &vec![md("c.mp4")]));
        let it = summary(&I18n::new("it"), "batch-title", &o, String::new());
        let headings: Vec<&str> = it.groups.iter().map(|g| g.heading.as_str()).collect();
        assert_eq!(
            headings[1..],
            ["2 video salvati senza le tracce di dati della fotocamera, che il formato scelto non può contenere (in MP4 e MOV passano)", "1 video salvato senza le tracce di dati della fotocamera, che non si sono potute scrivere"]
        );
        assert!(it.copy.contains("c.mp4") && it.copy.contains(&it.groups[2].heading), "{}", it.copy);
    }

    /// Files saved without metadata too large for a JPEG (#217): a line after the files saved,
    /// and their group first, each with what it lost.
    #[test]
    fn meta_too_large_said() {
        let i18n = I18n::new("en");
        let thin = [(META_TOO_LARGE, "b.png (EXIF)".to_string()), (META_TOO_LARGE, format!("a.tif (EXIF {} XMP)", crate::encoders::AND))];
        let failed = [("skip-not-picture", "c.txt".to_string())];
        let s = summary(&i18n, "batch-title", &Outcome { left_out_meta: &thin, ..outcome(&failed, 2, 3, 3) }, String::new());
        assert!(s.text.starts_with("2 files saved in **converted**.\n\nIt took") && s.text.ends_with("\n\n2 files saved without part of their metadata, because it is too large for a JPEG file."), "{}", s.text);
        assert_eq!(s.groups[0].heading, "2 files saved without the metadata named in brackets, too large for a JPEG file");
        assert_eq!(s.groups[0].items, ["a\\.tif \\(EXIF and XMP\\)", "b\\.png \\(EXIF\\)"]);
        let it = summary(&I18n::new("it"), "batch-title", &Outcome { left_out_meta: &thin[..1], ..outcome(&[], 1, 1, 1) }, String::new());
        assert!(it.text.contains("1 file salvato senza una parte dei suoi metadati, perché sono troppo grandi per un file JPEG."), "{}", it.text);
    }

    /// Audit 15/12 M.3: drawings saved with frames in place of some pictures, too many to draw,
    /// were not told. A line after the files saved, and their group, after the metadata left out
    /// and before the files left out (Piero's words, 15/12).
    #[test]
    fn m3_drawings_with_frames_said() {
        let frames = ["b.dxf".to_string(), "a.dwg".to_string()];
        let thin = [(META_TOO_LARGE, "c.png (EXIF)".to_string())];
        let failed = [("skip-not-picture", "d.txt".to_string())];
        let s = summary(&I18n::new("en"), "batch-title", &Outcome { frames_only: &frames, left_out_meta: &thin, ..outcome(&failed, 3, 4, 4) }, String::new());
        assert!(s.text.contains("1 file saved without part of its metadata, because it is too large for a JPEG file.\n2 drawings saved with some images shown only as a frame: too many to draw."), "{}", s.text);
        assert_eq!(s.groups[1].heading, "2 drawings saved with some images shown only as a frame");
        assert_eq!(s.groups[1].items, ["a\\.dwg", "b\\.dxf"]);
        assert!(s.groups[2].heading.starts_with("1 "), "{}", s.groups[2].heading);
        assert!(s.copy.contains("b.dxf"), "{}", s.copy);
        let it = summary(&I18n::new("it"), "batch-title", &Outcome { frames_only: &frames[..1], ..outcome(&[], 1, 1, 1) }, String::new());
        assert!(it.text.contains("1 disegno salvato con alcune immagini solo come cornice: troppe da disegnare."), "{}", it.text);
        assert_eq!(it.groups[0].heading, "1 disegno salvato con alcune immagini solo come cornice");
        let en = summary(&I18n::new("en"), "batch-title", &Outcome { frames_only: &frames[..1], ..outcome(&[], 1, 1, 1) }, String::new());
        assert!(en.text.contains("1 drawing saved with some images shown only as a frame: too many to draw."), "{}", en.text);
        let it = summary(&I18n::new("it"), "batch-title", &Outcome { frames_only: &frames, ..outcome(&[], 2, 2, 2) }, String::new());
        assert!(it.text.contains("2 disegni salvati con alcune immagini solo come cornice: troppe da disegnare."), "{}", it.text);
        assert_eq!(it.groups[0].heading, "2 disegni salvati con alcune immagini solo come cornice");
    }

    /// #439: the originals counted, the files of their pages apart, and the page left out named.
    #[test]
    fn pages_of_tiffs() {
        let left = [crate::fault::not_opened("scan (page 2).tif", "cut")];
        let s = summary(&I18n::new("en"), "batch-title", &Outcome { pages: 4, pages_left_out: &left, ..outcome(&[], 2, 2, 2) }, String::new());
        assert!(s.text.starts_with("2 files") && s.text.contains("\n4 pages saved, each in a file of its own.\n\nIt took") && s.text.ends_with("\n\n1 page left out."), "{}", s.text);
        assert_eq!(s.groups.len(), 1);
        assert!(s.copy.contains("scan (page 2).tif"), "{}", s.copy);
        // Stopped halfway through the first: its pages saved are said, and their folder opens.
        let s = summary(&I18n::new("it"), "batch-title", &Outcome { pages: 1, ..outcome(&[], 0, 0, 1) }, String::new());
        assert!(s.text.starts_with("1 pagina salvata in un file suo.") && s.open.is_some(), "{}", s.text);
    }
}
