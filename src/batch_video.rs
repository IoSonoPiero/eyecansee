//! The videos' part of the Convert window: container, codec, encoder, quality, audio and
//! metadata, FFmpeg downloaded first where there is none, the audio jobs, and the audio files'
//! part (#120). Split from
//! `batch_page.rs` on 2026-11-02.

use std::sync::atomic::Ordering;

use eframe::egui;

use crate::audio_job::AudioJob;
use crate::downloads::Slot;
use crate::ffmpeg::{CONTAINERS, Codec, Quality};
use crate::i18n::I18n;
use crate::confirm::FollowList;


/// The choices for the videos.
#[derive(Clone)]
pub(crate) struct VideoForm {
    /// Index in `CONTAINERS`.
    pub(crate) container: usize,
    pub(crate) codec: Codec,
    /// One of `codec`'s encoders that works here, once checked.
    pub(crate) encoder: Option<&'static str>,
    pub(crate) quality: Quality,
    pub(crate) audio: bool,
    pub(crate) meta: bool,
    /// Copied as it is (`Codec::Copy`): the containers offered for the videos chosen, and the one
    /// it starts on (`video_copy::targets`, `default`), set when the window opens.
    pub(crate) copy_into: Vec<usize>,
    pub(crate) copy_own: usize,
}

impl VideoForm {
    /// The videos chosen (`names`), for the containers of a copy.
    pub(crate) fn files<'a>(&mut self, names: impl IntoIterator<Item = &'a str> + Clone) {
        self.copy_into = crate::video_copy::targets(names.clone());
        self.copy_own = crate::video_copy::default(names);
    }

    /// "Same as the original (no re-encoding)" chosen: the copy starts on the originals'
    /// container, unless the one chosen is offered for them too.
    pub(crate) fn copy_container(&mut self) {
        if self.codec == Codec::Copy && !self.copy_into.contains(&self.container) {
            self.container = self.copy_own;
        }
    }
}

/// The audio jobs: FFmpeg ready, and what the job does; nothing else to choose. They copy the
/// streams: an FFmpeg without the phones' decoders does them too (`ffmpeg::copier`), no encoder
/// to try.
pub(crate) fn audio_rows(ui: &mut egui::Ui, dl: &mut Slot, job: AudioJob, i18n: &I18n) {
    if !system_known(ui, i18n) {
        return;
    }
    if crate::ffmpeg::copier().is_none() {
        ffmpeg_download(ui, dl, i18n);
        return;
    }
    ui.label(i18n.t(match job {
        AudioJob::Strip => "batch-strip-hint",
        AudioJob::Extract => "batch-extract-hint",
    }));
}

/// The choices for the audio files (#120).
#[derive(Clone)]
pub(crate) struct SoundForm {
    /// Index in `audio_convert::FORMATS`.
    pub(crate) format: usize,
    pub(crate) quality: Quality,
    /// FFmpeg found and the format's encoder there (`sound_rows`).
    pub(crate) ready: bool,
}

/// The format of the audio files (only those whose encoder this FFmpeg has) and its quality;
/// FFmpeg downloaded first where there is none. No video decoder is needed: an FFmpeg without
/// the phones' decoders does it too (`ffmpeg::copier`).
pub(crate) fn sound_rows(ui: &mut egui::Ui, s: &mut SoundForm, dl: &mut Slot, i18n: &I18n) {
    use crate::audio_convert::{FORMATS, available, hint};
    let t = |id| i18n.t(id);
    s.ready = false;
    if !system_known(ui, i18n) {
        return;
    }
    if crate::ffmpeg::copier().is_none() {
        ffmpeg_download(ui, dl, i18n);
        return;
    }
    let ctx = ui.ctx().clone();
    crate::ffmpeg::start_copy_probe(move || ctx.request_repaint());
    let Some(probe) = crate::ffmpeg::copy_probed() else {
        checking(ui, i18n);
        return;
    };
    let formats = available(&probe.audio);
    let Some(&first) = formats.first() else {
        crate::error_bar::hint(ui, &t("batch-video-none"));
        return;
    };
    if !formats.contains(&s.format) {
        s.format = first;
    }
    egui::ComboBox::from_label(t("batch-sound-format")).selected_text(FORMATS[s.format].name).show_list(ui, |ui| {
        for &i in &formats {
            crate::confirm::choice(ui, &mut s.format, i, FORMATS[i].name);
        }
    });
    if !FORMATS[s.format].lossless {
        ui.horizontal(|ui| {
            ui.label(t("batch-video-quality"));
            for (q, id) in [(Quality::High, "batch-video-high"), (Quality::Medium, "batch-video-medium"), (Quality::Small, "batch-video-small")] {
                ui.radio_value(&mut s.quality, q, t(id));
            }
        });
    }
    ui.weak(t(hint(s.format)));
    s.ready = true;
}

