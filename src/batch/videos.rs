//! The videos of a Convert or Resize: each made again by FFmpeg, with the camera's preview and data
//! tracks when the new file can hold them. Moved out of `batch.rs` on 2026-12-22, without changes.

use std::collections::HashSet;
use std::sync::Arc;

use super::{Job, Progress, SKIP_VIDEO, ext};
use crate::mp4_data::DataTracks;
use crate::source::{self, Store};
use crate::transform::Turn;

/// A video converted by ffmpeg into the folder `dest` of `out`, with a name free in `taken`,
/// returned. ffmpeg reads and writes files of this computer: a video on a phone or a server is
/// copied into a temporary file first, a destination there gets the temporary result at the end.
pub(super) async fn video(op: &Store, path: &str, (out, dest, taken): (&Store, &str, &HashSet<String>), job: &Job, p: &Arc<Progress>) -> Result<String, source::Error> {
    use crate::ffmpeg_files::{Input, Output, deliver};
    let name = source::name(path).to_string();
    let failed = |e: String| crate::ffmpeg_files::failed(&name, e);
    // Copied streams: an FFmpeg without the phones' decoders does it too (`ffmpeg::copier`).
    let probe = job.video.as_ref().and_then(|v| if v.encoder == "copy" { crate::ffmpeg::copy_probed() } else { crate::ffmpeg::probed() });
    let (Some(mut v), Some(probe)) = (job.video.clone(), probe) else { return Err((SKIP_VIDEO, name)) };
    // Asked before the download: after it only the extension may change (a copy into MKV).
    p.fits(&ext(&name, crate::ffmpeg::CONTAINERS[v.container].ext))?;
    let mut input = Input::fetch(op, path, (out, dest), p).await?;
    let (program, file) = (probe.program.clone(), input.file.clone());
    let tracks = tokio::task::spawn_blocking(move || crate::ffmpeg_tracks::Tracks::read(&program, &file)).await.unwrap_or_default();
    // Copied as it is: into a container that holds its streams (`video_copy`), MKV otherwise.
    if v.encoder == "copy" {
        v.container = crate::video_copy::for_file(v.container, &name, &tracks);
    }
    let new_name = out.free_name(taken, &ext(&name, crate::ffmpeg::CONTAINERS[v.container].ext));
    let tags = if v.meta { crate::video_read::track_tags(op, path).await } else { Vec::new() };
    let (mut output, r) = loop {
        let output = Output::free(out, dest, &new_name, &name, input.aside).await?;
        input.placed(std::slice::from_ref(&output));
        let r = run_ffmpeg(probe, &v, job, &input, &output, (&tags, &tracks), crate::audio_job::PUT).await;
        if !input.again_on_stick(&r) {
            break (output, r);
        }
    };
    let left_out = if r.is_ok() { crate::ffmpeg_tracks::LeftOut::of(&v, &tracks) } else { Default::default() };
    let data = r.as_ref().map_or(DataTracks::Nothing, |k| k.1);
    let phases = input.phases.clone();
    drop(input);
    match r {
        // The grid reads the camera's preview from the file: no frame kept as its thumbnail.
        Ok((CameraPreview::Copied, _)) => crate::ffmpeg_files::send(out, std::slice::from_mut(&mut output), &phases, Ok(()), failed).await?,
        r => {
            let lost = matches!(r, Ok((CameraPreview::Lost, _)));
            deliver(out, &mut output, &phases, r.map(|_| ()).map_err(failed), failed).await?;
            if lost {
                p.no_preview.lock().unwrap().push(output.name().to_string());
            }
        }
    }
    left_out.tell(p, output.name());
    match data {
        DataTracks::NotHeld => p.no_data_tracks.lock().unwrap().push(output.name().to_string()),
        DataTracks::NotWritten => p.data_not_written.lock().unwrap().push(output.name().to_string()),
        DataTracks::Nothing | DataTracks::Copied => {}
    }
    Ok(output.name().to_string())
}

/// What became of the camera's own preview of a video converted (TD1).
#[derive(Debug, PartialEq)]
pub(super) enum CameraPreview {
    /// None to keep: the video converted as before.
    None,
    /// Written into the new file.
    Copied,
    /// Not written: the new file made again as before, without it.
    Lost,
}

/// The camera's own preview (a dashcam's `moov/udta/thmb`, `mp4::copy_preview`) goes into a
/// video converted with `v` and turned by `turn`: only MP4 and MOV can hold it. Left out, as
/// before, with Keep the metadata off, and when the video is turned or flipped, which the
/// preview would not be (TD1, decided on 16/12).
fn keeps_camera_preview(v: &crate::ffmpeg::Video, turn: Turn) -> bool {
    matches!(crate::ffmpeg::CONTAINERS[v.container].muxer, "mp4" | "mov") && v.meta && turn.is_none()
}

