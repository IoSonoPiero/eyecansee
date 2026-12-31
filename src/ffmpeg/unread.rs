//! What FFmpeg says of an original it could not read to its end, ending with 0 all the same: whether
//! the file is damaged, and converted as far as it goes, or its disk no longer gives it (VIDTRO, VIDMOT).

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// A new file cut short: the one that counts more is the last here, whichever is said first.
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Cut {
    /// Something in the original is damaged and FFmpeg went on past it: only an original that would be
    /// replaced counts it (`run_over`, D454).
    Flawed,
    /// The original is damaged.
    Damaged,
    /// For this reason, that a damaged file gives as well as a disk that went.
    Unsure(String),
    /// The original can no longer be read.
    Unread,
}

/// The reasons of a damaged file: a size in it that is more than the memory there is, and an Ogg that goes on
/// with another kind of track (seen on files made for the test, never with a read that fails).
const DAMAGED: [&str; 2] = ["Cannot allocate memory", "Not yet implemented in FFmpeg, patches welcome"];

/// The reasons of a disk, a share or a device that no longer gives the file. Any other is looked into
/// (`damaged`): "Invalid data found when processing input", of a damaged file and of an AAC whose disk has a
/// sector that cannot be read, or "Invalid argument", which Windows gives for a stick pulled out and FFmpeg
/// for two Ogg files joined.
const UNREAD: [&str; 16] = [
    "Input/output error",
    "No such device",
    "No such device or address",
    "Transport endpoint is not connected",
    "Host is down",
    "Stale file handle",
    "Connection reset by peer",
    "Connection timed out",
    "Software caused connection abort",
    "No route to host",
    "Network is unreachable",
    "Network is down",
    "Remote I/O error",
    "No medium found",
    "No data available",
    "Structure needs cleaning",
];

/// What the reader of Matroska and WebM says of a damaged file and goes on, maybe with less of it: in 922 of
/// the 983 files damaged for the test whose copy came out shorter, in none of the 82 sound ones (4.4, 9.0
/// and 9.1, 2026-12-28). Not "Unknown-sized element ... inside parent with finite size": a sound file of
/// GStreamer may give it.
const FLAWED: [&str; 9] = [
    "invalid as first byte of an EBML number",
    "indicated by an EBML number's first byte",
    "exceeds containing master element",
    "File ended prematurely",
    "Invalid track number",
    "Duplicate element",
    "for which no syntax for parsing is available",
    "Error parsing frame sizes",
    "EBML header parsing failed",
];

/// The reasons that an FFmpeg before 6.1 gives with the name of the file, of a damaged one it went on with.
const FLAWED_BEFORE: [&str; 3] = ["Invalid data found when processing input", "Invalid argument", "Cannot allocate memory"];

/// Whether a line of FFmpeg says that it could not go on reading `input` (a stick or a share gone, a
/// sector that cannot be read): it ends with 0 all the same, the new file cut there. In the words of
/// 6.1 and later, then of 6.0. Those before name the file, as they do in warnings and of a damaged file
/// they go on with: only the reasons of `UNREAD` say it there, those of `FLAWED_BEFORE` that it went on
/// (4.4 and 5.1 tried in containers on 2026-12-27); of an MP4 or a MOV 4.4 never gives one of `UNREAD`:
/// there it stays unseen. A line of `FLAWED` says that it went on too.
pub(super) fn cut_short(line: &str, input: &str) -> Option<Cut> {
    cut_short_on(line, input, cfg!(windows))
}

