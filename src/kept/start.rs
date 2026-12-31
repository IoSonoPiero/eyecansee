//! The changed versions an earlier start left on this computer (sending them to the phone or the
//! server had failed, or EyeCanSee was closed before), offered again (2.29f, D213): what is there
//! at the start, and the way of each one back to its place. Nothing connects before Save is
//! pressed. Then the original is looked at: as it was, the version goes over it; another file now,
//! or gone, the user is asked. A version leaves this computer only once it is there, read again.
//! The windows: `start_ui.rs`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Weak;
use std::sync::mpsc::Receiver;

use super::note::{Left, Note, Original};
use super::{Send, create, forget_in};
use crate::source::{self, Deletion, Error, Store};

/// The original as Save finds it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Found {
    /// The file the changed version was made from.
    Same,
    Changed,
    /// Not told: kept by a version before 0.80.0, a place that gives no dates.
    Unknown,
    /// No file of that name: the original gone, or a new copy that never arrived.
    Gone,
}

/// The original of `note`, whose place now has `now` under its name (size and date as listed).
fn found(note: &Note, now: Option<(u64, &str)>) -> Found {
    let Some((size, modified)) = now else { return Found::Gone };
    match &note.original {
        // The name was free then: whatever has it now is another file.
        _ if note.send == Some(Send::Create) => Found::Changed,
        Original::Changed => Found::Changed,
        Original::Unknown => Found::Unknown,
        Original::Seen { size: before, .. } if *before != size => Found::Changed,
        Original::Seen { modified: before, .. } if before.is_empty() || modified.is_empty() => Found::Unknown,
        Original::Seen { modified: before, .. } if before == modified => Found::Same,
        Original::Seen { .. } => Found::Changed,
    }
}

/// How a version goes to its place, once that is known.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Way {
    /// Over the original, which goes as said.
    Over(Deletion),
    /// A new file, at this path, never over another one.
    New(String),
}

/// Asked before a version is sent: its original is not the one it was made from.
#[derive(Clone, Debug)]
pub(crate) struct Question {
    pub(crate) left: Left,
    pub(crate) found: Found,
    /// Where Replace sends the original.
    pub(crate) how: Deletion,
    /// Where Save next to it puts the version: a free name of the same folder.
    pub(crate) beside: String,
}

/// What came of a version sent.
pub(crate) enum Step {
    /// There, at this path; the phone's session it went through.
    Done(String, Option<Store>),
    Ask(Box<Question>),
    /// Still on this computer: why, and the phone's session it could not go through.
    Failed(Error, Weak<crate::mtp::Phone>),
}

/// What a version needs from the settings: the word of a copy ("edited"), and where a file replaced
/// on a phone or a server goes, for a version whose note does not say it.
#[derive(Clone)]
pub(crate) struct Rules {
    pub(crate) word: String,
    pub(crate) remote: crate::settings::RemoteDelete,
}

/// `left` sent from the data folder `root` to its place, opened now; `way`: as the user answered.
pub(crate) async fn go(root: PathBuf, left: Left, way: Option<Way>, rules: Rules) -> Step {
    match source::open(&left.note.base) {
        Err(e) => Step::Failed(e, Weak::new()),
        Ok(place) => match sent(&root, &place.op, &left, way, &rules).await {
            Ok(Ok(path)) => Step::Done(path, matches!(place.op, Store::Mtp(_)).then_some(place.op)),
            Ok(Err(question)) => Step::Ask(question),
            Err(e) => Step::Failed(e, super::session(&place.op)),
        },
    }
}

