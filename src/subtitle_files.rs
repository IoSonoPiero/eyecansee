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
    let Some((stem, _)) = video.rsplit_once('.') else { return Vec::new() };
    let mut found: Vec<Beside> = names.into_iter().filter_map(|name| of(stem, name)).collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The small form of `c`, the final sigma as any other.
fn small(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase().map(|c| if c == 'ς' { 'σ' } else { c })
}

/// What comes in `name` after `start`, the case of the letters aside. Letter by letter: the small form
/// of some takes other bytes, and a length measured on it cut `name` inside a letter, a panic
/// (audit 0.80.0, N30.1).
fn after<'a>(name: &'a str, start: &str) -> Option<&'a str> {
    let mut left = name.chars();
    let mut start = start.chars().flat_map(small).peekable();
    while start.peek().is_some() {
        if !small(left.next()?).all(|c| start.next() == Some(c)) {
            return None;
        }
    }
    Some(left.as_str())
}

/// `name` as a subtitle file of the video whose name without its extension is `stem`, if it is one.
fn of(stem: &str, name: &str) -> Option<Beside> {
    let (rest, ext) = name.rsplit_once('.')?;
    if !EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)) {
        return None;
    }
    let words = match after(rest, stem)? {
        "" => "",
        words => words.strip_prefix('.')?,
    };
    let parts: Vec<&str> = words.split('.').collect();
    let lang = parts.iter().find(|p| is_code(p)).map(|p| p.to_string());
    let forced = parts.iter().any(|p| p.eq_ignore_ascii_case("forced"));
    Some(Beside { name: name.to_string(), lang, forced })
}

/// A word of a file's name that reads as a language code: two or three letters, a region after
/// a hyphen or an underscore ("it", "eng", "pt-BR"); not "sdh", "cc" and the like.
fn is_code(word: &str) -> bool {
    let base = word.split(['-', '_']).next().unwrap_or_default();
    (2..=3).contains(&base.len()) && base.chars().all(|c| c.is_ascii_alphabetic()) && !["sdh", "cc", "hi"].contains(&base.to_ascii_lowercase().as_str())
}

/// The start of a subtitle file, `head`, is a drone's telemetry, not subtitles: DJI's lines
/// `FrameCnt: 1, DiffTime: 33ms` and `[latitude: 12.30] [longitude: 67.80]`, or the older
/// `GPS(67.80,12.30,15) ... HOME(...)`.
pub(crate) fn is_telemetry(head: &str) -> bool {
    head.contains("FrameCnt:") || (head.contains("[latitude") && head.contains("[longitude")) || (head.contains("HOME(") && head.contains("GPS("))
}

/// The largest subtitle file copied from a phone or a server for the player (#193): a film's are
/// some 100 KB.
pub(crate) const COPIED_MAX: u64 = 10 << 20;