/// FFmpeg's work on one video of `video`, once it is a local file: on the card where the
/// encoder works there, otherwise or after a failure there on the processor. A video with the
/// camera's own preview that the new file can hold (`keeps_camera_preview`), or with the
/// camera's data tracks going into an MP4 or a MOV with Keep the metadata on (VTR, 19/12), is
/// written with `moov` last, without `+faststart`, and gets them from `put`, as Copy without
/// sound does (#216); if that fails, the new file is made again without them. Every other
/// video is converted as before. The data tracks left out by a container that cannot hold them
/// are `NotHeld`; with Keep the metadata off they go unsaid. The subtitles off in the original
/// are turned off in a new MP4 or MOV after that (`ffmpeg_tracks::keep_off`); last of all, with Keep
/// the metadata on, its tags are put where File Explorer looks too (`audio_job::tags`, #457).
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_ffmpeg(probe: &crate::ffmpeg::Probe, v: &crate::ffmpeg::Video, job: &Job, input: &crate::ffmpeg_files::Input, output: &crate::ffmpeg_files::Output, tags: (&[(String, String)], &crate::ffmpeg_tracks::Tracks), put: crate::audio_job::Put) -> Result<(CameraPreview, DataTracks), String> {
    let has = |f: fn(&std::path::Path) -> bool| {
        let file = input.file.clone();
        async move { tokio::task::spawn_blocking(move || f(&file)).await.unwrap_or(false) }
    };
    let preview = keeps_camera_preview(v, job.turn) && has(crate::mp4::has_camera_preview).await;
    let data = v.meta && has(crate::mp4_data::has_data_tracks).await;
    let holds = matches!(crate::ffmpeg::CONTAINERS[v.container].muxer, "mp4" | "mov");
    let plain = |on_card, moov_last: bool| {
        let a = crate::ffmpeg::args(v, job.size, job.enlarge, job.turn, on_card, (&input.file.to_string_lossy(), &output.file.to_string_lossy()), &probe.audio, (tags.0, tags.1));
        if moov_last { crate::ffmpeg::without_faststart(a) } else { a }
    };
    // Frames encoded again: no picture among the tags goes with them, into any container (R21.1).
    let clean = if v.meta && v.encoder != "copy" {
        let (program, file, a) = (probe.program.clone(), input.file.clone(), plain(false, false));
        tokio::task::spawn_blocking(move || crate::ffmpeg_tags::Tags::of(&program, &file, &a)).await.ok().flatten()
    } else {
        None
    };
    let args = |on_card, moov_last| match (&clean, plain(on_card, moov_last)) {
        (Some(clean), a) => clean.instead(a),
        (None, a) => a,
    };
    let copy_data = data && holds;
    let mut on_card = probe.card.contains(&v.encoder);
    let mut r = input.ffmpeg(&probe.program, args(on_card, preview || copy_data)).await;
    // A video the card cannot read (a codec or a format it lacks): again as before, on the processor.
    if on_card && r.as_ref().is_err_and(|e| !input.filled(e)) && !input.cancelled() {
        log!("ffmpeg on the card failed ({}), again on the processor", r.as_ref().unwrap_err());
        on_card = false;
        r = input.ffmpeg(&probe.program, args(false, preview || copy_data)).await;
    }
    r?;
    let mut kept = (CameraPreview::None, if data && !holds { DataTracks::NotHeld } else { DataTracks::Nothing });
    if preview {
        kept.0 = match crate::audio_job::preview(&input.file, output, put.preview).await {
            Ok(true) => CameraPreview::Copied,
            Err(e) if input.filled(&e) => return Err(e),
            not => {
                log!("ffmpeg: the camera's preview not copied ({not:?}): the video made again without it");
                input.ffmpeg(&probe.program, args(on_card, copy_data)).await?;
                CameraPreview::Lost
            }
        };
    }
    if copy_data {
        kept.1 = match crate::audio_job::data_tracks(input, output, put.data).await {
            Ok(copied) => copied,
            Err(e) if input.cancelled() || input.filled(&e) => return Err(e),
            // The new file may be cut off: made again as before, without the preview either.
            Err(e) => {
                log!("ffmpeg: the camera's data tracks not copied ({e}): the video made again without them");
                input.ffmpeg(&probe.program, args(on_card, false)).await?;
                if kept.0 == CameraPreview::Copied {
                    kept.0 = CameraPreview::Lost;
                }
                DataTracks::NotWritten
            }
        };
    }
    if holds {
        crate::audio_job::subtitles_off(crate::ffmpeg::CONTAINERS[v.container].muxer, tags.1, output).await;
    }
    if holds && v.meta {
        crate::audio_job::tags(&probe.program, input, output, tags.0, v.encoder != "copy").await?;
    }
    Ok(kept)
}
