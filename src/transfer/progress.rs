//! What a paste tells the UI while it runs (`Progress`): counts, bytes, the file under way, what
//! was left out, and the phase the copy box shows.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use super::Staging;
use super::by_phone::ByPhone;
use crate::source::Error;

/// Shared with the UI, which shows it while the copy runs.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub files: AtomicUsize,
    pub files_total: AtomicUsize,
    /// The files left out of the copy (`left_out::not_to_come`), and their bytes: counted in the
    /// totals, they will not come. Only what shows the copy under way looks at them (`counted`).
    pub left_files: AtomicUsize,
    pub left_bytes: AtomicU64,
    /// Items found while looking inside the folders, before the copy starts.
    pub found: AtomicUsize,
    /// Links to folders the walk of a server left out (`ftp::Server::walk`, `sftp::Server::walk`), and
    /// links out of the folder copied on this computer (`Store::walk`), to a file too, as walked: said at the end of the copy, and left where they were by a move (#183).
    pub links_skipped: Mutex<Vec<String>>,
    /// Those of `links_skipped` lead out of the folder copied, on this computer: said so at the end.
    pub links_out: AtomicBool,
    /// Destination folders that got something new since the UI last looked: it reads them again,
    /// so a copy shows up while it runs.
    pub touched: Mutex<Vec<String>>,
    /// Destination folders whose new names are not known to be on the disk yet (`on_disk`).
    pub unsynced: Mutex<std::collections::BTreeSet<String>>,
    /// The folders made on this computer, parents first, with the permissions of their originals: a read-only one can
    /// be written in until the end (`folders_done`). And with their date, those moved from another disk (`other_disk`).
    pub(crate) folders: Mutex<Vec<(std::path::PathBuf, crate::replace::rights::Rights, Option<std::time::SystemTime>)>>,
    /// Where a move goes, a folder on a disk of this computer.
    pub(crate) moved_to: OnceLock<std::path::PathBuf>,
    /// Seconds spent looking, for the log.
    pub looked: Mutex<f64>,
    /// When the copy itself started, after looking: the UI works out speed and time left from it.
    pub started: OnceLock<Instant>,
    /// When the paste began, counting its looking inside folders and the phone working by itself
    /// (`App::tell_transfer`: a long one says when it ends).
    pub begun: OnceLock<Instant>,
    /// Name of the file being copied.
    pub current: Mutex<String>,
    /// Shared with who writes on a server (`paste_stop`).
    pub cancel: Arc<AtomicBool>,
    /// The speed of the last seconds, as the UI shows it.
    pub recent: Mutex<Recent>,
    /// Items of a phone or a server left out because of their name (`allowed`), as found: a
    /// message at the end of the copy, which is not an error (the rest was copied), and a move
    /// keeps the folders that hold them.
    pub refused: Mutex<Vec<String>>,
    /// Folders named as EyeCanSee's trash (`TRASH_DIR`) below a folder copied, left out of the
    /// copy (`place`), each once: a message at the end names them (CTN). A folder of the user
    /// with that name cannot be told from a trash, so it is left out too.
    pub trash_left: Mutex<Vec<String>>,
    /// The file system of the disk of arrival (`crypt::file_system`), asked once, at the first
    /// file FAT would not hold (`fat::fits`).
    pub disk: OnceLock<Option<String>>,
    /// The items of the plan made in the folder of arrival, by their names there, in the order
    /// made: the UI selects the last one (#323). Not what is copied below a folder.
    pub made: Mutex<Vec<String>>,
    /// What a move left in the folders it moved without copying it (`originals`): items that
    /// arrived while it ran, or a folder holding what cannot be seen. They stay, with their
    /// folders, and a message at the end of the copy names them (#194).
    pub left: Mutex<Vec<String>>,
    /// While a move removes the originals of a folder it copied (`originals::delete`): how many
    /// files are to go, and how many went. 0 when not removing: the copy goes on, or it ended.
    pub removing: AtomicUsize,
    pub removed: AtomicUsize,
    /// Files whose source could not be read, or that did not arrive whole, with why, as found: left out, the rest copied, a
    /// message at the end names them, and a move keeps them where they were (L17 of 2026-11-21:
    /// a link a server listed as a file stopped the copy, and the files after it were never
    /// copied, with only the error to say so).
    pub failed: Mutex<Vec<(String, Error)>>,
    /// The last files, one after the other, that did not arrive whole (`not_whole::left_out`; among
    /// `failed`): one that arrives starts the count again.
    pub cut_in_a_row: AtomicUsize,
    /// The files left to copy, not those a rename moves; and how many were left when files that did
    /// not arrive whole, one after the other, stopped the paste: never tried (D347).
    pub to_come: AtomicUsize,
    pub never_tried: AtomicUsize,
    /// The files to copy by their paths, in the order they go (`in_order`): those a paste stopped by an
    /// error did not come to are the last of them, named at the end (`transfer_end::one_count`, CONTI3).
    pub planned: Mutex<Vec<String>>,
    /// Items answered Skip, their name already there (`skips`): said at the end (#356).
    pub skipped: AtomicUsize,
    /// Folders a move took whole, as a change of place (`renames`): among the files in the copy
    /// box, said as folders at the end (#356: "1 file moved" for a folder).
    pub folders_moved: AtomicUsize,
    /// Files a move copied without moving them: their folder stays whole, with an item below it
    /// left out for its name (`left_below`), or the original could not go, or the move stopped
    /// before it went (`only_copied`, `originals::delete`); said as copied at the end (audit F.8 of 27/11).
    pub kept: AtomicUsize,
    /// The files a phone moved one by one, their folder merged into another (`across::file`): their
    /// originals are gone, whatever becomes of the rest.
    pub in_place: Mutex<HashSet<String>>,
    /// The files a move copied, with the bytes that arrived: one no longer of that size when its
    /// original would go stays (`originals::remove_file`, SPG; `last_look`).
    pub last: super::last_look::Last,
    /// The dates of the files of a phone or a server, for their copies.
    pub(crate) dates: super::dates::Dates,
    /// Why, on FTP: the first folder of the move that could not be told from a link
    /// (`originals::Links::on_ftp`, `ftp::stopped`); said under their count (NOMSP).
    pub kept_why: OnceLock<Error>,
    /// Empty folders a move copied and could not remove (`originals::remove_link`: on FTP one not
    /// told from a link): no file of theirs is in `kept`, so they are named (FTPVUO, 23/12).
    pub kept_empty: Mutex<Vec<String>>,
    /// The deepest folder that holds every item pasted, and the folder of arrival: the message at
    /// the end names the files from there on (`notice_list::common_folder`). Unset: whole.
    pub tops: OnceLock<[String; 2]>,
    /// The address of the first of the two (`navigation::shown`): it may be of another place than the
    /// folder of arrival.
    pub from: OnceLock<String>,
    /// A big file of a phone on its way to the same phone through this computer, which half
    /// (`through_pc`): the copy box says it.
    pub staging: Mutex<Option<Staging>>,
    /// A copy the phone makes by itself inside one storage: its window is a modal (`by_phone`).
    pub by_phone: ByPhone,
    /// Photos that arrived without their `.xmp`, at which the paste stopped (`copy_item`): with none
    /// where they are, and with the one that was there before (`transfer_end::xmp_missing`, XMPDET).
    pub without_xmp: AtomicUsize,
    pub old_xmp: AtomicUsize,
    /// From a phone to itself, any of its storages: unplugged, it may still end the file it was
    /// given, so how many did not arrive is not known (`transfer_end::not_done`).
    pub inside_phone: AtomicBool,
    /// What the paste did, item by item, as it went (also when it stopped halfway), for Undo (#377).
    pub did: Mutex<Vec<crate::file_undo::Did>>,
    /// The undo of this paste, made at its end (`file_undo::seal`); unset when it did nothing.
    pub undo: OnceLock<crate::file_undo::Last>,
    /// What becomes of a file of this computer the paste replaces (#377): the app's go to the trash.
    pub replaced: crate::replaced::Replaced,
    /// Files not replaced because the trash refused the file there (#377, Piero, 30/11), or because it
    /// changed after the answer (INCSOS): source, destination and why. The rest is pasted; a message
    /// at the end names them, and a move keeps them where they were.
    pub not_replaced: Mutex<Vec<(String, String, Error)>>,
    /// The files there that the paste replaces, as they were as it started (`asked`).
    pub(crate) asked: Mutex<HashMap<String, crate::replace::seen::There>>,
    /// The files the question of the paste was about, by their names there, as they were when it opened
    /// (`transfer::question`).
    pub(crate) question: super::AsListed,
}

