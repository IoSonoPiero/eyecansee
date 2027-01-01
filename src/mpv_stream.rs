//! The stream of a video that is not a file on this computer (phone, server): the `Reader`
//! that reads it a piece at a time, and the callbacks mpv calls to read it ("eyecansee://",
//! `mpv_stream_cb_add_ro`). Split from `mpv.rs` on 2026-11-22.

use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ERROR_GENERIC: i64 = -20;

/// A video that is not a file on this computer (phone, server), read a piece at a time.
pub trait Reader: Send + Sync {
    fn size(&self) -> u64;
    /// `len` bytes from `offset`, inside the file. Called from mpv's threads: it may block.
    fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String>;
    /// The player closes: a read under way should return at once, and the next ones too.
    fn cancel(&self) {}
    /// Bytes the source has given so far that no read returned yet (a whole copy under way): the
    /// phone is answering, though mpv waits.
    fn received(&self) -> u64 {
        0
    }
}

/// Seconds without data, a read waiting, after which the viewer says the phone or the server is
/// not answering and the slideshow passes over the video (Piero, 22/11, #209).
pub(crate) const STALL: Duration = Duration::from_secs(20);

/// When data last came from a stream, and how many reads wait for more.
#[derive(Debug)]
pub(crate) struct Flow {
    last: Instant,
    waiting: u32,
    received: u64,
}

impl Flow {
    pub(crate) fn new(now: Instant) -> Flow {
        Flow { last: now, waiting: 0, received: 0 }
    }

    /// A read starts: when none was waiting, the time without data counts from now, not from the
    /// last data (a paused video asks nothing for minutes; Piero, 23/11/2026).
    fn read_started(&mut self, now: Instant) {
        if self.waiting == 0 {
            self.last = self.last.max(now);
        }
        self.waiting += 1;
    }

    /// A read ended, with data or not.
    fn read_ended(&mut self, now: Instant, data: bool) {
        self.waiting = self.waiting.saturating_sub(1);
        if data {
            self.last = now;
        }
    }

    /// The source has given `total` bytes outside the reads (`Reader::received`).
    fn received(&mut self, now: Instant, total: u64) {
        if total != self.received {
            (self.received, self.last) = (total, now);
        }
    }

    /// A read waits and no data came for `STALL`: not a time in all, a time without data.
    pub(crate) fn stalled(&self, now: Instant) -> bool {
        self.waiting > 0 && now.saturating_duration_since(self.last) >= STALL
    }
}

/// mpv_stream_cb_info (stream_cb.h).
#[repr(C)]
pub(crate) struct StreamInfo {
    cookie: *mut c_void,
    read: Option<unsafe extern "C" fn(*mut c_void, *mut c_char, u64) -> i64>,
    seek: Option<unsafe extern "C" fn(*mut c_void, i64) -> i64>,
    size: Option<unsafe extern "C" fn(*mut c_void) -> i64>,
    close: Option<unsafe extern "C" fn(*mut c_void)>,
    cancel: Option<unsafe extern "C" fn(*mut c_void)>,
}

pub(crate) type OpenFn = unsafe extern "C" fn(*mut c_void, *mut c_char, *mut StreamInfo) -> c_int;

/// Bytes asked of the `Reader` at a time: mpv reads in small pieces, a phone answers each request slowly.
// ponytail: one block kept, no read-ahead; mpv's own cache covers playback
pub(crate) const BLOCK: u64 = 1 << 20;

/// The stream of a player: its `Reader` and what the player needs to know of its reads, shared
/// with mpv's threads (the user data of `mpv_stream_cb_add_ro`, kept by `Mpv`).
pub(crate) struct Stream {
    reader: Arc<dyn Reader>,
    /// The error of the last read of the `Reader`, until one succeeds again: why a video stopped
    /// or did not open (a phone unplugged, a server gone, #209).
    failed: Mutex<Option<String>>,
    /// The player closes: every read from now on fails at once (#276).
    closed: AtomicBool,
    flow: Mutex<Flow>,
    /// The cursors mpv has closed (`stream_close`), kept until its core is destroyed: it may cancel
    /// one from another thread while it closes it, or just after (audit N08.d2).
    let_go: Mutex<Vec<Closed>>,
}

/// A cursor mpv has closed, freed with this.
struct Closed(*mut Cursor);

// SAFETY: the only one that still has the pointer, but for a late `stream_cancel`, over once the
// core is destroyed, before which nothing here is freed.
unsafe impl Send for Closed {}

impl Drop for Closed {
    fn drop(&mut self) {
        // SAFETY: the box of `stream_open`, put here once by `stream_close`.
        drop(unsafe { Box::from_raw(self.0) });
    }
}

