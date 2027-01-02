//! Export as a 3D model while it runs (#312): the models read, written and put in place one after
//! the other in the background, with how far it is in a box in the corner, as a copy's
//! (`file_dialogs::transfer_window`): the model under way (N of M), a bar, and Cancel, which
//! stops the model being written (its file removed) and those still to come. Its Cancel is
//! reached with F6 and Tab as the other boxes' (`box_keys`).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::App;
use crate::model_export::Kind;
use crate::source::Store;

/// The detail of a model not exported because Cancel was pressed: not said as a failure.
pub(crate) const CANCELLED: &str = "\u{1}cancelled";

/// Where the model under way is, in thousandths of its part of the bar: read, then turned into
/// the new format (`model_export::export_file`), then written.
const READ: f32 = 0.05;
const BUILT: f32 = 0.7;

/// The pieces a new file is written in: Cancel is seen between two of them.
const CHUNK: usize = if cfg!(test) { 4096 } else { 8 << 20 };

/// What an export did with one model: its new file, the original and what to say of the new
/// file; or the original and why not.
pub(crate) type Exported = Result<(String, String, Vec<&'static str>), (String, String)>;

/// How far an export is: the models done of all, the one under way and how far it is, and Cancel.
#[derive(Default)]
pub(crate) struct Progress {
    pub(crate) total: AtomicUsize,
    pub(crate) done: AtomicUsize,
    /// Of the model under way, in thousandths.
    pub(crate) part: AtomicU32,
    pub(crate) current: Mutex<String>,
    pub(crate) cancel: AtomicBool,
    /// Called after each piece written: the tests stop an export there.
    #[cfg(test)]
    pub(crate) on_chunk: Mutex<Option<OnChunk>>,
    /// Called before each file of a model gets its name.
    #[cfg(test)]
    pub(crate) on_name: Mutex<Option<OnChunk>>,
}

#[cfg(test)]
pub(crate) type OnChunk = Box<dyn Fn(&Progress) + Send>;

impl Progress {
    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// The model under way at `f` (0 to 1) of the stretch from `from` to `to` of its part.
    fn at(&self, from: f32, to: f32, f: f32) {
        self.part.store(((from + (to - from) * f.clamp(0.0, 1.0)) * 1000.0) as u32, Ordering::Relaxed);
    }

    /// The whole export, 0 to 1, for the bar.
    pub(crate) fn fraction(&self) -> f32 {
        let (done, total) = (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed).max(1));
        ((done as f32 + self.part.load(Ordering::Relaxed) as f32 / 1000.0) / total as f32).min(1.0)
    }
}

/// One export at a time: a second one waits for the first, so the box shows one model at a time.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The models `jobs` (original, new file) exported as `kind`, one after the other, each told to
/// `send` once done, also those Cancel left out (`CANCELLED`). With the phone gone or answering
/// nothing (`mtp::stops`) those left are not tried: each ends with that error (P267).
pub(crate) async fn run(op: Store, jobs: Vec<(String, String)>, kind: Kind, p: Arc<Progress>, send: impl Fn(Exported)) {
    let _turn = ONE_AT_A_TIME.lock().await;
    let mut gone: Option<String> = None;
    for (path, to) in jobs {
        if let Some(e) = &gone {
            p.done.fetch_add(1, Ordering::Relaxed);
            send(Err((path, e.clone())));
            continue;
        }
        // Asked of the folder too: the grid may not have read it yet, and a file of that name
        // (the original itself, exported into its own format) is never written over.
        let to = free_in_folder(&op, to).await;
        if !p.stopped() {
            *p.current.lock().unwrap() = crate::source::name(&path).to_string();
            p.part.store(0, Ordering::Relaxed);
        }
        let r = if p.stopped() { Err(CANCELLED.to_string()) } else { one(&op, &path, &to, kind, &p).await };
        let r = match r {
            // Cancelled: nothing more is asked, not even whether the phone is there.
            Err(e) if !p.stopped() => {
                gone = crate::mtp::stops(&[&op], &("error-detail", e.clone())).await.map(|(_, why)| why);
                Err(gone.clone().unwrap_or(e))
            }
            r => r,
        };
        p.done.fetch_add(1, Ordering::Relaxed);
        p.part.store(0, Ordering::Relaxed);
        send(r.map(|(to, notes)| (to, path.clone(), notes)).map_err(|e| (path, e)));
    }
}

