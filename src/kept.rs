//! An image changed on a phone or a server (Save, the editor's copy and overwrite) is first
//! written to the app's data folder (`~/.local/share/eyecansee/edits`,
//! `%LOCALAPPDATA%\eyecansee\edits`), one folder per file, then sent: over the original, or as a
//! new file next to it (`Send`). If sending fails the original there stays as it was
//! (`replace::replace_seen`) and the changed image is still on the computer: a window says so, where it
//! is, and offers to try again, save it elsewhere or open its folder. The copy goes away only when
//! sending works, or once it is saved elsewhere whole. One still there at a later start is offered
//! again (`kept/start.rs`), as its note says (`kept/note.rs`).

use std::path::{Path, PathBuf};

use eframe::egui;

use crate::App;
use crate::replace::seen::Seen;
use crate::source::stamp::Stamp;
use crate::source::{self, Store};

pub(crate) mod note;
pub(crate) mod start;
mod start_ui;

/// A changed image that could not be sent: where it was going, where it is kept, and why.
#[derive(Clone)]
pub struct Kept {
    /// The server, which connects again by itself. `None` for a phone: holding it would keep the
    /// session that broke (`Phone::shared` would hand it out again after the phone is plugged back
    /// in), so "Try again" opens it anew from `base`.
    pub store: Option<Store>,
    /// The address of the place (`Loader`'s base), which names the kept folder.
    pub base: String,
    pub path: String,
    pub file: PathBuf,
    pub how: source::Deletion,
    /// What sending it does, again with "Try again".
    pub send: Send,
    pub error: source::Error,
    /// The phone's session it could not be sent through, not kept alive by this: "Try again"
    /// after it broke forgets it, and only it (one the folder open took anew meanwhile stays, #40).
    pub broke: std::sync::Weak<crate::mtp::Phone>,
    /// A PDF made anew with some of its pages: "Try again" too replaces only the file it was made
    /// from (`replace_pdf`).
    pub still: Option<crate::replace::Still>,
    /// The file it goes over, as it was when this was made from it: "Try again" too replaces only
    /// that one.
    pub seen: Option<Seen>,
    /// One left by an earlier start (`start.rs`): "Try again" looks at the original first, as Save
    /// did.
    pub left: Option<Box<note::Left>>,
}

/// How a kept image goes where it belongs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Send {
    /// Over the original (`replace::replace_seen`): Save in the viewer and on the grid.
    Replace,
    /// Over the original only with the original in its trash (`replace::replace_seen`, `strict`): the
    /// editor's "Overwrite the original".
    Keeping,
    /// A new file, never over another one: the editor's copy.
    Create,
    /// Over a file EyeCanSee itself wrote in this editing (the copy updated, the original
    /// overwritten again): the version replaced is deleted, not trashed (it can be made again).
    Again,
}

/// The app's data folder for kept images.
pub fn dir() -> Option<PathBuf> {
    Some(crate::component::dir()?.parent()?.join("edits"))
}

/// Phones and servers: an upload there can break off half way.
pub fn remote(store: &Store) -> bool {
    !matches!(store, Store::Dal(_))
}

/// The place `base` is a phone (a server otherwise).
pub(crate) fn on_phone(base: &str) -> bool {
    base.starts_with("mtp://")
}

/// The folder for the image `path` of the place `base`, in `root`: its name and a hash of the
/// whole address, so the same image always gets the same folder and two images with the same name
/// do not mix. `n`: from 2 on, for another version of the image while one is still kept.
fn folder(root: &Path, base: &str, path: &str, n: usize) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    (base, path).hash(&mut h);
    let number = if n > 1 { format!("-{n}") } else { String::new() };
    root.join(format!("{}-{:016x}{number}", local_name(path), h.finish()))
}

/// The name of `path` as a file on this computer, also on Windows (`source::windows_name`): the
/// characters it does not allow in a name (a phone or a server allows them) become "_", a final
/// dot or space gets a "_" after it, a name it keeps for a device ("aux.jpg") one before it; a
/// long name is cut to `KEPT_NAME` bytes, keeping its extension, so that the folder
/// "name-<hash>-<n>" fits in 255 (audit 2.29).
fn local_name(path: &str) -> String {
    let mut name: String = source::name(path).chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    if name.len() > KEPT_NAME {
        let ext = name.rsplit_once('.').map(|(_, e)| e).filter(|e| e.len() <= 16).map(|e| format!(".{e}")).unwrap_or_default();
        let mut cut = KEPT_NAME - ext.len();
        while !name.is_char_boundary(cut) {
            cut -= 1;
        }
        name = format!("{}{ext}", &name[..cut]);
    }
    if name.ends_with(['.', ' ']) {
        name.push('_');
    }
    if !source::windows_name(&name) {
        name.insert(0, '_');
    }
    name
}

/// The longest name of a kept image, in bytes: with "-" and the 16 digits of the hash its folder
/// stays within 255.
const KEPT_NAME: usize = 200;

/// Writes `data` as the image `path` of `base` in its folder in `root`, with a note saying where
/// it was going and how (`note::Note`); gives the file. Another version of it still kept there (not
/// sent, nothing chosen for it yet) is never written over: this one gets a folder of its own, the one it has
/// already before any that is free (audit 30/12 X30b.1).
/// `seen`: the original as it was when the save read it.
fn keep_in(root: &Path, base: &str, path: &str, data: &[u8], (send, how): (Send, source::Deletion), seen: Option<&Stamp>) -> std::io::Result<PathBuf> {
    let name = local_name(path);
    let numbered = |n| folder(root, base, path, n);
    // Of the folders there, those of this image: the one before them can be gone, sent.
    let first = numbered(1).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut there: Vec<usize> = std::fs::read_dir(root).into_iter().flatten().flatten().filter_map(|e| match e.file_name().to_str()?.strip_prefix(&first)? {
        "" => Some(1),
        number => number.strip_prefix('-')?.parse().ok(),
    }).collect();
    there.sort_unstable();
    let its_own = there.into_iter().map(numbered).find(|f| holds(&f.join(&name), data));
    let folder = its_own.unwrap_or_else(|| (1..).map(numbered).find(|f| !f.join(&name).exists()).expect("a folder not taken"));
    let file = folder.join(name);
    std::fs::create_dir_all(&folder)?;
    // For the user only, also made before (audit 30/12 E.52).
    [root, &folder].into_iter().for_each(crate::open_copy::private);
    let original = match note::take_seen(base, path) {
        Some(listed) => note::Original::read(seen, listed),
        // "Try again", or nothing listed: one already known to be another file stays so.
        None => match note::Note::read(&folder).map(|n| n.original).unwrap_or_default() {
            note::Original::Changed => note::Original::Changed,
            before => note::Original::read(seen, before),
        },
    };
    note::Note { base: crate::address::without_password(base), path: path.to_string(), original, send: Some(send), how: Some(how) }.write(&folder)?;
    if !file.exists() {
        note::put(&file, data)?;
    }
    Ok(file)
}

/// `file` has exactly the bytes `data`.
fn holds(file: &Path, data: &[u8]) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.len() == data.len() as u64) && std::fs::read(file).is_ok_and(|there| there == data)
}

/// `save`, the image kept as `file` in `root` gone as soon as the new file has its name for good
/// (`replace::IN_PLACE`), not once the original is gone too: EyeCanSee closed in between, the next start
/// said of a photo already there that it was not saved. `forget_in` again at the end does nothing.
async fn until_in_place<T>(root: Option<&Path>, file: Option<&Path>, save: impl Future<Output = T>) -> T {
    let kept = root.zip(file).map(|(root, file)| (root.to_path_buf(), file.to_path_buf()));
    let gone = move || {
        if let Some((root, file)) = &kept {
            forget_in(root, file);
        }
    };
    crate::replace::IN_PLACE.scope(Box::new(gone), Box::pin(save)).await
}

/// The folder of a kept image in `root`, gone once the image has been sent. Only a folder right
/// inside `root`: nothing else is ever removed.
fn forget_in(root: &Path, file: &Path) {
    if let Some(folder) = file.parent().filter(|f| f.parent() == Some(root) && f.exists()) {
        let r = std::fs::remove_dir_all(folder);
        log!("kept copy {folder:?} removed: {r:?}");
    }
}

