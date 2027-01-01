//! A "video" that is a list of other files inside (audit L30.9). FFmpeg takes a file for what it
//! holds, whatever its name: an HLS playlist, a DASH or an IMF one, or a list to join, opens the files
//! it names, and `ffmpeg::ONLY_FILES` keeps out only the network. Another file of this computer would
//! end in the new one. So such a file is never given to FFmpeg.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// As much of a file as FFmpeg looks at to tell what it is.
const LOOKED_AT: u64 = 1 << 20;

/// `Err` with the words of a file that cannot be read, for one that is a list of others. One that does
/// not open is left to FFmpeg, which says why.
pub(crate) fn refused(file: &Path) -> Result<(), String> {
    match std::fs::File::open(file).and_then(|mut f| is_one(&mut f)) {
        Ok(true) => {
            log!("ffmpeg: {file:?} is a list of other files: not opened");
            Err(crate::fault::said(crate::fault::JOB_UNREADABLE, ""))
        }
        _ => Ok(()),
    }
}

/// Whether `f` is a list of other files, also behind an ID3 tag, which FFmpeg passes over.
fn is_one(f: &mut (impl Read + Seek)) -> std::io::Result<bool> {
    let mut head = Vec::new();
    f.by_ref().take(LOOKED_AT).read_to_end(&mut head)?;
    if let [b'I', b'D', b'3', _, _, flags, size @ ..] = &head[..]
        && let Some(size) = size.get(..4)
    {
        // Seven bits in each byte; ten more bytes at the end when the flags say so.
        let tag = size.iter().fold(0, |n, b| n << 7 | u64::from(b & 0x7F));
        f.seek(SeekFrom::Start(10 + tag + if flags & 0x10 != 0 { 10 } else { 0 }))?;
        head.clear();
        f.take(LOOKED_AT).read_to_end(&mut head)?;
    }
    Ok(names_files(&head))
}

/// Whether a file that begins with `head` names others to open: HLS, the list of FFmpeg's `concat`,
/// or the XML of DASH and IMF, which may have anything before its name but no zero byte.
fn names_files(head: &[u8]) -> bool {
    let text = head.split(|b| *b == 0).next().unwrap_or_default().to_ascii_lowercase();
    let holds = |name: &[u8]| crate::binary::find(&text, name).is_some();
    head.starts_with(b"#EXTM3U") || head.starts_with(b"ffconcat version") || holds(b"<mpd") || holds(b"<compositionplaylist")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Audit L30.9: lists that name a made-up file, and the beginnings of videos and sounds, made up too.
    #[test]
    fn a_list_of_files_is_told_from_a_video() {
        let late = format!("<?xml version=\"1.0\"?><!--{}--><mpd xmlns=\"urn:mpeg:dash:schema:mpd:2011\">", " made up".repeat(1000));
        let lists: [&[u8]; 5] = [
            b"#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\n/made-up/other.mp4\n",
            b"ffconcat version 1.0\nfile other.mp4\n",
            b"<?xml version=\"1.0\"?>\n<MPD profiles=\"made-up\">",
            b"<?xml version=\"1.0\"?>\n<CompositionPlaylist xmlns=\"made-up\">",
            late.as_bytes(),
        ];
        let tagged = |after: &[u8], footer: bool| [b"ID3\x04\0", &[if footer { 0x10 } else { 0 }, 0, 0, 1, 2][..], &[b' '; 130], &[0; 10][..if footer { 10 } else { 0 }], after].concat();
        for list in lists {
            assert!(names_files(list), "{}", String::from_utf8_lossy(&list[..40.min(list.len())]));
            for footer in [false, true] {
                assert!(is_one(&mut Cursor::new(tagged(list, footer))).unwrap(), "behind an ID3 tag, footer {footer}");
            }
        }
        let videos: [&[u8]; 6] = [
            b"\0\0\0\x18ftypisom\0\0\0\0isom<MPD #EXTM3U",
            b"\x1A\x45\xDF\xA3\x01\0\0\0\0\0\0\x1F\x42\x82\x88matroska",
            b"RIFF\x10\0\0\0AVI LIST",
            b"\xFF\xFB\x90\0 a sound, #EXTM3U inside",
            b"a text that says #EXTM3U",
            b"",
        ];
        for video in videos {
            assert!(!names_files(video) && !is_one(&mut Cursor::new(tagged(video, false))).unwrap(), "{video:?}");
        }
    }

    /// Audit L30.9: such a file, whatever its name, is told as one that cannot be read, before FFmpeg
    /// sees it; the copy of one of a phone or a server does not stay.
    #[test]
    fn a_list_of_files_does_not_reach_ffmpeg() {
        let dir = crate::test_folders::Scratch::new("ffmpeg-list");
        std::fs::write(dir.join("clip.mp4"), b"#EXTM3U\n/made-up/other.mp4\n").unwrap();
        let here = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let there = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            // An extension of its own: its copy is known among those of the other tests.
            there.write("clip.listcopy", b"ffconcat version 1.0\nfile other.mp4\n".to_vec()).await.unwrap();
            for (op, name) in [(here.clone(), "clip.mp4"), (crate::source::Store::Dal(there), "clip.listcopy")] {
                let got = crate::ffmpeg_files::Input::fetch(&op, name, (&here, ""), &Default::default()).await.map(|_| ());
                assert_eq!(got, Err(crate::fault::job_failed(name, &crate::fault::said(crate::fault::JOB_UNREADABLE, ""))));
            }
        });
        let copy = format!("{}-in-{}-", crate::test_copy::NAME, std::process::id());
        let left: Vec<_> = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with(&copy) && n.ends_with(".listcopy")).collect();
        assert_eq!(left, Vec::<String>::new(), "the copy left");
        // A video turned goes through its own way.
        let turned = crate::video_turn::write(Path::new("no-such-program"), &dir.join("clip.mp4"), (&dir.join("new.mkv"), "new.mkv"), 1, &Default::default(), |_| {});
        assert_eq!(turned, Err(crate::fault::said(crate::fault::JOB_UNREADABLE, "")));
    }

    /// `cargo test playlist_live -- --ignored --nocapture`: whether the `ffmpeg` of `PATH` follows a list
    /// named as a video, two clips made here and an HLS list with the whole path of one: the reason for
    /// `refused`, which the program asks first.
    #[test]
    #[ignore = "needs FFmpeg"]
    fn playlist_live() {
        let dir = crate::test_folders::Scratch::new("ffmpeg-list-live");
        let (clip, list, new) = (dir.join("a.mp4"), dir.join("c.mp4"), dir.join("new.mkv"));
        let ffmpeg = |args: &[&str], to: &Path| super::super::command(Path::new("ffmpeg")).args(["-v", "error", "-y"]).args(args).arg(to).output().unwrap();
        assert!(ffmpeg(&["-f", "lavfi", "-i", "color=c=blue:s=64x32:r=25:d=1", "-c:v", "mpeg4"], &clip).status.success());
        std::fs::write(&list, format!("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\n{}\n#EXT-X-ENDLIST\n", clip.display())).unwrap();
        let input = super::super::input(&list.to_string_lossy());
        let args: Vec<&str> = input.iter().map(String::as_str).chain(["-c", "copy"]).collect();
        let r = ffmpeg(&args, &new);
        println!("{:?}: followed {}\n{}", super::super::system_version(), r.status.success(), String::from_utf8_lossy(&r.stderr));
        assert!(refused(&list).is_err() && refused(&clip).is_ok());
    }
}
