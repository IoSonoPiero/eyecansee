//! The details of a video: its tags and tracks, and what the files beside it say of the place. Split from
//! `video_read.rs` on 2027-01-02.

use tokio::runtime::Handle;

use super::{said, video_input};
use crate::decode;
use crate::source::{Error, File, Store, parent};

/// The size of the video `path`. On an FTP server without SIZE the one that the listing of its folder gives, as for the
/// viewer (VIDFTP); not of a link, where that is the length of the path it holds.
pub(crate) async fn video_size(op: &Store, path: &str) -> Result<u64, Error> {
    let refused = match op.size(path).await {
        Err(e) if e.0 == "error-detail" => e,
        size => return size,
    };
    let Store::Ftp(server) = op else { return Err(refused) };
    let listing = server.list(&parent(path)).await?;
    let listed = listing.files.into_iter().find(|f| f.path == path && !server.is_known_link(path));
    listed.map(|f| f.size).ok_or(refused)
}

/// The metadata panel for a video: container tags and tracks (`mpv::info`), the file not read whole.
pub(crate) async fn video_meta(op: &Store, path: &str) -> Result<Option<crate::meta::Meta>, String> {
    let size = video_size(op, path).await.map_err(said)?;
    let input = video_input(Handle::current(), op, path, size);
    let file = op.local_file(path);
    let srt = drone_start(op, path).await;
    tokio::task::spawn_blocking(move || {
        let info = crate::mpv::info(input)?;
        let mut meta = crate::meta::from_video(&info, size);
        // A dashcam's track beside the videos, for the files on this computer.
        if let (Some(file), Some(start)) = (file, crate::meta::video_start(&info)) {
            let end = crate::gps_track::after(start, info.duration.unwrap_or(0.0).ceil());
            crate::meta::add_track(&mut meta, &crate::gps_track::points(&file, start, end));
        }
        if meta.gps.is_none() {
            meta.gps = srt;
        }
        Ok(Some(meta))
    })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

/// What a conversion writes in the new file beyond the tags FFmpeg copies: the date as
/// `date_recorded` too (Matroska has no `creation_time`: FFmpeg turns it into DateUTC, which
/// libmpv does not report), and the position kept beside the video: the dashcam's start point,
/// altitude and speeds (`gps_track`), or the drone's start point (`.SRT`); not when the file
/// carries its own `location` (copied with the other tags). Only the drone's without libmpv.
pub(crate) async fn track_tags(op: &Store, path: &str) -> Vec<(String, String)> {
    let mut tags = Vec::new();
    let mut located = false;
    if let Some(file) = op.local_to_read(path) {
        let found = tokio::task::spawn_blocking(move || {
            let info = crate::mpv::info(crate::mpv::Input::File(file.clone())).ok()?;
            let mut tags = Vec::new();
            if let Some((_, t)) = info.tags.iter().find(|(k, _)| *k == "creation_time") {
                tags.push(("date_recorded".to_string(), crate::meta::first(t).to_string()));
            }
            if info.tags.iter().any(|(k, _)| *k == "location" || *k == "com.apple.quicktime.location.ISO6709") {
                return Some((tags, true));
            }
            let points = crate::meta::video_start(&info)
                .map(|start| crate::gps_track::points(&file, start, crate::gps_track::after(start, info.duration.unwrap_or(0.0).ceil())))
                .unwrap_or_default();
            let Some(&(_, lat, lon, alt)) = points.first() else { return Some((tags, false)) };
            tags.push(("location".to_string(), crate::gps_track::location(lat, lon, Some(alt))));
            if let Some((avg, top)) = crate::gps_track::speeds(&points) {
                tags.push(("speed_average_kmh".into(), format!("{avg:.0}")));
                tags.push(("speed_top_kmh".into(), format!("{top:.0}")));
            }
            Some((tags, true))
        })
        .await
        .ok()
        .flatten();
        if let Some((t, l)) = found {
            (tags, located) = (t, l);
        }
    }
    if !located && let Some((lat, lon)) = drone_start(op, path).await {
        tags.push(("location".into(), crate::gps_track::location(lat, lon, None)));
    }
    tags
}

/// The key under which a video's metadata are kept in the thumbnail cache: the video's own
/// (size and date), plus the files beside it that its metadata come from, the drone's `.SRT`
/// (its size) and the dashcam's `gps.sqlite` (size and date). Without them, a `.SRT` copied after
/// the folder was first opened was never read: the metadata saved before stayed (15/11; with the
/// details under the thumbnails, #139, they are saved as soon as the folder is open). Keys saved
/// before this did not have the files beside: such metadata are read again, once. A RAW photo's
/// key has its sidecar too (`sidecar::key`, #24).
pub(crate) async fn meta_key(op: &Store, file: &File) -> File {
    if !decode::is_played(&file.path) {
        let beside = crate::sidecar::key(op, &file.path).await;
        return if beside.is_empty() { file.clone() } else { File { modified: format!("{}|{beside}", file.modified), ..file.clone() } };
    }
    let mut beside = String::new();
    if let Some((stem, _)) = file.path.rsplit_once('.') {
        for ext in ["SRT", "srt"] {
            if let Some(size) = size_beside(op, &file.path, &format!("{stem}.{ext}")).await {
                beside += &format!(" srt {size}");
                break;
            }
        }
    }
    if let Some(db) = op.local_file(&file.path).and_then(|f| crate::gps_track::db_of(&f))
        && let Ok(m) = std::fs::metadata(&db)
    {
        let secs = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        beside += &format!(" gps {} {secs}", m.len());
    }
    File { modified: format!("{}|{}", file.modified, beside.trim()), ..file.clone() }
}

/// The size of `beside`, a file next to `video`, if it is there. On a phone the last reading of
/// their folder says that it is not: asked for, the whole folder was listed again, twice for each
/// video without a `.SRT`. On an FTP server without SIZE (SRTFTP, as `sidecar::contents`) the size of
/// what is read of its start, no more than `SRT_HEAD`.
async fn size_beside(op: &Store, video: &str, beside: &str) -> Option<u64> {
    if let Store::Mtp(phone) = op
        && phone.known(video)
        && !phone.known(beside)
    {
        return None;
    }
    match op.size(beside).await {
        Err(e) if matches!(op, Store::Ftp(_)) && e.0 == "error-detail" => Some(op.read_range(beside, 0, crate::gps_track::SRT_HEAD).await.ok()?.len() as u64),
        size => size.ok(),
    }
}

/// A drone's position when the video started, from the first frame of the `.SRT` with the same
/// name (`gps_track::srt_start`); any source, only its first 2 KB read.
pub(crate) async fn drone_start(op: &Store, path: &str) -> Option<(f64, f64)> {
    let stem = path.rsplit_once('.')?.0;
    for ext in ["SRT", "srt"] {
        let srt = format!("{stem}.{ext}");
        if let Some(size) = size_beside(op, path, &srt).await {
            let head = op.read_range(&srt, 0, size.min(crate::gps_track::SRT_HEAD)).await.ok()?;
            return crate::gps_track::srt_start(&String::from_utf8_lossy(&head));
        }
    }
    None
}