/// `cut_short`, on `windows` or not: there "Invalid argument" is also what a stick pulled out gives
/// (audit V30.2), and the original decides.
fn cut_short_on(line: &str, input: &str, windows: bool) -> Option<Cut> {
    // Inside a line that begins with "[" too: after "[in#0/avi @ 0x5] ", or after a warning written without
    // its end of line ("[aac @ 0x5] Clipped noise gain (197 -> 155)Error during demuxing: ...", 9.1). A
    // title with the same words is in a line that begins with spaces.
    let after = |words: &str| if line.starts_with('[') { line.rsplit_once(words).map(|(_, why)| why) } else { line.strip_prefix(words) };
    match after(&format!("{input}: ")).filter(|_| !input.is_empty()) {
        Some(why) if UNREAD.contains(&why) => return Some(Cut::Unread),
        Some(why) if windows && why == "Invalid argument" => return Some(Cut::Unsure(why.to_string())),
        Some(why) if FLAWED_BEFORE.contains(&why) => return Some(Cut::Flawed),
        _ => {}
    }
    let before_6_1 = || after("Error demuxing input file ")?.split_once(": ").map(|(_, why)| why);
    let Some(why) = after("Error during demuxing: ").or_else(before_6_1) else {
        // "[matroska,webm @ 0x5] ", "[in#0/matroska,webm @ 0x5] " or "[in#0 @ 0x5] ", by the version.
        let matroska = line.starts_with('[') && (line.contains("matroska,webm @ ") || line.contains("[in#0 @ "));
        return (matroska && FLAWED.iter().any(|words| line.contains(words))).then_some(Cut::Flawed);
    };
    match why {
        why if DAMAGED.contains(&why) => Some(Cut::Damaged),
        why if UNREAD.contains(&why) => Some(Cut::Unread),
        why => Some(Cut::Unsure(why.to_string())),
    }
}

/// Whether the new file of the FFmpeg `program` with `args`, cut short for `cut`, is good: that of a damaged
/// original, converted as far as it goes, as 0.79.0 did.
pub(super) fn keeps(program: &Path, args: &[String], cut: &Cut, cancel: &AtomicBool) -> bool {
    match cut {
        Cut::Flawed | Cut::Damaged => true,
        Cut::Unsure(_) => damaged(program, args, cut, cancel),
        Cut::Unread => false,
    }
}

/// Whether what stopped the FFmpeg `program` with `args` (`cut`) is in the original itself: all of it can be
/// read again, and FFmpeg reading it again, without converting it, stops for the same reason. One that
/// goes on to the end now had its disk away for a moment (D453). `cancel` stops both: not damaged.
fn damaged(program: &Path, args: &[String], cut: &Cut, cancel: &AtomicBool) -> bool {
    let input = args.iter().position(|a| a == "-i").map_or(0, |i| i + 1);
    if !args.get(input).is_some_and(|file| reads_whole(Path::new(file), cancel)) {
        return false;
    }
    // Opened as it was, with the same tracks: those left out are skipped, and may hide the damage.
    let maps = args.windows(2).filter(|a| a[0] == "-map").flatten();
    let again: Vec<String> = args[..=input].iter().chain(maps).cloned().chain(["-c", "copy", "-f", "null", "-"].map(String::from)).collect();
    let r = super::ran(program, &again, |_| {}, cancel);
    log!("ffmpeg: read again without converting: {r:?}");
    r.is_ok_and(|r| r.as_ref() == Some(cut))
}

/// Whether `input` can be read again to its end, from its disk, not from what the system keeps in memory of it, and the disk still there after it.
/// `cancel` stops it: not read.
fn reads_whole(input: &Path, cancel: &AtomicBool) -> bool {
    crate::crypt::forget_cached(input);
    let read = File::open(input).and_then(|mut file| {
        let size = file.metadata()?.len();
        to_its_end(&mut file, size, cancel)
    });
    log!("ffmpeg: {input:?} read again to its end: {read:?}");
    read.unwrap_or(false) && !crate::stick::lost(input, None)
}

