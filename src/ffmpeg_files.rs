//! The files FFmpeg works on, all on this computer: a video or an audio file of a phone or a
//! server is copied into a temporary file first, the new files are written into temporary files
//! and sent there at the end, and every temporary file is removed, also after an error or Cancel.
//! A new file of this computer is written under a hidden name, and gets its own once whole, as one
//! pasted (`replace::hold`, `replace::give`); on a USB stick it is written into a temporary file too
//! and sent there in pieces (`Input::aside`).
//! Shared by the conversion of videos (`batch::video`), the audio jobs (`audio_job`) and the
//! conversion of audio files (`audio_convert`). Without the interface.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use crate::batch::{Phases, Progress, Writing, download, keep_thumbnail, upload_as};
use crate::source::{self, Store};

/// A new temporary file, empty, for the file `name`: `eyecansee-in-<process>-<random>.<ext>` for
/// the copy of an original, `eyecansee-out-…` for a new file (`temp_file::create`: only the user
/// can read it). Nothing of `name` but its extension, which FFmpeg reads: a name from a Linux
/// server may not be made on Windows (`:` or `?`). FFmpeg writes into it with `-y`.
pub(crate) fn temp(what: &str, name: &str) -> std::io::Result<PathBuf> {
    crate::temp_file::create(&format!("{}-{what}-", crate::test_copy::NAME), crate::trash::plain_ext(name).unwrap_or("tmp")).map(|(path, _)| path)
}

/// The error of a file of the job: its name and what went wrong, said in the user's language
/// (`fault::job_failed`).
pub(crate) fn failed(name: &str, e: String) -> source::Error {
    crate::fault::job_failed(name, &e)
}

/// The original as a local file for FFmpeg; a temporary copy is removed when this is dropped.
pub(crate) struct Input {
    /// The original's name.
    pub(crate) name: String,
    pub(crate) file: PathBuf,
    /// `file` is a temporary copy of a file of a phone or a server.
    copy: bool,
    /// The new files go to a USB stick: each is written into a file of this computer first and sent
    /// there at the end as to a server, for the bar and Cancel (CONVSYN, 25/12). FFmpeg writes far
    /// faster than the stick, into the memory of the computer: written there by it, all of a copied
    /// video was still to be waited for once its work was done.
    pub(crate) aside: bool,
    /// The file's bar: the download, ffmpeg and the upload, each where it is needed.
    pub(crate) phases: Phases,
}

impl Input {
    /// `path` of `op`, copied into a temporary file where it is not on this computer; the bar
    /// has a part for the upload where the folder `dest` of `out` is not on this computer either, or
    /// is on a USB stick (`aside`).
    pub(crate) async fn fetch(op: &Store, path: &str, (out, dest): (&Store, &str), p: &Arc<Progress>) -> Result<Input, source::Error> {
        let name = source::name(path).to_string();
        // Download, ffmpeg and upload share the file's bar in equal parts.
        // ponytail: equal parts, not by time: a "copy" conversion jumps through its third.
        let (remote_in, remote_out) = (op.local_to_read(path).is_none(), out.local_file(&format!("{dest}{name}")).is_none());
        let aside = through_this_computer(op, path, (out, dest)).await;
        let phases = Phases { p: p.clone(), count: 1 + remote_in as u32 + (remote_out || aside) as u32 };
        let (file, copy) = match op.local_to_read(path) {
            Some(file) => (file, false),
            None => {
                let file = temp("in", &name).map_err(|e| failed(&name, e.to_string()))?;
                download(op, path, &file, || phases.p.cancel.load(Ordering::Relaxed), |f| phases.set(0, f)).await.map_err(|e| failed(&name, e.to_string()))?;
                (file, true)
            }
        };
        // Made first: a temporary copy goes with it.
        let (input, looked_at) = (Input { name, file: file.clone(), copy, aside, phases }, file);
        let looked = tokio::task::spawn_blocking(move || crate::ffmpeg::playlist::refused(&looked_at)).await;
        looked.unwrap_or_else(|e| Err(e.to_string())).map_err(|e| failed(&input.name, e))?;
        Ok(input)
    }

    /// Cancel was pressed.
    pub(crate) fn cancelled(&self) -> bool {
        self.phases.p.cancel.load(Ordering::Relaxed)
    }

    /// Whether the error `e` of the work is this computer's disk that filled up under a file on its way
    /// to a USB stick (`aside`): nothing else is tried there, `again_on_stick` follows. Nor is it
    /// where the disk of the new file is no longer there (`stick::GONE`): that is the error to say.
    pub(crate) fn filled(&self, e: &str) -> bool {
        !self.cancelled() && (e.contains(crate::stick::GONE) || self.aside && crate::fault::no_space(e))
    }

    /// Whether the work that ended with `r` is to be done again: this computer's disk filled up
    /// (`filled`), and now the new files are written on the stick itself, as where there was no room
    /// from the start (`through_this_computer`). Once only: they no longer pass by here.
    pub(crate) fn again_on_stick<T>(&mut self, r: &Result<T, String>) -> bool {
        if !self.aside || !r.as_ref().is_err_and(|e| self.filled(e)) {
            return false;
        }
        log!("ffmpeg: {}: this computer's disk is full, made again on the USB stick itself", self.name);
        self.on_the_stick();
        true
    }

