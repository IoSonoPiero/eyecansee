//! What mpv reads for a video's thumbnail (`mpv::still` at a tenth), with each size of its read
//! buffer: reads, bytes and time, from a file (as a folder of the network: mpv reads the file
//! itself) and through a `Reader` (as a phone or a server), each read slowed down as on a Wi-Fi.
//! The reads of a file are counted and slowed by a small library put before libc (`read`), whose
//! source is in the comment of `Shim`; without it only the `Reader` is measured. Measured on
//! 9/12/2026 (a film of 3 GB in Matroska without an index, a dashcam's fragmented MP4): the
//! film's still reads 310 MB, a tenth of it, whatever the buffer (mpv reads the clusters up to
//! the time asked); at 14 MB/s that is past the 20 s of `still`.
//! `EYECANSEE_STILL_FILES=<video>[:<video>…] LD_PRELOAD=<libshim.so> cargo test --release still_reads -- --ignored --nocapture --test-threads=1`

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::mpv::{Input, Reader};

/// Milliseconds of every request and bytes a second: a laptop on Wi-Fi, a copy at 14 MB/s.
const DELAY: Duration = Duration::from_millis(3);
const SPEED: u64 = 14_000_000;

/// The wait of a request of `len` bytes.
fn wait(len: u64) -> Duration {
    DELAY + Duration::from_secs_f64(len as f64 / SPEED as f64)
}

/// A file read through `Reader`, counted, each read waiting as a request over the network.
struct Counted {
    file: std::fs::File,
    size: u64,
    reads: AtomicU64,
    bytes: AtomicU64,
}

impl Reader for Counted {
    fn size(&self) -> u64 {
        self.size
    }
    fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        use std::os::unix::fs::FileExt;
        let mut out = vec![0; len as usize];
        let n = self.file.read_at(&mut out, offset).map_err(|e| e.to_string())?;
        out.truncate(n);
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(n as u64, Ordering::Relaxed);
        std::thread::sleep(wait(n as u64));
        Ok(out)
    }
}

/// The library before libc, `shim.c` below, built with `gcc -O2 -shared -fPIC -o libshim.so
/// shim.c -ldl`: `read` on a file whose path holds the text given is counted, then waits
/// `delay_us` and its bytes at `bps`. `shim_set` also zeroes the counts.
/// ```c
/// // Counts (and slows down) read() calls on files whose path holds the text given to shim_set.
/// #define _GNU_SOURCE
/// #include <dlfcn.h>
/// #include <unistd.h>
/// #include <stdio.h>
/// #include <string.h>
/// #include <stdlib.h>
/// #include <stdatomic.h>
/// #include <time.h>
/// static atomic_ullong reads, bytes, delay_us, bps, enabled;
/// static char match_[256];
/// static ssize_t (*real_read)(int, void *, size_t);
/// void shim_set(unsigned long long d, unsigned long long b, unsigned long long on, const char *m) {
///   delay_us = d; bps = b; enabled = on; reads = 0; bytes = 0;
///   strncpy(match_, m, sizeof match_ - 1);
/// }
/// void shim_stats(unsigned long long out[2]) { out[0] = reads; out[1] = bytes; }
/// static int matches(int fd) {
///   char p[64], t[1024];
///   snprintf(p, sizeof p, "/proc/self/fd/%d", fd);
///   ssize_t n = readlink(p, t, sizeof t - 1);
///   if (n <= 0) return 0;
///   t[n] = 0;
///   return match_[0] && strstr(t, match_) != NULL;
/// }
/// ssize_t read(int fd, void *buf, size_t n) {
///   if (!real_read) real_read = dlsym(RTLD_NEXT, "read");
///   ssize_t r = real_read(fd, buf, n);
///   if (enabled && r >= 0 && matches(fd)) {
///     reads++; bytes += r;
///     unsigned long long us = delay_us + (bps ? (unsigned long long)r * 1000000ULL / bps : 0);
///     if (us) { struct timespec ts = { us / 1000000, (us % 1000000) * 1000 }; nanosleep(&ts, NULL); }
///   }
///   return r;
/// }
/// ```
struct Shim {
    set: unsafe extern "C" fn(u64, u64, u64, *const std::ffi::c_char),
    stats: unsafe extern "C" fn(*mut u64),
}