impl Progress {
    /// The next files to go are those of `list`, in its order: a folder puts each sidecar after its photo
    /// (`across::Couples`), and `planned` had them as they were read.
    pub(super) fn in_order(&self, list: &[(String, String, u64)]) {
        let mut planned = self.planned.lock().unwrap();
        let next = planned.len().saturating_sub(self.to_come.load(Ordering::Relaxed));
        for (file, (from, _, _)) in planned[next..].iter_mut().zip(list.iter().filter(|(from, _, _)| !from.ends_with('/'))) {
            file.clone_from(from);
        }
    }

    /// Nothing more is written in the `folders`.
    pub(super) async fn folders_done(&self) {
        let folders = std::mem::take(&mut *self.folders.lock().unwrap());
        // The deepest first: one that cannot be entered would hold them. The date before, of one that cannot be read after.
        let done = move || {
            for (folder, like, date) in folders.iter().rev() {
                super::other_disk::give(folder, *date);
                like.end(folder);
            }
        };
        let _ = crate::source::off(done).await;
    }

    /// `from` arrived whole as `to` (`file_undo::Did::Item`).
    pub(super) fn arrived(&self, from: &str, to: &str) {
        self.did.lock().unwrap().push(crate::file_undo::Did::Item { from: from.to_string(), to: to.to_string() });
    }

