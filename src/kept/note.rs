//! The note next to a kept file (`from.txt`): where the file was going, and what tells at a later
//! start whether the original changed meanwhile. Its first two lines are the address of the place
//! and the path there, all that versions before 0.80.0 wrote; then an empty line and one line for
//! each thing known. Without the interface.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::Send;
use crate::source::stamp::Stamp;
use crate::source::{Deletion, File};

const NOTE: &str = "from.txt";
/// A file being written in a kept folder: only a whole one has its name.
const PART: &str = ".part";

/// The original the changed version was made from.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) enum Original {
    /// Not known: a file kept by a version before 0.80.0, a folder not listed, a new file.
    #[default]
    Unknown,
    Seen {
        size: u64,
        modified: String,
    },
    /// Seen to be another file already when the save was refused.
    Changed,
}

impl Original {
    /// The file the save read (`seen`), not the one its folder's listing gave (`listed`): read again
    /// meanwhile, the listing may tell of a newer file, and the version kept would go over that one
    /// without a word. `listed` only where the place told no size or no date for `seen`, and not of
    /// another size than it.
    pub(super) fn read(seen: Option<&Stamp>, listed: Original) -> Original {
        let Some(Stamp { size: Some(size), modified }) = seen else { return listed };
        match &listed {
            Original::Seen { size: other, .. } if modified.is_empty() && other == size => listed,
            _ => Original::Seen { size: *size, modified: modified.clone() },
        }
    }
}

/// What `from.txt` says.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Note {
    pub(crate) base: String,
    pub(crate) path: String,
    pub(crate) original: Original,
    /// How it was to be sent, and where the original was to go; `None`: not written then.
    pub(crate) send: Option<Send>,
    pub(crate) how: Option<Deletion>,
}

const SENDS: [(&str, Send); 4] = [("replace", Send::Replace), ("keeping", Send::Keeping), ("create", Send::Create), ("again", Send::Again)];
const HOWS: [(&str, Deletion); 3] = [("system-trash", Deletion::SystemTrash), ("trash-folder", Deletion::TrashFolder), ("permanent", Deletion::Permanent)];