impl Shim {
    fn find() -> Option<Shim> {
        // SAFETY: symbols looked up in the process; their types are those of shim.c.
        unsafe {
            let set = libc::dlsym(libc::RTLD_DEFAULT, c"shim_set".as_ptr());
            let stats = libc::dlsym(libc::RTLD_DEFAULT, c"shim_stats".as_ptr());
            if set.is_null() || stats.is_null() {
                return None;
            }
            type Set = unsafe extern "C" fn(u64, u64, u64, *const std::ffi::c_char);
            type Stats = unsafe extern "C" fn(*mut u64);
            Some(Shim { set: std::mem::transmute::<*mut libc::c_void, Set>(set), stats: std::mem::transmute::<*mut libc::c_void, Stats>(stats) })
        }
    }

    fn start(&self, path: &std::path::Path, slow: bool) {
        self.paced(path, if slow { (DELAY.as_micros() as u64, SPEED) } else { (0, 0) });
    }

    /// Counts the reads of `path`, each waiting `delay` microseconds and its bytes at `bps`.
    fn paced(&self, path: &std::path::Path, (delay, bps): (u64, u64)) {
        let m = std::ffi::CString::new(path.to_string_lossy().as_bytes()).unwrap();
        // SAFETY: a C string alive for the call (the shim copies it).
        unsafe { (self.set)(delay, bps, 1, m.as_ptr()) }
    }

    fn stop(&self) -> (u64, u64) {
        let mut out = [0u64; 2];
        // SAFETY: room for the two counts.
        unsafe {
            (self.stats)(out.as_mut_ptr());
            (self.set)(0, 0, 0, c"".as_ptr());
        }
        (out[0], out[1])
    }
}

fn said(r: &Result<image::RgbaImage, String>) -> String {
    match r {
        Ok(i) => format!("{}x{}", i.width(), i.height()),
        Err(e) => e.clone(),
    }
}

#[test]
#[ignore = "needs libmpv and videos: EYECANSEE_STILL_FILES"]
fn still_reads() {
    let files = std::env::var("EYECANSEE_STILL_FILES").expect("EYECANSEE_STILL_FILES");
    let shim = Shim::find();
    if shim.is_none() {
        println!("no shim (LD_PRELOAD): the reads of a file are not measured");
    }
    // The engine loaded once before the first measure.
    let _ = crate::mpv::still(Input::Stream(Arc::new(Counted { file: std::fs::File::open(file!()).unwrap(), size: 10, reads: AtomicU64::new(0), bytes: AtomicU64::new(0) })), 64);
    println!("| video | buffer | as | reads | MB read | s | result |");
    for path in files.split(':').map(std::path::PathBuf::from) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for buffer in ["4k", "64k", "256k", "1M"] {
            let more = [("stream-buffer-size", buffer)];
            if let Some(shim) = &shim {
                for (how, slow, cache) in [("file", false, "auto"), ("file, 3 ms", true, "auto"), ("file, 3 ms, cache", true, "yes")] {
                    let more = [more[0], ("cache", cache)];
                    shim.start(&path, slow);
                    let t = Instant::now();
                    let r = crate::mpv::still_with(Input::File(path.clone()), 256, &more);
                    let s = t.elapsed().as_secs_f64();
                    let (reads, bytes) = shim.stop();
                    println!("| {name} | {buffer} | {how} | {reads} | {:.2} | {s:.2} | {} |", bytes as f64 / 1e6, said(&r));
                }
            }
            let reader = Arc::new(Counted { file: std::fs::File::open(&path).unwrap(), size: std::fs::metadata(&path).unwrap().len(), reads: AtomicU64::new(0), bytes: AtomicU64::new(0) });
            let t = Instant::now();
            let r = crate::mpv::still_with(Input::Stream(reader.clone()), 256, &more);
            let s = t.elapsed().as_secs_f64();
            let (reads, bytes) = (reader.reads.load(Ordering::Relaxed), reader.bytes.load(Ordering::Relaxed));
            println!("| {name} | {buffer} | Reader, 3 ms | {reads} | {:.2} | {s:.2} | {} |", bytes as f64 / 1e6, said(&r));
        }
    }
}

