//! The languages of the text recognition (OCR, #507), without windows: which ones there are, which
//! are on this computer, downloading one and removing it. The files are Tesseract's, two of each
//! language (`Quality`), in our release "ocr" with a list of them signed as the updates are
//! (`list`): a file is taken only with the size and the SHA-256 the list gives, so a language
//! replaced there reaches the copies already installed. Their names are in `names`.
//!
//! On the disk, in `component::dir()`: `tessdata/fast/ita.traineddata`,
//! `tessdata/best/script/Latin.traineddata`, with the names Tesseract looks for (5.5.6,
//! `ModelFileName`: the folder it is given, then `ita` or `script/Latin`, then the extension; the
//! languages a file loads by itself in the same folder). Next to each file its line
//! of the list it came from (`ita.txt`), which tells a file replaced since.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;

use crate::component::{self, Download};
use crate::download_fault as dl;

pub(crate) mod list;
pub(crate) mod names;
#[cfg(test)]
pub(crate) mod tests;

use list::{Entry, List};

/// The folder in `component::dir()`, and the name of its lock and of its downloads aside there. Never
/// one that starts with the `kind` of a component, which `component::remove_old` would delete.
const KIND: &str = "tessdata";

/// Where the files are.
#[cfg(not(test))]
const RELEASE: &str = "https://github.com/IoSonoPiero/eyecansee/releases/download/ocr";
/// The tests never reach the network: a port nobody answers on, unless they give their own.
#[cfg(test)]
const RELEASE: &str = "http://127.0.0.1:9";

/// The signed list as it was when this version was made: the sizes are there without the network. Part of
/// the program, it needs no signature. Its day must never be after that of the list in the release:
/// `refresh` refuses one older than this, and no language could be downloaded.
const INCLUDED: &str = include_str!("ocr_langs/included.txt");

/// The largest signature accepted: a minisign one is about 300 bytes.
const MAX_SIGNATURE: u64 = 4 << 10;

/// Each language comes in two files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Quality {
    Fast,
    Best,
}

impl Quality {
    /// Its folder, and the middle of the names in the release (`ita.fast.traineddata`).
    fn id(self) -> &'static str {
        match self {
            Quality::Fast => "fast",
            Quality::Best => "best",
        }
    }
}

/// A language on this computer, or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Missing,
    /// There and working, but the list has another file for it (or one it loads is missing).
    Older,
    Ready,
}

/// What `Languages::remove` did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Removal {
    Done,
    /// Kept: these languages on the disk (their codes) load it.
    Needed(Vec<String>),
    /// Kept: a download is under way, here or in another window.
    Busy,
}

/// `code` as Tesseract takes it (`-l`): `ita`, and `script/Latin` for the alphabet `script-Latin`.
pub(crate) fn tesseract_name(code: &str) -> String {
    match code.strip_prefix(names::SCRIPT) {
        Some(script) => format!("script/{script}"),
        None => code.to_string(),
    }
}

/// The languages' files on this computer and the release they come from.
pub(crate) struct Languages {
    /// `component::dir()`; the tests have their own.
    dir: PathBuf,
    release: String,
    keys: &'static [&'static str],
    agent: ureq::Agent,
    /// `INCLUDED`; the tests have their own.
    included: &'static str,
}

impl Languages {
    /// `None`: this system has no folder for the app's data.
    pub(crate) fn here() -> Option<Languages> {
        Some(Languages { dir: component::dir()?, release: RELEASE.to_string(), keys: crate::update::PUBLIC_KEYS, agent: crate::update::agent(), included: INCLUDED })
    }

    /// The folder Tesseract is given for `quality`.
    pub(crate) fn folder(&self, quality: Quality) -> PathBuf {
        self.dir.join(KIND).join(quality.id())
    }

    fn file(&self, quality: Quality, code: &str) -> PathBuf {
        self.folder(quality).join(format!("{}.traineddata", tesseract_name(code)))
    }

    /// The line of the list `file` came from, next to it.
    fn record(file: &Path) -> PathBuf {
        file.with_extension("txt")
    }

    /// The line of the list the file on the disk came from; `None` without the file.
    fn on_disk(&self, quality: Quality, code: &str) -> Option<Entry> {
        let file = self.file(quality, code);
        if !file.is_file() {
            return None;
        }
        Entry::parse(&std::fs::read_to_string(Self::record(&file)).ok()?).ok()
    }