/// FFmpeg found and its encoders tried: downloaded first where there is none, a spinner while
/// it is tried. With only a `copier` (an FFmpeg without the phones' decoders), the probe for the
/// copied streams and `true`: the other codecs ask for the download when chosen.
fn ffmpeg_ready(ui: &mut egui::Ui, dl: &mut Slot, i18n: &I18n) -> Option<(&'static crate::ffmpeg::Probe, bool)> {
    if !system_known(ui, i18n) {
        return None;
    }
    let ctx = ui.ctx().clone();
    let (probe, copy_only) = if crate::ffmpeg::program().is_some() {
        crate::ffmpeg::start_probe(move || ctx.request_repaint());
        (crate::ffmpeg::probed(), false)
    } else if crate::ffmpeg::copier().is_some() {
        crate::ffmpeg::start_copy_probe(move || ctx.request_repaint());
        (crate::ffmpeg::copy_probed(), true)
    } else {
        ffmpeg_download(ui, dl, i18n);
        return None;
    };
    if probe.is_none() {
        checking(ui, i18n);
    }
    probe.map(|p| (p, copy_only))
}

/// Whether the system's FFmpeg is known (`ffmpeg::system_known`): until then it is looked for in
/// the background, the window says it is checking and waits for nothing (#398).
fn system_known(ui: &mut egui::Ui, i18n: &I18n) -> bool {
    let ctx = ui.ctx().clone();
    let known = crate::ffmpeg::system_known(move || ctx.request_repaint());
    if !known {
        checking(ui, i18n);
    }
    known
}

/// FFmpeg being tried: a spinner and the words.
fn checking(ui: &mut egui::Ui, i18n: &I18n) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(i18n.t("batch-video-checking"));
    });
}

/// Container, codec, encoder (only those that work here), quality, sound and metadata; FFmpeg
/// downloaded first where there is none.
pub(crate) fn video_rows(ui: &mut egui::Ui, v: &mut VideoForm, dl: &mut Slot, i18n: &I18n) {
    let t = |id| i18n.t(id);
    let Some((probe, copy_only)) = ffmpeg_ready(ui, dl, i18n) else { return };
    if crate::ffmpeg::download_better(dl.is_some()) {
        better_download(ui, dl, i18n);
    }
    container_codec_rows(ui, v, probe, copy_only, i18n);
    let c = &CONTAINERS[v.container];
    let encoders = probe.of(v.codec);
    if encoders.is_empty() {
        v.encoder = None;
        if copy_only {
            ffmpeg_download(ui, dl, i18n);
        } else {
            crate::error_bar::hint(ui, &t("batch-video-none"));
        }
        return;
    }
    if !v.encoder.is_some_and(|e| encoders.contains(&e)) {
        v.encoder = Some(encoders[0]);
    }
    // Copied streams: nothing to choose about the encoder or the quality.
    if v.codec != Codec::Copy {
        // The graphics card's encoders in green, with a line that says so.
        let good = crate::theme::good(ui.visuals());
        let name = |e: &str| {
            let text = egui::RichText::new(format!("{} ({e})", crate::ffmpeg::maker(e)));
            if crate::ffmpeg::hardware(e) { text.color(good) } else { text }
        };
        egui::ComboBox::from_label(t("batch-video-encoder")).selected_text(name(v.encoder.unwrap_or_default())).show_list(ui, |ui| {
            for &e in &encoders {
                crate::confirm::choice(ui, &mut v.encoder, Some(e), name(e));
            }
        });
        let line = ui.weak(t(crate::ffmpeg::hint(v.encoder.unwrap_or_default())));
        crate::batch_page::encoder_line(ui, &line);
        if encoders.iter().any(|e| crate::ffmpeg::hardware(e)) {
            ui.weak(t("batch-video-hw-note"));
        }
        ui.horizontal(|ui| {
            ui.label(t("batch-video-quality"));
            for (q, id) in [(Quality::High, "batch-video-high"), (Quality::Medium, "batch-video-medium"), (Quality::Small, "batch-video-small")] {
                ui.radio_value(&mut v.quality, q, t(id));
            }
        });
    }
    // Copied as it is: sound and metadata stay, no choice.
    let copy = v.codec == Codec::Copy;
    if copy {
        (v.audio, v.meta) = (true, true);
    }
    ui.add_enabled_ui(!copy, |ui| {
        if !c.audio.is_empty() {
            ui.checkbox(&mut v.audio, t("batch-video-audio"));
        }
        ui.checkbox(&mut v.meta, t("batch-video-meta"));
    });
}