    /// The new files as they were taken (`Output::free`): with one written on the stick itself, as in a
    /// folder that takes no hidden file, a full disk may be the stick's, and nothing is made again
    /// (`filled`): what is there goes with the error (`send`).
    pub(crate) fn placed(&mut self, outputs: &[Output]) {
        if self.aside && outputs.iter().any(|o| !o.remote) {
            log!("ffmpeg: {}: written on the USB stick itself, its folder takes no hidden file", self.name);
            self.on_the_stick();
        }
    }

    /// The new files no longer pass by this computer: there is nothing to send at the end.
    fn on_the_stick(&mut self) {
        self.aside = false;
        self.phases.count -= 1;
    }

    /// `program` (an FFmpeg) run with `args`, written in the log, on the bar after the
    /// download, stopped by Cancel.
    pub(crate) async fn ffmpeg(&self, program: &Path, args: Vec<String>) -> Result<(), String> {
        log!("ffmpeg {args:?}");
        let (program, ph, first) = (program.to_path_buf(), self.phases.clone(), self.copy as u32);
        // The disk of the original may be the one that went.
        let original = (!self.copy).then(|| self.file.clone());
        let run = move || {
            let r = crate::ffmpeg::run(&program, &args, |f| ph.set(first, f), &ph.p.cancel);
            // The new file is the last argument.
            r.map_err(|e| crate::stick::told_of(Path::new(args.last().map_or("", String::as_str)), original.as_deref(), e))
        };
        tokio::task::spawn_blocking(run).await.unwrap_or_else(|e| Err(e.to_string()))
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        if self.copy {
            let _ = std::fs::remove_file(&self.file);
        }
    }
}

/// Whether the folder `dest` of `out` is on a USB stick, and this computer has room for what becomes of
/// `path` on its way there; without it FFmpeg writes on the stick, and the end is waited for as before.
pub(crate) async fn through_this_computer(op: &Store, path: &str, (out, dest): (&Store, &str)) -> bool {
    let Some(dir) = out.local_file(dest).filter(|dir| !out.gvfs(dest) && crate::stick::on_stick(dir)) else { return false };
    let room = op.size(path).await.is_ok_and(|size| crate::transfer::room_for(size, &dir));
    log!("ffmpeg: {dest:?} is on a USB stick, room on this computer: {room}");
    room
}

/// A new file: written by FFmpeg into `file`, marked as being written (`Writing`) until dropped.
pub(crate) struct Output {
    /// Its path in the destination.
    pub(crate) to: String,
    pub(crate) file: PathBuf,
    /// `file` is a temporary file, sent to `to` at the end: a phone's, a server's, a USB stick's.
    remote: bool,
    /// The hidden path in the destination that `file` is until it is whole; `None` for a file of
    /// this computer written under its own name (gvfs, a folder that takes no hidden file).
    hidden: Option<String>,
    _writing: Writing,
}

impl Output {
    /// The new file `to` of `out`, written under its own name on this computer.
    #[cfg(test)]
    pub(crate) fn new(out: &Store, to: String, temp_name: &str) -> std::io::Result<Output> {
        Self::written_as(out, to, None, temp_name)
    }

    /// The new file `to` of `out`: on this computer the file itself, or its `hidden` one, otherwise
    /// a temporary file with the extension of `temp_name`.
    fn written_as(out: &Store, to: String, hidden: Option<String>, temp_name: &str) -> std::io::Result<Output> {
        let (file, remote) = match out.local_file(hidden.as_ref().unwrap_or(&to)) {
            Some(f) => (f, false),
            None => (temp("out", temp_name)?, true),
        };
        let _writing = Writing::start(file.clone());
        Ok(Output { to, file, remote, hidden, _writing })
    }

    /// `new` for the file `name` in `dest` of `out`, a name free in the names read at the start
    /// of the job. On this computer FFmpeg's `-y` writes over an empty hidden file made here
    /// (`replace::hold`), or, where there can be none, over the empty file that takes the name
    /// (`replace::take_name`): an item that took the name since (another program or computer, D17)
    /// is neither written over nor deleted after an error; the new file gets the first name free
    /// then, and again at the end (`send`). A phone or a server is asked as the file is sent.
    /// `aside` (`Input::aside`): the hidden file made only tells that the folder takes it.
    pub(crate) async fn free(out: &Store, dest: &str, name: &str, temp_name: &str, aside: bool) -> Result<Output, source::Error> {
        let mut to = format!("{dest}{name}");
        for _ in 0..crate::replace::BESIDE_TRIES {
            let begun = match crate::replace::hold(out, &to).await {
                Ok(None) => crate::replace::take_name(out, &to).await.map(|()| None),
                hidden => hidden,
            };
            match begun {
                Err(("error-exists", _)) => {
                    let taken = out.names(dest).await?;
                    to = format!("{dest}{}", out.free_name(&taken, name));
                }
                Err(e) => return Err(e),
                Ok(Some(hidden)) if aside && let Ok(file) = crate::transfer::new_file_for(temp_name) => {
                    let _ = out.local_file(&hidden).map(std::fs::remove_file);
                    crate::job_log::ended(out, &hidden).await;
                    let _writing = Writing::start(file.clone());
                    return Ok(Output { to, file, remote: true, hidden: None, _writing });
                }
                Ok(hidden) => return Output::written_as(out, to, hidden, temp_name).map_err(|e| crate::fault::job_failed(name, &e.to_string())),
            }
        }
        Err(("error-exists", name.to_string()))
    }