    /// Whether the file `entry` tells of is the one on the disk.
    fn has(&self, entry: &Entry) -> bool {
        self.on_disk(entry.quality, &entry.code).is_some_and(|e| e.sha256 == entry.sha256)
    }

    /// The list last accepted (`refresh`), its signature checked again. `None` before the first.
    pub(crate) fn saved(&self) -> Option<List> {
        let text = std::fs::read_to_string(self.saved_file()).ok()?;
        // The signature, then the list, in one file: the two are never of different lists.
        let (minisig, list) = text.split_at(text.find(list::FIRST_WORD)?);
        List::open(list.as_bytes(), minisig, self.keys).ok()
    }

    /// The newest list there is without the network: the one in the program, or the one last accepted.
    pub(crate) fn known(&self) -> Option<List> {
        let included = List::parse(self.included).inspect_err(|e| log!("ocr languages: the list in the program: {e}")).ok();
        match (self.saved(), included) {
            (Some(saved), Some(included)) if included.date > saved.date => Some(included),
            (saved, included) => saved.or(included),
        }
    }

    fn saved_file(&self) -> PathBuf {
        self.dir.join(KIND).join("list.txt")
    }

    /// Downloads the list, and keeps it if it is signed and not older than the one known: an
    /// old one sent again would bring back a file replaced since. Not in the window's thread.
    pub(crate) fn refresh(&self) -> Result<List, String> {
        let minisig = self.small(&format!("{}.minisig", list::NAME), MAX_SIGNATURE)?;
        let minisig = String::from_utf8_lossy(&minisig);
        let text = self.small(list::NAME, list::MAX)?;
        let new = List::open(&text, &minisig, self.keys)?;
        let local = |e: std::io::Error| dl::local("ocr languages: the list", &e);
        std::fs::create_dir_all(self.dir.join(KIND)).map_err(local)?;
        let kind = format!("{KIND}-list");
        let _lock = crate::proc_lock::hold(&component::lock(&self.dir, &kind));
        if let Some(old) = self.known().filter(|old| old.date > new.date) {
            return Err(dl::other("ocr languages", format_args!("the list of {} refused, one of {} is known", new.date, old.date)));
        }
        let aside = component::staging(&self.dir, &kind);
        let whole = [minisig.trim_end().as_bytes(), b"\n", &text].concat();
        std::fs::write(&aside, whole).and_then(|()| crate::source::rename_patient(&aside, &self.saved_file())).map_err(|e| {
            let _ = std::fs::remove_file(&aside);
            local(e)
        })?;
        Ok(new)
    }

    /// A small file of the release, `max` bytes at most.
    fn small(&self, name: &str, max: u64) -> Result<Vec<u8>, String> {
        let (what, url) = (format!("ocr languages: {name}"), format!("{}/{name}", self.release));
        let body = self.agent.get(&url).call().map_err(|e| dl::request(&what, &url, &e))?.into_body().into_reader();
        let mut bytes = Vec::new();
        body.take(max + 1).read_to_end(&mut bytes).map_err(|e| dl::read(&what, &e))?;
        if bytes.len() as u64 > max {
            return Err(dl::damaged(&what, format_args!("larger than {max} bytes")));
        }
        Ok(bytes)
    }

    /// Whether `code` is on this computer, and is the one of `list` (`None`: no list yet, what is
    /// there is good). Reads the disk: not at every frame.
    pub(crate) fn state(&self, list: Option<&List>, quality: Quality, code: &str) -> State {
        if !self.file(quality, code).is_file() {
            return State::Missing;
        }
        // Nothing wanted also of a language no longer in the list: what is there is good.
        if list.is_none_or(|list| self.wanted(list, quality, code).is_empty()) { State::Ready } else { State::Older }
    }

    /// The bytes that downloading `code` takes now, with the languages it loads; 0: nothing to download.
    pub(crate) fn to_download(&self, list: &List, quality: Quality, code: &str) -> u64 {
        self.wanted(list, quality, code).iter().map(|e| e.size).sum()
    }

