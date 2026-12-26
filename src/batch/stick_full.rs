//! Videos and audio files converted onto a USB stick with this computer's disk full (SPAZIO, 25/12):
//! each is made on this computer first, and once its disk fills up it is made again, one time, on the
//! stick itself. Through `run`, as Convert… does it; what FFmpeg does is in `FAKE`, and the names and the
//! contents are made up. The same for the audio jobs: `audio_job`. With a real FFmpeg:
//! `ffmpeg_with_this_computer_full_live`.

use std::path::PathBuf;

use super::*;
use crate::audit_family_1::{guard, own_folder_with_ffmpeg};
use crate::ffmpeg::Quality;

/// Stands for FFmpeg: it says its version, has no encoder that works, writes in `runs`, next to the
/// input, the file it is given to write, and copies the input there. This computer's disk is full for a
/// name that begins with "fills-up" (`through_pc::new_file_for`); the stick too for one with "both-full".
const FAKE: &str = r#"prev=
for a; do [ "$prev" = -i ] && input=$a; prev=$a; last=$a; done
if [ $# -le 5 ]; then echo 'ffmpeg version 9.0 made-up' >&2; exit 1; fi
[ "$last" = - ] && exit 1
echo "$last" >> "${input%/*}/runs"
case "$input,$last" in
*both-full*,*/stick/*) echo cut > "$last"; echo 'Error writing trailer: No space left on device' >&2; exit 1 ;;
esac
LC_ALL=C cp "$input" "$last""#;

const SIZE: usize = 1 << 20;

/// Where FFmpeg wrote, one for each time it ran: on this computer, or on the stick.
const HERE: bool = false;
const STICK: bool = true;

/// What became of one file.
struct Done {
    saved: Vec<String>,
    failed: Vec<(&'static str, String)>,
    runs: Vec<bool>,
    /// The files on the stick, with their sizes.
    left: Vec<(String, u64)>,
    /// The bar, in thousandths.
    part: u32,
}

/// The made-up file `name` after `job`, into a folder taken for a USB stick. Nothing it wrote stays on
/// this computer, however it ended.
fn onto_the_stick(what: &str, name: &str, job: Job) -> Done {
    crate::ffmpeg::start_probe(|| {});
    crate::test_wait::Wait::new().until("FFmpeg looked at", || crate::ffmpeg::probed().is_some());
    let dir = guard().join(what);
    let stick = dir.join("stick");
    std::fs::create_dir_all(&stick).unwrap();
    std::fs::write(dir.join(name), vec![7; SIZE]).unwrap();
    crate::stick::pretend::plug(&stick);
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let to = Dest { op: op.clone(), dir: "stick/".into(), create: false, home: false };
    let p = Arc::new(Progress::default());
    tokio::runtime::Runtime::new().unwrap().block_on(run(&op, vec![name.into()], to, job, p.clone()));
    let runs: Vec<PathBuf> = std::fs::read_to_string(dir.join("runs")).unwrap().lines().map(PathBuf::from).collect();
    assert_eq!(crate::transfer::staged_here(), 0, "{what}: left on this computer");
    assert!(runs.iter().all(|f| f.symlink_metadata().is_err()), "{what}: left under the name it was written with: {runs:?}");
    Done {
        saved: p.saved.lock().unwrap().clone(),
        failed: p.failed.lock().unwrap().clone(),
        runs: runs.iter().map(|f| f.starts_with(&stick)).collect(),
        left: std::fs::read_dir(&stick).unwrap().flatten().map(|f| (f.file_name().to_string_lossy().into_owned(), f.metadata().unwrap().len())).collect(),
        part: p.part.load(Ordering::Relaxed),
    }
}

/// Made again on the stick once, with no error, whole, the bar to its end.
fn made_on_the_stick(done: &Done, new: &str) {
    assert_eq!((&done.saved[..], &done.failed[..]), (&[format!("stick/{new}")][..], &[][..]));
    assert_eq!(done.runs, [HERE, STICK], "{new}");
    assert_eq!((&done.left[..], done.part), (&[(new.to_string(), SIZE as u64)][..], 1000));
}

/// The disk said full, with the name of the original, and nothing on the stick.
fn said_full(done: &Done, name: &str, runs: &[bool]) {
    assert_eq!((&done.saved[..], &done.failed[..]), (&[][..], &[("batch-failed", format!("{name}: fault-no-space-brief\u{1}"))][..]));
    assert_eq!((&done.runs[..], &done.left[..]), (runs, &[][..]), "{name}");
}

/// Without the metadata: what is put in after FFmpeg has tests of its own (`batch::tests`).
fn video() -> Job {
    Job { video: Some(crate::ffmpeg::Video { container: 0, encoder: "mpeg4", quality: Quality::Medium, audio: true, meta: false }), ..Default::default() }
}

fn sound(format: usize) -> Job {
    Job { sound: Some(crate::audio_convert::Sound { format, quality: Quality::Medium }), ..Default::default() }
}

#[test]
fn a_video_with_this_computer_full() {
    if own_folder_with_ffmpeg("batch::stick_full::a_video_with_this_computer_full", FAKE) {
        return;
    }
    made_on_the_stick(&onto_the_stick("room", "fills-up.mp4", video()), "fills-up.mp4");
    let name = "fills-up both-full.mp4";
    said_full(&onto_the_stick("no-room", name, video()), name, &[HERE, STICK]);
}

/// An MP3, which can hold a cover, and a WAV, which cannot. On a full stick an MP3 is tried there
/// once more, without the cover, as on any other disk.
#[test]
fn an_audio_file_with_this_computer_full() {
    if own_folder_with_ffmpeg("batch::stick_full::an_audio_file_with_this_computer_full", FAKE) {
        return;
    }
    for (format, new, tries) in [(0, "fills-up.mp3", &[HERE, STICK, STICK][..]), (4, "fills-up.wav", &[HERE, STICK])] {
        made_on_the_stick(&onto_the_stick(&format!("room-{format}"), "fills-up.flac", sound(format)), new);
        let name = "fills-up both-full.flac";
        said_full(&onto_the_stick(&format!("no-room-{format}"), name, sound(format)), name, tries);
    }
}