/// The mean brightness of a frame, 0 to 255: under about 16 the frame is black.
fn brightness(img: &image::RgbaImage) -> f64 {
    let sum: u64 = img.pixels().map(|p| (u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2])) / 3).sum();
    sum as f64 / (img.width() * img.height()).max(1) as f64
}

/// A thumbnail taken near the start of each video, at each point: bytes read, time and
/// brightness, from the file read at `SPEED` (the shim, no wait for each read: a folder of the
/// network) and through a `Reader` (as a server). The frames are saved in `$TMPDIR/points/`.
/// `EYECANSEE_STILL_FILES=<video>[:<video>…] LD_PRELOAD=<libshim.so> cargo test --release start_points -- --ignored --nocapture --test-threads=1`
#[test]
#[ignore = "needs libmpv and videos: EYECANSEE_STILL_FILES"]
fn start_points() {
    let files = std::env::var("EYECANSEE_STILL_FILES").expect("EYECANSEE_STILL_FILES");
    let shim = Shim::find();
    let out = std::env::temp_dir().join("points");
    std::fs::create_dir_all(&out).unwrap();
    let _ = crate::mpv::still(Input::Stream(Arc::new(Counted { file: std::fs::File::open(file!()).unwrap(), size: 10, reads: AtomicU64::new(0), bytes: AtomicU64::new(0) })), 64);
    println!("| video | start | as | reads | MB read | s | brightness | result |");
    for path in files.split(':').map(std::path::PathBuf::from) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for start in ["0%", "0.25%", "0.5%", "1%", "2%", "10%"] {
            let more = [("start", start)];
            let row = |how: &str, reads: u64, bytes: u64, s: f64, r: &Result<image::RgbaImage, String>| {
                let light = r.as_ref().map(|i| format!("{:.1}", brightness(i))).unwrap_or_default();
                println!("| {name} | {start} | {how} | {reads} | {:.2} | {s:.2} | {light} | {} |", bytes as f64 / 1e6, said(r));
            };
            if let Some(shim) = &shim {
                shim.paced(&path, (0, SPEED));
                let t = Instant::now();
                let r = crate::mpv::still_with(Input::File(path.clone()), 256, &more);
                let s = t.elapsed().as_secs_f64();
                let (reads, bytes) = shim.stop();
                row("file at 14 MB/s", reads, bytes, s, &r);
                if let Ok(img) = &r {
                    img.save(out.join(format!("{name}-{start}.png"))).unwrap();
                }
            }
            let reader = Arc::new(Counted { file: std::fs::File::open(&path).unwrap(), size: std::fs::metadata(&path).unwrap().len(), reads: AtomicU64::new(0), bytes: AtomicU64::new(0) });
            let t = Instant::now();
            let r = crate::mpv::still_with(Input::Stream(reader.clone()), 256, &more);
            let s = t.elapsed().as_secs_f64();
            row("Reader, 3 ms", reader.reads.load(Ordering::Relaxed), reader.bytes.load(Ordering::Relaxed), s, &r);
        }
    }
}

/// MB a second of `bytes` in `t`.
fn speed(bytes: u64, t: Duration) -> f64 {
    bytes as f64 / 1e6 / t.as_secs_f64()
}