/// One model read, turned into `kind` and written as `to`, with the files that go next to it
/// (an OBJ's materials and pictures) before it; the path written (`to`, or the next free name
/// when a file took `to` during the export, D17) and what to say of the new file.
async fn one(op: &Store, path: &str, to: &str, kind: Kind, p: &Arc<Progress>) -> Result<(String, Vec<&'static str>), String> {
    let bytes = op.read(path).await.map_err(|(_, detail)| detail)?;
    p.at(0.0, READ, 1.0);
    let (sibling, local, name, q) = (crate::loader::siblings(op.clone(), path.to_string()), crate::occt::local(op, path), path.to_string(), p.clone());
    let free = free_names(op.clone(), to);
    let stem = crate::source::name(to).rsplit_once('.').map_or(crate::source::name(to), |(s, _)| s).to_string();
    let made = tokio::task::spawn_blocking(move || {
        let tick = |f: f32| {
            q.at(READ, BUILT, f);
            !q.stopped()
        };
        let beside = crate::model_export::Beside { stem: &stem, free: &free };
        // A CAD model's parts and its engine too: Cancel does not wait for them.
        let stopped = q.clone();
        let made = || crate::model_export::export_file(&bytes, &name, &sibling, kind, &tick, &beside);
        crate::occt_engine::stopping_when(move || stopped.stopped(), || crate::occt::from_file(local, made))
    });
    let (made, notes) = made.await.unwrap_or_else(|e| Err(e.to_string())).map_err(|e| if p.stopped() { CANCELLED.to_string() } else { e })?;
    let total = (made.beside.iter().map(|(_, d)| d.len()).sum::<usize>() + made.main.len()).max(1) as f32;
    let span = |at: usize, len: usize| (BUILT + (1.0 - BUILT) * at as f32 / total, BUILT + (1.0 - BUILT) * (at + len) as f32 / total);
    let (mut at, mut pieces) = (0, Pieces { op, dir: crate::source::parent(to), all: Vec::new() });
    // The names beside are written inside the model (`mtllib`, `map_Kd`): one taken meanwhile
    // stops the export, nothing written over. The model, the last, may get another one.
    for (name, data) in made.beside {
        let (path, len) = (format!("{}{name}", pieces.dir), data.len());
        if let Err(e) = pieces.write(path, data.into(), p, span(at, len)).await {
            return Err(pieces.undo(e).await);
        }
        at += len;
    }
    let main = bytes::Bytes::from(made.main);
    let ended = async {
        pieces.write_free(to.to_string(), main.clone(), p, span(at, main.len())).await?;
        pieces.name(p).await
    };
    match ended.await {
        Ok(to) => Ok((to, notes)),
        Err(e) => Err(pieces.undo(e).await),
    }
}

/// The files of one model: the model, last, and those next to it, which are nothing without it. All
/// are written whole under hidden names first (`replace::stage`); then they get their names one
/// right after the other. EyeCanSee killed while they are written leaves none of them.
struct Pieces<'a> {
    op: &'a Store,
    dir: String,
    /// Each with its hidden path, until it has its name.
    all: Vec<(String, Option<String>)>,
}