    /// What is missing, or replaced since, of `code` and of the languages it loads; `code` last.
    fn wanted<'a>(&self, list: &'a List, quality: Quality, code: &str) -> Vec<&'a Entry> {
        let mut with_links = list.with_links(quality, code);
        with_links.retain(|e| !self.has(e));
        with_links
    }

    /// The languages on the disk that load `code`, by their codes: with one, `code` is not removed.
    pub(crate) fn needed_by(&self, quality: Quality, code: &str) -> Vec<String> {
        let folder = self.folder(quality);
        let mut needed: Vec<String> = [folder.join("script"), folder]
            .iter()
            .flat_map(|f| std::fs::read_dir(f).into_iter().flatten().flatten())
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e == "txt") && p.with_extension("traineddata").is_file())
            .filter_map(|p| Entry::parse(&std::fs::read_to_string(p).ok()?).ok())
            .filter(|e| e.links.iter().any(|l| l == code))
            .map(|e| e.code)
            .collect();
        needed.sort();
        needed
    }

    /// Removes `code`, unless another language on the disk loads it. Never waits.
    pub(crate) fn remove(&self, quality: Quality, code: &str) -> Result<Removal, String> {
        let Ok(_lock) = crate::proc_lock::hold_alone(&component::lock(&self.dir, KIND)) else { return Ok(Removal::Busy) };
        let needed = self.needed_by(quality, code);
        if !needed.is_empty() {
            return Ok(Removal::Needed(needed));
        }
        let file = self.file(quality, code);
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(dl::local(&format!("ocr languages: removing {code}"), &e)),
            _ => {}
        }
        let _ = std::fs::remove_file(Self::record(&file));
        Ok(Removal::Done)
    }

    /// Downloads `code` and the languages it loads, those not there yet or replaced since; `done`
    /// counts the bytes. The list is asked again first: one read a while ago may tell of a file
    /// replaced since. One download at a time, in all the windows. Nothing goes in its place before
    /// all of it has arrived with the size and the SHA-256 of the list.
    pub(crate) fn install(&self, quality: Quality, code: &str, done: &AtomicU64) -> Result<(), String> {
        let local = |e: std::io::Error| dl::local(&format!("ocr languages: {code}"), &e);
        std::fs::create_dir_all(&self.dir).map_err(local)?;
        let _lock = crate::proc_lock::hold(&component::lock(&self.dir, KIND));
        let list = self.refresh()?;
        if list.get(quality, code).is_none() {
            return Err(dl::other("ocr languages", format_args!("{code} ({}) is not in the list of {}", quality.id(), list.date)));
        }
        let wanted = self.wanted(&list, quality, code);
        let aside = component::staging(&self.dir, KIND);
        let _ = std::fs::remove_dir_all(&aside);
        std::fs::create_dir_all(&aside).map_err(local)?;
        let r = (|| {
            for e in &wanted {
                let (name, to) = (e.name(), aside.join(e.name()));
                component::fetch(&format!("ocr languages: {name}"), &format!("{}/{name}", self.release), (e.size, &e.sha256), &self.agent, &to, done)?;
                // On the disk before it has its name: a power cut leaves no file cut short there.
                std::fs::OpenOptions::new().write(true).open(&to).and_then(|f| f.sync_all()).map_err(local)?;
            }
            // `code` last: once it is there, so is what it loads.
            wanted.iter().try_for_each(|e| self.put(e, &aside.join(e.name()))).map_err(local)
        })();
        let _ = std::fs::remove_dir_all(&aside);
        r
    }

    /// The checked file `from` in its place, then its line of the list: stopped between the two, the
    /// language is there and said older, and a download mends it.
    fn put(&self, entry: &Entry, from: &Path) -> std::io::Result<()> {
        let to = self.file(entry.quality, &entry.code);
        std::fs::create_dir_all(to.parent().unwrap_or(&to))?;
        crate::source::rename_patient(from, &to)?;
        std::fs::write(Self::record(&to), entry.to_string())
    }
}

/// `Languages::install` in a thread of its own, followed as the add-ons' downloads are; `repaint`
/// when it ends. The download of the same file under way, if there is one.
pub(crate) fn start(languages: std::sync::Arc<Languages>, quality: Quality, code: &str, repaint: impl Fn() + Send + 'static) -> std::sync::Arc<Download> {
    let code = code.to_string();
    // By its place on the disk: the same file of the same folder is the one under way.
    let name = languages.file(quality, &code).display().to_string();
    component::begin(&name, move |done| languages.install(quality, &code, done), repaint)
}
