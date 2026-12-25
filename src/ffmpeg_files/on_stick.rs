//! A video converted into a folder of a USB stick: how long the bar stands still, and whether
//! Cancel answers.

use super::*;
use std::time::{Duration, Instant};

/// A folder with the made-up video `v.mp4` (`BIG` bytes) and `stick/`, taken for a USB stick; the
/// store on it; and what is in `stick/`.
fn folder(what: &str) -> (PathBuf, Store, impl Fn() -> Vec<String> + Clone + Send + Sync + 'static) {
    let dir = std::env::temp_dir().join(format!("eyecansee-convsyn-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("stick")).unwrap();
    std::fs::write(dir.join("v.mp4"), vec![7u8; BIG]).unwrap();
    // As OpenDAL makes its root: on Windows "\\?\C:\…", which does not start with "C:\…".
    let stick = dir.canonicalize().unwrap().join("stick");
    crate::stick::pretend::plug(&stick);
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let names = move || std::fs::read_dir(&stick).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    (dir, op, names)
}

/// 40 MB: Cancel at the first wait (8 MB) comes long before the last piece is read.
const BIG: usize = 40 << 20;

/// CONVSYN (25/12): FFmpeg's work done, a video for a USB stick was all in the memory of the
/// computer, and was written there in one wait at the end: the bar said 100% for as long as it took
/// (35 s for 300 MB) and Cancel did nothing. It goes there in pieces as one pasted (`stick::Steps`):
/// at the first of them the bar has room left, the folder has only the hidden file, and Cancel
/// leaves nothing there nor on this computer. Not cancelled, it has its name, whole.
#[test]
fn a_new_video_reaches_the_stick_in_pieces_and_cancel_stops_it() {
    let (dir, op, names) = folder("video");
    let real = dir.canonicalize().unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let convert = |cancelled: bool| {
        let p = Arc::new(Progress::default());
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (s, at, n) = (seen.clone(), p.clone(), names.clone());
        crate::stick::pretend::at_waits(&real, move || {
            s.lock().unwrap().push((at.part.load(Ordering::Relaxed), n()));
            at.cancel.store(cancelled, Ordering::Relaxed);
        });
        let (r, temp) = rt.block_on(async {
            let input = Input::fetch(&op, "v.mp4", (&op, "stick/"), &p).await.unwrap();
            let mut output = Output::free(&op, "stick/", "new.mp4", "v.mp4", input.aside).await.unwrap();
            // FFmpeg's work, which fills its part of the bar.
            std::fs::copy(&input.file, &output.file).unwrap();
            input.phases.set(0, 1.0);
            let temp = output.file.clone();
            (send(&op, std::slice::from_mut(&mut output), &input.phases, Ok::<(), String>(()), |e| e).await, temp)
        });
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        assert!(!temp.exists(), "left: {temp:?}");
        (r, seen, names(), p.part.load(Ordering::Relaxed))
    };
    let (stopped, whole) = (convert(true), convert(false));
    let same = std::fs::read(dir.join("stick/new.mp4")).is_ok_and(|b| b == vec![7u8; BIG]);
    std::fs::remove_dir_all(&dir).unwrap();
    let (r, seen, left, _) = stopped;
    assert!(!seen.is_empty(), "written in one go: {r:?}, {left:?}");
    assert!((500..1000).contains(&seen[0].0), "the bar at the first piece: {}", seen[0].0);
    assert!(seen[0].1.len() == 1 && crate::trash::is_paste(&seen[0].1[0]), "there at the first piece: {:?}", seen[0].1);
    assert!(r.is_err() && left.is_empty(), "stopped: {r:?}, left {left:?}");
    let (r, seen, left, part) = whole;
    assert_eq!((r, left, part, same), (Ok(()), vec!["new.mp4".to_string()], 1000, true));
    assert_eq!(seen.len(), BIG >> 23, "a wait every 8 MB");
}

/// The tracks of a video saved each in a file of its own, on a USB stick: Cancel as the second goes
/// there takes the first back too, as elsewhere on this computer.
#[test]
fn cancel_at_the_second_of_two_files_leaves_neither() {
    let (dir, op, names) = folder("two");
    let p = Arc::new(Progress::default());
    let (at, n) = (p.clone(), names.clone());
    crate::stick::pretend::at_waits(&dir.canonicalize().unwrap(), move || {
        if n().iter().any(|n| n == "a.m4a") {
            at.cancel.store(true, Ordering::Relaxed);
        }
    });
    let r = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let input = Input::fetch(&op, "v.mp4", (&op, "stick/"), &p).await.unwrap();
        let mut two = Output::free_all(&op, "stick/", &["a.m4a".to_string(), "b.m4a".into()], input.aside).await.unwrap();
        for o in &two {
            std::fs::copy(&input.file, &o.file).unwrap();
        }
        send(&op, &mut two, &input.phases, Ok::<(), String>(()), |e| e).await
    });
    let (cancelled, left) = (p.cancel.load(Ordering::Relaxed), names());
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(cancelled, "the second never seen on its way");
    assert!(r.is_err() && left.is_empty(), "{r:?}, left {left:?}");
}