/// The word of `what` in `words`, and what a word says.
fn word<T: PartialEq>(words: &[(&'static str, T)], what: &T) -> &'static str {
    words.iter().find(|(_, t)| t == what).map_or("", |(w, _)| w)
}

fn said<T: Copy>(words: &[(&'static str, T)], word: &str) -> Option<T> {
    words.iter().find(|(w, _)| *w == word).map(|(_, t)| *t)
}

/// `text` on one line: a name of a phone or a server can have line breaks, and lines of its own after them
/// would be read as the note's (audit 30/12 S30b.6).
fn one_line(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n")
}

/// The text `one_line` was given.
fn lines_again(text: &str) -> String {
    let (mut out, mut chars) = (String::new(), text.chars());
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' if chars.next() == Some('n') => '\n',
            c => c,
        });
    }
    out
}

impl Note {
    fn text(&self) -> String {
        // Only when needed: the older versions read the two lines as they are.
        let escaped = self.base.contains('\n') || self.path.contains('\n');
        let own = |text: &str| if escaped { one_line(text) } else { text.to_string() };
        let mut out = format!("{}\n{}\n\n", own(&self.base), own(&self.path));
        let mut line = |key: &str, value: &str| out.push_str(&format!("{key} {value}\n"));
        if escaped {
            line("one-line", "yes");
        }
        if let Some(send) = &self.send {
            line("send", word(&SENDS, send));
        }
        if let Some(how) = &self.how {
            line("original-to", word(&HOWS, how));
        }
        match &self.original {
            Original::Unknown => {}
            Original::Seen { size, modified } => {
                line("original-size", &size.to_string());
                line("original-date", modified);
            }
            Original::Changed => line("original-changed", "yes"),
        }
        out
    }

    fn parse(text: &str) -> Option<Note> {
        let (base, rest) = text.split_once('\n')?;
        let (path, lines) = rest.split_once("\n\n").unwrap_or((rest.trim_end_matches('\n'), ""));
        if base.is_empty() || path.is_empty() {
            return None;
        }
        let lines: HashMap<&str, &str> = lines.lines().filter_map(|l| l.split_once(' ')).collect();
        let get = |key: &str| lines.get(key).copied();
        let original = match (get("original-changed"), get("original-size").and_then(|s| s.parse().ok())) {
            (Some(_), _) => Original::Changed,
            (None, Some(size)) => Original::Seen { size, modified: get("original-date").unwrap_or_default().to_string() },
            (None, None) => Original::Unknown,
        };
        let own = |text: &str| if get("one-line").is_some() { lines_again(text) } else { text.to_string() };
        Some(Note { base: own(base), path: own(path), original, send: get("send").and_then(|w| said(&SENDS, w)), how: get("original-to").and_then(|w| said(&HOWS, w)) })
    }

    pub(super) fn write(&self, folder: &Path) -> std::io::Result<()> {
        put(&folder.join(NOTE), self.text().as_bytes())
    }

    pub(super) fn read(folder: &Path) -> Option<Note> {
        Note::parse(&std::fs::read_to_string(folder.join(NOTE)).ok()?)
    }
}

/// `data` as `file`, for the user only, written under another name first: one cut short is never taken for a file.
pub(super) fn put(file: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut part = file.as_os_str().to_os_string();
    part.push(PART);
    let part = PathBuf::from(part);
    // One left there would keep its own permissions.
    let _ = std::fs::remove_file(&part);
    let mut out = crate::temp_file::new_private(&part)?;
    out.write_all(data).and_then(|()| out.sync_all())?;
    drop(out);
    std::fs::rename(&part, file)
}

/// The save of the kept `file` was refused because the original is another file now: the next
/// start asks, also if the folder was listed again since.
pub(super) fn original_changed(file: &Path) {
    let Some(folder) = file.parent() else { return };
    if let Some(note) = Note::read(folder) {
        let r = Note { original: Original::Changed, ..note }.write(folder);
        log!("kept copy {file:?}: the original is another file ({r:?})");
    }
}

/// The originals about to be saved over, by place and path, for the note of the kept file.
static SEEN: Mutex<Option<HashMap<(String, String), Original>>> = Mutex::new(None);

/// The original of `path`, as its folder was listed (`None`: not listed, or not there), told before
/// a save of it: once the connection is gone it can no longer be asked.
pub(super) fn saw(base: &str, path: &str, file: Option<&File>) {
    let key = (crate::address::without_password(base), path.to_string());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let seen = seen.get_or_insert_default();
    match file {
        Some(f) => _ = seen.insert(key, Original::Seen { size: f.size, modified: f.modified.clone() }),
        None => _ = seen.remove(&key),
    }
}

pub(super) fn take_seen(base: &str, path: &str) -> Option<Original> {
    let key = (crate::address::without_password(base), path.to_string());
    SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_mut()?.remove(&key)
}

/// A changed version still on this computer.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Left {
    pub(crate) note: Note,
    pub(crate) file: PathBuf,
}

impl Left {
    /// The one kept in `folder`: its note and its file, whole.
    pub(super) fn of(folder: &Path) -> Option<Left> {
        let mut note = Note::read(folder)?;
        let file = folder.join(super::local_name(&note.path));
        if file.is_file() {
            return Some(Left { note, file });
        }
        // A name an older version wrote in another way: the only other file there. What the note says of the
        // original is not of this file for sure: asked before it goes over that one.
        let ours = |name: &str| name != NOTE && !name.ends_with(PART);
        let mut files = std::fs::read_dir(folder).ok()?.flatten().filter(|e| e.path().is_file() && ours(&e.file_name().to_string_lossy()));
        let file = files.next()?.path();
        if note.original != Original::Changed {
            note.original = Original::Unknown;
        }
        Some(Left { note, file })
    }

    pub(crate) fn name(&self) -> &str {
        crate::source::name(&self.note.path)
    }

    pub(crate) fn on_phone(&self) -> bool {
        super::on_phone(&self.note.base)
    }
}

/// The changed versions in `root`, in the order of their names. The folder, which a version before 0.80.0 made open to
/// others, is closed to them (audit 30/12 E.52).
pub(super) fn left_in(root: &Path) -> Vec<Left> {
    crate::open_copy::private(root);
    let mut all: Vec<Left> = std::fs::read_dir(root).into_iter().flatten().flatten().filter_map(|e| Left::of(&e.path())).collect();
    all.sort_by(|a, b| crate::source::natural(a.name(), b.name()).then_with(|| a.file.cmp(&b.file)));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> Note {
        Note { base: "sftp://someone@server.invalid/".into(), path: "made up/a b.jpg".into(), original: Original::Seen { size: 12, modified: "Fake date 1".into() }, send: Some(Send::Keeping), how: Some(Deletion::TrashFolder) }
    }

    /// What is written is read again, whatever is known; the two lines of 0.79.0 and before too,
    /// with nothing known of the original.
    #[test]
    fn a_note_written_and_read() {
        for original in [note().original, Original::Unknown, Original::Changed] {
            for (send, how) in [(None, None), (Some(Send::Again), Some(Deletion::Permanent)), (Some(Send::Create), Some(Deletion::SystemTrash)), (Some(Send::Replace), None)] {
                let n = Note { original: original.clone(), send, how, ..note() };
                assert_eq!(Note::parse(&n.text()), Some(n));
            }
        }
        let old = Note { original: Original::Unknown, send: None, how: None, ..note() };
        assert_eq!(Note::parse("sftp://someone@server.invalid/\nmade up/a b.jpg\n"), Some(old));
        assert_eq!(Note::parse(""), None);
        assert_eq!(Note::parse("sftp://server.invalid/\n"), None);
    }

    /// Audit 30/12 S30b.6: a name of a server with line breaks in it is read again as it is, and says nothing
    /// of its own in the note. One of an older version with a "\" in it is as it was written.
    #[test]
    fn a_path_with_line_breaks_adds_no_line() {
        let paths = ["made up/a\n\noriginal-size 5\noriginal-date Fake date 2\nb.jpg", "made up/a\nb.jpg", "made up/a\\n\nb.jpg", "made up/a\\nb.jpg", "a\n\n.jpg", "a\r\n.jpg"];
        for path in paths {
            for original in [Original::Unknown, note().original, Original::Changed] {
                let n = Note { path: path.into(), base: "sftp://server.invalid/a\n\nb/".into(), original, ..note() };
                assert_eq!(Note::parse(&n.text()), Some(n));
            }
        }
        let old = "sftp://server.invalid/\nmade up/a\\nb.jpg\n\nsend replace\n";
        assert_eq!(Note::parse(old).unwrap().path, "made up/a\\nb.jpg");
        // Written as before when there is nothing to tell apart: older versions read it.
        assert!(Note { path: "made up/a\\b.jpg".into(), ..note() }.text().starts_with("sftp://someone@server.invalid/\nmade up/a\\b.jpg\n\nsend keeping\n"));
    }

    /// What was left is listed by name; a file cut short, a folder with no note, one with a note
    /// and no file are not. A file of another name than the note says is not sent without asking.
    #[test]
    fn what_is_left() {
        let root = std::env::temp_dir().join(format!("eyecansee-kept-left-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let made = |folder: &str, path: &str, files: &[&str]| {
            let folder = root.join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            Note { path: path.into(), ..note() }.write(&folder).unwrap();
            files.iter().for_each(|f| std::fs::write(folder.join(f), b"made up").unwrap());
        };
        made("1", "p/b10.jpg", &["b10.jpg"]);
        made("2", "p/b9.jpg", &["b9.jpg", "b9.jpg.part"]);
        made("3", "p/cut.jpg", &["cut.jpg.part"]);
        made("4", "p/none.jpg", &[]);
        made("5", "p/c?.jpg", &["c-older-name.jpg"]);
        std::fs::create_dir_all(root.join("6")).unwrap();
        std::fs::write(root.join("6/x.jpg"), b"no note").unwrap();
        let left = left_in(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(left.iter().map(Left::name).collect::<Vec<_>>(), ["b9.jpg", "b10.jpg", "c?.jpg"]);
        assert!(left[2].file.ends_with("5/c-older-name.jpg"));
        assert_eq!([0, 2].map(|n| left[n].note.original.clone()), [note().original, Original::Unknown]);
        assert!(left_in(&root).is_empty(), "no folder: nothing left");
    }
}