/// The container and the codec. Copied as it is, only the containers that hold the originals'
/// streams (`video_copy`); choosing the copy from another one moves to the originals' own.
fn container_codec_rows(ui: &mut egui::Ui, v: &mut VideoForm, probe: &crate::ffmpeg::Probe, copy_only: bool, i18n: &I18n) {
    let t = |id| i18n.t(id);
    let copy = v.codec == Codec::Copy;
    egui::ComboBox::from_label(t("batch-video-container")).selected_text(CONTAINERS[v.container].name).show_list(ui, |ui| {
        for (i, c) in CONTAINERS.iter().enumerate().filter(|(i, _)| !copy || v.copy_into.contains(i)) {
            crate::confirm::choice(ui, &mut v.container, i, c.name);
        }
    });
    let c = &CONTAINERS[v.container];
    // With only a copier the codecs that encode stay open: choosing one offers the download.
    let usable = |k: Codec| copy_only || !probe.of(k).is_empty();
    if !c.codecs.contains(&v.codec) || !usable(v.codec) {
        v.codec = c.codecs.iter().copied().find(|k| usable(*k)).unwrap_or(c.codecs[0]);
    }
    let label = |k: Codec| if k == Codec::Copy { t("batch-video-copy") } else { k.label().to_string() };
    egui::ComboBox::from_label(t("batch-video-codec")).selected_text(label(v.codec)).show_list(ui, |ui| {
        for &k in c.codecs {
            let usable = usable(k);
            let label = if usable { label(k) } else { i18n.t_args("batch-video-unavailable", &[("codec", k.label())]) };
            ui.add_enabled_ui(usable, |ui| crate::confirm::choice(ui, &mut v.codec, k, label));
        }
    });
    v.copy_container();
    ui.weak(t(v.codec.hint()));
}

/// What the Convert window says where no FFmpeg can be used here, by what `ffmpeg::status`
/// says, with the size of the download as the Options say it (`human::size`).
fn need_text(i18n: &I18n, status: &crate::engine::Status, c: &crate::component::Component) -> String {
    use crate::engine::Status;
    let size = crate::human::size(i18n, c.size);
    match status {
        Status::SystemOnly => i18n.t("batch-video-system-only"),
        Status::TooOld { found, required } => i18n.t_args("batch-video-old-ffmpeg", &[("found", found), ("required", required), ("size", &size)]),
        Status::Lacks { found, missing } => i18n.t_args("batch-video-lacks-ffmpeg", &[("found", found), ("missing", missing), ("size", &size)]),
        _ => i18n.t_args("batch-video-need-ffmpeg", &[("size", &size)]),
    }
}

/// What it says where the downloaded FFmpeg would do better than the system's.
fn better_text(i18n: &I18n, c: &crate::component::Component) -> String {
    i18n.t_args("batch-video-better-ffmpeg", &[("size", &crate::human::size(i18n, c.size))])
}

/// No usable FFmpeg on this computer (none, too old, or without the phones' decoders): what it is, its size and the button;
/// then the progress. With "the system's only" in the Options, just the reason.
fn ffmpeg_download(ui: &mut egui::Ui, dl: &mut Slot, i18n: &I18n) {
    let Some(c) = crate::component::FFMPEG else { return };
    let status = crate::ffmpeg::status();
    let text = need_text(i18n, &status, &c);
    if status == crate::engine::Status::SystemOnly {
        crate::error_bar::hint(ui, &text);
        return;
    }
    ui.label(text);
    // Done: `ffmpeg::program` finds it at the next frame.
    if download_row(ui, dl, i18n, c) {
        ui.ctx().request_repaint();
    }
}

/// The system's FFmpeg works, but the downloaded one would also keep the reading, turning and
/// resizing on the card ("Automatic", `ffmpeg::download_better`): said, with the button.
fn better_download(ui: &mut egui::Ui, dl: &mut Slot, i18n: &I18n) {
    let Some(c) = crate::component::FFMPEG else { return };
    ui.label(better_text(i18n, &c));
    if download_row(ui, dl, i18n, c) {
        ui.label(i18n.t("opt-engine-restart"));
    }
    ui.add_space(4.0);
}