/// The fake FTP server (`ftp::tests::fake`) as over Wi-Fi: every answer after a round trip of
/// `DELAY`, files sent at `SPEED`. For each video: (1) the copy (`send_chunks`), up to 200 MB;
/// (2) the viewer's reading ahead (`Ahead`), 32 MiB read as mpv's stream asks them (1 MiB);
/// (3) a thumbnail (`mpv::still` through `video_input`), with each read buffer of mpv: bytes
/// sent, RETR, time; (4) the thumbnail as the grid makes it (`video_still`).
/// `EYECANSEE_STILL_FILES=<video>[:<video>…] cargo test --release ftp_speeds -- --ignored --nocapture --test-threads=1`
#[test]
#[ignore = "needs libmpv and videos: EYECANSEE_STILL_FILES"]
fn ftp_speeds() {
    use crate::source::Store;
    let files = std::env::var("EYECANSEE_STILL_FILES").expect("EYECANSEE_STILL_FILES");
    let (target, seen) = crate::ftp::tests::fake::start();
    *seen.pace.lock().unwrap() = Some((DELAY, SPEED));
    let rt = tokio::runtime::Runtime::new().unwrap();
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let counts = || (seen.retrs.swap(0, Ordering::SeqCst), seen.sent.swap(0, std::sync::atomic::Ordering::SeqCst));
    println!("| video | what | RETR | MB sent | s | MB/s | result |");
    for file in files.split(':').map(std::path::PathBuf::from) {
        *seen.disk.lock().unwrap() = file.parent().map(std::path::Path::to_path_buf);
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let (path, size) = (format!("disk/{name}"), std::fs::metadata(&file).unwrap().len());
        counts();
        if size <= 200_000_000 {
            let t = Instant::now();
            let (tx, mut rx) = tokio::sync::mpsc::channel(8);
            let (done, cancel) = (AtomicU64::new(0), std::sync::atomic::AtomicBool::new(false));
            let r = rt.block_on(async {
                let drain = async { while rx.recv().await.is_some() {} };
                let (r, ()) = tokio::join!(op.send_chunks(&path, size, tx, &done, &cancel), drain);
                r
            });
            let (retrs, sent) = counts();
            println!("| {name} | copy | {retrs} | {:.2} | {:.2} | {:.2} | {:?} |", sent as f64 / 1e6, t.elapsed().as_secs_f64(), speed(done.load(Ordering::Relaxed), t.elapsed()), r.map(|_| "ok"));
        }
        let (input, _) = crate::video_read::video_input_copied(rt.handle().clone(), &op, &path, size);
        let Input::Stream(reader) = input else { panic!("not a stream") };
        let t = Instant::now();
        let mut at = 0;
        while at < size.min(32 << 20) {
            at += reader.read(at, 1 << 20).unwrap().len() as u64;
        }
        reader.cancel();
        drop(reader);
        let took = t.elapsed();
        std::thread::sleep(Duration::from_millis(300));
        let (retrs, sent) = counts();
        println!("| {name} | viewer (Ahead) | {retrs} | {:.2} | {:.2} | {:.2} | ok |", sent as f64 / 1e6, took.as_secs_f64(), speed(at, took));
        for buffer in ["4k", "64k", "256k", "1M"] {
            let input = crate::video_read::video_input(rt.handle().clone(), &op, &path, size);
            let t = Instant::now();
            let r = crate::mpv::still_with(input, 256, &[("stream-buffer-size", buffer)]);
            let took = t.elapsed();
            std::thread::sleep(Duration::from_millis(300));
            let (retrs, sent) = counts();
            println!("| {name} | still, buffer {buffer} | {retrs} | {:.2} | {:.2} | {:.2} | {} |", sent as f64 / 1e6, took.as_secs_f64(), speed(sent, took), said(&r));
        }
        // The thumbnail as the grid makes it (`video_still`: at a tenth, then near the start).
        let t = Instant::now();
        let r = rt.block_on(crate::video_read::video_still(&op, &path, size, crate::loader::THUMB_SIDE)).map(|i| i.to_rgba8());
        let took = t.elapsed();
        std::thread::sleep(Duration::from_millis(300));
        let (retrs, sent) = counts();
        println!("| {name} | thumbnail (video_still) | {retrs} | {:.2} | {:.2} | {:.2} | {} |", sent as f64 / 1e6, took.as_secs_f64(), speed(sent, took), said(&r));
        let (input, _) = crate::video_read::video_input_copied(rt.handle().clone(), &op, &path, size);
        let t = Instant::now();
        let r = crate::mpv::still_with(input, 256, &[]);
        let took = t.elapsed();
        std::thread::sleep(Duration::from_millis(300));
        let (retrs, sent) = counts();
        println!("| {name} | still read ahead (Ahead) | {retrs} | {:.2} | {:.2} | {:.2} | {} |", sent as f64 / 1e6, took.as_secs_f64(), speed(sent, took), said(&r));
    }
}