/// `left` sent to `store`: the path where it is, or what to ask first. No longer kept in `root`
/// once it is there.
async fn sent(root: &Path, store: &Store, left: &Left, way: Option<Way>, rules: &Rules) -> Result<Result<String, Box<Question>>, Error> {
    let path = left.note.path.clone();
    let data = bytes::Bytes::from(tokio::fs::read(&left.file).await.map_err(|e| ("error-detail", e.to_string()))?);
    let how = goes(left, store, rules);
    let way = match way {
        Some(way) => way,
        None => {
            let dir = source::parent(&path);
            let listing = store.list(&dir).await?;
            let now = listing.files.iter().find(|f| f.path == path);
            // Sent already, its answer lost (the connection gone, EyeCanSee closed at that moment).
            if now.is_some_and(|f| f.size == data.len() as u64) && store.read(&path).await? == data {
                log!("kept copy {:?}: already in its place", left.file);
                forget_in(root, &left.file);
                return Ok(Ok(path));
            }
            let names = store.names(&dir).await?;
            // Some places list a folder that is not there as an empty one.
            if names.is_empty() {
                store.check_dir(&dir).await?;
            }
            // There, but not among the images listed, or not listed at all (a hidden name on some
            // FTP servers, #459): nothing is known of it.
            let there = names.contains(left.name()) || now.is_none() && store.unlisted(&path).await;
            let found = match now {
                None if there => found(&Note { original: Original::Unknown, ..left.note.clone() }, Some((0, ""))),
                now => found(&left.note, now.map(|f| (f.size, f.modified.as_str()))),
            };
            let found = match found {
                Found::Changed | Found::Unknown if now.is_some() && as_asked(store, left).await => Found::Same,
                found => found,
            };
            log!("kept copy {:?}: the original {found:?}", left.file);
            if found != Found::Same {
                let beside = format!("{dir}{}", beside(store, &dir, left.name(), &rules.word, names.into_iter().collect()).await);
                return Ok(Err(Box::new(Question { left: left.clone(), found, how, beside })));
            }
            // Over a file EyeCanSee itself had written: deleted, as that save would have done.
            Way::Over(if left.note.send == Some(Send::Again) { Deletion::Permanent } else { how })
        }
    };
    let path = match way {
        Way::Over(how) => super::until_in_place(Some(root), Some(&left.file), crate::replace::replace_checked(store, &path, data, how)).await.map(|()| path)?,
        Way::New(to) => new(store, &to, data).await.map(|()| to)?,
    };
    forget_in(root, &left.file);
    Ok(Ok(path))
}

/// Whether the original of `left`, asked of the file itself, is as its note says. The date of the note
/// may come from there (`Original::read`), and an FTP server writes it there in another way than in
/// a listing, or a listing tells it to the minute.
async fn as_asked(store: &Store, left: &Left) -> bool {
    if !matches!(left.note.original, Original::Seen { .. }) {
        return false;
    }
    let now = store.stamp(&left.note.path).await.ok();
    now.and_then(|s| Some((s.size?, s.modified))).is_some_and(|(size, modified)| found(&left.note, Some((size, &modified))) == Found::Same)
}

/// The name of a copy of `name` free in `dir`, whose names are `taken`: free also of the items its
/// listing leaves out (`Store::unlisted`, #459).
async fn beside(store: &Store, dir: &str, name: &str, word: &str, mut taken: Vec<String>) -> String {
    let mut free = crate::edit::save::copy_name(name, None, word, &taken);
    for _ in 0..crate::trash::UNLISTED_TRIES {
        if !store.unlisted(&format!("{dir}{free}")).await {
            break;
        }
        taken.push(free);
        free = crate::edit::save::copy_name(name, None, word, &taken);
    }
    free
}

/// Where the original of `left` goes when it is replaced: as its note says, else as the settings.
fn goes(left: &Left, store: &Store, rules: &Rules) -> Deletion {
    left.note.how.unwrap_or_else(|| store.deletion(&left.note.path, false, rules.remote, crate::recycle_bin::Check::Keep))
}

/// `data` as the new file `path`, read again.
async fn new(store: &Store, path: &str, data: bytes::Bytes) -> Result<(), Error> {
    create(store, path, data.to_vec()).await?;
    whole_there(store, path, &data).await
}