/// `replace::replace_seen`, for a phone or a server with the image kept on the computer first: on
/// success the copy goes, on failure it stays and comes back with the error. On the computer's
/// own disks, or if the copy cannot be written, as `replace` alone.
pub(crate) async fn replace(store: &Store, base: &str, path: &str, data: Vec<u8>, how: source::Deletion, seen: &Seen) -> Result<(), (source::Error, Option<Box<Kept>>)> {
    send(store, base, path, data, how, Send::Replace, Some(seen)).await
}

/// As `replace`, sent as `send` says. `seen`: the file it goes over, `None` for a new one.
pub(crate) async fn send(store: &Store, base: &str, path: &str, data: Vec<u8>, how: source::Deletion, send: Send, seen: Option<&Seen>) -> Result<(), (source::Error, Option<Box<Kept>>)> {
    send_in(dir().filter(|_| remote(store)), store, base, path, data, how, send, seen).await
}

/// A new file `path`, never over an item already there.
async fn create(store: &Store, path: &str, data: Vec<u8>) -> Result<(), source::Error> {
    if store.names(&source::parent(path)).await?.contains(source::name(path)) {
        return Err(("error-exists", source::name(path).to_string()));
    }
    #[cfg(test)]
    crate::replace::seen::meanwhile::run(path);
    // Asked again where it goes as it is written: an item that took the name since, or one
    // with other capitals where they do not count, is not written over (D17).
    crate::replace::write_new(store, path, data).await
}

/// `replace` for a PDF made anew with some of its pages (`replace::replace_pdf`): kept on the
/// computer the same way, and only over the file it was made from. Gives where the original went.
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
pub(crate) async fn replace_pdf(store: &Store, base: &str, path: &str, data: bytes::Bytes, how: source::Deletion, still: crate::replace::Still) -> Result<Option<crate::replaced::Away>, (source::Error, Option<Box<Kept>>)> {
    replace_pdf_in(dir().filter(|_| remote(store)), store, base, path, data, how, still).await
}

async fn replace_pdf_in(root: Option<PathBuf>, store: &Store, base: &str, path: &str, data: bytes::Bytes, how: source::Deletion, still: crate::replace::Still) -> Result<Option<crate::replaced::Away>, (source::Error, Option<Box<Kept>>)> {
    let file = keep(root.clone(), base, path, data.clone(), (Send::Keeping, how), None).await;
    let sent = until_in_place(root.as_deref(), file.as_deref(), crate::replace::replace_pdf(store, path, data, how, still.clone())).await;
    settle(root, store, base, path, file, how, Send::Keeping, sent).map_err(|(e, kept)| (e, kept.map(|k| Box::new(Kept { still: Some(still), ..*k }))))
}

/// `data` kept in `root` when there is one; `None` too when it cannot be written there.
async fn keep(root: Option<PathBuf>, base: &str, path: &str, data: impl AsRef<[u8]> + std::marker::Send + 'static, sent: (Send, source::Deletion), seen: Option<Stamp>) -> Option<PathBuf> {
    let (root, at, to) = (root?, base.to_string(), path.to_string());
    tokio::task::spawn_blocking(move || keep_in(&root, &at, &to, data.as_ref(), sent, seen.as_ref())).await.ok().and_then(|r| r.inspect_err(|e| log!("keep {path:?}: {e}")).ok())
}

/// `send`, keeping the image in `root` when there is one.
#[allow(clippy::too_many_arguments)]
async fn send_in(root: Option<PathBuf>, store: &Store, base: &str, path: &str, data: Vec<u8>, how: source::Deletion, send: Send, seen: Option<&Seen>) -> Result<(), (source::Error, Option<Box<Kept>>)> {
    let file = if root.is_some() { keep(root.clone(), base, path, data.clone(), (send, how), seen.and_then(|s| s.stamp.clone())).await } else { None };
    let save = async {
        match send {
            Send::Replace => crate::replace::replace_seen(store, path, data, how, false, seen).await,
            Send::Keeping => crate::replace::replace_seen(store, path, data, how, true, seen).await,
            Send::Create => create(store, path, data).await,
            Send::Again => crate::replace::replace_seen(store, path, data, source::Deletion::Permanent, false, seen).await,
        }
    };
    let sent = until_in_place(root.as_deref(), file.as_deref(), save).await;
    settle(root, store, base, path, file, how, send, sent).map_err(|(e, kept)| (e, kept.map(|k| Box::new(Kept { seen: seen.cloned(), ..*k }))))
}

/// The end of a save whose image was kept as `file`: sent, the copy goes; not sent, it comes back
/// with the error; refused because the original is another file now, its note says so.
#[allow(clippy::too_many_arguments)]
fn settle<T>(root: Option<PathBuf>, store: &Store, base: &str, path: &str, file: Option<PathBuf>, how: source::Deletion, send: Send, sent: Result<T, source::Error>) -> Result<T, (source::Error, Option<Box<Kept>>)> {
    match (sent, file) {
        (Ok(done), Some(file)) => {
            if let Some(root) = &root {
                forget_in(root, &file);
            }
            Ok(done)
        }
        (Ok(done), None) => Ok(done),
        (Err(e), file) => {
            if let Some(file) = file.as_ref().filter(|_| [true, false].map(crate::save_back::pages::changed).contains(&e.0)) {
                note::original_changed(file);
            }
            log!("save {path:?} failed, kept as {file:?}");
            let kept = file.map(|file| Box::new(Kept { store: (!matches!(store, Store::Mtp(_))).then(|| store.clone()), base: base.to_string(), path: path.to_string(), file, how, send, error: e.clone(), broke: session(store), still: None, seen: None, left: None }));
            Err((e, kept))
        }
    }
}

/// "Try again" of `k`, its image `data` read from the computer, sent to `store`.
pub(crate) async fn again(store: &Store, k: &Kept, data: Vec<u8>) -> Result<(), (source::Error, Option<Box<Kept>>)> {
    match &k.still {
        Some(still) => replace_pdf(store, &k.base, &k.path, data.into(), k.how, still.clone()).await.map(|_| ()),
        None => send(store, &k.base, &k.path, data, k.how, k.send, k.seen.as_ref()).await,
    }
}

/// The phone's session of `store`, not kept alive (`Kept::broke`).
fn session(store: &Store) -> std::sync::Weak<crate::mtp::Phone> {
    match store {
        Store::Mtp(phone) => std::sync::Arc::downgrade(phone),
        _ => std::sync::Weak::new(),
    }
}

/// Where "Try again" sends a kept image: the server, or the phone in use (`Phone::shared`), the
/// session that broke forgotten first.
pub(crate) fn retry_store(k: &Kept) -> Result<Store, source::Error> {
    if let Some(store) = &k.store {
        return Ok(store.clone());
    }
    forget_broken(k);
    source::open(&k.base).map(|s| s.op)
}

/// The phone's session that broke while `k` was sent, forgotten.
fn forget_broken(k: &Kept) {
    if k.error.0 == crate::mtp::DISCONNECTED
        && let Some(phone) = k.broke.upgrade()
    {
        phone.forget_session();
    }
}

/// The messages at the end of "Try again" of a kept image (`Loader::replace_kept`): sent through
/// the phone opened anew (`renewed`, the session that broke forgotten), first that session, for
/// the folder open on the phone, which kept the old one (`Msg::Renewed`, #40), then the end of
/// the save, which reads that folder again.
pub(crate) fn retried(base: &str, path: String, renewed: Option<Store>, r: Result<(), (source::Error, Option<Box<Kept>>)>) -> Vec<crate::loader::Msg> {
    let renewed = renewed.filter(|_| r.is_ok()).map(|store| crate::loader::Msg::Renewed(base.to_string(), store));
    renewed.into_iter().chain([crate::loader::replaced(base.to_string(), path, r)]).collect()
}