/// Where nothing goes through this computer: a disk that is no stick, and a stick when this computer
/// has no room for the video (an original as large as all that is free, its bytes never written).
/// There the new file is made hidden in its folder, as before, and gets its name without an error.
#[cfg(unix)]
#[test]
fn elsewhere_and_without_room_as_before() {
    let (dir, op, names) = folder("room");
    std::fs::create_dir_all(dir.join("disk")).unwrap();
    let huge = std::fs::File::create(dir.join("huge.mp4")).unwrap();
    huge.set_len(crate::transfer::free_space(&dir).unwrap()).unwrap();
    drop(huge);
    let made = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut made = Vec::new();
        for (from, dest) in [("v.mp4", "disk/"), ("huge.mp4", "stick/"), ("v.mp4", "stick/")] {
            let input = Input::fetch(&op, from, (&op, dest), &Arc::new(Progress::default())).await.unwrap();
            let mut output = Output::free(&op, dest, "new.mp4", from, input.aside).await.unwrap();
            let there = output.file.starts_with(dir.canonicalize().unwrap().join(dest));
            std::fs::write(&output.file, b"the new video").unwrap();
            let r = send(&op, std::slice::from_mut(&mut output), &input.phases, Ok::<(), String>(()), |e| e).await;
            made.push((input.aside, input.phases.count, there, r, output.to.clone()));
        }
        made
    });
    let (left, whole) = (names().len(), std::fs::read(dir.join("disk/new.mp4")).unwrap() == b"the new video");
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(made[0], (false, 1, true, Ok(()), "disk/new.mp4".into()), "another disk");
    assert_eq!(made[1], (false, 1, true, Ok(()), "stick/new.mp4".into()), "a stick, no room");
    assert_eq!(made[2], (true, 2, false, Ok(()), "stick/new (2).mp4".into()), "a stick");
    assert!(whole && left == 2, "{left} on the stick");
}

/// FFmpeg failed, or nothing sent: no file on the stick, none on this computer.
#[test]
fn an_error_leaves_nothing_on_the_stick_nor_here() {
    let (dir, op, names) = folder("error");
    let (failed, temps) = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let input = Input::fetch(&op, "v.mp4", (&op, "stick/"), &Arc::new(Progress::default())).await.unwrap();
        let mut output = Output::free(&op, "stick/", "a.mp4", "v.mp4", input.aside).await.unwrap();
        std::fs::write(&output.file, b"half").unwrap();
        let r = send(&op, std::slice::from_mut(&mut output), &input.phases, Err("ffmpeg failed".to_string()), |e| e).await;
        let never = Output::free(&op, "stick/", "b.mp4", "v.mp4", input.aside).await.unwrap();
        (r, [output.file.clone(), never.file.clone()])
    });
    let left = names();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(failed, Err("ffmpeg failed".into()));
    assert!(left.is_empty() && temps.iter().all(|t| !t.exists()), "left {left:?}, {temps:?}");
}