    /// The file at `to`, replaced, went `away` (`file_undo::Did::Replaced`).
    pub(crate) fn went(&self, to: &str, away: crate::replaced::Away) {
        self.did.lock().unwrap().push(crate::file_undo::Did::Replaced { to: to.to_string(), away });
    }

    /// The folder `to` made by a merge for `from` (`file_undo::Did::Dir`).
    pub(super) fn made_dir(&self, from: &str, to: &str) {
        self.did.lock().unwrap().push(crate::file_undo::Did::Dir { from: from.to_string(), to: to.to_string() });
    }

    /// The files done so far, without those a phone moved one by one (`in_place`).
    pub(super) fn copied(&self) -> usize {
        self.files.load(Ordering::Relaxed) - self.in_place.lock().unwrap().len()
    }

    /// The files copied of an item of the plan, `before` it so many (`copied`), when its originals all
    /// stay: a move (`cut`) stopped half way through a folder said those moved.
    pub(super) fn only_copied(&self, cut: bool, before: usize) {
        if cut {
            self.kept.fetch_add(self.copied() - before, Ordering::Relaxed);
        }
    }

    /// The folder `from` arrived whole as `to`, a new one; `parts`: what a move (`cut`) copied of it, itself
    /// first (`file_undo::Did::Part`).
    pub(super) fn folder_arrived(&self, (from, to): (&str, &str), cut: bool, parts: &[(String, String)]) {
        self.arrived(from, to);
        let parts = parts.iter().filter(|_| cut).cloned();
        self.did.lock().unwrap().extend(parts.map(|(from, to)| crate::file_undo::Did::Part { from, to }));
    }
}

/// What the copy box shows (`Progress::phase`).
#[derive(Debug, PartialEq)]
pub enum Phase {
    /// Looking inside the folders, before the copy: items found.
    Looking(usize),
    /// Copying: files and bytes, copied and in all.
    Copying { files: usize, files_total: usize, done: u64, total: u64 },
    /// Removing the originals of a folder moved: files gone and to go. No bytes move then, so
    /// no speed and no time left (#194: a speed falling to nothing showed at 100%).
    Removing { removed: usize, total: usize },
}

impl Phase {
    /// The part of the bar filled: bytes copied, or originals removed.
    pub fn fraction(&self) -> f32 {
        let part = |n: u64, of: u64| if of > 0 { n as f32 / of as f32 } else { 0.0 };
        match *self {
            Phase::Looking(_) => 0.0,
            Phase::Copying { done, total, .. } => part(done, total),
            Phase::Removing { removed, total } => part(removed as u64, total as u64),
        }
    }
}

impl Progress {
    pub fn phase(&self) -> Phase {
        let removing = self.removing.load(Ordering::Relaxed);
        if removing > 0 {
            return Phase::Removing { removed: self.removed.load(Ordering::Relaxed).min(removing), total: removing };
        }
        if self.started.get().is_none() {
            return Phase::Looking(self.found.load(Ordering::Relaxed));
        }
        let (files, done, total) = self.counted();
        Phase::Copying { files, files_total: self.files_total.load(Ordering::Relaxed), done, total }
    }

    /// The files gone by, the bytes copied and those to copy in all, as the box and the window of
    /// a phone show them: the files left out have gone by; their bytes are off the total, not
    /// among those copied, which tell the speed.
    pub fn counted(&self) -> (usize, u64, u64) {
        let total = self.total.load(Ordering::Relaxed).saturating_sub(self.left_bytes.load(Ordering::Relaxed));
        (self.files.load(Ordering::Relaxed) + self.left_files.load(Ordering::Relaxed), self.done.load(Ordering::Relaxed), total)
    }
}

/// Bytes copied over the last `SPAN` seconds: the speed of the moment, as a system network meter
/// shows it, which moves with the line; the average since the start gives the time left.
#[derive(Default)]
pub struct Recent(std::collections::VecDeque<(f64, u64)>);

impl Recent {
    const SPAN: f64 = 4.0;

    /// `done` bytes at `now` seconds; bytes per second once a second has been seen.
    pub fn speed(&mut self, now: f64, done: u64) -> Option<f64> {
        self.0.push_back((now, done));
        while self.0.front().is_some_and(|(t, _)| now - t > Self::SPAN) {
            self.0.pop_front();
        }
        let (t0, d0) = *self.0.front()?;
        (now - t0 >= 1.0).then(|| done.saturating_sub(d0) as f64 / (now - t0))
    }
}
