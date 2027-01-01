//! A folder's listing: its folders, the images and videos shown, the trash folder, the leftovers
//! of an interrupted "Save", Android's trashed files and what the grid leaves out; its sorting.

use super::{TRASH_DIR, android_trashed, is_trash, leftover};
use crate::decode::is_media;
use crate::settings::SortBy;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

/// The order of names wherever they are listed (the grid, the tree, the lists of the messages;
/// Piero, 21/11: "img10" came before "img2"): capitals and small letters together, numbers by
/// their value ("photo2" before "photo10"), and a name before the same name with something
/// added in front of its extension ("model.gltf" before "model-02.gltf"). Paths are compared
/// folder by folder. Two names that differ only in capitals, or in the zeros in front of a
/// number, always come in the same order (that of their characters).
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.split('/'), b.split('/'));
    loop {
        let (p, q) = match (x.next(), y.next()) {
            (Some(p), Some(q)) => (p, q),
            (p, q) => return p.is_some().cmp(&q.is_some()).then_with(|| a.cmp(b)),
        };
        let ((p, p_ext), (q, q_ext)) = (apart(p), apart(q));
        let order = runs(p, q).then_with(|| runs(p_ext, q_ext));
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// A name and its extension; the dot of a hidden name (".git") is not that of an extension.
fn apart(name: &str) -> (&str, &str) {
    name.rfind('.').filter(|&i| i > 0).map_or((name, ""), |i| (&name[..i], &name[i + 1..]))
}

/// `natural` on a piece of a name: character by character without their case, a run of digits
/// as the number it writes.
fn runs(mut a: &str, mut b: &str) -> Ordering {
    loop {
        let (Some(c), Some(d)) = (a.chars().next(), b.chars().next()) else { return a.len().cmp(&b.len()) };
        let order = if c.is_ascii_digit() && d.is_ascii_digit() {
            let digits = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            let (m, n) = (digits(a), digits(b));
            let (p, q) = (a[..m].trim_start_matches('0'), b[..n].trim_start_matches('0'));
            (a, b) = (&a[m..], &b[n..]);
            p.len().cmp(&q.len()).then_with(|| p.cmp(q))
        } else {
            (a, b) = (&a[c.len_utf8()..], &b[d.len_utf8()..]);
            c.to_lowercase().cmp(d.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Files whose kind `Listing::kinds` looked at on this thread (audit 1.9: every file of the
    /// folder at every pass of the status bar).
    pub static KINDS_LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Default, Clone)]
pub struct Listing {
    /// In the grid's order (`sort_items`): by name, or by date when the files are (`Listing::sort`
    /// leaves them by name, as the folder pickers want them).
    pub dirs: Vec<String>,
    /// The date of each folder of `dirs`, by its path, as the source gives it (as
    /// `File::modified`); one without a date (or dated the first second of 1970) is not in it. For the sorting by date (Piero, 7/12).
    pub dir_dates: HashMap<String, String>,
    pub files: Vec<File>,
    /// The trash folder in this folder, if any: kept out of `dirs`, it opens from its own button
    /// in the toolbar (among the folders it was in the way).
    pub trash: Option<String>,
    /// Hidden files of an interrupted "Save" (`save_names`), for `Store::recover`: their size and
    /// date tell whether one is still being written.
    pub leftovers: Vec<File>,
    /// Files whose last change was cut short, given up by this reading: they are as they were before
    /// it (`Store::recover`), and it is said once (`App::save_cut_said`).
    pub cut_short: Vec<String>,
    /// Files in Android's trash (`android_trashed`): shown in the folder's trash, not here.
    pub trashed: Vec<File>,
    /// Names of what the grid leaves out: files that are not media, hidden items (a name starting
    /// with ".", EyeCanSee's trash too, Android's trashed files, Windows' hidden attribute), and
    /// in the app what View > Show leaves out (`App::on_listed`). For the check before deleting a
    /// folder, and the names taken by Save as… (`App::convert_free`).
    pub unseen: Vec<String>,
    /// `kinds`, worked out once: the status bar asked it of every file at every pass (audit 1.9),
    /// the menu bar's buttons of the add-ons at every frame (audit 6/12 P.1). A listing made anew
    /// starts without it; one whose `files` change in place is given `OnceLock::new()`
    /// (`App::renamed`), as one sorted again (`sort_items`, `sort_pixels`).
    pub kinds: std::sync::OnceLock<Kinds>,
    /// The folder was not found, or is not a folder (`local::list`): read as empty. A share of the
    /// network that cannot be reached gives it too (on Windows ERROR_BAD_NETPATH is io's
    /// NotFound), so its timed reading, or the watcher's, keeps the grid (`App::network_listed`).
    pub missing: bool,
    /// With `missing`, on a disk of this computer: the first folder above still there
    /// (`local::above`), opened in its place (`folder_gone`).
    pub above: Option<String>,
    /// When the folder itself was made, on a disk of this computer that says it: another date is
    /// another folder under the same name (`App::folder_gone`).
    pub made: Option<std::time::SystemTime>,
}

/// What the files of a listing are, as their names say (`Listing::kinds`).
#[derive(Clone, Default)]
pub struct Kinds {
    pub videos: usize,
    pub audio: usize,
    /// A file only the additional formats open (`decode::is_magick`).
    pub magick: bool,
    /// A STEP, IGES or BREP file, opened by the CAD engine (`occt::occt_name`).
    pub occt: bool,
    /// PDFs (`decode::is_pdf`: none without the feature `pdf`), shown by the PDF engine.
    pub pdfs: usize,
    /// Files encrypted with a password (`decode::is_encrypted`): the viewer goes past them.
    pub encrypted: usize,
    /// With some encrypted, the positions in `files` of the others: those the viewer moves among,
    /// asked for at every frame (`App::viewer_set`, audit V.2 of the 0.80.0).
    pub clear: Option<Arc<[usize]>>,
}

#[derive(Clone)]
pub struct File {
    pub path: String,
    /// Size and modification date: they identify the file's version for the thumbnail cache.
    pub size: u64,
    /// As the source gives it ("" if it does not): only used for comparison.
    pub modified: String,
}

impl Listing {
    /// One item of a folder being read, put where it belongs: the hidden files of an interrupted
    /// "Save" in `leftovers`, Android's trashed files in `trashed`, then folders and images. Hidden
    /// items are not shown, apart from EyeCanSee's trash folders; `shown` false hides it too
    /// (Windows' hidden attribute, a file being written). Folder paths end in "/".
    pub(crate) fn add(&mut self, path: String, name: &str, is_dir: bool, size: u64, modified: String, shown: bool) {
        // A folder a move put aside too (audit F.7 of 27/11): its name back when free.
        if (!is_dir && leftover(name)) || (is_dir && crate::trash::moved_aside(name)) {
            self.leftovers.push(File { path: path.clone(), size, modified: modified.clone() });
        }
        if !is_dir && android_trashed(name).is_some() {
            self.unseen.push(name.to_string());
            self.trashed.push(File { path, size, modified });
            return;
        }
        if !shown || name.starts_with('.') {
            self.unseen.push(name.to_string());
        }
        if !shown || (name.starts_with('.') && !(is_dir && name == TRASH_DIR)) {
            return;
        }
        if is_dir {
            // An FTP server that gives no date gives the first second of 1970 (`ftp::Server::list`).
            if !modified.is_empty() && modified != "0" {
                self.dir_dates.insert(path.clone(), modified);
            }
            self.dirs.push(path);
        } else if is_media(name) {
            self.files.push(File { path, size, modified });
        } else {
            self.unseen.push(name.to_string());
        }
    }

    /// What the files are, looked at once (`kinds`).
    pub fn kinds(&self) -> Kinds {
        self.kinds.get_or_init(|| {
            #[cfg(test)]
            KINDS_LOOKED.with(|n| n.set(n.get() + self.files.len()));
            let count = |kind: fn(&str) -> bool| self.files.iter().filter(|f| kind(&f.path)).count();
            let any = |kind: fn(&str) -> bool| self.files.iter().any(|f| kind(&f.path));
            let encrypted = count(crate::decode::is_encrypted);
            Kinds {
                videos: count(crate::decode::is_video),
                audio: count(crate::decode::is_audio),
                magick: any(crate::decode::is_magick),
                occt: any(crate::occt::occt_name),
                pdfs: count(crate::decode::is_pdf),
                encrypted,
                clear: (encrypted > 0).then(|| (0..self.files.len()).filter(|&i| !crate::decode::is_encrypted(&self.files[i].path)).collect()),
            }
        }).clone()
    }

    /// How many of the files are videos, and how many audio files (the status bar), counted once.
    pub fn played(&self) -> (usize, usize) {
        let k = self.kinds();
        (k.videos, k.audio)
    }

    /// Folders and files by name (`natural`). Also takes the trash folder out of `dirs`, into
    /// `trash`.
    pub fn sort(&mut self) {
        if let Some(i) = self.dirs.iter().position(|d| is_trash(d)) {
            self.trash = Some(self.dirs.remove(i));
        }
        self.dirs.sort_by(|a, b| natural(a, b));
        self.files.sort_by(|a, b| natural(&a.path, &b.path));
    }

    /// Items in the order chosen by the user: folders (always before the files) by name, or by
    /// date when sorting by date (Piero, 7/12, as File Explorer and Nautilus); the images by
    /// it, ties broken by name (`natural`). Those without a date (or with zero size) go last, in
    /// descending order too. The extension and the date of each item are worked out once, not
    /// for each comparison (audit 2.28).
    pub fn sort_items(&mut self, by: SortBy, desc: bool) {
        let tz = jiff::tz::TimeZone::system();
        self.sort_dirs(by, desc, &tz);
        let key = |f: &File| match by {
            SortBy::Type => Key::Ext(f.path.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()),
            SortBy::Date => Key::Date(crate::human::parse_modified_in(&f.modified, &tz)),
            SortBy::Size => Key::Size(f.size),
            SortBy::Name => Key::Name,
        };
        let mut keyed: Vec<(Key, File)> = std::mem::take(&mut self.files).into_iter().map(|f| (key(&f), f)).collect();
        keyed.sort_by(|(x, a), (y, b)| {
            let flip = |o: Ordering| if desc { o.reverse() } else { o };
            let primary = match (x, y) {
                (Key::Ext(x), Key::Ext(y)) => flip(x.cmp(y)),
                (Key::Size(x), Key::Size(y)) => (*x == 0).cmp(&(*y == 0)).then(flip(x.cmp(y))),
                (Key::Date(x), Key::Date(y)) => by_date(*x, *y, desc),
                _ => flip(natural(&a.path, &b.path)),
            };
            primary.then_with(|| natural(&a.path, &b.path))
        });
        self.files = keyed.into_iter().map(|(_, f)| f).collect();
        // `Kinds::clear` is by position.
        self.kinds = Default::default();
    }

    /// By the number of pixels of each file (`of`), those without one last in descending order too,
    /// ties broken by name; the folders by name (#449, the details view's Resolution).
    pub fn sort_pixels(&mut self, of: impl Fn(&File) -> Option<u64>, desc: bool) {
        self.dirs.sort_by(|a, b| natural(a, b));
        let mut keyed: Vec<(Option<u64>, File)> = std::mem::take(&mut self.files).into_iter().map(|f| (of(&f), f)).collect();
        keyed.sort_by(|(x, a), (y, b)| {
            let primary = match (x, y) {
                (Some(x), Some(y)) if desc => y.cmp(x),
                (Some(x), Some(y)) => x.cmp(y),
                _ => x.is_none().cmp(&y.is_none()),
            };
            primary.then_with(|| natural(&a.path, &b.path))
        });
        self.files = keyed.into_iter().map(|(_, f)| f).collect();
        // As in `sort_items`.
        self.kinds = Default::default();
    }

    /// The folders by date with `SortBy::Date`, those without one after the others, in
    /// descending order too, and among them by name; by name (ascending) otherwise.
    fn sort_dirs(&mut self, by: SortBy, desc: bool, tz: &jiff::tz::TimeZone) {
        if by != SortBy::Date {
            self.dirs.sort_by(|a, b| natural(a, b));
            return;
        }
        let date = |d: &String| self.dir_dates.get(d).and_then(|m| crate::human::parse_modified_in(m, tz));
        let mut keyed: Vec<_> = std::mem::take(&mut self.dirs).into_iter().map(|d| (date(&d), d)).collect();
        keyed.sort_by(|(x, a), (y, b)| by_date(*x, *y, desc).then_with(|| natural(a, b)));
        self.dirs = keyed.into_iter().map(|(_, d)| d).collect();
    }
}

/// Two dates in the order chosen (`desc`); without a date after one with it, in both orders.
fn by_date(x: Option<jiff::Timestamp>, y: Option<jiff::Timestamp>, desc: bool) -> Ordering {
    match (x, y) {
        (Some(x), Some(y)) if desc => y.cmp(&x),
        (Some(x), Some(y)) => x.cmp(&y),
        _ => x.is_none().cmp(&y.is_none()),
    }
}

/// What `sort_items` compares the files by, worked out once for each.
enum Key {
    Name,
    Size(u64),
    Ext(String),
    Date(Option<jiff::Timestamp>),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By pixels: 10 × 10 and 5 × 20 are the same, by name; without a size last both ways, by name;
    /// the folders A-Z both ways, whatever order they were in.
    #[test]
    fn sort_pixels() {
        let f = |path: &str| File { path: path.into(), size: 1, modified: String::new() };
        let of = |f: &File| match f.path.as_str() {
            "big.png" => Some(4_000_000_000 * 3),
            "same10.png" | "same2.png" => Some(100),
            "small.png" => Some(1),
            _ => None,
        };
        let files = ["same10.png", "none2.mp3", "big.png", "none1.pdf", "same2.png", "small.png"];
        for (desc, wanted) in [
            (false, ["small.png", "same2.png", "same10.png", "big.png", "none1.pdf", "none2.mp3"]),
            (true, ["big.png", "same2.png", "same10.png", "small.png", "none1.pdf", "none2.mp3"]),
        ] {
            let mut l = Listing { dirs: vec!["b/".into(), "a10/".into(), "a2/".into()], files: files.map(f).to_vec(), ..Default::default() };
            l.sort_pixels(of, desc);
            assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), wanted, "descending {desc}");
            assert_eq!(l.dirs, ["a2/", "a10/", "b/"], "descending {desc}");
        }
    }

    #[test]
    fn sort_items() {
        let f = |path: &str, size, modified: &str| File { path: path.into(), size, modified: modified.into() };
        let mut l = Listing {
            files: vec![
                f("b.png", 300, "1776333600"),
                f("A.jpg", 100, ""),
                f("c.jpg", 200, "2026-01-01T00:00:00Z"),
            ],
            ..Default::default()
        };
        let names = |l: &Listing| l.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        l.sort_items(SortBy::Name, false);
        assert_eq!(names(&l), ["A.jpg", "b.png", "c.jpg"]);
        l.sort_items(SortBy::Size, true);
        assert_eq!(names(&l), ["b.png", "c.jpg", "A.jpg"]);
        // Without a date last, in reverse order too.
        l.sort_items(SortBy::Date, false);
        assert_eq!(names(&l), ["c.jpg", "b.png", "A.jpg"]);
        l.sort_items(SortBy::Date, true);
        assert_eq!(names(&l), ["b.png", "c.jpg", "A.jpg"]);
        l.sort_items(SortBy::Type, false);
        assert_eq!(names(&l), ["A.jpg", "c.jpg", "b.png"]);
    }

    /// Sorted by date the folders follow their date too, before the files all the same (Piero,
    /// 7/12); those without one (a phone or a server that does not say) after the others, in
    /// descending order too, and among them by name. Sorted otherwise, by name as before.
    #[test]
    fn folders_by_date() {
        let mut l = Listing::default();
        for (name, modified) in [("p/Old", "1600000000"), ("p/none 2", ""), ("p/new", "2026-11-01T10:00:00Z"), ("p/None 10", ""), ("p/mid", "2025-03-01T08:00:00"), ("p/same", "1600000000"), ("p/epoch", "0")] {
            l.add(format!("{name}/"), name.rsplit('/').next().unwrap(), true, 0, modified.into(), true);
        }
        l.add("p/z.jpg".into(), "z.jpg", false, 5, "1500000000".into(), true);
        l.add("p/a.jpg".into(), "a.jpg", false, 5, "2027-01-01T00:00:00Z".into(), true);
        assert_eq!(l.dir_dates.len(), 4, "a folder without a date has none: {:?}", l.dir_dates);
        l.sort();
        let dirs = |l: &Listing| l.dirs.iter().map(|d| d.trim_start_matches("p/").trim_end_matches('/').to_string()).collect::<Vec<_>>();
        let files = |l: &Listing| l.files.iter().map(|f| f.path.trim_start_matches("p/").to_string()).collect::<Vec<_>>();
        assert_eq!(dirs(&l), ["epoch", "mid", "new", "none 2", "None 10", "Old", "same"]);
        l.sort_items(SortBy::Date, false);
        assert_eq!(dirs(&l), ["Old", "same", "mid", "new", "epoch", "none 2", "None 10"]);
        assert_eq!(files(&l), ["z.jpg", "a.jpg"]);
        l.sort_items(SortBy::Date, true);
        assert_eq!(dirs(&l), ["new", "mid", "Old", "same", "epoch", "none 2", "None 10"]);
        assert_eq!(files(&l), ["a.jpg", "z.jpg"]);
        // The files after the folders, whatever their dates: the first file is the item after the last folder.
        assert_eq!(crate::listing::place(&l, "p/a.jpg"), Some(l.dirs.len()));
        assert_eq!(crate::listing::place(&l, "p/new/"), Some(0));
        for (by, desc) in [(SortBy::Name, false), (SortBy::Name, true), (SortBy::Size, true), (SortBy::Type, false)] {
            l.sort_items(by, desc);
            assert_eq!(dirs(&l), ["epoch", "mid", "new", "none 2", "None 10", "Old", "same"], "{} desc {desc}", by.label());
        }
    }

    /// Audit 1.9: the status bar counts the videos and the audio files of the folder once, not
    /// at every pass; a file renamed into another kind is counted as such.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn kinds_counted_once() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("source::listing::tests::kinds_counted_once") {
            return;
        }
        const N: usize = 300;
        let mut names: Vec<String> = (0..N).map(|i| format!("p{i:03}.png")).collect();
        names.extend(["v.mp4", "s.mp3"].map(String::from));
        let mut h = Harness::new(&folder("kinds-once", &names.iter().map(String::as_str).collect::<Vec<_>>()));
        h.until(|app| app.files().len() == N + 2 && app.listing_pending.is_empty(), "the folder listed");
        h.frame(Vec::new());
        KINDS_LOOKED.with(|n| n.set(0));
        h.frame(Vec::new());
        h.frame(Vec::new());
        let looked = KINDS_LOOKED.with(|n| n.get());
        assert_eq!(looked, 0, "the kinds of {} files looked at {looked} times in two frames", N + 2);
        let Some(Ok(l)) = h.app.listings.get(&h.app.dir) else { panic!("no listing") };
        assert_eq!(l.played(), (1, 1));
        let old = format!("{}p000.png", h.app.dir);
        h.app.renamed(&old, &format!("{}p000.mov", h.app.dir));
        let Some(Ok(l)) = h.app.listings.get(&h.app.dir) else { panic!("no listing") };
        assert_eq!(l.played(), (2, 1), "renamed into a video");
        assert!(h.app.thumb_state.thumb_queue_key.is_none(), "the thumbnail queue not made again with the new name");
    }

    /// Audit 2.28: sorted by date, each file's date is read once, not twice for each comparison
    /// (a phone's date without its zone is three `parse` and a change of zone each time).
    #[test]
    fn sort_by_date_reads_each_date_once() {
        const N: usize = 1000;
        let files = (0..N).map(|i| File { path: format!("p/{i:04}.jpg"), size: 1, modified: format!("2026-11-{:02}T10:{:02}:{:02}", 1 + i * 7 % 28, i * 13 % 60, i % 60) }).collect();
        let mut l = Listing { files, ..Default::default() };
        crate::human::PARSED.with(|n| n.set(0));
        l.sort_items(SortBy::Date, false);
        let parsed = crate::human::PARSED.with(|n| n.get());
        let dates: Vec<_> = l.files.iter().map(|f| crate::human::parse_modified(&f.modified).unwrap()).collect();
        assert!(dates.is_sorted(), "not by date");
        assert!(parsed <= N, "{parsed} dates read to sort {N} files");
    }

    /// Names as people read them (Piero, 21/11): numbers by their value, capitals and small
    /// letters together, a name before the same name with something added in front of its
    /// extension; whatever order they come in, also the names that differ only in capitals or in
    /// the zeros in front of a number.
    #[test]
    fn names_in_natural_order() {
        fn sorted<'a>(names: &[&'a str]) -> Vec<&'a str> {
            let mut v: Vec<&str> = names.to_vec();
            v.sort_by(|a, b| natural(a, b));
            let mut back: Vec<&str> = names.iter().rev().copied().collect();
            back.sort_by(|a, b| natural(a, b));
            assert_eq!(v, back, "the order depends on how they came");
            v
        }
        assert_eq!(sorted(&["foto10.jpg", "foto2.jpg", "Foto1.jpg", "foto.jpg"]), ["foto.jpg", "Foto1.jpg", "foto2.jpg", "foto10.jpg"]);
        assert_eq!(sorted(&["nodo-doppio-10.gltf", "nodo-doppio-02.gltf", "nodo-doppio.gltf", "nodo-doppio-3.gltf"]), ["nodo-doppio.gltf", "nodo-doppio-02.gltf", "nodo-doppio-3.gltf", "nodo-doppio-10.gltf"]);
        assert_eq!(sorted(&["foto (2).jpg", "foto.png", "foto.jpg", "B.jpg", "a.JPG"]), ["a.JPG", "B.jpg", "foto.jpg", "foto.png", "foto (2).jpg"]);
        // The same name but for capitals or zeros: always in the same order.
        assert_eq!(sorted(&["a.jpg", "A.jpg", "img02.jpg", "img2.jpg", "IMG2.jpg"]), ["A.jpg", "a.jpg", "IMG2.jpg", "img02.jpg", "img2.jpg"]);
        // Numbers longer than any integer, and those of an extension or of a folder's version.
        assert_eq!(sorted(&["a100000000000000000000000.jpg", "a99999999999999999999999.jpg", "v1.10/", "v1.2/"]), ["a99999999999999999999999.jpg", "a100000000000000000000000.jpg", "v1.2/", "v1.10/"]);
        // Paths folder by folder; a hidden name first, its dot not an extension's.
        assert_eq!(sorted(&["p/10/a.jpg", "p/9/b.jpg", "p/9/a.jpg", "p/.git/", "p/a/"]), ["p/.git/", "p/9/a.jpg", "p/9/b.jpg", "p/10/a.jpg", "p/a/"]);
        assert_eq!(natural("a.jpg", "a.jpg"), Ordering::Equal);
    }

    /// The grid and the tree use it: by name, and by name among files of the same date, size or
    /// type, also in descending order.
    #[test]
    fn listing_in_natural_order() {
        let f = |path: &str, size, modified: &str| File { path: path.into(), size, modified: modified.into() };
        let dirs = ["p/Viaggio 10/", "p/viaggio 2/", "p/Viaggio 1/"].map(String::from).to_vec();
        let files = vec![f("p/img10.jpg", 5, "2026-01-01T00:00:00Z"), f("p/IMG2.jpg", 5, "2026-01-01T00:00:00Z"), f("p/img1.png", 5, "2026-01-01T00:00:00Z"), f("p/a.jpg", 9, "2026-02-01T00:00:00Z")];
        let mut l = Listing { dirs, files, ..Default::default() };
        let names = |l: &Listing| l.files.iter().map(|f| f.path.trim_start_matches("p/").to_string()).collect::<Vec<_>>();
        l.sort();
        assert_eq!(l.dirs, ["p/Viaggio 1/", "p/viaggio 2/", "p/Viaggio 10/"]);
        assert_eq!(names(&l), ["a.jpg", "img1.png", "IMG2.jpg", "img10.jpg"]);
        l.sort_items(SortBy::Name, true);
        assert_eq!(names(&l), ["img10.jpg", "IMG2.jpg", "img1.png", "a.jpg"]);
        for (by, desc, want) in [(SortBy::Date, false, ["img1.png", "IMG2.jpg", "img10.jpg", "a.jpg"]), (SortBy::Date, true, ["a.jpg", "img1.png", "IMG2.jpg", "img10.jpg"]), (SortBy::Size, false, ["img1.png", "IMG2.jpg", "img10.jpg", "a.jpg"]), (SortBy::Size, true, ["a.jpg", "img1.png", "IMG2.jpg", "img10.jpg"]), (SortBy::Type, false, ["a.jpg", "IMG2.jpg", "img10.jpg", "img1.png"])] {
            l.sort_items(by, desc);
            assert_eq!(names(&l), want, "{} desc {desc}", by.label());
        }
    }

    #[test]
    fn trash_apart() {
        let dirs = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let trash = format!("p/{TRASH_DIR}/");
        let mut l = Listing { dirs: dirs(&["p/b/", &trash, "p/.a/", "p/A/"]), ..Default::default() };
        l.sort();
        assert_eq!(l.dirs, dirs(&["p/.a/", "p/A/", "p/b/"]));
        assert_eq!(l.trash, Some(trash));
    }

    /// What the grid leaves out of a folder is noted, for the check before deleting it.
    #[test]
    fn unseen_names() {
        let mut l = Listing::default();
        for (name, is_dir) in [("a.jpg", false), ("contract.pdf", false), ("sub", true), (".git", true), (TRASH_DIR, true), (".trashed-1795803477-b.jpg", false), ("c.stl", false)] {
            l.add(if is_dir { format!("{name}/") } else { name.to_string() }, name, is_dir, 1, String::new(), true);
        }
        l.add("hidden.jpg".into(), "hidden.jpg", false, 1, String::new(), false);
        let mut unseen = l.unseen.clone();
        unseen.sort();
        // A PDF is in the grid in a build with the `pdf` feature (#396), with or without its engine.
        let pdf: &[&str] = if cfg!(feature = "pdf") { &[] } else { &["contract.pdf"] };
        assert_eq!(unseen, [&[TRASH_DIR, ".git", ".trashed-1795803477-b.jpg"], pdf, &["hidden.jpg"]].concat());
    }
}
