//! The tags FFmpeg writes into a video whose frames it encodes again: those of the original, of the whole
//! file, of each track and of each chapter, but the pictures written among them as a text, which would show
//! the video as it was (R21.1, ETIUGU). FFmpeg cannot be told to leave out a tag whose name has a "=" in it
//! (`-metadata name=`): it gets all of them from a text of this computer, a second input, in place of the
//! original's. Without the interface.

use std::path::{Path, PathBuf};

/// The tags of a video without the pictures, in a temporary file, private and removed with this.
pub(crate) struct Tags {
    file: PathBuf,
    /// The tracks of the new file, each with its own tags.
    streams: usize,
}

impl Drop for Tags {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

impl Tags {
    /// For the new file FFmpeg (`program`) makes of `original` with `args` (`ffmpeg::args`). `None` when there
    /// is no picture among the tags: they go as always. Also when they cannot be read, told by the log.
    pub(crate) fn of(program: &Path, original: &Path, args: &[String]) -> Option<Tags> {
        let (text, streams, gone) = read(program, original, args).inspect_err(|e| log!("ffmpeg: the tags of {original:?} not looked at for pictures: {e}")).ok().and_then(|text| without_pictures(&text))?;
        log!("ffmpeg: not kept in a converted video, they hold a picture: {gone:?}");
        let file = crate::ffmpeg_files::temp("in", "tags.ffmeta").inspect_err(|e| log!("ffmpeg: no file for the tags: {e}")).ok()?;
        let tags = Tags { file, streams };
        std::fs::write(&tags.file, text).inspect_err(|e| log!("ffmpeg: the tags not written: {e}")).ok()?;
        Some(tags)
    }

    /// `args` with these tags in place of the original's.
    pub(crate) fn instead(&self, mut args: Vec<String>) -> Vec<String> {
        let (Some(input), Some(map)) = (args.iter().position(|a| a == "-i"), args.iter().position(|a| a == "-map_metadata")) else { return args };
        let tracks = (0..self.streams).flat_map(|n| [format!("-map_metadata:s:{n}"), format!("1:s:{n}")]);
        let maps = ["-map_metadata", "1"].map(String::from).into_iter().chain(tracks).chain(["-map_chapters", "1"].map(String::from));
        args.splice(map..map + 2, maps);
        let [only, files, i, file] = crate::ffmpeg::input(&self.file.to_string_lossy());
        args.splice(input + 2..input + 2, [only, files, "-f".into(), "ffmetadata".into(), i, file]);
        args
    }
}

/// The tags of `original` in FFmpeg's `ffmetadata` format, of the tracks `args` takes, in their order.
fn read(program: &Path, original: &Path, args: &[String]) -> std::io::Result<Vec<u8>> {
    let mut c = crate::ffmpeg::command(program);
    // Nothing of the tracks themselves: "-t 0" after the input would cut the chapters too.
    c.args(["-hide_banner", "-v", "error", "-t", "0"]).args(crate::ffmpeg::input(&original.to_string_lossy()));
    c.args(args.windows(2).filter(|a| a[0] == "-map").flatten());
    let out = c.args(["-c", "copy", "-f", "ffmetadata", "-"]).output()?;
    if out.status.success() { Ok(out.stdout) } else { Err(std::io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_string())) }
}

/// The tags `text` without those that hold a picture (`encode::texts::holds_data`), all the others as they
/// are; how many tracks they are of, and the names of those left out. `None`: none to leave out.
fn without_pictures(text: &[u8]) -> Option<(Vec<u8>, usize, Vec<String>)> {
    let (mut kept, mut streams, mut gone, mut track) = (Vec::with_capacity(text.len()), 0, Vec::new(), false);
    for line in lines(text) {
        if let Some((name, value)) = tag(line) {
            if crate::encode::texts::holds_data(&value) {
                gone.push(String::from_utf8_lossy(&name).into_owned());
                continue;
            }
            // What the original was encoded with: FFmpeg writes its own only where there is none.
            if track && name.eq_ignore_ascii_case(b"encoder") {
                continue;
            }
        } else if line.starts_with(b"[") {
            track = line.starts_with(b"[STREAM]");
            streams += usize::from(track);
        }
        kept.extend_from_slice(line);
    }
    (!gone.is_empty()).then_some((kept, streams, gone))
}

/// The lines of `text`, each with its end: one after a "\" is of the value.
fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut escaped = false;
    text.split_inclusive(move |&b| {
        let end = b == b'\n' && !escaped;
        escaped = b == b'\\' && !escaped;
        end
    })
}

/// The name and the value of a line, without their "\". `None`: not a tag.
fn tag(line: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let (mut name, mut word, mut bytes) = (None, Vec::new(), line.strip_suffix(b"\n").unwrap_or(line).iter());
    while let Some(&b) = bytes.next() {
        match b {
            b'\\' => word.extend(bytes.next()),
            b'=' if name.is_none() => name = Some(std::mem::take(&mut word)),
            _ => word.push(b),
        }
    }
    Some((name?, word))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up: a picture in the tags of the file, of a track and of a chapter, one with a "=" in its name;
    /// a value of two lines, one of which looks like a track, and marks with a "\".
    #[test]
    fn only_the_pictures_left_out() {
        let data = "QUJD".repeat(400);
        let text = |odd: &str, sound: &str, part: &str, encoder: &str| format!(";FFMETADATA1\ntitle=Two\\\n[STREAM]\\\nlines \\=\\;\\#\\\\\n{odd}[STREAM]\nlanguage=ita\n{encoder}[STREAM]\n{sound}[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=500\n{part}title=Part\n");
        let whole = text(&format!("odd\\=name={data}\n"), &format!("sound={data}\n"), &format!("part={data}\n"), "ENCODER=Made-up 1\n");
        let (kept, streams, gone) = without_pictures(whole.as_bytes()).unwrap();
        assert_eq!(String::from_utf8(kept).unwrap(), text("", "", "", ""));
        assert_eq!((streams, gone), (2, ["odd=name", "sound", "part"].map(String::from).to_vec()));
        assert!(without_pictures(text("odd\\=name=short\n", "", "", "ENCODER=Made-up 1\n").as_bytes()).is_none());
    }

    #[test]
    fn a_second_input_in_place_of_the_tags() {
        let tags = Tags { file: "made-up.ffmeta".into(), streams: 2 };
        let args = "-hide_banner -protocol_whitelist file,pipe -i in.mkv -map 0:V:0 -map 0:a? -dn -map_metadata 0 -metadata a=b -f avi out.avi".split(' ').map(String::from).collect();
        let want = "-hide_banner -protocol_whitelist file,pipe -i in.mkv -protocol_whitelist file,pipe -f ffmetadata -i made-up.ffmeta -map 0:V:0 -map 0:a? -dn -map_metadata 1 -map_metadata:s:0 1:s:0 -map_metadata:s:1 1:s:1 -map_chapters 1 -metadata a=b -f avi out.avi";
        assert_eq!(tags.instead(args).join(" "), want);
    }
}