/// The text of the window of a kept image (Markdown): its name, the error said plainly, that the
/// original is as it was (not when the file or its folder was not found there: EyeCanSee cannot
/// tell), and the folder on this computer that holds the changed image; and that
/// folder.
fn kept_text(i18n: &crate::i18n::I18n, k: &Kept) -> (String, String) {
    let place = match (k.pdf(), on_phone(&k.base)) {
        (false, true) => "kept-failed-phone",
        (false, false) => "kept-failed-server",
        (true, true) => "pdfpages-kept-phone",
        (true, false) => "pdfpages-kept-server",
    };
    let (id, detail) = &k.error;
    let mut error = i18n.error_md_apart(crate::fault::tried_once(id), detail);
    if !crate::fault::said_not_there(&k.error) {
        let original = if on_phone(&k.base) { "kept-original-phone" } else { "kept-original-server" };
        error = format!("{error}\n\n{}", i18n.t(original));
    }
    let folder = crate::win_root::said(k.file.parent().unwrap_or(&k.file).to_path_buf());
    let text = i18n.t_args(place, &[("name", &crate::save_dialogs::md(source::name(&k.path))), ("error", &error), ("folder", &format!("**{}**", crate::save_dialogs::md(&folder)))]);
    (text, folder)
}

impl Kept {
    /// A PDF: its window says so.
    fn pdf(&self) -> bool {
        self.still.is_some() || pdf(&self.path)
    }
}

/// `path` is a PDF, by its name.
fn pdf(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".pdf")
}

#[derive(Clone, Copy)]
enum Choice {
    Retry,
    SaveAs,
    Folder,
}

impl App {
    /// Before a save over `path` of the place `base`: its original as its folder was listed, for
    /// the note of the version kept, where what the save read does not tell (`Original::read`).
    pub(crate) fn note_original(&self, base: &str, path: &str) {
        // On this computer's own disks nothing is kept (`remote`).
        if !base.contains("://") {
            return;
        }
        let listing = self.listings.get(&source::parent(path)).filter(|_| base == self.base).and_then(|l| l.as_ref().ok());
        note::saw(base, path, listing.and_then(|l| l.files.iter().find(|f| f.path == path)));
    }

    /// A save that did not reach the phone or server, its image kept: the window, then the usual
    /// end of a save.
    pub(crate) fn on_not_replaced(&mut self, ctx: &egui::Context, kept: Box<Kept>) {
        let (base, path, error) = (kept.base.clone(), kept.path.clone(), kept.error.clone());
        self.kept.push(*kept);
        self.on_replaced(ctx, &base, path, Err(error));
    }

    /// The first kept image: what happened, where it is, and what can be done. A message as the
    /// others that say something failed: the warning triangle, and Copy (it was drawn as a
    /// question, without them; the error is what a report needs).
    pub(crate) fn kept_window(&mut self, ctx: &egui::Context) {
        let Some(k) = self.kept.first().cloned() else { return };
        let (text, folder) = kept_text(&self.i18n, &k);
        let t = |id| self.i18n.t(id);
        // Esc closes; Enter presses the highlighted button (`confirm::buttons`).
        let mut answer = crate::confirm::answer(ctx, &mut self.key_answer, "kept").and_then(|enter| (!enter).then_some(None));
        let choices = [(t("kept-retry"), self.loader.is_some(), Some(Choice::Retry)), (t("menu-save-copy"), true, Some(Choice::SaveAs)), (t("kept-open-folder"), true, Some(Choice::Folder)), (t("notice-close"), true, None)];
        let head = crate::save_dialogs::Head { title: &t(if k.pdf() { "pdfpages-kept-title" } else { "kept-title" }), warning: true };
        crate::save_dialogs::message(ctx, "kept", head, &text, &t("notice-copy"), |ui| {
            // Try again highlighted: it repeats a save already confirmed (#311).
            let labels: Vec<(String, bool)> = choices.iter().map(|(l, on, _)| (l.clone(), *on)).collect();
            if let Some(i) = crate::ask_look::buttons(ui, "kept", &labels, 0, &[]) {
                answer = choices.into_iter().nth(i).map(|(_, _, c)| c);
            }
        });
        match answer {
            Some(Some(Choice::Retry)) if self.told_held(&k.base, &k.path) => {}
            Some(Some(Choice::Retry)) if k.left.is_some() => {
                forget_broken(&k);
                self.kept_start_send(ctx, k.left.into_iter().map(|l| *l).collect());
            }
            Some(Some(Choice::Retry)) => {
                self.kept.remove(0);
                if self.loader.is_some() {
                    self.saving.begin_as(&k.base, k.path.clone(), k.send == Send::Create);
                }
                if let Some(loader) = &self.loader {
                    log!("save {:?}: again from {:?}", k.path, k.file);
                    // The editor's copy: shown once it is there, as after a Save that went well; not
                    // the file of that path of another place, open since.
                    if matches!(k.send, Send::Create | Send::Again) && self.place_open(&k.base) {
                        self.select_after = Some(k.path.clone());
                    }
                    loader.replace_kept(k);
                }
            }
            // The window stays until the copy is written whole (`on_kept_saved`).
            Some(Some(Choice::SaveAs)) => self.save_kept_as(ctx, k.file),
            Some(Some(Choice::Folder)) => open_path(Path::new(&folder)),
            Some(None) => {
                self.kept.remove(0);
            }
            None => {}
        }
    }

    /// The system window to choose where a kept image goes. Written there whole and read again, it
    /// is no longer kept (D213); otherwise it stays, and so does its window.
    fn save_kept_as(&self, ctx: &egui::Context, file: PathBuf) {
        let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let dialog = crate::window_parent::file_dialog().set_title(self.i18n.t("menu-save-copy")).set_file_name(name);
        let dialog = match std::env::home_dir() {
            Some(home) => dialog.set_directory(home),
            None => dialog,
        };
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let Some(to) = dialog.save_file().await else { return };
            let to = to.path().to_path_buf();
            // Off the threads of the runtime: an error of a disk may be waited on (`stick::told`).
            let (from, dest) = (file.clone(), to.clone());
            let work = move || dir().ok_or_else(|| said(std::io::ErrorKind::NotFound.into())).and_then(|root| moved_out(&root, &from, &dest)).map(|()| dest.display().to_string());
            let r = tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| Err(("error-detail", e.to_string())));
            log!("kept copy {file:?} saved as {to:?}: {r:?}");
            let _ = tx.send(crate::loader::Msg::KeptSaved(file, to, r));
            ctx.request_repaint();
        });
    }

    pub(crate) fn on_kept_saved(&mut self, file: &Path, asked: &Path, r: Result<String, source::Error>) {
        match r {
            Ok(to) => {
                self.kept.retain(|k| k.file != file);
                self.kept_start.forget(file);
                self.tell_saved_as("kept-saved-title", "kept-saved", &to);
            }
            Err((id, detail)) => self.say_failed(&[asked.display().to_string()], self.i18n.save_failed(&(id, detail))),
        }
    }
}

/// The kept `file` of `root` saved as `to`: copied whole, both read again, and only then no longer
/// kept. One saved inside `root` itself stays: its folder would go with it.
fn moved_out(root: &Path, file: &Path, to: &Path) -> Result<(), source::Error> {
    copy_whole(file, to)?;
    checked(root, file, to).map_err(said)
}

/// An error of the disk, as `I18n::error` takes it.
fn said(e: std::io::Error) -> source::Error {
    ("error-detail", e.to_string())
}