/// SPAZIO, 25/12: a video converted, one copied into another container and a sound made MP3, onto a
/// stick, with a real FFmpeg and this computer's disk full (`through_pc::new_file_for`): each is made on the
/// stick itself, with no error.
#[cfg(target_os = "linux")]
#[ignore = "needs FFmpeg"]
#[test]
fn ffmpeg_with_this_computer_full_live() {
    use crate::batch::{Dest, Job, run};
    crate::ffmpeg::start_probe(|| {});
    crate::ffmpeg::start_copy_probe(|| {});
    while crate::ffmpeg::probed().is_none() || crate::ffmpeg::copy_probed().is_none() {
        std::thread::sleep(Duration::from_millis(100));
    }
    let (dir, op, names) = folder("full");
    let made = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=25:duration=2", "-f", "lavfi", "-i", "sine=duration=2", "-c:v", "mpeg4", "-c:a", "aac", "fills-up.mp4", "-map", "1:a", "fills-up.wav"]).status();
    assert!(made.unwrap().success());
    let quality = crate::ffmpeg::Quality::Medium;
    let video = |container, encoder| Job { video: Some(crate::ffmpeg::Video { container, encoder, quality, audio: true, meta: true }), ..Default::default() };
    let sound = Job { sound: Some(crate::audio_convert::Sound { format: 0, quality }), ..Default::default() };
    let mut got = Vec::new();
    for (name, job) in [("fills-up.mp4", video(0, "mpeg4")), ("fills-up.mp4", video(1, "copy")), ("fills-up.wav", sound)] {
        let p = Arc::new(Progress::default());
        let to = Dest { op: op.clone(), dir: "stick/".into(), create: false, home: false };
        tokio::runtime::Runtime::new().unwrap().block_on(run(&op, vec![name.into()], to, job, p.clone()));
        let (saved, failed) = (p.saved.lock().unwrap().clone(), p.failed.lock().unwrap().clone());
        let whole = saved.iter().all(|f| {
            let read = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(dir.join("stick").join(f.trim_start_matches("stick/"))).args(["-f", "null", "-"]).output().unwrap();
            read.status.success() && read.stderr.is_empty()
        });
        println!("saved {saved:?}, whole: {whole}, failed {failed:?}");
        got.push((saved.len(), whole, failed.len()));
    }
    let mut left = names();
    left.sort();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(got, [(1, true, 0); 3]);
    assert_eq!(left, ["fills-up.mkv", "fills-up.mp3", "fills-up.mp4"]);
}