impl Pieces<'_> {
    async fn write(&mut self, path: String, data: bytes::Bytes, p: &Arc<Progress>, span: (f32, f32)) -> Result<(), String> {
        let hidden = write(self.op, &path, data, p, span).await?;
        self.all.push((path, hidden));
        Ok(())
    }

    /// `write`, under the next free name when `path` is taken.
    async fn write_free(&mut self, mut path: String, data: bytes::Bytes, p: &Arc<Progress>, span: (f32, f32)) -> Result<(), String> {
        for _ in 1..crate::replace::BESIDE_TRIES {
            match self.write(path.clone(), data.clone(), p, span).await {
                Err(e) if e.starts_with(TAKEN) => path = self.next(&path).await?,
                r => return r,
            }
        }
        self.write(path, data, p, span).await
    }

    /// The name of the model when `path` was taken meanwhile: the first one free now.
    async fn next(&self, path: &str) -> Result<String, String> {
        let taken = self.op.names(&self.dir).await.map_err(|(_, detail)| detail)?;
        let to = format!("{}{}", self.dir, self.op.free_name(&taken, path.strip_prefix(&self.dir).unwrap_or(path)));
        log!("export: {path:?} taken meanwhile, written as {to:?}");
        Ok(to)
    }

    /// Each file given its name, the model last: its path. Cancel is seen before each.
    async fn name(&mut self, p: &Arc<Progress>) -> Result<String, String> {
        let last = self.all.len() - 1;
        // All whole, and nothing one without the other: closed by force from here on, some have their names
        // and the others are not to go.
        for hidden in self.all.iter().filter(|_| last > 0).filter_map(|(_, hidden)| hidden.as_ref()) {
            crate::job_log::over(self.op, hidden);
        }
        for i in 0..=last {
            #[cfg(test)]
            if let Some(f) = &*p.on_name.lock().unwrap() {
                f(p);
            }
            if p.stopped() {
                return Err(CANCELLED.to_string());
            }
            let mut tries = 1;
            while let (path, Some(hidden)) = self.all[i].clone() {
                match crate::replace::call(self.op, &path, &hidden).await {
                    Ok(()) => self.all[i].1 = None,
                    Err(("error-exists", _)) if i == last && tries < crate::replace::BESIDE_TRIES => self.all[i].0 = self.next(&path).await?,
                    Err(e) => return Err(said(e)),
                }
                tries += 1;
            }
        }
        let to = self.all[last].0.clone();
        crate::replace::on_disk(self.op, &to).await;
        Ok(to)
    }

    /// `e`, with the files written so far removed, those that have their names too: nothing of a
    /// model half there.
    async fn undo(self, e: String) -> String {
        for (path, hidden) in self.all {
            let gone = self.op.delete(hidden.as_ref().unwrap_or(&path), crate::source::Deletion::Permanent).await;
            log!("export: {path:?} removed after {e:?}: {gone:?}");
            if let Some(hidden) = hidden {
                crate::job_log::ended(self.op, &hidden).await;
            }
        }
        e
    }
}

/// An error of a new file as `one` gives it: a name taken as `TAKEN` and the name.
fn said((id, detail): crate::source::Error) -> String {
    if id == "error-exists" { format!("{id}\u{1}{detail}") } else { detail }
}

/// `to`, or the next free name in its folder when a file has that name.
async fn free_in_folder(op: &Store, to: String) -> String {
    let dir = crate::source::parent(&to);
    let mut given = std::collections::HashSet::new();
    let mut name = crate::source::name(&to).to_string();
    while op.exists(&format!("{dir}{name}")).await {
        given.insert(name.clone());
        name = op.free_name(&given, crate::source::name(&to));
    }
    format!("{dir}{name}")
}

/// Free names in the folder of `to` for the files next to it, asked of the folder itself: a
/// file already there is never written over (the user's `a.png` next to `a.glb`), nor `to`,
/// nor a name given before. A name taken gets "_2", "_3"…: no spaces next to an OBJ (#340).
fn free_names(op: Store, to: &str) -> impl Fn(&str) -> String + Send + 'static {
    let rt = tokio::runtime::Handle::current();
    let dir = crate::source::parent(to);
    let given = Mutex::new(std::collections::HashSet::from([crate::source::name(to).to_lowercase()]));
    move |wanted| {
        let mut given = given.lock().unwrap();
        let (stem, ext) = wanted.rsplit_once('.').map_or((wanted, String::new()), |(s, e)| (s, format!(".{e}")));
        let names = std::iter::once(wanted.to_string()).chain((2..).map(|n| format!("{stem}_{n}{ext}")));
        let free = |name: &String| !given.contains(&name.to_lowercase()) && !rt.block_on(op.exists(&format!("{dir}{name}")));
        let name = names.into_iter().find(free).unwrap_or_default();
        given.insert(name.to_lowercase());
        name
    }
}

/// The start of the error of a name taken since it was found free (`TAKEN` + "\u{1}" + name, said
/// as `error-exists`).
const TAKEN: &str = "error-exists\u{1}";