/// The subtitle files `files` beside a video on a phone or a server (`Store` paths, with what
/// their names say), copied into temporary files the player opens (`mpv_tracks::add_beside`), in
/// their order: not those larger than `max` nor a drone's telemetry; one that cannot be read is
/// left out, in the log.
pub(crate) async fn copies(op: &crate::source::Store, files: Vec<(String, Beside)>, max: u64) -> Vec<(std::path::PathBuf, Beside)> {
    let mut copies = Vec::new();
    for (path, beside) in files {
        let bytes = match op.size(&path).await {
            Ok(size) if size > max => {
                log!("video: subtitles {:?} left out, {size} bytes", beside.name);
                continue;
            }
            Ok(_) => op.read(&path).await,
            Err(e) => Err(e),
        };
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(e) => {
                log!("video: subtitles {:?} not read: {e:?}", beside.name);
                continue;
            }
        };
        let head = &bytes[..bytes.len().min(HEAD as usize)];
        if is_telemetry(&String::from_utf8_lossy(head)) {
            log!("video: {:?} is a drone's telemetry, not subtitles", beside.name);
            continue;
        }
        // The prefix and the extension of the video copies: one left by a crash goes at the next
        // start (`temp_file::remove_old_copies`).
        let written = crate::temp_file::create(&crate::video_read::temp_prefix(), "tmp").and_then(|(tmp, mut f)| std::io::Write::write_all(&mut f, &bytes).map(|()| tmp));
        match written {
            Ok(tmp) => copies.push((tmp, beside)),
            Err(e) => log!("video: subtitles {:?} not copied: {e}", beside.name),
        }
    }
    copies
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

    /// Audit 0.80.0, N30.1: a letter whose small form takes other bytes than itself (the capital ẞ,
    /// the signs of kelvin and ohm, the Turkish İ), between the video's name and the extension or in
    /// the name itself: opening the video cut the name inside a letter and closed the program.
    #[test]
    fn letters_whose_small_form_has_another_length() {
        for (video, file) in [
            ("film.mkv", "film.ẞ.srt"),
            ("film.mkv", "film.\u{212A}.srt"),
            ("film.mkv", "film.\u{2126}.srt"),
            ("Düğün.mkv", "Düğün.İNGİLİZCE.srt"),
            ("a.mkv", "a.İİİ.srt"),
            ("STRAẞE.mkv", "straße.srt"),
            ("ΔΡΟΜΟΣ.mkv", "δρομος.srt"),
        ] {
            assert_eq!(names(&beside(video, [file])), [file], "{video}");
        }
        assert_eq!(beside("İzmir.mkv", ["İzmir.it.forced.srt"]), [Beside { name: "İzmir.it.forced.srt".into(), lang: Some("it".into()), forced: true }]);
        // The name of the video is not cut inside a letter either: "i" is not "İ" without its dot.
        assert!(beside("i.mkv", ["İ.srt", "İ.it.srt"]).is_empty());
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
        // Made-up positions, in the open sea.
        let mini = "1\n00:00:00,000 --> 00:00:00,033\n<font size=\"28\">FrameCnt: 1, DiffTime: 33ms\n2024-06-01 10:00:00.000\n[iso: 100] [shutter: 1/1000.0] [fnum: 2.8] [ev: 0] [latitude: 12.300000] [longitude: 67.800000] [rel_alt: 1.200 abs_alt: 3.400] </font>\n";
        assert!(is_telemetry(mini));
        let positions = "1\n00:00:00,000 --> 00:00:01,000\n[latitude: 12.3] [longitude: 67.8]\n";
        assert!(is_telemetry(positions));
        let old = "1\n00:00:01,000 --> 00:00:02,000\nHOME(67.8000,12.3000) 2017.08.05 14:11:51\nGPS(67.8001,12.3001,16) BAROMETER:64.3\nISO:100 Shutter:120 EV: Fnum:F2.2\n";
        assert!(is_telemetry(old));
        let film = "1\n00:00:01,000 --> 00:00:04,000\nThe drone took off at dawn.\n\n2\n00:00:05,000 --> 00:00:07,000\nFrameCnt is what they call it.\n";
        assert!(!is_telemetry(film), "subtitles that only mention a word");
        assert!(!is_telemetry(""));
    }

    #[test]
    fn copies_of_the_files_of_a_phone_or_a_server() {
        let dir = std::env::temp_dir().join(format!("eyecansee-193-copies-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("DCIM")).unwrap();
        let film = "1\n00:00:01,000 --> 00:00:04,000\nHello\n";
        std::fs::write(dir.join("DCIM/film.srt"), film).unwrap();
        std::fs::write(dir.join("DCIM/film.it.srt"), "1\n00:00:00,000 --> 00:00:00,033\nFrameCnt: 1, DiffTime: 33ms\n").unwrap();
        std::fs::write(dir.join("DCIM/film.en.srt"), "x".repeat(2000)).unwrap();
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let beside = |name: &str| (format!("DCIM/{name}"), Beside { name: name.into(), lang: None, forced: false });
        let files = vec![beside("film.srt"), beside("film.it.srt"), beside("film.en.srt"), beside("gone.srt")];
        let rt = tokio::runtime::Runtime::new().unwrap();
        let got = rt.block_on(copies(&op, files, 1000));
        let names: Vec<&str> = got.iter().map(|(_, b)| b.name.as_str()).collect();
        assert_eq!(names, ["film.srt"], "the telemetry, the file too large and the one gone left out");
        let (tmp, _) = &got[0];
        assert_eq!(std::fs::read_to_string(tmp).unwrap(), film);
        let name = tmp.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(&crate::video_read::temp_prefix()) && name.ends_with(".tmp"), "removed at the next start if left: {name}");
        for (tmp, _) in got {
            let _ = std::fs::remove_file(tmp);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