impl Stream {
    pub(crate) fn new(reader: Arc<dyn Reader>) -> Stream {
        Stream { reader, failed: Mutex::new(None), closed: AtomicBool::new(false), flow: Mutex::new(Flow::new(Instant::now())), let_go: Mutex::default() }
    }

    /// No data for `STALL` while mpv waits for some: the phone or the server is not answering.
    pub(crate) fn stalled(&self) -> bool {
        let now = Instant::now();
        let mut flow = self.flow.lock().unwrap();
        flow.received(now, self.reader.received());
        flow.stalled(now)
    }

    /// The cursors mpv has closed, freed: once its core is destroyed (`Drop for Mpv`).
    pub(crate) fn let_closed_go(&self) {
        // Out of the lock first: each holds this stream.
        let closed = std::mem::take(&mut *self.let_go.lock().unwrap());
        drop(closed);
    }

    /// The player closes: a read under way is let go (`Reader::cancel`), the next ones fail at
    /// once, so mpv is not kept waiting for a slow phone or server (#276). Called by the player
    /// and by mpv (`cancel_fn`).
    pub(crate) fn cancel(&self) {
        if !self.closed.swap(true, Ordering::Relaxed) {
            self.reader.cancel();
        }
    }

    /// The log line of a read that failed: an error, unless it failed because the player closed.
    /// A video from a phone or a server ends with a failed read every time it closes (a read under
    /// way let go, "error-cancelled", the next ones "closed"): 46 "ERROR" lines in 70 s for
    /// thumbnails that all worked (23/11, TD25). Any other failure stays an error, also after the
    /// close.
    fn failed_line(&self, e: &str) -> String {
        let stopped = e == "closed" || e.split('\u{1}').next() == Some("error-cancelled");
        let e = e.replace('\u{1}', ": ");
        if stopped && self.closed.load(Ordering::Relaxed) { format!("video stream: read stopped, the player closed ({e})") } else { format!("video stream: ERROR {e}") }
    }

    pub(crate) fn last_error(&self) -> Option<String> {
        self.failed.lock().unwrap().clone()
    }

    fn fetch(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        if self.closed.load(Ordering::Relaxed) {
            return Err("closed".into());
        }
        self.flow.lock().unwrap().read_started(Instant::now());
        let r = self.reader.read(offset, len).and_then(|d| if d.is_empty() { Err("empty read".into()) } else { Ok(d) });
        self.flow.lock().unwrap().read_ended(Instant::now(), r.is_ok());
        *self.failed.lock().unwrap() = r.as_ref().err().cloned();
        r
    }
}

/// An open stream: position and the last block read.
struct Cursor {
    stream: Arc<Stream>,
    pos: u64,
    block: (u64, Vec<u8>),
}

impl Cursor {
    fn new(stream: Arc<Stream>) -> Cursor {
        Cursor { stream, pos: 0, block: (0, Vec::new()) }
    }