/// The kept `file`, just copied as `to`, is no longer kept if the copy is as it is.
fn checked(root: &Path, file: &Path, to: &Path) -> std::io::Result<()> {
    if !holds(to, &std::fs::read(file)?) {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    let inside = to.canonicalize()?.starts_with(root.canonicalize()?);
    if !inside {
        forget_in(root, file);
    }
    Ok(())
}

/// `file` copied to `to` on this computer under the hidden name of a "Save" next to it, renamed at
/// the end: a copy that fails (a full disk) leaves nothing, and a file it replaces stays as it was
/// (#90). In a folder where no file can be made, a file `to` that can be written is written in
/// place, and has its bytes back at a failure (`replace::over`, SOSCHI). The new file has the permissions of the one it
/// replaces, and is open to nobody else while it is written (E.47).
pub(crate) fn copy_whole(file: &Path, to: &Path) -> Result<(), source::Error> {
    let mut from = std::fs::File::open(file).map_err(said)?;
    let own = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = to.with_file_name(source::fat_names::new_name(to, &own));
    let old = to.exists().then_some(to);
    let mut out = match crate::replace::new_hidden(&tmp, old) {
        Ok(f) => f,
        Err(e) if crate::replace::closed_folder(&e) && std::fs::OpenOptions::new().write(true).open(to).is_ok() => {
            log!("copy {file:?} to {to:?}: no hidden file next to it ({e}), written in place");
            return crate::replace::over(file, to).map_err(|(e, _)| e);
        }
        Err(e) => return Err(said(e)),
    };
    let r = std::io::copy(&mut from, &mut out).and_then(|_| source::fat_names::new_on_disk(&out, &tmp));
    drop(out);
    let r = r.and_then(|()| old.map_or(Ok(()), |old| crate::replace::like_old(&tmp, old)));
    let named = || source::rename_patient(&tmp, to);
    let r = match r {
        Err(e) => Err(e),
        // On a stick the file it replaces keeps its bytes until its name is off the disk.
        Ok(()) if source::fat_names::goes(to.parent().unwrap_or(to)) => return source::fat_names::over(&tmp, to, named).map_err(said),
        Ok(()) => named(),
    };
    if r.is_err() {
        let _ = source::fat_names::remove(&tmp);
    }
    r.map_err(said)
}

/// A folder in the system's file manager, or a file in the program the system opens it with (the
/// licences of the libraries, from About).
pub(crate) fn open_path(path: &Path) {
    let path = crate::win_root::for_a_child(path.to_path_buf());
    #[cfg(windows)]
    let r = crate::desktop_icon::system_root().and_then(|root| std::process::Command::new(crate::desktop_icon::explorer_in(&root)).arg(&path).spawn().map_err(|e| e.to_string()));
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(&path).spawn();
    log!("open {path:?}: {:?}", r.map(|_| ()));
}

#[cfg(test)]
mod seen_tests;
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// How the made-up images were being sent.
    const SENT: (Send, source::Deletion) = (Send::Replace, source::Deletion::TrashFolder);

    /// An image of a phone that was not sent there.
    fn not_sent() -> Kept {
        let file = PathBuf::from("/home/p/.local/share/eyecansee/edits/a_b.jpg-1f/a_b.jpg");
        Kept { store: None, base: "mtp://phone/".into(), path: "DCIM/a*b.jpg".into(), file, how: source::Deletion::Permanent, send: Send::Replace, error: ("error-detail", "timeout".into()), broke: Default::default(), still: None, seen: None, left: None }
    }

    /// The folder its window says (`win_root`'s test).
    pub(crate) fn folder_said() -> String {
        kept_text(&crate::i18n::I18n::new("it"), &not_sent()).1
    }

    /// The window of a kept image: the name, the error, the folder that holds it; Copy takes it
    /// as it reads, the error and the folder too (a name or a folder with `*` or `_` as they are).
    #[test]
    fn kept_window_text() {
        let it = crate::i18n::I18n::new("it");
        let k = not_sent();
        let (text, folder) = kept_text(&it, &k);
        assert_eq!(folder, "/home/p/.local/share/eyecansee/edits/a_b.jpg-1f");
        assert!(text.starts_with(&format!("**{}** non è stato salvato sul telefono.\n\n(timeout)\n\n", crate::save_dialogs::md("a*b.jpg"))), "{text}");
        let copy = crate::save_dialogs::plain(&text);
        assert!(copy.starts_with("a*b.jpg non è stato salvato sul telefono.") && copy.contains("(timeout)") && copy.ends_with(&folder), "{copy}");
        assert!(copy.contains("L'originale sul telefono è intatto."), "{copy}");
    }

    /// A phone not there: neither the window of a save that failed (just now, or of an earlier
    /// start) nor the list at the end says that EyeCanSee retries by itself, since only Try again or
    /// the next start does. The folder open, which is tried again, says it still.
    #[test]
    fn a_phone_not_there_is_not_said_to_be_retried() {
        for (lang, retries, asks) in [("en", "EyeCanSee retries by itself every 2 seconds.", "File transfer"), ("it", "EyeCanSee riprova da solo ogni 2 secondi.", "Trasferimento file")] {
            let i18n = crate::i18n::I18n::new(lang);
            for id in ["error-no-device", "error-not-ready", "error-no-storage"] {
                let error = (id, "made up".to_string());
                let window = kept_text(&i18n, &Kept { error: error.clone(), ..not_sent() }).0;
                let list = start_ui::failures(&i18n, &[("a.jpg".into(), error.clone()), ("b.jpg".into(), error)], 3);
                for text in [window, list.text, list.copy.unwrap()] {
                    assert!(text.contains(asks) && !text.contains(retries), "{lang} {id}: {text}");
                }
                let grid = i18n.error(id, "made up");
                assert!(grid.contains(asks) && grid.ends_with(&format!("\n{retries}")), "{lang} {id}: {grid}");
            }
        }
    }

    /// The file or its folder not found on the phone or the server: the window does not say that the
    /// original there is unchanged, which EyeCanSee cannot tell. With any other error it does; an
    /// image or a PDF alike.
    #[test]
    fn an_original_not_found_is_not_said_unchanged() {
        const GONE: &str = "NotFound (permanent) at stat, context: { path: p/a.jpg } => made up";
        const DENIED: &str = "PermissionDenied (permanent) at write, context: { path: p/a.jpg } => made up";
        for (lang, phone, server) in [("en", "The original on the phone is unchanged.", "The original on the server is unchanged."), ("it", "L'originale sul telefono è intatto.", "L'originale sul server è intatto.")] {
            let i18n = crate::i18n::I18n::new(lang);
            for (base, unchanged) in [("mtp://phone/", phone), ("sftp://server.invalid/", server)] {
                for path in ["p/a.jpg", "p/a.pdf"] {
                    let text = |id, detail: &str| kept_text(&i18n, &Kept { base: base.into(), path: path.into(), error: (id, detail.into()), ..not_sent() }).0;
                    for (id, detail) in [(source::NOT_FOUND, "p/"), (source::NOT_FOUND, GONE), ("error-detail", GONE)] {
                        let text = text(id, detail);
                        assert!(!text.contains(unchanged) && !text.contains("\n\n\n"), "{lang} {base} {path} {id} {detail}: {text}");
                    }
                    for (id, detail) in [("error-detail", "timeout"), ("error-detail", DENIED), (source::NOT_FOUND, DENIED), (crate::mtp::DISCONNECTED, "made up"), ("error-no-device", "made up")] {
                        let text = text(id, detail);
                        assert!(text.contains(&format!("\n\n{unchanged}\n\n")), "{lang} {base} {path} {id} {detail}: {text}");
                    }
                }
            }
        }
    }

    /// In the app (no screen): the window of a kept image is as wide as the other messages in both
    /// languages (its four buttons fit in a row, with room for Copy at the right), Enter leaves
    /// it open and Esc closes it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn kept_window_fits() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("kept::tests::kept_window_fits") {
            return;
        }
        let mut h = Harness::new(&folder("kept-window", &["a.png"]));
        let file = PathBuf::from("/home/p/.local/share/eyecansee/edits/a.png-1f/a.png");
        let kept = Kept { store: None, base: "mtp://phone/".into(), path: "DCIM/a.png".into(), file, how: source::Deletion::Permanent, send: Send::Replace, error: ("error-detail", "timeout".into()), broke: Default::default(), still: None, seen: None, left: None };
        for lang in ["en", "it"] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            h.app.kept = vec![kept.clone()];
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            let rect = h.ctx.memory(|m| m.area_rect(egui::Id::unique("kept"))).expect("no window for the kept image");
            // 460 points of text and buttons at most, and the window's margins (477.5 in all).
            assert!(rect.width() >= 320.0 && rect.width() <= 480.0, "{lang}: the window is {} points wide", rect.width());
            // Tab moves off Try again: Enter on Save as… leaves the window open no more than Esc.
            h.key(egui::Key::Escape);
            assert!(h.app.kept.is_empty(), "{lang}: Esc did not close the window");
        }
    }

    /// #40: "Try again" after the phone's session broke, the folder open having taken a new one
    /// meanwhile (`phone_session`): sent through that one. It was forgotten too, and a third one
    /// opened while the folder held the second (on Linux a second opening finds the phone busy).
    #[test]
    fn try_again_keeps_the_session_the_folder_took_anew() {
        let serial = "TESTPHONE0044";
        let broke = crate::mtp::Phone::shared(serial);
        broke.forget_session();
        let anew = crate::mtp::Phone::shared(serial);
        let file = PathBuf::from("/k/a.jpg-1f/a.jpg");
        let kept = Kept { store: None, base: format!("mtp://{serial}/"), path: "DCIM/a.jpg".into(), file, how: source::Deletion::Permanent, send: Send::Replace, error: (crate::mtp::DISCONNECTED, "x".into()), broke: std::sync::Arc::downgrade(&broke), still: None, seen: None, left: None };
        let Ok(Store::Mtp(sent)) = retry_store(&kept) else { panic!("no phone") };
        assert!(std::sync::Arc::ptr_eq(&sent, &anew), "the session the folder took anew forgotten");
        // Its session gone with nobody holding it: opened anew.
        drop((broke, anew, sent));
        let Ok(Store::Mtp(_)) = retry_store(&kept) else { panic!("no phone") };
    }

    /// #40: "Try again" of an image kept from a phone opens the phone anew (the session that broke
    /// forgotten). Sent, the new session goes to the window before the end of the save, which reads
    /// the folder again with it; not sent, or a server (which connects again by itself), only the
    /// end of the save, as before.
    #[test]
    fn try_again_hands_the_phone_opened_anew_to_the_window() {
        use crate::loader::Msg;
        let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new("TESTPHONE0040")));
        let ok = retried("mtp://TESTPHONE0040/", "DCIM/a.jpg".into(), Some(phone.clone()), Ok(()));
        assert_eq!(ok.len(), 2, "the new session not handed to the window");
        assert!(matches!(&ok[0], Msg::Renewed(base, Store::Mtp(p)) if base == "mtp://TESTPHONE0040/" && matches!(&phone, Store::Mtp(q) if std::sync::Arc::ptr_eq(p, q))));
        assert!(matches!(&ok[1], Msg::Replaced(base, path, Ok(())) if base == "mtp://TESTPHONE0040/" && path == "DCIM/a.jpg"));
        let file = PathBuf::from("/k/a.jpg-1f/a.jpg");
        let kept = Kept { store: None, base: "mtp://TESTPHONE0040/".into(), path: "DCIM/a.jpg".into(), file, how: source::Deletion::Permanent, send: Send::Replace, error: ("error-phone-disconnected", "x".into()), broke: Default::default(), still: None, seen: None, left: None };
        let failed = retried("mtp://TESTPHONE0040/", "DCIM/a.jpg".into(), Some(phone), Err((kept.error.clone(), Some(Box::new(kept)))));
        assert!(matches!(failed.as_slice(), [Msg::NotReplaced(_)]), "a Try again that failed handed its session");
        let server = retried("sftp://h/", "a.jpg".into(), None, Ok(()));
        assert!(matches!(server.as_slice(), [Msg::Replaced(base, _, Ok(()))] if base == "sftp://h/"));
    }

    /// Audit 2.29 (g): the copy of an image being sent is made also for a name Windows keeps for a
    /// device ("aux.jpg"), one with a final dot, and one too long for a folder "name-<hash>" (255
    /// bytes at most): before, it was not made, and the save went on without it.
    #[test]
    fn audit_2_29_g_kept_with_any_name() {
        let root = std::env::temp_dir().join(format!("eyecansee-kept-names-{}", std::process::id())).join("edits");
        let long = format!("{}.jpg", "é".repeat(120));
        for name in ["aux.jpg", "CON", "a.jpg.", "b ", "lpt1.png"] {
            let local = local_name(&format!("DCIM/{name}"));
            assert!(source::windows_name(&local) && source::safe_name(&local), "{name:?} kept as {local:?}");
        }
        let kept = keep_in(&root, "mtp://phone/", &format!("DCIM/{long}"), b"long", SENT, None);
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
        let file = kept.unwrap();
        assert!(file.file_name().unwrap().to_string_lossy().ends_with(".jpg"), "{file:?}");
    }

    /// A kept image: in its own folder under the data folder, with where it was going; the same
    /// image gets the same folder, another image another; `forget` removes it, and nothing outside.
    #[test]
    fn kept_and_forgotten() {
        let data = std::env::temp_dir().join(format!("eyecansee-kept-{}", std::process::id()));
        let root = data.join("edits");
        let file = keep_in(&root, "mtp://phone/", "DCIM/a:b.jpg", b"new", SENT, None).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert_eq!(file.file_name().unwrap(), "a_b.jpg");
        let folder = file.parent().unwrap();
        assert_eq!(folder.parent(), Some(root.as_path()));
        assert!(folder.file_name().unwrap().to_string_lossy().starts_with("a_b.jpg-"));
        assert_eq!(std::fs::read_to_string(folder.join("from.txt")).unwrap(), "mtp://phone/\nDCIM/a:b.jpg\n\nsend replace\noriginal-to trash-folder\n");
        assert_eq!(keep_in(&root, "mtp://phone/", "DCIM/a:b.jpg", b"new", SENT, None).unwrap(), file, "sent again");
        assert_ne!(keep_in(&root, "mtp://other/", "DCIM/a:b.jpg", b"x", SENT, None).unwrap(), file);
        // Another version while this one is still here, nothing chosen for it: both stay (2.29f).
        let newer = keep_in(&root, "mtp://phone/", "DCIM/a:b.jpg", b"newer", SENT, None).unwrap();
        assert_eq!((std::fs::read(&file).unwrap(), std::fs::read(&newer).unwrap()), (b"new".to_vec(), b"newer".to_vec()));
        forget_in(&root, &newer);
        forget_in(&root, &file);
        assert!(!folder.exists());
        // Not a kept image: left alone.
        let outside = data.join("x.jpg");
        std::fs::write(&outside, b"x").unwrap();
        forget_in(&root, &outside);
        assert!(outside.exists());
        std::fs::remove_dir_all(&data).unwrap();
    }

    /// E.52: the photos kept, from a phone or a server, were open to others. The folder a version before made is closed at
    /// the start too, with what is in it.
    #[cfg(target_os = "linux")]
    #[test]
    fn kept_for_its_user_only() {
        use crate::replace::private_tests::linux::mode;
        let data = std::env::temp_dir().join(format!("eyecansee-kept-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let root = data.join("edits");
        std::fs::create_dir_all(&root).unwrap();
        assert_ne!(mode(&root), 0o700, "any new folder is private here: this proves nothing");
        note::left_in(&root);
        let at_the_start = mode(&root);
        let folder = folder(&root, "mtp://phone/", "DCIM/a.jpg", 1);
        std::fs::create_dir_all(&folder).unwrap();
        // Left by a write cut short: its permissions are not those of the new one.
        std::fs::write(folder.join("a.jpg.part"), b"made up, half").unwrap();
        let file = keep_in(&root, "mtp://phone/", "DCIM/a.jpg", b"made up", SENT, None).unwrap();
        let now = [&root, &folder, &file, &folder.join("from.txt")].map(|p| format!("{:o}", mode(p)));
        let whole = std::fs::read(&file).unwrap();
        std::fs::remove_dir_all(&data).unwrap();
        assert_eq!((format!("{at_the_start:o}"), now), ("700".into(), ["700", "700", "600", "600"].map(String::from)));
        assert_eq!(whole, b"made up");
    }

    /// Audit 30/12 X30b.1: two versions kept, the first sent, then "Try again" of the second: its own folder is
    /// used, and goes, whatever number it has; nothing is left for the next start to say not saved.
    #[test]
    fn the_second_version_sent_leaves_nothing() {
        let dir = std::env::temp_dir().join(format!("eyecansee-kept-second-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("p")).unwrap();
        std::fs::write(dir.join("p/a.jpg"), b"old").unwrap();
        let root = dir.join("edits");
        let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let [first, second, third] = [&b"first"[..], b"second", b"third"].map(|data| keep_in(&root, "sftp://x.invalid/", "p/a.jpg", data, SENT, None).unwrap());
        forget_in(&root, &first);
        // The third, with the two numbers before it free or not.
        for (data, file) in [(b"third".to_vec(), third), (b"second".to_vec(), second)] {
            assert_eq!(keep_in(&root, "sftp://x.invalid/", "p/a.jpg", &data, SENT, None).unwrap(), file, "kept twice");
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(send_in(Some(root.clone()), &store, "sftp://x.invalid/", "p/a.jpg", data.clone(), source::Deletion::Permanent, Send::Replace, None)).unwrap_or_else(|e| panic!("{:?}", e.0));
            assert_eq!(std::fs::read(dir.join("p/a.jpg")).unwrap(), data);
            assert!(!file.exists(), "still kept once sent");
        }
        assert!(note::left_in(&root).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A save that fails (a folder that cannot be written): the original as it was, the new image
    /// kept with where it was going; once the folder can be written, trying again saves it and the
    /// kept copy goes.
    #[cfg(unix)]
    #[test]
    fn failed_save_kept_then_retried() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let dir = std::env::temp_dir().join(format!("eyecansee-kept-save-{}", std::process::id()));
        let (p, root) = (dir.join("p"), dir.join("edits"));
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("a.jpg"), b"old").unwrap();
        let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o555)).unwrap();
        let save = || rt.block_on(send_in(Some(root.clone()), &store, "file:///x/", "p/a.jpg", b"new".to_vec(), source::Deletion::Permanent, Send::Replace, None));
        let Err((_, Some(k))) = save() else { panic!("not kept") };
        assert_eq!(std::fs::read(p.join("a.jpg")).unwrap(), b"old");
        assert_eq!(std::fs::read(&k.file).unwrap(), b"new");
        assert_eq!((k.base.as_str(), k.path.as_str()), ("file:///x/", "p/a.jpg"));
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        save().unwrap_or_else(|_| panic!("not saved"));
        assert_eq!(std::fs::read(p.join("a.jpg")).unwrap(), b"new");
        assert!(!k.file.parent().unwrap().exists());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// D17 (16/12): the editor's copy onto a server that does not tell capitals apart, as Windows
    /// does not: "IMG_001.JPG" was free among the names read ("img_001.jpg"), and STOR wrote over
    /// that file. Refused now, as a name taken. Server: `ftp::tests::fake`, `/caps/`.
    #[test]
    fn d17_a_copy_never_goes_over_a_name_with_other_capitals() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let r = tokio::runtime::Runtime::new().unwrap().block_on(create(&op, "caps/IMG_001.JPG", b"copy".to_vec()));
        assert_eq!(r, Err(("error-exists", "IMG_001.JPG".to_string())));
        assert!(seen.stors.lock().unwrap().is_empty(), "written over: {:?}", seen.stors.lock().unwrap());
    }

    /// The same onto the name of a hidden file no listing shows (vsftpd, #459): refused as the file
    /// is written (`replace::write_new`). Server: `ftp::tests::fake`, `/hname-kept/`.
    #[test]
    fn a_copy_never_goes_over_a_name_not_listed() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let r = tokio::runtime::Runtime::new().unwrap().block_on(create(&op, "hname-kept/.x.jpg", b"copy".to_vec()));
        assert_eq!(r, Err(("error-exists", ".x.jpg".to_string())));
        assert!(seen.stors.lock().unwrap().is_empty(), "written over: {:?}", seen.stors.lock().unwrap());
    }

    /// The editor's copy: a new file, kept on the computer until it is there; never over an item
    /// of the same name (the copy stays kept, sent as a copy again). Its overwrite, with a trash
    /// that cannot be made: the original as it was, the new image kept, to be sent the same way.
    #[test]
    fn copy_and_overwrite_kept() {
        let dir = std::env::temp_dir().join(format!("eyecansee-kept-copy-{}", std::process::id()));
        let (p, root) = (dir.join("p"), dir.join("edits"));
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("a.jpg"), b"old").unwrap();
        let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let go = |path: &str, send| rt.block_on(send_in(Some(root.clone()), &store, "sftp://x/", path, b"new".to_vec(), source::Deletion::TrashFolder, send, None));
        go("p/a (edited).jpg", Send::Create).unwrap_or_else(|_| panic!("copy not written"));
        assert_eq!(std::fs::read(p.join("a (edited).jpg")).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0, "kept copy gone once sent");
        let Err((e, Some(k))) = go("p/a.jpg", Send::Create) else { panic!("written over a.jpg") };
        assert_eq!((e.0, k.send), ("error-exists", Send::Create));
        assert_eq!(std::fs::read(p.join("a.jpg")).unwrap(), b"old");
        std::fs::write(p.join(crate::trash::TRASH_DIR), b"a file").unwrap();
        let Err((_, Some(k))) = go("p/a.jpg", Send::Keeping) else { panic!("overwritten without a trash") };
        assert_eq!((std::fs::read(p.join("a.jpg")).unwrap(), std::fs::read(&k.file).unwrap(), k.send), (b"old".to_vec(), b"new".to_vec(), Send::Keeping));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// EyeCanSee ends with the new photo under its name and the original not gone yet: the copy kept is
    /// gone already, or the next start said "not yet saved, the original is unchanged" of a photo that
    /// is there. Not when the save can still be taken back (`strict`, the original to the trash of its
    /// folder): there the copy stays to the end. What is on the disk then is what the next start finds.
    #[test]
    fn a_photo_in_place_is_kept_no_more() {
        use source::Deletion::{Permanent, TrashFolder};
        let dir = std::env::temp_dir().join(format!("eyecansee-kept-in-place-{}", std::process::id()));
        let (p, root) = (dir.join("p"), dir.join("edits"));
        std::fs::create_dir_all(&p).unwrap();
        let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let still: crate::replace::Still = std::sync::Arc::new(|_| Ok(()));
        for (n, (send, how, stays)) in [(Some(Send::Replace), Permanent, 0), (Some(Send::Replace), TrashFolder, 0), (Some(Send::Keeping), Permanent, 0), (Some(Send::Keeping), TrashFolder, 1), (None, Permanent, 0), (None, TrashFolder, 1)].into_iter().enumerate() {
            let (name, what) = (format!("made-up-{n}.pdf"), format!("{send:?} {how:?}"));
            let (path, old) = (format!("p/{name}"), dir.join(source::save_names(&format!("p/{name}")).1));
            std::fs::write(p.join(&name), b"old").unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let (file, at) = (p.join(&name), root.clone());
            crate::replace::seen::meanwhile::once(&format!("in place {path}"), move || {
                tx.send((std::fs::read(&file).unwrap(), std::fs::read(&old).unwrap(), note::left_in(&at).len())).unwrap();
            });
            let sent = match send {
                Some(send) => rt.block_on(send_in(Some(root.clone()), &store, "sftp://x/", &path, b"new".to_vec(), how, send, None)),
                None => rt.block_on(replace_pdf_in(Some(root.clone()), &store, "sftp://x/", &path, b"new"[..].into(), how, still.clone())).map(drop),
            };
            assert!(sent.is_ok(), "{what}: not saved");
            assert_eq!(rx.try_recv().unwrap(), (b"new".to_vec(), b"old".to_vec(), stays), "{what}");
            assert!(note::left_in(&root).is_empty() && std::fs::read(p.join(&name)).unwrap() == b"new", "{what}: at the end");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A PDF made anew (`replace_pdf`) that a server refuses to take: the original as it was, the new
    /// one kept on the computer, and "Try again" too replaces only the file it was made from. Taken,
    /// it is in its place and the copy kept goes. Server: `ftp::tests::fake`, `/in-refused/`,
    /// `/loop/`; its files stand for the made-up PDFs.
    #[test]
    fn a_pdf_kept_until_the_server_has_it() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let root = std::env::temp_dir().join(format!("eyecansee-kept-pdf-{}", std::process::id())).join("edits");
        let go = |path: &str, still: crate::replace::Still| rt.block_on(replace_pdf_in(Some(root.clone()), &op, "ftp://x/", path, bytes::Bytes::from_static(b"%PDF- new"), source::Deletion::Permanent, still));
        let made_from = |bytes: Vec<u8>| -> crate::replace::Still { std::sync::Arc::new(move |now| (now == Some(&bytes)).then_some(()).ok_or("save-file-changed")) };
        let there = |path: &str| rt.block_on(op.read(path)).unwrap();
        let before = there("in-refused/a.jpg");
        let Err((_, Some(k))) = go("in-refused/a.jpg", made_from(before.clone())) else { panic!("not kept") };
        assert_eq!((there("in-refused/a.jpg"), std::fs::read(&k.file).unwrap()), (before, b"%PDF- new".to_vec()));
        assert!(k.still.is_some(), "Try again would replace any file");
        let text = kept_text(&crate::i18n::I18n::new("en"), &k).0;
        assert!(text.contains("The new PDF is kept on this computer") && text.contains("on the server"), "{text}");
        // Another one there now: not replaced, and kept.
        let photo = there("loop/a.jpg");
        let r = go("loop/a.jpg", made_from(b"%PDF- as it was".to_vec()));
        assert!(matches!(&r, Err((("save-file-changed", _), Some(_)))));
        assert_eq!(there("loop/a.jpg"), photo);
        let left: Vec<_> = seen.stored.lock().unwrap().keys().cloned().collect();
        assert!(left.is_empty(), "left on the server: {left:?}");
        // The same again, once it is that file: sent.
        let away = go("loop/a.jpg", made_from(photo)).unwrap_or_else(|(e, _)| panic!("{e:?}"));
        assert_eq!(away, None);
        assert_eq!(there("loop/a.jpg"), b"%PDF- new");
        let kept: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name()).collect();
        std::fs::remove_dir_all(root.parent().unwrap()).unwrap();
        assert_eq!(kept.len(), 1, "only the one not sent stays: {kept:?}");
    }

    /// The editor's copy and overwrite on a real server, in a new folder deleted at the end; the
    /// kept copies in a temporary folder. `EYECANSEE_SFTP=sftp://host/folder/` (or `EYECANSEE_FTP`)
    /// `cargo test --release … kept::tests::edit_server_live -- --exact --ignored --nocapture`.
    /// A copy written, never over a name already there; an overwrite with the original in the
    /// folder's trash; the copy updated and the original overwritten again (only the true original in
    /// the trash); with a trash that cannot be made (a file has its name) nothing changes.
    #[test]
    #[ignore = "needs a real server or the phone: EYECANSEE_SFTP, EYECANSEE_FTP or EYECANSEE_MTP"]
    fn edit_server_live() {
        let root = std::env::temp_dir().join(format!("eyecansee-kept-live-{}", std::process::id()));
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            // A phone (EYECANSEE_MTP=<serial>, EyeCanSee closed): in its first storage.
            let (store, dir, url) = if let Ok(serial) = std::env::var("EYECANSEE_MTP") {
                let op = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
                let first = op.list("").await.unwrap().dirs[0].clone();
                (op, format!("{first}eyecansee-edit-test-{secs}/"), format!("mtp://{serial}/"))
            } else {
                server_dir(secs).await
            };
            edit_live(&root, &store, &dir, &url).await;
        });
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The same steps on mtp-rs's virtual phone, made of a folder of this computer: its dates too are
    /// to the second, as a server's.
    #[cfg(unix)]
    #[test]
    fn edit_steps_on_the_virtual_phone() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-kept-virtual-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("phone/DCIM")).unwrap();
        let serial = format!("eyecansee-test-kept-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
        let location = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, ..Default::default() }).location_id;
        let op = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(edit_live(&root.join("kept"), &op, "Internal storage/DCIM/edit-test/", &format!("mtp://{serial}/")));
        drop((op, runtime));
        unregister_virtual_device(location);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The server of EYECANSEE_SFTP or EYECANSEE_FTP, the test folder in its home, its address
    /// without the password.
    pub(crate) async fn server_dir(secs: u64) -> (Store, String, String) {
        let var = if std::env::var("EYECANSEE_SFTP").is_ok() { "EYECANSEE_SFTP" } else { "EYECANSEE_FTP" };
        let (op, top, base) = server(var).await;
        (op, format!("{top}eyecansee-edit-test-{secs}/"), base)
    }

    /// The server of the variable `var` (EYECANSEE_SFTP or EYECANSEE_FTP), the folder where the
    /// tests make theirs (its home, or the folder of the address), its address without the password.
    pub(crate) async fn server(var: &str) -> (Store, String, String) {
        let url = crate::test_live::address(var);
        {
            let mut s = source::open(&url).unwrap();
            // A key with a passphrase, as a saved server has it (never the system's agent):
            // EYECANSEE_SSH_KEY and EYECANSEE_SSH_PASSPHRASE, never written to a file.
            if let (true, Ok(key), Ok(passphrase)) = (url.starts_with("sftp:"), std::env::var("EYECANSEE_SSH_KEY"), std::env::var("EYECANSEE_SSH_PASSPHRASE")) {
                let u = url::Url::parse(&url).unwrap();
                let target = crate::sftp::Target { user: u.username().into(), host: u.host_str().unwrap().into(), port: u.port(), password: None, key: Some((key.into(), passphrase)), saved: true };
                s.op = Store::Sftp(crate::sftp::Server::shared(target));
            }
            let home = match &s.op {
                Store::Sftp(server) => server.home().await.unwrap(),
                Store::Ftp(server) => server.home().await.unwrap(),
                _ => panic!("not a server"),
            };
            let top = if s.home { home } else { s.dir };
            // The address without its password, as the app keeps it (`Source::base`).
            (s.op, top, s.base)
        }
    }

    /// The steps of `edit_server_live` in `dir` (made, then deleted) of `op`.
    async fn edit_live(root: &std::path::Path, op: &Store, dir: &str, url: &str) {
        {
            println!("{url}: {dir}");
            crate::test_live::in_a_folder(op, dir, async {
                let put = |path: String, data: &'static [u8]| async move { crate::replace::write_whole(op, &path, data.to_vec()).await.unwrap() };
                put(format!("{dir}a.jpg"), b"original").await;
                let send = |path: String, data: &'static [u8], how| {
                    let (root, url) = (root.to_path_buf(), url.to_string());
                    async move { send_in(Some(root), op, &url, &path, data.to_vec(), source::Deletion::TrashFolder, how, None).await }
                };
                // The copy, then the same name again: refused, kept.
                send(format!("{dir}a (edited).jpg"), b"copy", Send::Create).await.unwrap_or_else(|_| panic!("copy not written"));
                assert_eq!(op.read(&format!("{dir}a (edited).jpg")).await.unwrap(), b"copy");
                let Err((e, Some(k))) = send(format!("{dir}a (edited).jpg"), b"again", Send::Create).await else { panic!("written over the copy") };
                assert_eq!((e.0, k.send), ("error-exists", Send::Create));
                assert_eq!(op.read(&format!("{dir}a (edited).jpg")).await.unwrap(), b"copy");
                // Update copy: the same copy written again, the old one not trashed.
                send(format!("{dir}a (edited).jpg"), b"copy 2", Send::Again).await.unwrap_or_else(|_| panic!("copy not updated"));
                assert_eq!(op.read(&format!("{dir}a (edited).jpg")).await.unwrap(), b"copy 2");
                // Overwrite: the original into the trash of the folder.
                send(format!("{dir}a.jpg"), b"new", Send::Keeping).await.unwrap_or_else(|_| panic!("not overwritten"));
                assert_eq!(op.read(&format!("{dir}a.jpg")).await.unwrap(), b"new");
                assert_eq!(op.read(&format!("{dir}{}/a.jpg", crate::trash::TRASH_DIR)).await.unwrap(), b"original");
                // Overwrite again: over what was written, the trash keeps only the true original.
                send(format!("{dir}a.jpg"), b"newer", Send::Again).await.unwrap_or_else(|_| panic!("not overwritten again"));
                assert_eq!(op.read(&format!("{dir}a.jpg")).await.unwrap(), b"newer");
                assert_eq!(op.read(&format!("{dir}{}/a.jpg", crate::trash::TRASH_DIR)).await.unwrap(), b"original");
                let trashed: Vec<String> = op.names(&format!("{dir}{}/", crate::trash::TRASH_DIR)).await.unwrap().into_iter().collect();
                println!("trash after two overwrites and an update: {trashed:?}");
                assert!(!trashed.iter().any(|n| n.contains("edited") || n.contains("new")), "{trashed:?}");
                // Only over the file seen: another one of the name stays, with its bytes and its date. Of
                // another length: written in the same second, one as long is the file seen (`Seen::same`).
                let seen = Seen::of(op, &format!("{dir}a.jpg")).await.with(crate::tiff_file::mark::sha256(b"newer"));
                println!("{url}: {:?}", seen.stamp);
                let over = async |seen: &Seen| send_in(Some(root.to_path_buf()), op, url, &format!("{dir}a.jpg"), b"seen".to_vec(), source::Deletion::Permanent, Send::Replace, Some(seen)).await;
                op.rename(&format!("{dir}a.jpg"), "c.jpg").await.unwrap();
                put(format!("{dir}a.jpg"), b"another one").await;
                assert_eq!(over(&seen).await.unwrap_err().0.0, "save-changed-meanwhile");
                assert_eq!((op.read(&format!("{dir}a.jpg")).await.unwrap(), op.read(&format!("{dir}c.jpg")).await.unwrap()), (b"another one".to_vec(), b"newer".to_vec()));
                op.delete(&format!("{dir}a.jpg"), source::Deletion::Permanent).await.unwrap();
                op.rename(&format!("{dir}c.jpg"), "a.jpg").await.unwrap();
                over(&seen).await.unwrap_or_else(|e| panic!("{:?}", e.0));
                assert_eq!(op.read(&format!("{dir}a.jpg")).await.unwrap(), b"seen");
                // A trash that cannot be made: the original stays, nothing hidden is left.
                op.create_dir(&format!("{dir}b/")).await.unwrap();
                put(format!("{dir}b/a.jpg"), b"original").await;
                put(format!("{dir}b/{}", crate::trash::TRASH_DIR), b"a file").await;
                let Err((e, Some(k))) = send(format!("{dir}b/a.jpg"), b"new", Send::Keeping).await else { panic!("overwritten without a trash") };
                println!("blocked trash: {e:?}");
                assert_eq!((op.read(&format!("{dir}b/a.jpg")).await.unwrap(), k.send), (b"original".to_vec(), Send::Keeping));
                let mut names: Vec<String> = op.names(&format!("{dir}b/")).await.unwrap().into_iter().collect();
                names.sort();
                assert_eq!(names, [crate::trash::TRASH_DIR, "a.jpg"]);
            })
            .await;
            assert_eq!(op.check_dir(dir).await.unwrap_err().0, source::NOT_FOUND);
            println!("{url}: all done, {dir} deleted");
        }
    }

    /// SOSCHI (Piero, 25/12): a kept image saved over the file of a folder where no file can be made,
    /// and refused half way (the largest file this process may write is longer than the one there,
    /// shorter than the new one): that one is as it was, and the image is still kept.
    #[cfg(target_os = "linux")]
    #[test]
    fn soschi_a_kept_image_leaves_the_file_of_a_closed_folder() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if crate::audit_family_1::own_folder("kept::tests::soschi_a_kept_image_leaves_the_file_of_a_closed_folder") {
            return;
        }
        crate::test_skip::as_a_user();
        let dir = crate::audit_family_1::folder("kept-closed", &[]);
        let (root, closed) = (dir.join("kept"), dir.join("closed"));
        std::fs::create_dir_all(root.join("1")).unwrap();
        std::fs::create_dir_all(&closed).unwrap();
        let (kept, to) = (root.join("1/a.jpg"), closed.join("a.jpg"));
        std::fs::write(&kept, vec![7; 4 << 20]).unwrap();
        let theirs: Vec<u8> = (0..1u32 << 18).flat_map(u32::to_le_bytes).collect();
        std::fs::write(&to, &theirs).unwrap();
        let mode = |m| std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o555);
        let is = || std::fs::metadata(&to).map(|m| (m.ino(), m.mode(), m.modified().unwrap())).unwrap();
        let before = is();
        crate::test_skip::limit(2 << 20);
        let r = moved_out(&root, &kept, &to);
        crate::test_skip::limit(libc::RLIM_INFINITY);
        let now = std::fs::read(&to).unwrap();
        assert!(now == theirs, "the file there has {} bytes, not its {}: {r:?}", now.len(), theirs.len());
        assert_eq!((is(), kept.exists(), crate::transfer::staged_here()), (before, true, 0));
        let e = r.unwrap_err().1;
        assert_eq!(crate::fault::recognise(&e), Some((crate::fault::Kind::TooLarge, Some("a.jpg".into()))), "{e}");
        moved_out(&root, &kept, &to).unwrap();
        assert_eq!((std::fs::read(&to).unwrap(), kept.exists()), (vec![7; 4 << 20], false));
        mode(0o755);
    }

    /// The same with the disk of that file gone half way: the error of the window says where a whole
    /// copy of it is, and the image is still kept.
    #[cfg(target_os = "linux")]
    #[test]
    fn soschi_a_kept_image_and_a_disk_gone_say_where_the_copy_is() {
        use std::os::unix::fs::PermissionsExt;
        if crate::audit_family_1::own_folder("kept::tests::soschi_a_kept_image_and_a_disk_gone_say_where_the_copy_is") {
            return;
        }
        crate::test_skip::as_a_user();
        let dir = crate::audit_family_1::folder("kept-gone", &[]);
        let (root, closed) = (dir.join("kept"), dir.join("closed"));
        std::fs::create_dir_all(root.join("1")).unwrap();
        std::fs::create_dir_all(&closed).unwrap();
        let (kept, to) = (root.join("1/a.jpg"), closed.join("a.jpg"));
        std::fs::write(&kept, b"ours").unwrap();
        std::fs::write(&to, b"theirs, made up").unwrap();
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o555)).unwrap();
        crate::replace::unplug(&to);
        let e = moved_out(&root, &kept, &to).unwrap_err();
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
        let copy = super::dir().unwrap().with_file_name("recovered").join("a.jpg");
        let text = crate::i18n::I18n::new("en").save_failed(&e);
        assert!(text.contains(&*copy.to_string_lossy()), "{text}");
        assert_eq!((std::fs::read(&copy).unwrap(), kept.exists()), (b"theirs, made up".to_vec(), true));
    }

    /// "Save a copy" of a kept image: it replaces a file through a hidden name; a copy that fails
    /// leaves the file there as it was and nothing hidden (#90).
    #[test]
    fn copy_whole_replaces_or_leaves_nothing() {
        let dir = std::env::temp_dir().join(format!("eyecansee-copy-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kept.jpg"), b"new").unwrap();
        std::fs::write(dir.join("a.jpg"), b"old").unwrap();
        let names = || std::fs::read_dir(&dir).unwrap().count();
        assert!(copy_whole(&dir.join("missing.jpg"), &dir.join("a.jpg")).is_err());
        assert_eq!((std::fs::read(dir.join("a.jpg")).unwrap(), names()), (b"old".to_vec(), 2));
        #[cfg(target_os = "linux")]
        {
            // A folder opens as a file does, and cannot be read: it fails with the hidden file made.
            assert!(copy_whole(&dir, &dir.join("a.jpg")).is_err());
            assert_eq!((std::fs::read(dir.join("a.jpg")).unwrap(), names()), (b"old".to_vec(), 2));
        }
        copy_whole(&dir.join("kept.jpg"), &dir.join("a.jpg")).unwrap();
        assert_eq!((std::fs::read(dir.join("a.jpg")).unwrap(), names()), (b"new".to_vec(), 2));
        // A folder where no file can be made: a file that can be written is written in place, a
        // read-only one is refused.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            crate::test_skip::as_a_user();
            let closed = dir.join("closed");
            std::fs::create_dir_all(&closed).unwrap();
            std::fs::write(closed.join("a.jpg"), b"old").unwrap();
            std::fs::write(closed.join("b.jpg"), b"old").unwrap();
            std::fs::set_permissions(closed.join("b.jpg"), std::fs::Permissions::from_mode(0o444)).unwrap();
            std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o555)).unwrap();
            copy_whole(&dir.join("kept.jpg"), &closed.join("a.jpg")).unwrap();
            assert_eq!(std::fs::read(closed.join("a.jpg")).unwrap(), b"new");
            assert!(copy_whole(&dir.join("kept.jpg"), &closed.join("b.jpg")).is_err());
            assert_eq!(std::fs::read(closed.join("b.jpg")).unwrap(), b"old");
            assert_eq!(std::fs::read_dir(&closed).unwrap().count(), 2);
            std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