/// Whether `file` gives all of its `size` bytes before its end, and `cancel` did not stop it.
fn to_its_end(file: &mut impl Read, size: u64, cancel: &AtomicBool) -> std::io::Result<bool> {
    let (mut piece, mut done) = (vec![0; 1 << 20], 0);
    while !cancel.load(Ordering::Relaxed) {
        match file.read(&mut piece) {
            Ok(0) => return Ok(done >= size),
            Ok(n) => done += n as u64,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::super::{ran, run, run_and, run_over};
    use super::*;

    const DAMAGE: &str = "[in#0/avi @ 0x5] Error during demuxing: Cannot allocate memory";
    const INVALID_DATA: &str = "[in#0/aac @ 0x5] Error during demuxing: Invalid data found when processing input";
    const GONE: &str = "[in#0/avi @ 0x5] Error during demuxing: Input/output error";
    /// As Windows 11 said it of a stick pulled out (FFmpeg 9.1), and as a damaged file may.
    const UNSURE: &str = "[in#0/mov,mp4,m4a,3gp,3g2,mj2 @ 0x5] Error during demuxing: Invalid argument";

    /// VIDTRO: the lines of an FFmpeg that could not read its input to the end, as they were written on
    /// Windows 11 with the stick pulled out (9.1) and on Linux with a read that fails (9.0, 4.4); not
    /// those of a file cut or damaged, nor the same words in a title. That of 6.0 from its sources.
    /// VIDMOT: a reason that says neither is told apart.
    #[test]
    fn an_input_not_read_to_its_end_is_told() {
        let said = |line: &str| cut_short(line, "/made-up/clip.mkv");
        for line in [
            "[in#0/matroska,webm @ 0x558d916b7240] Error during demuxing: Input/output error",
            "[in#0/matroska,webm @ 0x558d916b7240] Error during demuxing: No such device",
            "Error demuxing input file 0: Input/output error",
            "/made-up/clip.mkv: Input/output error",
        ] {
            assert_eq!(said(line), Some(Cut::Unread), "{line}");
        }
        for line in [
            "[in#0/mov,mp4,m4a,3gp,3g2,mj2 @ 000002baf0ddab40] Error during demuxing: Invalid argument",
            "[in#0/avi @ 0x5622ffc41880] Error during demuxing: A made-up reason",
            "Error demuxing input file 0: Invalid argument",
            "[in#0/avi @ 0x5622ffc41880] Error during demuxing: Invalid data found when processing input",
            "Error demuxing input file 0: Invalid data found when processing input",
        ] {
            assert!(matches!(said(line), Some(Cut::Unsure(why)) if line.ends_with(&why)), "{line}");
        }
        for line in [
            "[in#0/avi @ 0x5622ffc41880] Error during demuxing: Cannot allocate memory",
            "[in#0/ogg @ 0x5622ffc41880] Error during demuxing: Not yet implemented in FFmpeg, patches welcome",
            "Error demuxing input file 0: Cannot allocate memory",
        ] {
            assert_eq!(said(line), Some(Cut::Damaged), "{line}");
        }
        for line in [
            "/made-up/clip.mkv: corrupt input packet in stream 0",
            "[in#0/matroska,webm @ 0x558d916b7540] Read error",
            "[mov,mp4,m4a,3gp,3g2,mj2 @ 0x55707d79d200] stream 1, offset 0x566a1: partial file",
            "[aist#0:1/aac @ 0x557d5d235e40] [dec:aac @ 0x557d5d29d840] Error submitting packet to decoder: Invalid data found when processing input",
            "    title           : Error during demuxing: Input/output error",
            "",
        ] {
            assert_eq!(said(line), None, "{line}");
        }
        assert_eq!(cut_short("/made-up/clip.mkv: Input/output error", ""), None, "no input");
        let unsure = || Cut::Unsure("made up".into());
        assert!(Cut::Unread > unsure() && unsure() > Cut::Damaged && Cut::Damaged > Cut::Flawed && Some(Cut::Flawed) > None, "the one that counts more");
    }

    /// D454: the lines of the reader of Matroska on damaged files, as 9.1, 9.0 and 4.4 write them, and the
    /// reasons before 6.1; not what it says of a sound file, nor the same words in a title.
    #[test]
    fn a_damage_ffmpeg_went_past_is_told() {
        let said = |line: &str| cut_short(line, "/made-up/clip.mkv");
        for line in [
            "0x00 at pos 5 (0x5) invalid as first byte of an EBML number",
            "Length 5 indicated by an EBML number's first byte 0x08 at pos 5 (0x5) exceeds max length 4.",
            "Element at 0x5 ending at 0x55 exceeds containing master element ending at 0x50",
            "File ended prematurely at pos. 5 (0x5)",
            "Invalid track number 5",
            "Duplicate element",
            "Found unknown-length element with ID 0x5 at pos. 0x5 for which no syntax for parsing is available.",
            "Error parsing frame sizes",
            "EBML header parsing failed",
        ] {
            for from in ["[matroska,webm @ 0x5]", "[in#0/matroska,webm @ 000002baf0ddab40]", "[in#0 @ 0x5]"] {
                assert_eq!(said(&format!("{from} {line}")), Some(Cut::Flawed), "{from} {line}");
            }
            for from in ["    title           :", "    title           : [matroska,webm @ 0x5]", "[mp3 @ 0x5]", "[out#0/matroska @ 0x5]"] {
                assert_eq!(said(&format!("{from} {line}")), None, "{from} {line}");
            }
        }
        // On Windows "Invalid argument" is also a disk gone (audit V30.2), and is looked at again.
        for (why, windows) in FLAWED_BEFORE.into_iter().flat_map(|why| [(why, false), (why, true)]) {
            let cut = if windows && why == "Invalid argument" { Cut::Unsure(why.into()) } else { Cut::Flawed };
            assert_eq!(cut_short_on(&format!("/made-up/clip.mkv: {why}"), "/made-up/clip.mkv", windows), Some(cut), "{why}, Windows {windows}");
        }
        for line in [
            "Unknown-sized element at 0xff inside parent with finite size",
            "Found unknown-length element 0x5 other than a cluster at 0x5. Spec-incompliant, but parsing will nevertheless be attempted.",
            "The tags at index 5 refer to a non-existent track 5.",
            "Could not find codec parameters for stream 0 (Audio: vorbis): unspecified number of channels",
        ] {
            assert_eq!(said(&format!("[in#0/matroska,webm @ 0x5] {line}")), None, "{line}");
        }
    }

    /// D454: a damage FFmpeg went past is refused where the new file takes the place of the original, and
    /// converted as before anywhere else.
    #[test]
    fn a_damage_ffmpeg_went_past_counts_only_over_the_original() {
        let dir = folder("cut-flawed");
        let clip = dir.join("clip.mp4");
        for line in ["[matroska,webm @ 0x5] File ended prematurely".to_string(), format!("{}: Invalid data found when processing input", clip.display())] {
            let (program, args) = made_up(&clip, &line, "nothing wrong");
            let go = AtomicBool::new(false);
            assert_eq!(run(&program, &args, |_| {}, &go), Ok(()), "{line}");
            assert_eq!(run_over(&program, &args, |_| {}, &go), Err(crate::fault::said(crate::fault::JOB_UNREADABLE, "")), "{line}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// VIDMOT: a reason written right after a warning without its end of line, as 9.1 did ("Cannot allocate
    /// memory" there), counts as on a line of its own; the same words in a title or another tag do not.
    #[test]
    fn a_reason_after_a_warning_is_told() {
        let warned = |reason: &str| cut_short(&format!("[aac @ 0x5622ffc41880] Clipped noise gain (197 -> 155){reason}"), "/made-up/clip.mkv");
        for reason in ["Error during demuxing: Input/output error", "Error demuxing input file 0: Input/output error", "/made-up/clip.mkv: Input/output error"] {
            assert_eq!(warned(reason), Some(Cut::Unread), "{reason}");
        }
        assert_eq!(warned("Error during demuxing: Cannot allocate memory"), Some(Cut::Damaged));
        let invalid = "Invalid data found when processing input";
        assert_eq!(warned(&format!("Error during demuxing: {invalid}")), Some(Cut::Unsure(invalid.into())));
        assert_eq!(warned(&format!("/made-up/clip.mkv: {invalid}")), Some(Cut::Flawed));
        assert_eq!(warned("[matroska,webm @ 0x5622ffc41880] File ended prematurely"), Some(Cut::Flawed));
        for tag in [
            "    title           : [aac @ 0x5622ffc41880] Error during demuxing: Input/output error",
            "    comment         : /made-up/clip.mkv: Input/output error",
        ] {
            assert_eq!(cut_short(tag, "/made-up/clip.mkv"), None, "{tag}");
        }
        assert_eq!(cut_short("[aac @ 0x5622ffc41880] A made-up warning: Input/output error", ""), None, "no input");
    }

    /// This program run again as an FFmpeg that ends with 0 (`made_up`), on Windows too, where there is no
    /// `sh`: it says the first argument after "--", and the second one when it only reads its input again.
    /// Without `-i`, among all the tests, it does nothing.
    #[test]
    fn a_made_up_ffmpeg() {
        let args: Vec<String> = std::env::args().collect();
        if args.iter().any(|a| a == "-i") {
            let said = args.iter().position(|a| a == "--").unwrap() + 1;
            let again = args.ends_with(&["-map", "0:V:0", "-c", "copy", "-f", "null", "-"].map(String::from));
            eprintln!("{}", args[said + again as usize]);
        }
    }

    /// The program and the arguments of an FFmpeg that says `line` of `input`, then `again` when it reads it
    /// again, and ends with 0.
    fn made_up(input: &Path, line: &str, again: &str) -> (std::path::PathBuf, Vec<String>) {
        let args = ["ffmpeg::unread::tests::a_made_up_ffmpeg", "--exact", "--nocapture", "--", line, again, "-i", &input.to_string_lossy(), "-map", "0:V:0", "-c:v", "made-up", "new.mkv"].map(String::from);
        (std::env::current_exe().unwrap(), args.to_vec())
    }

    /// A folder of this test with a made-up video in it, "clip.mp4".
    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("clip.mp4"), b"a made-up video").unwrap();
        dir
    }

    /// VIDMOT: FFmpeg ends with 0, the new file cut short. A damaged file is converted, one that can no
    /// longer be read is not. For any other reason the original decides: read again to its end it is
    /// damaged; not there any more, not readable, or on a disk that went while the system still
    /// had it in memory, it is refused. Always refused where the new file takes its place, damaged too.
    /// D453: a disk that went and came back gives it all, and FFmpeg no longer stops, or no longer for
    /// the same reason: refused.
    #[test]
    fn an_original_cut_short_is_read_again_when_in_doubt() {
        let dir = folder("cut-short");
        let (clip, missing) = (dir.join("clip.mp4"), dir.join("missing.mp4"));
        let on_disk = dir.join("disk").join("clip.mp4");
        std::fs::create_dir(dir.join("disk")).unwrap();
        crate::stick::pretend::pull(&dir.join("disk"));
        std::fs::remove_file(dir.join("disk")).unwrap();
        std::fs::create_dir(dir.join("disk")).unwrap();
        std::fs::write(&on_disk, b"a made-up video").unwrap();
        let said = |input: &Path, line: &str, again: &str| {
            let (program, args) = made_up(input, line, again);
            run(&program, &args, |_| {}, &AtomicBool::new(false))
        };
        let over = ["nothing wrong", DAMAGE, UNSURE, GONE].map(|line| {
            let (program, args) = made_up(&clip, line, line);
            run_over(&program, &args, |_| {}, &AtomicBool::new(false))
        });
        let back = ["nothing wrong", GONE, DAMAGE, "[in#0/avi @ 0x5] Error during demuxing: A made-up reason"].map(|again| said(&clip, UNSURE, again));
        // A folder opens on Linux and gives an error when it is read; on Windows it does not open.
        let got = [(&clip, "nothing wrong"), (&missing, DAMAGE), (&clip, GONE), (&clip, UNSURE), (&clip, INVALID_DATA), (&missing, UNSURE), (&missing, INVALID_DATA), (&dir, UNSURE), (&on_disk, UNSURE)].map(|(input, line)| said(input, line, line));
        std::fs::remove_dir_all(&dir).unwrap();
        let refused = Err(crate::fault::said(crate::fault::JOB_UNREADABLE, ""));
        assert_eq!(got[..5], [Ok(()), Ok(()), refused.clone(), Ok(()), Ok(())]);
        assert!(got[5..].iter().all(|r| *r == refused), "{got:?}");
        assert_eq!(over, [Ok(()), refused.clone(), refused.clone(), refused.clone()], "in the place of the original");
        assert_eq!(back, [refused.clone(), refused.clone(), refused.clone(), refused], "not stopped again as it was");
    }

    /// VIDMOT: Cancel while the original is read again stops the reading at the next piece, and FFmpeg as it
    /// reads it, and the job as cancelled, not as a file that cannot be read.
    #[test]
    fn cancel_stops_the_reading_again() {
        struct Endless<'a>(&'a AtomicBool, u32);
        impl Read for Endless<'_> {
            fn read(&mut self, piece: &mut [u8]) -> std::io::Result<usize> {
                self.1 += 1;
                assert!(self.1 < 3, "read on after Cancel");
                self.0.store(self.1 == 2, Ordering::Relaxed);
                Ok(piece.len())
            }
        }
        let cancel = AtomicBool::new(false);
        assert!(!to_its_end(&mut Endless(&cancel, 0), 0, &cancel).unwrap());
        let dir = folder("cut-cancel");
        let clip = dir.join("clip.mp4");
        let (program, args) = made_up(&clip, UNSURE, UNSURE);
        let cancelled = |then: &dyn Fn(&AtomicBool) -> bool| {
            let cancel = AtomicBool::new(false);
            run_and(&program, &args, |_| {}, &cancel, |_| {
                cancel.store(true, Ordering::Relaxed);
                then(&cancel)
            })
        };
        let reading = cancelled(&|cancel| reads_whole(&clip, cancel));
        let ffmpeg = cancelled(&|cancel| {
            assert_eq!(ran(&program, &args, |_| {}, cancel), Err("cancelled".to_string()));
            true
        });
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(reading, Err("cancelled".to_string()));
        assert_eq!(ffmpeg, Err("cancelled".to_string()));
    }

    /// `cargo test damaged_files_live -- --ignored --nocapture`: every file of the folder `EYECANSEE_DAMAGED`,
    /// damaged or not, converted and copied by the `ffmpeg` of `PATH`: whatever ends with 0, as 0.79.0
    /// asked, is kept, as long as it was before `keeps` looked into it. One conversion only: FFmpeg does not
    /// always decode the same frames out of damaged data, and two may differ in length by themselves.
    #[test]
    #[ignore = "needs FFmpeg and a folder of damaged files: EYECANSEE_DAMAGED"]
    fn damaged_files_live() {
        use crate::ffmpeg::{CONTAINERS, Quality, Video, args};
        let (ffmpeg, out) = (Path::new("ffmpeg"), folder("damaged-live"));
        let new = out.join("new.mkv").to_string_lossy().into_owned();
        let container = CONTAINERS.iter().position(|c| c.muxer == "matroska").unwrap();
        let size = || std::fs::metadata(&new).map_or(0, |m| m.len());
        let (go, mut reasons, mut wrong) = (AtomicBool::new(false), std::collections::BTreeMap::<String, u32>::new(), Vec::new());
        for file in std::fs::read_dir(std::env::var("EYECANSEE_DAMAGED").unwrap()).unwrap().flatten().map(|e| e.path()) {
            let input = file.to_string_lossy();
            let video = |encoder| {
                let v = Video { container, encoder, quality: Quality::Medium, audio: true, meta: true };
                args(&v, crate::batch::Size::Same, false, Default::default(), false, (&input, &new), &["aac".into()], (&[], &Default::default()))
            };
            let sound = crate::audio_convert::Sound { format: 3, quality: Quality::Medium };
            let flac = crate::audio_convert::args(sound, (&input, &new), true);
            for a in [video("mpeg4"), video("copy"), flac] {
                let mut cut_short = None;
                let r = run_and(ffmpeg, &a, |_| {}, &go, |cut| {
                    let before = size();
                    let kept = keeps(ffmpeg, &a, cut, &go);
                    cut_short = Some((format!("{cut:?}"), before, size()));
                    kept
                });
                if let Some((said, before, after)) = &cut_short
                    && (r.is_err() || before != after)
                {
                    wrong.push(format!("{input}: {said}, {before} bytes, then {after}, {r:?}"));
                }
                let said = cut_short.map_or(if r.is_ok() { "whole" } else { "not converted" }.to_string(), |(said, ..)| said);
                *reasons.entry(said).or_default() += 1;
            }
        }
        std::fs::remove_dir_all(&out).unwrap();
        println!("{reasons:#?}");
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert!(reasons.keys().any(|said| !["whole", "not converted"].contains(&said.as_str())), "no file cut short in the folder");
    }

    /// A file that gives less than it holds, without an error, or an error half way, is not read whole.
    #[test]
    fn less_than_the_whole_file_is_not_whole() {
        struct Fails;
        impl Read for Fails {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("made-up error"))
            }
        }
        let go = AtomicBool::new(false);
        assert!(to_its_end(&mut &b"made up"[..], 7, &go).unwrap());
        assert!(!to_its_end(&mut &b"made up"[..], 8, &go).unwrap());
        assert!(to_its_end(&mut b"made up".chain(Fails), 7, &go).is_err());
    }
}