/// `data` written as the new file `to` in pieces, telling how far along `span` of the model's
/// part; at Cancel the file is removed, as a write that fails (`replace::write_file`), and the
/// error is `CANCELLED`. A file that took `to` since its name was found free is never written
/// over (D17): the error starts with `TAKEN`. Its hidden path, until it gets its name; `None` where
/// it has it already (`replace::stage`).
async fn write(op: &Store, to: &str, data: bytes::Bytes, p: &Arc<Progress>, span: (f32, f32)) -> Result<Option<String>, String> {
    let size = data.len() as u64;
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    let feed = async move {
        let mut at = 0;
        while at < data.len() {
            if p.stopped() {
                let _ = tx.send(Err(std::io::Error::other("cancelled"))).await;
                return true;
            }
            let end = (at + CHUNK).min(data.len());
            if tx.send(Ok(data.slice(at..end))).await.is_err() {
                return false;
            }
            at = end;
            p.at(span.0, span.1, at as f32 / data.len() as f32);
            #[cfg(test)]
            if let Some(f) = &*p.on_chunk.lock().unwrap() {
                f(p);
            }
        }
        false
    };
    let (written, cancelled) = tokio::join!(Box::pin(crate::replace::stage(op, to, size, rx)), feed);
    match written {
        Err(_) if cancelled => Err(CANCELLED.to_string()),
        r => r.map_err(said),
    }
}