/// The text of the button that downloads FFmpeg (`id`: Download or Update), with its size as
/// every button that downloads an add-on has it (CU3).
fn button_text(i18n: &I18n, c: &crate::component::Component, id: &str) -> String {
    i18n.t_args(id, &[("size", &crate::human::size(i18n, c.size))])
}

/// The progress of the download, or its button (with the error of the last try): true once done.
pub(crate) fn download_row(ui: &mut egui::Ui, download: &mut Slot, i18n: &I18n, c: crate::component::Component) -> bool {
    let (done, button) = download_button(ui, download, i18n, c);
    if button.is_some_and(|b| b.clicked()) {
        let ctx = ui.ctx().clone();
        *download = Some(crate::component::start(c, move || ctx.request_repaint()));
    }
    done
}

/// `download_row` without starting the download: true once done, and the button when it is shown
/// (the FFmpeg question takes its keys, `ffmpeg_ask.rs`).
pub(crate) fn download_button(ui: &mut egui::Ui, download: &Slot, i18n: &I18n, c: crate::component::Component) -> (bool, Option<egui::Response>) {
    let state = download.as_ref().map(|d| (d.done.load(Ordering::Relaxed), d.result.lock().unwrap().clone()));
    match state {
        Some((done, None)) => {
            // As every add-on's download (CU4): "Downloading: x of y" over a plain bar.
            ui.label(crate::addons_ui::progress_text(i18n, done, c.size));
            ui.add(egui::ProgressBar::new(done as f32 / c.size as f32));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            (false, None)
        }
        Some((_, Some(Ok(())))) => (true, None),
        failed => {
            if let Some((_, Some(Err(e)))) = failed {
                crate::error_bar::inline(ui, &crate::addons_ui::failed_text(i18n, &e));
            }
            (false, Some(ui.button(button_text(i18n, &c, crate::component::button_id(&c, "batch-video-download", "batch-video-update")))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Status;

    /// MB2: every sentence of Convert that offers FFmpeg says its size as the Options do
    /// (`human::size`), not in whole megabytes of a million bytes ("67 MB" for "64.2 MB").
    #[test]
    fn ffmpeg_size_said_as_in_the_options() {
        let c = crate::component::Component { kind: "ffmpeg", version: "1", file: "ffmpeg", url: "", archive: true, sha256: "", size: 67_319_701, shown: "1" };
        let old = Status::TooOld { found: "4.4".into(), required: "6.1" };
        let lacks = Status::Lacks { found: "8.1".into(), missing: "HEVC".into() };
        for (lang, size) in [("en", "64.2\u{a0}MB"), ("it", "64,2\u{a0}MB")] {
            let i18n = I18n::new(lang);
            for text in [need_text(&i18n, &Status::Missing, &c), need_text(&i18n, &old, &c), need_text(&i18n, &lacks, &c), better_text(&i18n, &c)] {
                assert!(text.contains(size), "{lang}: {text}");
            }
            assert!(!need_text(&i18n, &Status::SystemOnly, &c).contains("MB"), "{lang}");
        }
    }

    /// CU4 (6/12): FFmpeg's download shows its progress as every add-on's does, "Downloading: x
    /// of y", not a bar with a percentage.
    #[test]
    fn ffmpeg_progress_as_every_add_on() {
        let c = crate::component::Component { kind: "ffmpeg", version: "1", file: "ffmpeg", url: "", archive: true, sha256: "", size: 2 * 1024 * 1024, shown: "1" };
        let d = std::sync::Arc::new(crate::component::Download::default());
        d.done.store(1024 * 1024, Ordering::Relaxed);
        let slot: Slot = Some(d);
        let (ctx, _) = crate::addons_ui::tests::headless();
        let i18n = I18n::new("en");
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            download_button(ui, &slot, &i18n, c);
        });
        out.textures_delta.clear();
        fn texts(s: &egui::Shape, out: &mut Vec<String>) {
            match s {
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                _ => {}
            }
        }
        let mut said = Vec::new();
        out.shapes.iter().for_each(|c| texts(&c.shape, &mut said));
        assert!(said.iter().any(|t| t == &crate::addons_ui::progress_text(&i18n, 1024 * 1024, 2 * 1024 * 1024)), "{said:?}");
        assert!(!said.iter().any(|t| t.contains('%')), "{said:?}");
    }
}