/// By hand, in a folder of a real stick (`EYECANSEE_STICK`): a made-up video of 300 MB copied into
/// another container and made again, a picture of 90 MB converted and Save as… of 100 MB, each once whole and once
/// stopped 5 s after its start. The longest the bar stood still, and how long the stop took.
/// Everything made is removed at the end. On Windows too, a folder of a removable disk (`E:\test`): there
/// nothing goes through this computer (`stick::on_stick`), and what is measured is how it does without.
#[ignore = "needs FFmpeg and a USB stick"]
#[test]
fn save_live_convert_on_a_stick() {
    use crate::batch::{Dest, Job, run};
    use crate::save_stop::{Stop, write_free};
    let Some(stick) = std::env::var_os("EYECANSEE_STICK").map(PathBuf::from) else { return };
    crate::ffmpeg::start_probe(|| {});
    crate::ffmpeg::start_copy_probe(|| {});
    while crate::ffmpeg::probed().is_none() || crate::ffmpeg::copy_probed().is_none() {
        std::thread::sleep(Duration::from_millis(100));
    }
    let program = crate::ffmpeg::probed().unwrap().program.clone();
    let from = std::env::temp_dir().join(format!("eyecansee-convsyn-live-{}", std::process::id()));
    let to = stick.join(format!("eyecansee-convsyn-live-to-{}", std::process::id()));
    std::fs::create_dir_all(&from).unwrap();
    std::fs::create_dir_all(&to).unwrap();
    let r = crate::ffmpeg::command(&program)
        .args(["-hide_banner", "-nostdin", "-y", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=25,noise=alls=100:allf=t", "-c:v", "mpeg4", "-q:v", "1", "-fs", "300M"])
        .arg(from.join("v.mp4"))
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let mut x = 88172645463325252u64;
    let random: Vec<u8> = (0..100 << 17).flat_map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x.to_le_bytes() }).collect();
    image::RgbImage::from_raw(6000, 5000, random[..90_000_000].to_vec()).unwrap().save(from.join("p.bmp")).unwrap();
    let store = |d: &Path| Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&d.to_string_lossy())).unwrap());
    let (op, out) = (store(&from), store(&to));
    let left = || std::fs::read_dir(&to).unwrap().flatten().map(|e| format!("{} ({} MB)", e.file_name().to_string_lossy(), e.metadata().map_or(0, |m| m.len() >> 20))).collect::<Vec<_>>();
    let clear = || std::fs::read_dir(&to).unwrap().flatten().for_each(|e| std::fs::remove_file(e.path()).unwrap());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let stop_at = Duration::from_secs(5);
    let video = crate::ffmpeg::Video { container: 1, encoder: "copy", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
    let mp4 = crate::ffmpeg::Video { container: 0, ..video.clone() };
    let again = crate::ffmpeg::Video { container: 1, encoder: "mpeg4", quality: crate::ffmpeg::Quality::High, audio: true, meta: true };
    let tiff = Job { format: Some(crate::encode::Format::Tiff), ..Default::default() };
    for (what, path, job) in [("video to the second container", "v.mp4", Job { video: Some(video), ..Default::default() }), ("video to MP4", "v.mp4", Job { video: Some(mp4), ..Default::default() }), ("video made again", "v.mp4", Job { video: Some(again), ..Default::default() }), ("picture", "p.bmp", tiff)] {
        for cancelled in [false, true] {
            let p = Arc::new(Progress::default());
            let start = Instant::now();
            let (mut seen, mut since, mut longest, mut stopped) = (0, start, (Duration::ZERO, 0), None);
            let work = rt.spawn({
                let (op, dest, job, p) = (op.clone(), Dest { op: out.clone(), dir: String::new(), create: false, home: false }, job.clone(), p.clone());
                async move { run(&op, vec![path.into()], dest, job, p).await }
            });
            while !work.is_finished() {
                let now = p.part.load(Ordering::Relaxed);
                if now != seen {
                    (seen, since) = (now, Instant::now());
                }
                longest = longest.max((since.elapsed(), seen));
                if cancelled && stopped.is_none() && start.elapsed() > stop_at {
                    p.cancel.store(true, Ordering::Relaxed);
                    stopped = Some(Instant::now());
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            rt.block_on(work).unwrap();
            println!("{what}: {:.1?} in all, still for {:.1?} at {} of 1000, ended {:.1?} after Cancel; left {:?}, failed {:?}", start.elapsed(), longest.0, longest.1, stopped.map(|s| s.elapsed()), left(), p.failed.lock().unwrap());
            clear();
        }
    }
    for cancelled in [false, true] {
        let (stop, start) = (Stop::default(), Instant::now());
        let r = rt.block_on(async {
            let raise = async {
                if cancelled {
                    tokio::time::sleep(stop_at).await;
                    stop.raise();
                }
                Instant::now()
            };
            let (r, stopped) = tokio::join!(write_free(&out, "saved.bin", random.clone(), &stop), raise);
            (r, stopped.elapsed())
        });
        println!("save as: {:.1?} in all, stopped: {cancelled}, ended {:.1?} after; {:?}; left {:?}", start.elapsed(), r.1, r.0, left());
        clear();
    }
    let _ = std::fs::remove_dir_all(&from);
    let _ = std::fs::remove_dir_all(&to);
}