impl App {
    /// The box of an export under way, in the bottom right corner above the others
    /// (`box_keys::offset`): the model under way, N of M, the bar and Cancel.
    pub(crate) fn export_window(&mut self, ctx: &egui::Context) {
        let Some(p) = self.export_said.progress() else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        let (done, total) = (p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed));
        let counts = self.i18n.t_args("model-export-counts", &[("n", &(done + 1).min(total).to_string()), ("total", &total.to_string())]);
        let current = p.current.lock().unwrap().clone();
        let stopping = p.stopped();
        let shown = egui::Window::new(self.i18n.t("model-export-running"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, crate::box_keys::offset(ctx, "export"))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.add(egui::Label::new(egui::RichText::new(current).strong()).truncate());
                ui.label(counts);
                ui.scope(|ui| {
                    ui.visuals_mut().extreme_bg_color = ui.visuals().widgets.inactive.bg_fill;
                    let fill = crate::theme::accent(ui.visuals());
                    ui.add(egui::ProgressBar::new(p.fraction()).fill(fill).desired_height(16.0).show_percentage());
                });
                if stopping {
                    ui.label(self.i18n.t("batch-stopping"));
                } else {
                    // Reached with F6 and Tab, as Cancel of a copy (`box_keys`).
                    let cancel = ui.button(self.i18n.t("delete-no"));
                    crate::box_keys::mark(&cancel);
                    if cancel.clicked() {
                        log!("export: Cancel pressed, {done} of {total} done");
                        p.cancel.store(true, Ordering::Relaxed);
                    }
                }
            });
        if let Some(r) = shown {
            crate::box_keys::drawn(ctx, "export", r.response.rect.height());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A binary STL of `n` triangles in a row.
    fn stl(n: usize) -> Vec<u8> {
        let mut out = vec![0u8; 80];
        out.extend((n as u32).to_le_bytes());
        for i in 0..n {
            let x = i as f32;
            for f in [0.0, 0.0, 1.0, x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x, 1.0, 0.0] {
                out.extend(f32::to_le_bytes(f));
            }
            out.extend([0, 0]);
        }
        out
    }

    /// The export of `names` (STL, in a folder of their own) as OBJ, with `on_chunk` called after
    /// each piece written: what each model gave, the files left in the folder, the progress.
    fn export(folder: &str, names: &[&str], on_chunk: impl Fn(&Progress) + Send + 'static) -> (Vec<Exported>, Vec<String>, Arc<Progress>) {
        let files = names.iter().map(|n| (format!("{n}.stl"), stl(300))).collect();
        let jobs = names.iter().map(|n| (format!("{n}.stl"), format!("{n}.obj"))).collect();
        export_in(folder, files, jobs, on_chunk)
    }

    /// As `export`, from the folder with `files` in it, the models `jobs` (original, new file).
    fn export_in(folder: &str, files: Vec<(String, Vec<u8>)>, jobs: Vec<(String, String)>, on_chunk: impl Fn(&Progress) + Send + 'static) -> (Vec<Exported>, Vec<String>, Arc<Progress>) {
        let (got, files, p) = export_named(folder, files, jobs, on_chunk, |_| {});
        (got, files.into_keys().collect(), p)
    }

    /// The folder of a test's export.
    fn folder_of(folder: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("eyecansee-export-job-{folder}-{}", std::process::id()))
    }

    /// As `export_in`, with `on_name` called before each file gets its name, and the files left with
    /// what is in them.
    fn export_named(
        folder: &str,
        files: Vec<(String, Vec<u8>)>,
        jobs: Vec<(String, String)>,
        on_chunk: impl Fn(&Progress) + Send + 'static,
        on_name: impl Fn(&Progress) + Send + 'static,
    ) -> (Vec<Exported>, std::collections::BTreeMap<String, Vec<u8>>, Arc<Progress>) {
        let dir = crate::test_folders::Scratch::new(&format!("eyecansee-export-job-{folder}"));
        for (name, data) in files {
            std::fs::write(dir.join(name), data).unwrap();
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let p = Arc::new(Progress::default());
        p.total.store(jobs.len(), Ordering::Relaxed);
        *p.on_chunk.lock().unwrap() = Some(Box::new(on_chunk));
        *p.on_name.lock().unwrap() = Some(Box::new(on_name));
        let got = Mutex::new(Vec::new());
        tokio::runtime::Runtime::new().unwrap().block_on(run(op, jobs, Kind::Obj, p.clone(), |r| got.lock().unwrap().push(r)));
        let files = std::fs::read_dir(&*dir).unwrap().flatten().map(|f| (f.file_name().to_string_lossy().to_string(), std::fs::read(f.path()).unwrap())).collect();
        (got.into_inner().unwrap(), files, p)
    }

    /// #312: the progress of an export of three models goes from the first to the last, each
    /// written in more than one piece with the bar going forward, and ends with all done.
    #[test]
    fn progress_from_the_first_to_the_last() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let dir = folder_of("progress");
        let (got, files, p) = export("progress", &["a", "b", "c"], move |p| {
            let model = p.current.lock().unwrap().clone();
            // Nor has it its name before it is whole (25/12).
            assert!(!dir.join(model.replace(".stl", ".obj")).exists(), "{model}: half written under its name");
            log.lock().unwrap().push((model, p.fraction()));
        });
        assert!(got.iter().all(Result::is_ok), "{got:?}");
        assert_eq!(files, ["a.obj", "a.stl", "b.obj", "b.stl", "c.obj", "c.stl"]);
        let seen = seen.lock().unwrap();
        let mut names: Vec<&str> = seen.iter().map(|(n, _)| n.as_str()).collect();
        names.dedup();
        assert_eq!(names, ["a.stl", "b.stl", "c.stl"]);
        assert!(seen.len() > 6, "each model in more than one piece: {}", seen.len());
        assert!(seen.windows(2).all(|w| w[1].1 >= w[0].1), "the bar went back: {seen:?}");
        assert_eq!((p.done.load(Ordering::Relaxed), p.fraction()), (3, 1.0));
    }

    /// #312: Cancel while the second of three models is written: its file is removed (nothing
    /// half written, nothing hidden left), the first stays, the third is not exported; both said
    /// as cancelled, not as failures.
    #[test]
    fn cancel_removes_the_file_being_written() {
        let (got, files, p) = export("cancel", &["a", "b", "c"], |p| {
            if p.done.load(Ordering::Relaxed) == 1 {
                p.cancel.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(files, ["a.obj", "a.stl", "b.stl", "c.stl"]);
        assert!(got[0].is_ok(), "{got:?}");
        assert_eq!(got[1..].iter().map(|r| r.as_ref().map_err(|(from, e)| (from.as_str(), e.as_str()))).collect::<Vec<_>>(), [Err(("b.stl", CANCELLED)), Err(("c.stl", CANCELLED))]);
        assert_eq!(p.done.load(Ordering::Relaxed), 3);
    }

    /// P267: the phone unplugged as the second of three models is read. The third is not asked for, both
    /// end with that error, and nothing of them is made.
    #[test]
    fn a_phone_gone_stops_the_export() {
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let phone = crate::mtp::unplugged::Plugged::new("export", &["DCIM/a.stl", "DCIM/b.stl", "DCIM/c.stl"].map(|f| (f, stl(300))));
        phone.goes_when(|_, path| path.ends_with("b.stl"));
        let jobs = ["a", "b", "c"].map(|n| (phone.path(&format!("DCIM/{n}.stl")), phone.path(&format!("DCIM/{n}.obj")))).to_vec();
        let (p, got) = (Arc::new(Progress::default()), Mutex::new(Vec::new()));
        p.total.store(jobs.len(), Ordering::Relaxed);
        tokio::runtime::Runtime::new().unwrap().block_on(run(phone.store.clone(), jobs, Kind::Obj, p.clone(), |r| got.lock().unwrap().push(r)));
        let got = got.into_inner().unwrap();
        assert!(got[0].is_ok(), "{got:?}");
        let failed: Vec<_> = got[1..].iter().map(|r| r.as_ref().map(drop).map_err(|(from, e)| (from.clone(), crate::mtp::in_words(e)))).collect();
        assert_eq!(failed, ["DCIM/b.stl", "DCIM/c.stl"].map(|f| Err((phone.path(f), Some(crate::mtp::DISCONNECTED)))));
        assert!(!phone.asked().is_empty() && phone.asked().iter().all(|a| a.ends_with("b.stl")), "{:?}", phone.asked());
        let mut files: Vec<_> = std::fs::read_dir(phone.file("DCIM")).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect();
        files.sort();
        assert_eq!((files, p.done.load(Ordering::Relaxed)), (["a.obj", "a.stl", "b.stl", "c.stl"].map(String::from).to_vec(), 3));
    }

    /// CONVSYN (25/12): a big model for a USB stick reaches it in pieces, as a copy, and Cancel at the
    /// first of them leaves nothing there.
    #[test]
    fn on_a_stick_in_pieces_and_cancel_stops_it() {
        let dir = std::env::temp_dir().canonicalize().unwrap().join(folder_of("stick").file_name().unwrap());
        crate::stick::pretend::plug(&dir);
        let waited = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let w = waited.clone();
        crate::stick::pretend::at_waits(&dir, move || w.store(true, Ordering::Relaxed));
        let w = waited.clone();
        let (got, files, _) = export_in("stick", vec![("a.stl".into(), stl(200_000))], vec![("a.stl".into(), "a.obj".into())], move |p| {
            p.cancel.store(w.load(Ordering::Relaxed), Ordering::Relaxed);
        });
        assert!(waited.load(Ordering::Relaxed), "written in one go: {files:?}");
        assert_eq!(files, ["a.stl"]);
        assert_eq!(got.iter().map(|r| r.as_ref().map_err(|(_, e)| e.as_str()).map(|_| ())).collect::<Vec<_>>(), [Err(CANCELLED)]);
    }

    /// Audit 6.16: a model with a picture exported as OBJ in a folder that has a picture named
    /// as the model already: the user's picture stays as it was, the model's goes next to it with
    /// a free name, with the `.mtl`. Cancel while the OBJ is written removes it and the files
    /// written next to it.
    #[test]
    fn obj_files_beside_free_and_removed_at_cancel() {
        let glb = crate::model_export::export(&crate::model_export::tests::pictured(), Kind::Glb);
        let mine = b"the user's picture".to_vec();
        // The name with a space: the files next to it with "_", and "_2" for a name taken
        // (Piero, 24/11, #340).
        let files = || vec![("my a.glb".to_string(), glb.clone()), ("my_a.png".to_string(), mine.clone())];
        let jobs = || vec![("my a.glb".to_string(), "my a.obj".to_string())];
        let (got, left, _) = export_named("beside", files(), jobs(), |_| {}, |_| {});
        assert!(got[0].is_ok(), "{got:?}");
        assert!(left.keys().eq(["my a.glb", "my a.obj", "my_a.mtl", "my_a.png", "my_a_2.png"]), "{:?}", left.keys());
        assert_eq!(left["my_a.png"], mine, "the user's picture written over");
        // Stopped after the picture and the `.mtl` (a piece each), before the OBJ.
        let pieces = AtomicUsize::new(0);
        let cancel = move |p: &Progress| {
            if pieces.fetch_add(1, Ordering::Relaxed) + 1 == 2 {
                p.cancel.store(true, Ordering::Relaxed);
            }
        };
        let (got, left, _) = export_named("beside-cancel", files(), jobs(), cancel, |_| {});
        assert!(left.keys().eq(["my a.glb", "my_a.png"]), "{:?}, {got:?}", left.keys());
        assert_eq!(left["my_a.png"], mine, "the user's picture written over");
    }

    /// The files of an OBJ get their names one after the other, once all are whole. Cancel then, or
    /// the name of its `.mtl` taken by another program: none of them stays, those that had their
    /// names already too, and the file of the other program is as it was. The name of the model
    /// itself taken: the model gets the next free one.
    #[test]
    fn stopped_while_the_files_get_their_names() {
        let glb = crate::model_export::export(&crate::model_export::tests::pictured(), Kind::Glb);
        let run = |what: &'static str, at: usize, then: fn(&Progress, &std::path::Path)| {
            let dir = folder_of(what);
            let (named, seen) = (AtomicUsize::new(0), Arc::new(Mutex::new(Vec::new())));
            let log = seen.clone();
            let on_name = move |p: &Progress| {
                if named.fetch_add(1, Ordering::Relaxed) == at {
                    *log.lock().unwrap() = ["a.png", "a.mtl", "a.obj"].map(|n| dir.join(n).exists()).to_vec();
                    then(p, &dir);
                }
            };
            let (got, left, _) = export_named(what, vec![("a.glb".to_string(), glb.clone())], vec![("a.glb".to_string(), "a.obj".to_string())], |_| {}, on_name);
            let there = seen.lock().unwrap().iter().filter(|t| **t).count();
            assert_eq!(there, at, "{what}: the names given before");
            (got.into_iter().next().unwrap(), left)
        };
        for at in 0..3 {
            let (got, left) = run("names-cancel", at, |p, _| p.cancel.store(true, Ordering::Relaxed));
            assert_eq!((got.unwrap_err().1.as_str(), left.into_keys().collect()), (CANCELLED, vec!["a.glb".to_string()]), "{at}");
        }
        let (got, mut left) = run("names-taken", 1, |_, dir| {
            for n in ["a.mtl", "a.png"].iter().filter(|n| !dir.join(n).exists()) {
                std::fs::write(dir.join(n), b"theirs").unwrap();
            }
        });
        assert!(got.unwrap_err().1.starts_with(TAKEN));
        assert!(left.remove("a.glb").is_some_and(|b| b == glb));
        assert!(left.len() == 1 && left.values().all(|b| b == b"theirs"), "only the model and the other program's file, as it was: {:?}", left.keys());
        let (got, left) = run("names-model", 2, |_, dir| std::fs::write(dir.join("a.obj"), b"theirs").unwrap());
        assert_eq!(got.unwrap().0, "a (2).obj");
        assert!(left.keys().eq(["a (2).obj", "a.glb", "a.mtl", "a.obj", "a.png"]), "{:?}", left.keys());
        assert_eq!(left["a.obj"], b"theirs", "the other program's file written over");
    }

    /// D17 (16/12): the new file's name is asked of the folder before the model is converted,
    /// then written over whatever took it meanwhile (another program, another computer on a
    /// server), without the trash. Here "my a.obj" made while the files beside it are written
    /// (the picture, then the `.mtl`): it stays as it was.
    #[test]
    fn a_name_taken_during_the_export_is_never_written_over() {
        let glb = crate::model_export::export(&crate::model_export::tests::pictured(), Kind::Glb);
        let obj = folder_of("meanwhile").join("my a.obj");
        let pieces = AtomicUsize::new(0);
        let taken = move |_: &Progress| {
            if pieces.fetch_add(1, Ordering::Relaxed) + 1 == 2 {
                std::fs::write(&obj, b"made meanwhile").unwrap();
            }
        };
        let (got, left, _) = export_named("meanwhile", vec![("my a.glb".to_string(), glb)], vec![("my a.glb".to_string(), "my a.obj".to_string())], taken, |_| {});
        assert_eq!(left["my a.obj"], b"made meanwhile", "the file made meanwhile written over: {got:?}");
        assert!(matches!(&got[0], Ok((to, _, _)) if to == "my a (2).obj" && left.contains_key(to)), "{got:?}");
    }

    /// #312: a new name already taken in the folder (the grid had not read it yet: the PLY
    /// exported as PLY at once wrote over its original) is never written over: the next free
    /// name, which the end says.
    #[test]
    fn a_name_taken_is_never_written_over() {
        let files = vec![("a.stl".to_string(), stl(10)), ("a.obj".to_string(), b"mine".to_vec())];
        let (got, left, _) = export_named("taken", files, vec![("a.stl".to_string(), "a.obj".to_string())], |_| {}, |_| {});
        assert!(left.keys().eq(["a (2).obj", "a.obj", "a.stl"]), "{:?}, {got:?}", left.keys());
        assert_eq!(left["a.obj"], b"mine", "the user's file written over");
        assert!(matches!(&got[0], Ok((to, _, _)) if to == "a (2).obj"), "{got:?}");
    }
}