    fn read(&mut self, out: &mut [u8]) -> Result<usize, String> {
        let size = self.stream.reader.size();
        if self.pos >= size {
            return Ok(0);
        }
        let (start, data) = &self.block;
        if self.pos < *start || self.pos >= start + data.len() as u64 {
            let data = self.stream.fetch(self.pos, BLOCK.min(size - self.pos))?;
            self.block = (self.pos, data);
        }
        let (start, data) = &self.block;
        let from = &data[(self.pos - start) as usize..];
        let n = from.len().min(out.len());
        out[..n].copy_from_slice(&from[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}

pub(crate) unsafe extern "C" fn stream_open(user: *mut c_void, _uri: *mut c_char, info: *mut StreamInfo) -> c_int {
    // SAFETY: `user` is the pointer of the `Arc<Stream>` kept in `Mpv`, alive as long as the core:
    // one more reference to it is taken here.
    let stream = unsafe {
        Arc::increment_strong_count(user as *const Stream);
        Arc::from_raw(user as *const Stream)
    };
    let cursor = Box::new(Cursor::new(stream));
    // SAFETY: `info` is mpv's, to be filled here.
    unsafe {
        *info = StreamInfo {
            cookie: Box::into_raw(cursor) as *mut c_void,
            read: Some(stream_read),
            seek: Some(stream_seek),
            size: Some(stream_size),
            close: Some(stream_close),
            cancel: Some(stream_cancel),
        };
    }
    0
}

unsafe extern "C" fn stream_read(cookie: *mut c_void, buf: *mut c_char, n: u64) -> i64 {
    // SAFETY: the cookie is the `Cursor` of `stream_open`, used by one mpv thread at a time;
    // `buf` holds `n` bytes.
    let (cursor, out) = unsafe { (&mut *(cookie as *mut Cursor), std::slice::from_raw_parts_mut(buf as *mut u8, n as usize)) };
    match cursor.read(out) {
        Ok(n) => n as i64,
        Err(e) => {
            log!("{}", cursor.stream.failed_line(&e));
            -1
        }
    }
}

unsafe extern "C" fn stream_seek(cookie: *mut c_void, offset: i64) -> i64 {
    // SAFETY: as `stream_read`.
    let cursor = unsafe { &mut *(cookie as *mut Cursor) };
    if offset < 0 {
        return ERROR_GENERIC;
    }
    cursor.pos = offset as u64;
    offset
}

unsafe extern "C" fn stream_size(cookie: *mut c_void) -> i64 {
    // SAFETY: as `stream_read`.
    let cursor = unsafe { &*(cookie as *const Cursor) };
    cursor.stream.reader.size() as i64
}

unsafe extern "C" fn stream_cancel(cookie: *mut c_void) {
    // SAFETY: the cursor of `stream_open`, there until the core is destroyed (`Closed`); from any
    // thread, only its shared `Stream` is looked at, which nothing changes.
    let stream = unsafe { &(*(cookie as *const Cursor)).stream };
    stream.cancel();
}

unsafe extern "C" fn stream_close(cookie: *mut c_void) {
    let cursor = cookie as *mut Cursor;
    // SAFETY: the box of `stream_open`, closed once, read by no one any more: only its `stream` may
    // still be looked at (`stream_cancel`), not the block let go here.
    let stream = unsafe {
        (*cursor).block = (0, Vec::new());
        &(*cursor).stream
    };
    stream.let_go.lock().unwrap().push(Closed(cursor));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file read through `Reader`, as a phone would be.
    struct Bytes(Vec<u8>);

    impl Reader for Bytes {
        fn size(&self) -> u64 {
            self.0.len() as u64
        }
        fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            Ok(self.0[offset as usize..(offset + len) as usize].to_vec())
        }
    }

    #[test]
    fn cursor_reads_across_blocks() {
        let data: Vec<u8> = (0..BLOCK as usize * 2 + 100).map(|i| (i % 251) as u8).collect();
        let mut c = Cursor::new(Arc::new(Stream::new(Arc::new(Bytes(data.clone())))));
        c.pos = BLOCK - 10;
        let mut out = vec![0; 30];
        assert_eq!(c.read(&mut out), Ok(30)); // block read from BLOCK - 10
        assert_eq!(out, data[BLOCK as usize - 10..BLOCK as usize + 20]);
        c.pos = BLOCK * 2 - 15;
        assert_eq!(c.read(&mut out), Ok(5)); // to the end of that block
        assert_eq!(c.read(&mut out), Ok(30)); // the next one
        assert_eq!(out, data[BLOCK as usize * 2 - 10..BLOCK as usize * 2 + 20]);
        c.pos = BLOCK * 2 + 90;
        assert_eq!(c.read(&mut out), Ok(10));
        assert_eq!(out[..10], data[data.len() - 10..]);
        assert_eq!(c.read(&mut out), Ok(0)); // end of file
    }

    /// Audit N08.d2: mpv may cancel a stream from another thread while it closes it, so what the
    /// cancel looks at is still there after the close, until the core is destroyed.
    #[test]
    fn a_cancel_after_the_close_finds_its_stream() {
        let stream = Arc::new(Stream::new(Arc::new(Bytes(vec![7; 100]))));
        let mut info = StreamInfo { cookie: std::ptr::null_mut(), read: None, seek: None, size: None, close: None, cancel: None };
        // SAFETY: called as mpv does, `stream` alive throughout.
        unsafe {
            assert_eq!(stream_open(Arc::as_ptr(&stream) as *mut c_void, std::ptr::null_mut(), &mut info), 0);
            let mut out = [0 as c_char; 10];
            assert_eq!(info.read.unwrap()(info.cookie, out.as_mut_ptr(), 10), 10);
            info.close.unwrap()(info.cookie);
        }
        assert_eq!(Arc::strong_count(&stream), 2, "the cursor freed by the close");
        // SAFETY: as above: the cursor is still there.
        unsafe { info.cancel.unwrap()(info.cookie) };
        assert!(stream.closed.load(Ordering::Relaxed), "the cancel did not reach the stream");
        stream.let_closed_go();
        assert_eq!(Arc::strong_count(&stream), 1, "the cursor never freed");
    }

    /// Bytes failing in a range, as a phone that comes back.
    struct Gap(Bytes, std::ops::Range<u64>);

    impl Reader for Gap {
        fn size(&self) -> u64 {
            self.0.size()
        }
        fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            if self.1.contains(&offset) { Err("error-device-gone\u{1}USB".into()) } else { self.0.read(offset, len) }
        }
    }

    /// #209 (Piero, 22/11): "no data for 20 s" counts the time without data while a read waits,
    /// not the time in all; data, or bytes of a whole copy, start it again.
    #[test]
    fn no_data_for_a_while() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut f = Flow::new(t0);
        assert!(!f.stalled(at(60)), "no read waiting: nothing to say");
        f.read_started(t0);
        assert!(!f.stalled(at(19)));
        assert!(f.stalled(at(20)));
        f.read_ended(at(21), true);
        f.read_started(at(21));
        assert!(!f.stalled(at(40)), "data at 21 s: 19 s without");
        assert!(f.stalled(at(41)));
        // A whole copy that goes on: the phone answers.
        f.received(at(41), 5_000);
        assert!(!f.stalled(at(60)));
        f.received(at(60), 5_000);
        assert!(f.stalled(at(61)), "the copy stopped at 41 s");
        // A read that fails gives no data; none waits after it.
        f.read_ended(at(62), false);
        assert!(!f.stalled(at(90)));
    }

