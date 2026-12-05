//! Subtitle files beside a video (#193): `film.srt`, `film.it.srt`, `film.en.forced.ass`, offered
//! as tracks of `film.mkv`; not the `.SRT` a DJI drone writes beside its videos, its telemetry
//! (`gps_track`), told apart by what it holds, so that a real `.srt` beside a DJI video is still
//! offered.

/// The extensions of the subtitle files offered, in any case.
pub(crate) const EXTENSIONS: [&str; 4] = ["srt", "ass", "ssa", "vtt"];

/// Bytes read from the start of a subtitle file to tell telemetry from subtitles: a drone's first
/// frame is some 350 bytes (`gps_track::SRT_HEAD`).
pub(crate) const HEAD: u64 = crate::gps_track::SRT_HEAD;

/// A subtitle file beside the video.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Beside {
    /// Its name in the folder.
    pub name: String,
    /// The language written in its name, between the video's name and the extension (`it` in
    /// `film.it.srt`), if one is.
    pub lang: Option<String>,
    /// `forced` written in its name.
    pub forced: bool,
}

/// Among the `names` of a folder, the subtitle files of the video named `video` ("film.mkv"): the
/// same name with a subtitle extension, or with words between ("film.it.srt"), the case of the
/// letters aside. In the order of their names.
pub(crate) fn beside<'a>(video: &str, names: impl IntoIterator<Item = &'a str>) -> Vec<Beside> {
    let _ = (video, names.into_iter().count());
    Vec::new()
}

/// The start of a subtitle file, `head`, is a drone's telemetry, not subtitles: DJI's lines
/// `FrameCnt: 1, DiffTime: 33ms` and `[latitude: 40.30] [longitude: 18.40]`, or the older
/// `GPS(18.40,40.30,15) ... HOME(...)`.
pub(crate) fn is_telemetry(head: &str) -> bool {
    let _ = head;
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(found: &[Beside]) -> Vec<&str> {
        found.iter().map(|b| b.name.as_str()).collect()
    }

    #[test]
    fn the_same_name_with_a_subtitle_extension() {
        let folder = ["film.mkv", "film.srt", "film.ASS", "film.vtt", "film.ssa", "film.txt", "film.srt.bak", "other.srt", "filmx.srt", "film.jpg"];
        let found = beside("film.mkv", folder);
        assert_eq!(names(&found), ["film.ASS", "film.srt", "film.ssa", "film.vtt"]);
        assert!(found.iter().all(|b| b.lang.is_none() && !b.forced));
    }

    #[test]
    fn words_between_the_name_and_the_extension() {
        let folder = ["Film.MP4", "film.it.srt", "film.eng.forced.srt", "film.English.vtt", "film.pt-BR.srt", "film..srt"];
        let found = beside("Film.MP4", folder);
        assert_eq!(names(&found), ["film..srt", "film.English.vtt", "film.eng.forced.srt", "film.it.srt", "film.pt-BR.srt"]);
        let get = |n: &str| found.iter().find(|b| b.name == n).unwrap();
        assert_eq!(get("film.it.srt").lang.as_deref(), Some("it"));
        assert_eq!(get("film.eng.forced.srt").lang.as_deref(), Some("eng"));
        assert!(get("film.eng.forced.srt").forced && !get("film.it.srt").forced);
        assert_eq!(get("film.pt-BR.srt").lang.as_deref(), Some("pt-BR"));
        // A word that is no language code is no language.
        assert_eq!(get("film.English.vtt").lang, None);
        assert_eq!(get("film..srt").lang, None);
    }

    #[test]
    fn a_video_with_dots_in_its_name() {
        let folder = ["holiday.2024.06.mkv", "holiday.2024.06.srt", "holiday.2024.srt", "holiday.2024.06.it.srt"];
        assert_eq!(names(&beside("holiday.2024.06.mkv", folder)), ["holiday.2024.06.it.srt", "holiday.2024.06.srt"]);
        // A video without an extension has none beside it.
        assert!(beside("film", ["film.srt"]).is_empty());
    }

    #[test]
    fn a_drones_telemetry_is_not_subtitles() {
        let mini = "1\n00:00:00,000 --> 00:00:00,033\n<font size=\"28\">FrameCnt: 1, DiffTime: 33ms\n2024-06-01 10:00:00.000\n[iso: 100] [shutter: 1/1000.0] [fnum: 2.8] [ev: 0] [latitude: 40.300000] [longitude: 18.400000] [rel_alt: 1.200 abs_alt: 3.400] </font>\n";
        assert!(is_telemetry(mini));
        let positions = "1\n00:00:00,000 --> 00:00:01,000\n[latitude: 40.3] [longitude: 18.4]\n";
        assert!(is_telemetry(positions));
        let old = "1\n00:00:01,000 --> 00:00:02,000\nHOME(18.4000,40.3000) 2017.08.05 14:11:51\nGPS(18.4001,40.3001,16) BAROMETER:64.3\nISO:100 Shutter:120 EV: Fnum:F2.2\n";
        assert!(is_telemetry(old));
        let film = "1\n00:00:01,000 --> 00:00:04,000\nThe drone took off at dawn.\n\n2\n00:00:05,000 --> 00:00:07,000\nFrameCnt is what they call it.\n";
        assert!(!is_telemetry(film), "subtitles that only mention a word");
        assert!(!is_telemetry(""));
    }
}