    /// `free` for each of `names`, in order. One that cannot be taken: the empty files of those
    /// taken before it go, and its error comes back.
    pub(crate) async fn free_all(out: &Store, dest: &str, names: &[String], aside: bool) -> Result<Vec<Output>, source::Error> {
        let mut outputs = Vec::with_capacity(names.len());
        for n in names {
            match Output::free(out, dest, n, n, aside).await {
                Ok(o) => outputs.push(o),
                Err(e) => {
                    for o in outputs.iter().filter(|o| !o.remote) {
                        let _ = std::fs::remove_file(&o.file);
                    }
                    return Err(e);
                }
            }
        }
        Ok(outputs)
    }

    /// The name of the new file in its folder: the one asked, or the one it got (`free`, `send`).
    pub(crate) fn name(&self) -> &str {
        source::name(&self.to)
    }
}

impl Drop for Output {
    /// A temporary or hidden file not sent (an error before `send`) does not stay.
    fn drop(&mut self) {
        if self.remote || self.hidden.is_some() {
            let _ = std::fs::remove_file(&self.file);
        }
        if self.hidden.is_some() {
            crate::job_log::ended_here(&self.file);
        }
    }
}

/// The one new file of a conversion after ffmpeg: its thumbnail kept, then `send`.
pub(crate) async fn deliver<E>(out: &Store, output: &mut Output, phases: &Phases, r: Result<(), E>, failed: impl Fn(String) -> E) -> Result<(), E> {
    if r.is_ok() {
        keep_thumbnail(&output.to, &output.file).await;
    }
    send(out, std::slice::from_mut(output), phases, r, failed).await
}

/// The new files, whole, sent to their phone or server, or given their names on this computer, while
/// `r` is good (Cancel stops an upload), `failed` making the error; then the temporary ones removed,
/// and every one after an error: nothing half written stays. A name taken there since the job read
/// the names is never written over: the file goes under the first name free then, in `to` (D17).
pub(crate) async fn send<E>(out: &Store, outputs: &mut [Output], phases: &Phases, mut r: Result<(), E>, failed: impl Fn(String) -> E) -> Result<(), E> {
    // On the phone or the server, whole.
    let mut there = Vec::new();
    for o in outputs.iter_mut() {
        if r.is_ok() && (o.remote || o.hidden.is_some()) {
            r = send_one(out, o, phases).await.map_err(|e| failed(e.to_string()));
            if r.is_ok() && out.local_file(&o.to).is_none() {
                there.push(o.to.clone());
            }
        }
    }
    for to in there.iter().filter(|_| r.is_err()) {
        if let Err(e) = out.delete(to, source::Deletion::Permanent).await {
            log!("ffmpeg: {to:?}, sent before the one that failed, stays: {e:?}");
        }
    }
    for o in outputs {
        if o.remote || r.is_err() {
            let _ = std::fs::remove_file(&o.file);
        }
    }
    r
}

/// The temporary file of `o` sent as its `to`, or its hidden one renamed so; that name taken there
/// since, under the first name free then; its kept thumbnail goes with it (`keep_thumbnail`), not to
/// the other file.
async fn send_one(out: &Store, o: &mut Output, phases: &Phases) -> std::io::Result<()> {
    for _ in 0..crate::replace::BESIDE_TRIES {
        let done = match &o.hidden {
            Some(hidden) => crate::replace::give(out, &o.to, hidden).await.map_err(|(id, d)| match id {
                "error-exists" => std::io::Error::new(std::io::ErrorKind::AlreadyExists, d),
                _ => std::io::Error::other(d),
            }),
            None => {
                let (ph, last, p) = (phases.clone(), phases.count - 1, phases.p.clone());
                upload_as(out, &o.to, &o.file, true, move || p.cancel.load(Ordering::Relaxed), move |f| ph.set(last, f)).await
            }
        };
        match done {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let (dir, name) = (source::parent(&o.to), o.name().to_string());
                let taken = out.names(&dir).await.map_err(|(_, d)| std::io::Error::other(d))?;
                let to = format!("{dir}{}", out.free_name(&taken, &name));
                log!("convert: {:?} taken since the start, now {to:?}", o.to);
                let size = std::fs::metadata(&o.file).map_or(0, |m| m.len());
                if let Some(thumb) = crate::thumbcache::take(&o.to, size) {
                    crate::thumbcache::keep(&to, size, thumb);
                }
                o.to = to;
            }
            Ok(()) => {
                // Removed under its own name, if one after it fails.
                o.hidden = None;
                if let Some(file) = out.local_file(&o.to) {
                    if o.remote {
                        let _ = std::fs::remove_file(&o.file);
                        o.remote = false;
                        crate::replace::on_disk(out, &o.to).await;
                    }
                    o.file = file;
                }
                return Ok(());
            }
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, o.name().to_string()))
}

#[cfg(test)]
mod on_stick;

#[cfg(test)]
mod tests {
    use super::*;