/// `path` has exactly the bytes `data` just written there. One that has not stays where it is:
/// another program may have put its own file under the name since, and only that one be lost.
async fn whole_there(store: &Store, path: &str, data: &[u8]) -> Result<(), Error> {
    if store.read(path).await? == data {
        return Ok(());
    }
    log!("kept copy: {path:?} is not what was written, left there");
    Err(("tiff-error-check", String::new()))
}

/// The kept `file` of `root` copied into `folder` under its name, " (2)" after it when taken; whole
/// there, it is no longer kept. Gives the new file.
pub(super) fn into_folder(root: &Path, file: &Path, folder: &Path) -> std::io::Result<PathBuf> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Each name can be taken by another program as it is tried.
    for _ in 0..crate::replace::BESIDE_TRIES {
        let taken = std::fs::read_dir(folder)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        let to = folder.join(source::free_name(&taken, &name));
        let mut out = match std::fs::File::create_new(&to) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            r => r?,
        };
        let copied = std::fs::File::open(file).and_then(|mut from| std::io::copy(&mut from, &mut out)).and_then(|_| out.sync_all());
        drop(out);
        // Cut short (a full disk) it goes; copied and not the same, it stays: it may be another
        // program's by now.
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&to);
            return Err(e);
        }
        return super::checked(root, file, &to).map(|()| to);
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// A version of the window, and whether its box is ticked.
pub(crate) struct Row {
    pub(crate) left: Left,
    pub(crate) on: bool,
}

/// The versions Save is sending, one at a time.
pub(crate) struct Run {
    pub(super) queue: VecDeque<Left>,
    /// The one on its way, and its end.
    pub(super) now: Option<(Left, Receiver<Step>)>,
    /// Those there: their name, and whether on a phone.
    pub(super) done: Vec<(String, bool)>,
    pub(super) failed: Vec<(Left, Error, Weak<crate::mtp::Phone>)>,
}

/// What came of Save to a folder: the folder, the files made, those that failed.
pub(crate) type Copied = (PathBuf, Vec<PathBuf>, Vec<(Left, Error)>);

/// The versions left by an earlier start, in the app (`App::kept_start`).
#[derive(Default)]
pub(crate) struct State {
    /// Found at the start, until the grid is in front for the first time.
    pub(super) waiting: Vec<PathBuf>,
    /// Those of the window: open while there is one.
    pub(crate) rows: Vec<Row>,
    /// Delete… asked about these.
    pub(super) deleting: Option<Vec<Left>>,
    /// To be sent once the master password of the servers is given.
    pub(super) locked: Vec<Left>,
    pub(super) run: Option<Run>,
    pub(super) question: Option<Box<Question>>,
    pub(super) folder: Option<Receiver<Option<Copied>>>,
}

impl State {
    /// At the start of the only window open: another one could be sending what is there now.
    pub(crate) fn at_start() -> Self {
        let waiting: Vec<_> = super::dir().filter(|_| crate::other_windows::alone()).map(|root| super::note::left_in(&root)).unwrap_or_default().into_iter().map(|l| l.file).collect();
        if !waiting.is_empty() {
            log!("kept: {} changed versions left on this computer", waiting.len());
        }
        State { waiting, ..Default::default() }
    }

    /// The window is still to come at this start: no tip of the day then.
    pub(crate) fn to_come(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The grid is in front: the versions found at the start and still there, all ticked, but
    /// those of a save made since, sent now or with a window of its own (`sending`).
    pub(super) fn open(&mut self, sending: impl Fn(&Left) -> bool) {
        let still = std::mem::take(&mut self.waiting).into_iter().filter_map(|file| Left::of(file.parent()?));
        self.rows = still.filter(|l| !sending(l)).map(|left| Row { left, on: true }).collect();
    }

    /// The version kept as `file` is no longer to be offered.
    pub(crate) fn forget(&mut self, file: &Path) {
        self.rows.retain(|r| r.left.file != file);
    }

    pub(super) fn ticked(&self) -> Vec<Left> {
        self.rows.iter().filter(|r| r.on || self.rows.len() == 1).map(|r| r.left.clone()).collect()
    }
}

#[cfg(test)]
#[path = "start_tests.rs"]
mod tests;