    /// Piero, 23/11: a video paused for 20 s or more, then a click elsewhere on the timeline,
    /// said at once "no data for 20 seconds": the time was counted from the last data, also while
    /// nothing was asked. It counts from when a read starts waiting.
    #[test]
    fn paused_then_sought_is_not_stalled() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut f = Flow::new(t0);
        f.read_started(t0);
        f.read_ended(at(1), true);
        // Paused: no read for 29 s, then the seek reads.
        f.read_started(at(30));
        assert!(!f.stalled(at(30)), "the read has just started");
        assert!(!f.stalled(at(49)));
        assert!(f.stalled(at(50)), "20 s waiting without data");
    }

    /// A phone or a server whose read waits until the player closes, then gives up as `StoreReader`
    /// does ("error-cancelled"); `fails` instead fails every read (an unplugged phone).
    struct Waiting {
        cancelled: Mutex<bool>,
        woken: std::sync::Condvar,
        fails: bool,
    }

    impl Reader for Waiting {
        fn size(&self) -> u64 {
            100
        }
        fn read(&self, _offset: u64, _len: u64) -> Result<Vec<u8>, String> {
            if self.fails {
                return Err("error-device-gone\u{1}USB".into());
            }
            let cancelled = self.woken.wait_while(self.cancelled.lock().unwrap(), |c| !*c).unwrap();
            assert!(*cancelled);
            Err("error-cancelled\u{1}".into())
        }
        fn cancel(&self) {
            *self.cancelled.lock().unwrap() = true;
            self.woken.notify_all();
        }
    }

    /// TD25 (23/11): the reads that fail because the player closed (the one under way, the next
    /// ones) are not errors in the log; a phone or server that fails is, before and after the close.
    #[test]
    fn closing_is_not_an_error() {
        let waiting = |fails| Arc::new(Stream::new(Arc::new(Waiting { cancelled: Mutex::new(false), woken: std::sync::Condvar::new(), fails })));
        let stream = waiting(false);
        let mut c = Cursor::new(stream.clone());
        let under_way = std::thread::spawn(move || c.read(&mut [0; 10]).map(|_| ()).unwrap_err());
        while stream.flow.lock().unwrap().waiting == 0 {
            std::thread::yield_now();
        }
        stream.cancel();
        let let_go = under_way.join().unwrap();
        let next = Cursor::new(stream.clone()).read(&mut [0; 10]).unwrap_err();
        for e in [let_go, next] {
            let line = stream.failed_line(&e);
            assert!(line.starts_with("video stream: read stopped, the player closed (") && !line.contains("ERROR"), "{e:?}: {line}");
        }

        let gone = waiting(true);
        let e = Cursor::new(gone.clone()).read(&mut [0; 10]).unwrap_err();
        assert_eq!(gone.failed_line(&e), "video stream: ERROR error-device-gone: USB");
        gone.cancel();
        assert_eq!(gone.failed_line(&e), "video stream: ERROR error-device-gone: USB", "a failure that is not the close");
    }

    /// #209: the error of the last read is kept for the player, until a read succeeds again; the
    /// end of the file reads nothing and changes nothing.
    #[test]
    fn last_read_error_kept() {
        let stream = Arc::new(Stream::new(Arc::new(Gap(Bytes(vec![7; BLOCK as usize * 3]), BLOCK..BLOCK * 2))));
        let mut c = Cursor::new(stream.clone());
        let mut out = vec![0; 10];
        assert_eq!((c.read(&mut out), stream.last_error()), (Ok(10), None));
        c.pos = BLOCK;
        assert!(c.read(&mut out).is_err());
        c.pos = BLOCK * 3;
        assert_eq!(c.read(&mut out), Ok(0));
        assert_eq!(stream.last_error().as_deref(), Some("error-device-gone\u{1}USB"));
        c.pos = BLOCK * 2;
        assert_eq!((c.read(&mut out), stream.last_error()), (Ok(10), None));
    }
}