    fn local(dir: &Path) -> Store {
        Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap())
    }

    /// A store that is not on this computer, like a phone or a server.
    fn remote() -> Store {
        Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap())
    }

    /// A file put into `store` for the test.
    async fn put(store: &Store, path: &str, data: &'static [u8]) {
        let Store::Dal(op) = store else { unreachable!() };
        op.write(path, data).await.unwrap();
    }

    fn progress() -> Arc<Progress> {
        Arc::new(Progress::default())
    }

    /// ffmpeg's work, done here: the input copied into the output.
    fn convert(input: &Input, output: &Output) -> Result<(), String> {
        std::fs::copy(&input.file, &output.file).map(|_| ()).map_err(|e| e.to_string())
    }

    /// D440 (27/12): the stick of the original, or of the new file, goes a moment after FFmpeg's error:
    /// said of the disk, also where FFmpeg takes it for the end of the original. A shell stands for
    /// FFmpeg.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_stick_gone_a_moment_after_ffmpeg_failed() {
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-gone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let (op, rt) = (local(&dir), tokio::runtime::Runtime::new().unwrap());
        let (failed, cut) = ("echo 'Error: Input/output error' >&2; exit 1", "echo 'Error during demuxing: Input/output error' >&2");
        for (n, (stick, script)) in [("in", failed), ("in", cut), ("out", failed)].into_iter().enumerate() {
            let run = dir.join(n.to_string());
            for sub in ["in", "out"] {
                std::fs::create_dir_all(run.join(sub)).unwrap();
            }
            std::fs::write(run.join("in/a.mp4"), b"made up").unwrap();
            crate::stick::pretend::on_disk(&run.join(stick), crate::stick::pretend::gone_from);
            let r = rt.block_on(async {
                let input = Input::fetch(&op, &format!("{n}/in/a.mp4"), (&op, &format!("{n}/out/")), &progress()).await.unwrap();
                input.ffmpeg(Path::new("/bin/sh"), vec!["-c".into(), script.into(), run.join("out/b.mp4").display().to_string()]).await
            });
            assert!(r.as_ref().is_err_and(|e| e.ends_with(crate::stick::GONE)), "{stick}, {script}: {r:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn local_files_used_as_they_are() {
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-files-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::write(dir.join("a.mp4"), b"video").unwrap();
        let op = local(&dir);
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let input = Input::fetch(&op, "a.mp4", (&op, "out/"), &progress()).await.unwrap();
            assert_eq!((input.name.as_str(), input.phases.count), ("a.mp4", 1));
            assert_eq!(input.file.canonicalize().unwrap(), dir.join("a.mp4").canonicalize().unwrap());
            let mut output = Output::new(&op, "out/a.mkv".into(), "a.mp4").unwrap();
            assert!(!output.remote && crate::batch::writing(&dir.join("out").join("a.mkv")));
            convert(&input, &output).unwrap();
            send(&op, std::slice::from_mut(&mut output), &input.phases, Ok::<(), String>(()), |e| e).await.unwrap();
            // Failed: what ffmpeg wrote is removed.
            let mut half = Output::new(&op, "out/b.mkv".into(), "a.mp4").unwrap();
            std::fs::write(&half.file, b"half").unwrap();
            let r = send(&op, std::slice::from_mut(&mut half), &input.phases, Err("ffmpeg failed".to_string()), |e| e).await;
            assert_eq!(r, Err("ffmpeg failed".into()));
            assert!(!half.file.exists());
            drop(half);
            drop(output);
            assert!(!crate::batch::writing(&dir.join("out").join("a.mkv")));
        });
        // The original and the new file stay.
        assert_eq!(std::fs::read(dir.join("a.mp4")).unwrap(), b"video");
        assert_eq!(std::fs::read(dir.join("out").join("a.mkv")).unwrap(), b"video");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn remote_files_through_temporary_ones() {
        let (op, out) = (remote(), remote());
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            put(&op, "v/clip-remote.mp4", b"the video").await;
            let input = Input::fetch(&op, "v/clip-remote.mp4", (&out, "dest/"), &progress()).await.unwrap();
            assert!(input.file.file_name().unwrap().to_string_lossy().starts_with(&format!("{}-in-", crate::test_copy::NAME)));
            assert_eq!((std::fs::read(&input.file).unwrap(), input.phases.count), (b"the video".to_vec(), 3));
            let mut output = Output::new(&out, "dest/clip-remote.mkv".into(), "clip-remote.mp4").unwrap();
            assert!(output.remote && output.file.file_name().unwrap().to_string_lossy().starts_with(&format!("{}-out-", crate::test_copy::NAME)));
            convert(&input, &output).unwrap();
            let (phases, copy) = (input.phases.clone(), input.file.clone());
            drop(input);
            assert!(!copy.exists());
            send(&out, std::slice::from_mut(&mut output), &phases, Ok::<(), String>(()), |e| e).await.unwrap();
            assert!(!output.file.exists());
            assert_eq!(out.read("dest/clip-remote.mkv").await.unwrap(), b"the video");
            assert_eq!(phases.p.part.load(Ordering::Relaxed), 1000);
        });
    }

    /// Two new files of one original to a phone or a server, the second refused: the first, whole
    /// there already, does not stay alone, as on this computer.
    #[test]
    fn the_file_sent_before_the_one_refused_does_not_stay() {
        let out = remote();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            put(&out, "dest/other.m4a", b"not ours").await;
            let mut outputs = ["dest/a.m4a", "dest/b.m4a"].map(|to| Output::new(&out, to.into(), "v.mp4").unwrap());
            for o in &outputs {
                std::fs::write(&o.file, b"made up").unwrap();
            }
            // The second cannot be read when its turn comes.
            std::fs::remove_file(&outputs[1].file).unwrap();
            let r = send(&out, &mut outputs, &Phases { p: progress(), count: 2 }, Ok::<(), String>(()), |e| e).await;
            assert!(r.is_err());
            assert!(!out.exists("dest/a.m4a").await, "the first file stayed");
            assert!(out.exists("dest/other.m4a").await && outputs.iter().all(|o| !o.file.exists()));
        });
    }

    /// D17 (16/12): Convert reads the names of the destination once, at its start. On this
    /// computer FFmpeg wrote with `-y` over a file that took the new file's name since, and after
    /// an error deleted it; on a server the upload wrote over it. Both stay; the new file goes
    /// under the first name free then. Server: `ftp::tests::fake`, `/loop/a.jpg`.
    #[test]
    fn d17_a_name_taken_since_the_start_is_neither_written_over_nor_deleted() {
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::write(dir.join("out/v.mkv"), b"made after the start").unwrap();
        let op = local(&dir);
        let (target, seen) = crate::ftp::tests::fake::start();
        let ftp = Store::Ftp(crate::ftp::Server::shared(target));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (here, there) = rt.block_on(async {
            let p = progress();
            let phases = Phases { p: p.clone(), count: 1 };
            // This computer: FFmpeg fails after writing into its file.
            let mut output = Output::free(&op, "out/", "v.mkv", "v.mp4", false).await.unwrap();
            std::fs::write(&output.file, b"half").unwrap();
            let r = send(&op, std::slice::from_mut(&mut output), &phases, Err("ffmpeg failed".to_string()), |e| e).await;
            let here = (output.to.clone(), r);
            // A server: the new file sent.
            let mut output = Output::free(&ftp, "loop/", "a.jpg", "a.jpg", false).await.unwrap();
            std::fs::write(&output.file, b"converted").unwrap();
            let r = send(&ftp, std::slice::from_mut(&mut output), &phases, Ok::<(), String>(()), |e| e).await;
            (here, (output.to.clone(), r))
        });
        let (theirs, ours) = (std::fs::read(dir.join("out/v.mkv")).ok(), dir.join("out/v (2).mkv").exists());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(theirs.as_deref(), Some(&b"made after the start"[..]), "this computer: written over or deleted");
        assert_eq!((here, ours), (("out/v (2).mkv".to_string(), Err("ffmpeg failed".to_string())), false), "this computer");
        assert_eq!(there, ("loop/a (2).jpg".to_string(), Ok(())), "the server");
        assert_eq!(*seen.stors.lock().unwrap(), ["/loop/a (2).jpg"], "the server: written over");
    }

    /// 25/12: on this computer FFmpeg writes under a hidden name with the extension of the new file,
    /// which has its own only once whole, with the permissions of any new file. A name taken while
    /// FFmpeg works stays as it is, and the new file goes beside it. When the second of two fails,
    /// or nothing is sent, neither a file nor a hidden one is left.
    #[test]
    fn a_new_file_has_its_name_only_once_whole() {
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let (op, out) = (local(&dir), dir.join("out"));
        let left = || {
            let mut names: Vec<_> = std::fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        };
        let phases = Phases { p: progress(), count: 1 };
        let longest = format!("{}.mkv", "x".repeat(251));
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for name in ["v.mkv", &longest] {
                let mut output = Output::free(&op, "out/", name, "v.mp4", false).await.unwrap();
                std::fs::write(&output.file, b"half").unwrap();
                let hidden = left();
                assert!(hidden.len() == 1 && crate::trash::is_paste(&hidden[0]) && hidden[0].ends_with(".mkv"), "{hidden:?}");
                std::fs::write(&output.file, b"the whole video").unwrap();
                send(&op, std::slice::from_mut(&mut output), &phases, Ok::<(), String>(()), |e| e).await.unwrap();
                drop(output);
                assert_eq!((left(), std::fs::read(out.join(name)).unwrap()), (vec![name.to_string()], b"the whole video".to_vec()));
                std::fs::write(out.join("plain"), b"").unwrap();
                let permissions = |n: &str| std::fs::metadata(out.join(n)).unwrap().permissions();
                assert_eq!(permissions(name), permissions("plain"));
                std::fs::remove_file(out.join("plain")).unwrap();
                std::fs::remove_file(out.join(name)).unwrap();
            }

            let mut output = Output::free(&op, "out/", "v.mkv", "v.mp4", false).await.unwrap();
            std::fs::write(&output.file, b"ours").unwrap();
            std::fs::write(out.join("v.mkv"), b"theirs").unwrap();
            send(&op, std::slice::from_mut(&mut output), &phases, Ok::<(), String>(()), |e| e).await.unwrap();
            assert_eq!((output.to.as_str(), left()), ("out/v (2).mkv", vec!["v (2).mkv".to_string(), "v.mkv".into()]));
            assert_eq!((std::fs::read(out.join("v.mkv")).unwrap(), std::fs::read(out.join("v (2).mkv")).unwrap()), (b"theirs".to_vec(), b"ours".to_vec()));

            let mut two = Output::free_all(&op, "out/", &["a.m4a".to_string(), "b.m4a".into()], false).await.unwrap();
            std::fs::remove_file(&two[1].file).unwrap();
            assert!(send(&op, &mut two, &phases, Ok::<(), String>(()), |e| e).await.is_err());
            assert_eq!(left(), ["v (2).mkv", "v.mkv"], "left of two of which one failed");
            drop(Output::free(&op, "out/", "c.mkv", "c.mp4", false).await.unwrap());
            assert_eq!(left(), ["v (2).mkv", "v.mkv"], "left of one never sent");
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 25/12: a new file sent to an SFTP server has its name there only once whole, as a paste.
    #[test]
    fn sent_to_sftp_under_a_hidden_name_first() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, world) = crate::sftp::tests::fake::start(&[]).await;
            let (op, before) = (Store::Sftp(server), world.up().len());
            let mut output = Output::free(&op, "up/", "new.mkv", "v.mp4", false).await.unwrap();
            std::fs::write(&output.file, b"the whole video").unwrap();
            let phases = Phases { p: progress(), count: 1 };
            send(&op, std::slice::from_mut(&mut output), &phases, Ok::<(), String>(()), |e| e).await.unwrap();
            assert_eq!(world.wrote("new.mkv").unwrap(), b"the whole video");
            assert_eq!((world.renamed.lock().unwrap().len(), world.up().len()), (1, before + 1), "{:?}", world.up());
        });
    }

    /// `Output::free_all` with a name that cannot be taken (its folder is not there): the empty
    /// file taken for the one before it does not stay.
    #[test]
    fn names_taken_before_one_that_fails_do_not_stay() {
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = local(&dir);
        let names = ["a.m4a", "missing/b.m4a"].map(String::from);
        let r = tokio::runtime::Runtime::new().unwrap().block_on(Output::free_all(&op, "", &names, false));
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(r.is_err(), "the second name taken");
        assert!(left.is_empty(), "left behind: {left:?}");
    }

    /// The temporary file `what` for `name`.
    fn temp_file(what: &str, name: &str) -> PathBuf {
        temp(what, name).unwrap()
    }

    /// #190 (audit 4.15 b): the temporary files carried the original's name, and a name from a
    /// Linux server with `:` or `?` cannot be made on Windows: the conversion failed. Nothing of
    /// the original but its extension; one that is not letters and digits is left out too.
    #[test]
    fn temporary_names_hold_only_the_extension() {
        for what in ["in", "out"] {
            let (file, odd) = (temp_file(what, "a:b?c.MP4"), temp_file(what, "clip.m:p4"));
            let names = [&file, &odd].map(|f| f.file_name().unwrap().to_string_lossy().into_owned());
            println!("{names:?}");
            let _ = (std::fs::remove_file(&file), std::fs::remove_file(&odd));
            assert!(names.iter().all(|n| n.starts_with(&format!("{}-{what}-", crate::test_copy::NAME))), "{names:?}");
            assert!(names.iter().all(|n| !n.contains("a:b?c") && !n.contains("clip") && !n.contains(':')), "{names:?}");
            assert!(names[0].ends_with(".MP4"), "{names:?}");
        }
    }

    /// #190: the copy of a video of a phone or a server was made with the permissions of any new
    /// file (readable by every user of the computer), under a name that can be worked out (the
    /// process number and the original's name), through a link already there.
    #[test]
    #[cfg(unix)]
    fn copy_is_private_and_follows_no_link() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = std::env::temp_dir();
        let ours = tmp.join(format!("eyecansee-ffmpeg-ours-{}", std::process::id()));
        std::fs::write(&ours, b"ours").unwrap();
        let link = tmp.join(format!("eyecansee-in-{}-linked.mp4", std::process::id()));
        std::os::unix::fs::symlink(&ours, &link).unwrap();
        let op = remote();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (mode, after) = rt.block_on(async {
            put(&op, "linked.mp4", b"the video").await;
            let input = Input::fetch(&op, "linked.mp4", (&op, ""), &progress()).await.unwrap();
            let mode = std::fs::metadata(&input.file).unwrap().permissions().mode() & 0o777;
            println!("{}: permissions {mode:o}", input.file.display());
            (mode, std::fs::read(&ours).unwrap())
        });
        println!("our file now holds {:?}", String::from_utf8_lossy(&after));
        let _ = (std::fs::remove_file(&link), std::fs::remove_file(&ours));
        assert_eq!(after, b"ours", "the copy was written through a link, over another file");
        assert_eq!(mode & 0o077, 0, "permissions {mode:o}");
    }

    /// #190: the temporary file FFmpeg writes a new file into (it opens one there with `-y`)
    /// must be readable by its owner only.
    #[test]
    #[cfg(unix)]
    fn new_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let output = Output::new(&remote(), "new.mkv".into(), "new.mkv").unwrap();
        std::fs::File::create(&output.file).unwrap();
        let mode = std::fs::metadata(&output.file).unwrap().permissions().mode() & 0o777;
        println!("{}: permissions {mode:o}", output.file.display());
        let _ = std::fs::remove_file(&output.file);
        assert_eq!(mode & 0o077, 0, "permissions {mode:o}");
    }

    /// A new video whose name the phone refuses (24/12): said in the words of a picture of that
    /// name, or, longer than MTP holds, with the file it is; "unexpected error" before. On mtp-rs's
    /// virtual phone, a folder of this computer: it refuses what the disks here do.
    #[test]
    fn a_name_the_phone_refuses_is_said() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-ffmpeg-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("DCIM")).unwrap();
        // A made-up serial.
        let serial = format!("eyecansee-test-ffmpeg-refused-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
        let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, ..Default::default() });
        let phone = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let refused = if cfg!(windows) { "what?.mkv".to_string() } else { format!("{}.mkv", "\u{e8}".repeat(200)) };
        let long = format!("{}.mkv", "a".repeat(251));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let got = [&refused, &long].map(|new| {
            let to = format!("Internal storage/DCIM/{new}");
            let mut output = Output::new(&phone, to.clone(), "clip.mp4").unwrap();
            std::fs::write(&output.file, b"made-up video").unwrap();
            let phases = Phases { p: progress(), count: 1 };
            let video = rt.block_on(send(&phone, std::slice::from_mut(&mut output), &phases, Ok(()), |e| failed("clip.mp4", e)));
            (video, rt.block_on(crate::replace::write_beside(&phone, &to, b"made-up picture".to_vec())).map(|_| ()))
        });
        let left = std::fs::read_dir(root.join("DCIM")).unwrap().count();
        drop((phone, rt));
        unregister_virtual_device(device.location_id);
        std::fs::remove_dir_all(&root).unwrap();
        let [(video, picture), (too_long, _)] = got;
        assert_eq!(picture, Err((crate::mtp::NAME_REFUSED, refused)));
        assert_eq!(video, picture);
        assert_eq!(too_long, Err(("batch-failed", "clip.mp4: error-name-too-long\u{1}255".to_string())));
        assert_eq!(left, 0, "left on the phone");
    }

    #[test]
    fn errors_and_cancel_leave_nothing() {
        let (op, out) = (remote(), remote());
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            put(&op, "clip-cancel.mp4", b"the video").await;
            let p = progress();
            // All that is there, hidden names too.
            let Store::Dal(there) = &out else { unreachable!() };
            let sent = async || there.list("").await.unwrap().into_iter().map(|e| e.path().to_string()).filter(|p| p != "/").collect::<Vec<_>>();
            let input = Input::fetch(&op, "clip-cancel.mp4", (&out, ""), &p).await.unwrap();
            // ffmpeg failed: nothing sent, the temporary file removed.
            let mut output = Output::new(&out, "a.mkv".into(), "clip-cancel.mp4").unwrap();
            convert(&input, &output).unwrap();
            let r = send(&out, std::slice::from_mut(&mut output), &input.phases, Err(failed("clip-cancel.mp4", "no".into())), |e| failed("x", e)).await;
            assert_eq!(r, Err(("batch-failed", "clip-cancel.mp4: batch-failed-other\u{1}".into())));
            assert!(!output.file.exists());
            assert_eq!(sent().await, Vec::<String>::new(), "FFmpeg failed");
            // Cancel before the upload: stopped, nothing half written there or here.
            let mut output = Output::new(&out, "b.mkv".into(), "clip-cancel.mp4").unwrap();
            convert(&input, &output).unwrap();
            p.cancel.store(true, Ordering::Relaxed);
            let r = send(&out, std::slice::from_mut(&mut output), &input.phases, Ok(()), |e| failed("clip-cancel.mp4", e)).await;
            assert_eq!(r, Err(("batch-failed", "clip-cancel.mp4: batch-failed-other\u{1}".into())));
            assert!(!output.file.exists());
            assert_eq!(sent().await, Vec::<String>::new(), "cancelled");
            // The copy of the original goes with it.
            let copy = input.file.clone();
            drop(input);
            assert!(!copy.exists());
            // Cancelled as it is downloaded: the copy started for it removed (known among those of
            // the other tests by an extension of its own).
            put(&op, "clip.halfcopy", b"the video").await;
            assert!(Input::fetch(&op, "clip.halfcopy", (&out, ""), &p).await.is_err());
            let left: Vec<_> = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with(&format!("{}-in-{}-", crate::test_copy::NAME, std::process::id())) && n.ends_with(".halfcopy")).collect();
            assert_eq!(left, Vec::<String>::new(), "a half copy left");
        });
    }

    /// VIDTRO: the original can no longer be read half way (a stick pulled out): FFmpeg writes what it
    /// has, says so and ends with 0. The file fails with its name, no new file is left, neither its
    /// own nor the hidden one, and the original is as it was. The same FFmpeg without that line: kept.
    /// VIDMOT: with a reason that may be of a damaged file, kept when the original is read again to its end,
    /// also in its copy from a phone or a server; not when it went meanwhile.
    #[cfg(unix)]
    #[test]
    fn an_original_not_read_to_its_end_leaves_no_new_file() {
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::write(dir.join("a.mp4"), b"first half, second half").unwrap();
        let op = local(&dir);
        let made = |from: &Store, line: &str, after: &str| {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let input = Input::fetch(from, "a.mp4", (&op, "out/"), &progress()).await.unwrap();
                let mut output = Output::free(&op, "out/", "a.mkv", "a.mp4", false).await.unwrap();
                // The new file last, as the program gives it to FFmpeg (`Input::ffmpeg`); none when the
                // original is only read again.
                let script = format!("echo \"$0\" >&2; [ \"$3\" = -c ] && exit; head -c 10 \"$2\" > \"$3\"; {after}");
                let args = vec!["-c".into(), script, line.into(), "-i".into(), input.file.to_string_lossy().into_owned(), output.file.to_string_lossy().into_owned()];
                let r = input.ffmpeg(Path::new("sh"), args).await.map_err(|e| failed("a.mp4", e));
                assert_eq!(std::fs::read(&output.file).unwrap(), b"first half", "the made-up FFmpeg did not write");
                send(&op, std::slice::from_mut(&mut output), &input.phases, r, |e| failed("a.mkv", e)).await
            })
        };
        let left = || std::fs::read_dir(dir.join("out")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
        let unsure = "[in#0/mov,mp4,m4a,3gp,3g2,mj2 @ 0x5] Error during demuxing: Invalid argument";
        let cut = (made(&op, "[in#0/mov,mp4,m4a,3gp,3g2,mj2 @ 0x5] Error during demuxing: Input/output error", "true"), left());
        let went = (made(&op, unsure, "mv \"$2\" \"$2.away\""), left());
        std::fs::rename(dir.join("a.mp4.away"), dir.join("a.mp4")).unwrap();
        let server = remote();
        tokio::runtime::Runtime::new().unwrap().block_on(put(&server, "a.mp4", b"first half, second half"));
        let again = || {
            let names = left();
            names.iter().for_each(|n| std::fs::remove_file(dir.join("out").join(n)).unwrap());
            names
        };
        let kept = [(&op, "nothing wrong"), (&op, unsure), (&server, unsure)].map(|(from, line)| (made(from, line, "true"), again()));
        let original = std::fs::read(dir.join("a.mp4")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(cut, (Err(("batch-failed", "a.mp4: batch-failed-unreadable\u{1}".to_string())), Vec::new()));
        assert_eq!(went, cut, "gone meanwhile");
        for kept in kept {
            assert_eq!(kept, (Ok(()), vec!["a.mkv".to_string()]));
        }
        assert_eq!(original, b"first half, second half");
    }

    /// Piero, 27/12: FFmpeg writes on a disk pulled out meanwhile, its folder gone: said so, and nothing
    /// is tried again there; as before where the folder is still there. A made-up FFmpeg.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_disk_pulled_out_under_ffmpeg_is_said() {
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-pulled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("disk")).unwrap();
        std::fs::write(dir.join("a.mp4"), b"a video").unwrap();
        let op = local(&dir);
        let mut input = tokio::runtime::Runtime::new().unwrap().block_on(Input::fetch(&op, "a.mp4", (&op, "disk/"), &progress())).unwrap();
        let mut made = |pull: &str| {
            let script = format!("{pull}; echo 'av_interleaved_write_frame(): Input/output error' >&2; for i in 1 2 3 4 5 6 7 8 9; do echo \"made up $i\" >&2; done; exit 1");
            let args = vec!["-c".into(), script, "sh".into(), dir.join("disk/new.mkv").to_string_lossy().into_owned()];
            let r = tokio::runtime::Runtime::new().unwrap().block_on(input.ffmpeg(Path::new("sh"), args));
            let (e, again) = (r.clone().unwrap_err(), input.again_on_stick(&r));
            (input.filled(&e), again, failed("new.mkv", e))
        };
        let (failing, pulled) = (made("true"), made("rm -r \"$(dirname \"$1\")\""));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((failing.0, failing.1), (false, false));
        assert_eq!(failing.2.1, format!("new.mkv: {}\u{1}", crate::fault::JOB_FAILED_OTHER));
        assert_eq!((pulled.0, pulled.1), (true, false), "(nothing tried again, not made again)");
        for (lang, said) in [("en", "new.mkv: the disk was disconnected"), ("it", "new.mkv: il disco è stato scollegato")] {
            assert_eq!(crate::i18n::I18n::new(lang).error(pulled.2.0, &pulled.2.1), said);
        }
    }

    /// The "command" run as ffmpeg is: `cp` in place of FFmpeg, and `false` for one that fails.
    #[cfg(unix)]
    #[test]
    fn the_command_run() {
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-command-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.wav"), b"sound").unwrap();
        let op = local(&dir);
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let input = Input::fetch(&op, "a.wav", (&op, ""), &progress()).await.unwrap();
            let output = Output::new(&op, "b.flac".into(), "a.wav").unwrap();
            let args = vec![input.file.to_string_lossy().into_owned(), output.file.to_string_lossy().into_owned()];
            input.ffmpeg(Path::new("cp"), args).await.unwrap();
            assert!(input.ffmpeg(Path::new("false"), Vec::new()).await.is_err());
            input.phases.p.cancel.store(true, Ordering::Relaxed);
            assert_eq!(input.ffmpeg(Path::new("true"), Vec::new()).await, Err("cancelled".into()));
        });
        assert_eq!(std::fs::read(dir.join("b.flac")).unwrap(), b"sound");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
