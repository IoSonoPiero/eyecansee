//! How a file starts in the player, once mpv has loaded it: the rotation of its video track set
//! before any frame, its tracks chosen, its chapters read. Split from `mpv_player.rs` on
//! 2026-12-06.

use std::ffi::c_int;

use crate::mpv::{FORMAT_DOUBLE, FORMAT_FLAG, FORMAT_INT64, Mpv};

/// A chapter of the file: where it starts and its title, when it has one (#374).
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub start: f64,
    pub title: Option<String>,
}

/// The chapters read of a file, from its start: each takes two questions to mpv as it opens, and its
/// mark on the bar at every frame. A long audio book has some hundreds.
pub(crate) const MOST_CHAPTERS: i64 = 1_000;

/// The chapters of the file loaded (mpv's `chapter-list`): an MKV's, an MP4's, an audio book's.
/// `access-references=no` leaves out only the chapters that are other files (ordered chapters).
pub(crate) fn read_chapters(mpv: &Mpv) -> Vec<Chapter> {
    let count = mpv.property::<i64>("chapter-list/count", FORMAT_INT64).unwrap_or(0);
    if count > MOST_CHAPTERS {
        log!("video: {count} chapters, the first {MOST_CHAPTERS} read");
    }
    (0..count.min(MOST_CHAPTERS))
        .filter_map(|i| {
            let start = mpv.property::<f64>(&format!("chapter-list/{i}/time"), FORMAT_DOUBLE)?;
            let title = mpv.string(&format!("chapter-list/{i}/title")).filter(|t| !t.trim().is_empty());
            Some(Chapter { start, title })
        })
        .collect()
}

/// The frames turned by the file's rotation, by a filter. A turn not saved yet (#125) is not
/// mpv's: the window turns the frames it draws (`video::paint_fitted`), at once (#168).
fn turn_frames(mpv: &Mpv) {
    turn_by(mpv, mpv.rotation());
}

fn turn_by(mpv: &Mpv, rotation: i64) {
    let filter = match rotation {
        90 => "transpose=clock",
        180 => "hflip,vflip",
        270 => "transpose=cclock",
        _ => "",
    };
    let _ = if filter.is_empty() { mpv.command(&["vf", "clr", ""]) } else { mpv.command(&["vf", "set", filter]) };
}

/// The file was opened with no track (`track-auto-selection=no`): the rotation of the video
/// track mpv is going to choose is read from the track list and its filter set, and only then
/// mpv chooses the tracks, as it does by itself, audio and subtitles too (Piero, 22/11). The first
/// frame decoded is already turned: set after the tracks, the filter came 0.4-0.5 s late and the
/// first frames lay as the file stores them (#173). Opened with `vid=no` instead, a video without
/// sound did not open at all (mpv: "nothing to play").
pub(crate) fn start_tracks(mpv: &Mpv, seek: Option<[String; 3]>) {
    let ahead = rotation_ahead(mpv);
    if ahead != 0 {
        turn_by(mpv, ahead);
    }
    let _ = mpv.command(&["set", "track-auto-selection", "yes"]);
    // Already "auto", it is set again for mpv to choose now. All in one command: one by one, a
    // short picture that does not decode reached its end, and mpv paused on its last frame, before
    // the sound was chosen (a test that failed under load, 6/12). `no-osd`: no message drawn.
    let tracks = "no-osd set vid no; no-osd set vid auto; no-osd set aid no; no-osd set aid auto; no-osd set sid no; no-osd set sid auto";
    if let Err(e) = mpv.command_list(tracks) {
        log!("video: {e}, the tracks set one by one");
        for track in ["vid", "aid", "sid"] {
            let _ = mpv.command(&["set", track, "no"]);
            let _ = mpv.command(&["set", track, "auto"]);
        }
    }
    // Measured with the system's libmpv 0.41: in case another one chooses nothing this way, the
    // first video and audio tracks (a file never opened silently without a word).
    if mpv.property::<i64>("current-tracks/video/id", FORMAT_INT64).is_none() && mpv.property::<i64>("current-tracks/audio/id", FORMAT_INT64).is_none() {
        let count = mpv.property::<i64>("track-list/count", FORMAT_INT64).unwrap_or(0);
        let first = |kind: &str| (0..count).find(|i| mpv.string(&format!("track-list/{i}/type")).as_deref() == Some(kind)).and_then(|i| mpv.property::<i64>(&format!("track-list/{i}/id"), FORMAT_INT64));
        for (track, kind) in [("vid", "video"), ("aid", "audio")] {
            if let Some(id) = first(kind) {
                log!("video: mpv chose no track, {track} {id} set");
                let _ = mpv.command(&["set", track, &id.to_string()]);
            }
        }
    }
    // Where the video was before Save (#211), before the first frame is decoded.
    if let Some(seek) = seek {
        let _ = mpv.command(&seek.each_ref().map(String::as_str));
    }
    // Another video track chosen (a file with two), turned another way: as before.
    if mpv.rotation() != ahead {
        turn_frames(mpv);
    }
}

/// Whether the file loaded has a video track that is not a cover image (`track-list`, read before
/// any track is chosen; once mpv drops the file the list is empty).
pub(crate) fn video_track(mpv: &Mpv) -> bool {
    let count = mpv.property::<i64>("track-list/count", FORMAT_INT64).unwrap_or(0);
    (0..count).any(|i| mpv.string(&format!("track-list/{i}/type")).as_deref() == Some("video") && mpv.property::<c_int>(&format!("track-list/{i}/image"), FORMAT_FLAG) != Some(1))
}

/// The rotation of the video track mpv chooses by itself: the first one marked default, or else
/// the first one (`track-list`, read before any track is chosen).
fn rotation_ahead(mpv: &Mpv) -> i64 {
    let count = mpv.property::<i64>("track-list/count", FORMAT_INT64).unwrap_or(0);
    let video: Vec<i64> = (0..count).filter(|i| mpv.string(&format!("track-list/{i}/type")).as_deref() == Some("video")).collect();
    let default = video.iter().find(|i| mpv.property::<c_int>(&format!("track-list/{i}/default"), FORMAT_FLAG) == Some(1));
    default.or(video.first()).and_then(|i| mpv.property::<i64>(&format!("track-list/{i}/demux-rotation"), FORMAT_INT64)).unwrap_or(0).rem_euclid(360)
}