/// A film of a network folder without an index (Matroska without cues, 3 GB) read at `SPEED`
/// through the fake FTP server: its thumbnail's frame at a tenth needs 310 MB, past the 20 s of
/// `mpv::still`, so the thumbnail failed (Piero, 9/12, on Windows from a NAS). It now looks again
/// near the start and gives a frame. Says how long the thumbnail waited in all. A private film,
/// named by `EYECANSEE_FAR_FILM`; skipped without it. With the shim (`Shim`) also from the file.
/// `EYECANSEE_FAR_FILM=<film.mkv> [LD_PRELOAD=<libshim.so>] cargo test --release far_film_thumbnail -- --ignored --nocapture`
#[test]
#[ignore = "needs libmpv and a private film: EYECANSEE_FAR_FILM"]
fn far_film_thumbnail() {
    use crate::source::Store;
    let Some(film) = std::env::var_os("EYECANSEE_FAR_FILM").map(std::path::PathBuf::from).filter(|f| f.is_file()) else {
        crate::test_skip::skip("no EYECANSEE_FAR_FILM");
        return;
    };
    if !crate::mpv_load::available() {
        crate::test_skip::skip("no libmpv");
        return;
    }
    let (target, seen) = crate::ftp::tests::fake::start();
    *seen.pace.lock().unwrap() = Some((DELAY, SPEED));
    *seen.disk.lock().unwrap() = film.parent().map(std::path::Path::to_path_buf);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let path = format!("disk/{}", film.file_name().unwrap().to_string_lossy());
    let size = std::fs::metadata(&film).unwrap().len();
    let t = Instant::now();
    let still = rt.block_on(crate::video_read::video_still(&op, &path, size, crate::loader::THUMB_SIDE));
    let took = t.elapsed().as_secs_f64();
    let (retrs, sent) = (seen.retrs.load(Ordering::SeqCst), seen.sent.load(Ordering::SeqCst));
    println!("thumbnail in {took:.2} s in all, {retrs} RETR, {:.2} MB sent: {:?}", sent as f64 / 1e6, still.as_ref().map(|i| (i.width(), i.height())));
    assert!(still.is_ok(), "{:?} after {took:.2} s", still.err());
    // As a folder of the network on Windows, where mpv reads the file itself: the film's file at
    // `SPEED` through the shim, when it is there (LD_PRELOAD).
    if let Some(shim) = Shim::find() {
        let dir = film.parent().unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        shim.paced(&film, (0, SPEED));
        let t = Instant::now();
        let still = rt.block_on(crate::video_read::video_still(&op, &film.file_name().unwrap().to_string_lossy(), size, crate::loader::THUMB_SIDE));
        let took = t.elapsed().as_secs_f64();
        let (reads, bytes) = shim.stop();
        println!("from the file at 14 MB/s: thumbnail in {took:.2} s in all, {reads} reads, {:.2} MB: {:?}", bytes as f64 / 1e6, still.as_ref().map(|i| (i.width(), i.height())));
        assert!(still.is_ok(), "{:?} after {took:.2} s", still.err());
    }
}
