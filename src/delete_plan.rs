//! What a deletion asked does to each of its items (#432, Piero 11/12): each item its own way,
//! by its disk (system trash, the `.EyeCanSee-trash` of its folder, or for good), and the
//! confirmation by them all: red as soon as one goes for good, with the reason when it is
//! Windows' Recycle Bin switched off. Without egui: the window (`App::delete_window`) shows it.

use crate::recycle_bin::Off;
use crate::source::Deletion;

/// A deletion asked and not answered yet: the items, the size of their images, how each goes
/// (`hows`, as `paths`), whether the first is on an NTFS disk of Linux, and why the Recycle Bin
/// of an item going for good is switched off.
#[derive(Clone, Debug)]
pub(crate) struct DeleteAsk {
    pub paths: Vec<String>,
    pub size: Option<u64>,
    pub hows: Vec<Deletion>,
    pub ntfs: bool,
    pub off: Option<Off>,
}

impl DeleteAsk {
    /// How the window asks: for good as soon as one item goes for good, else as the first.
    pub fn how(&self) -> Deletion {
        window_how(&self.hows)
    }

    /// Each item with how it goes.
    pub fn items(&self) -> Vec<(String, Deletion)> {
        self.paths.iter().cloned().zip(self.hows.iter().copied()).collect()
    }
}

/// How each of `paths` goes (`how_of`), asked once for the files of each folder (a folder is on
/// one disk) and for each folder chosen: on Windows each asking reads the links on its way and
/// the drive, in the window, and Ctrl + A on thousands of photos asked as many times.
pub fn by_folder(paths: &[String], mut how_of: impl FnMut(&str) -> Deletion) -> Vec<Deletion> {
    let mut folders = std::collections::HashMap::new();
    paths
        .iter()
        .map(|p| match p.ends_with('/') {
            true => how_of(p),
            false => *folders.entry(crate::source::parent(p)).or_insert_with(|| how_of(p)),
        })
        .collect()
}

/// Whether `path` goes for good wherever it is: deleting for good chosen (`permanent`: Shift +
/// Delete, File > Delete for good…), a trash folder emptied, or an item in a trash (there is no
/// trash of the trash).
pub fn chosen_for_good(permanent: bool, path: &str) -> bool {
    permanent || crate::source::is_trash(path) || crate::source::in_trash(path)
}

/// How each of `paths` goes: for good when chosen so (`chosen_for_good`), else by its place
/// (`how_of`, asked once for the files of each folder: `by_folder`).
pub fn hows(paths: &[String], permanent: bool, mut how_of: impl FnMut(&str) -> Deletion) -> Vec<Deletion> {
    by_folder(paths, |p| match chosen_for_good(permanent, p) {
        true => Deletion::Permanent,
        false => how_of(p),
    })
}

/// How the window asks for items going `hows`: for good as soon as one does; else as the first.
pub fn window_how(hows: &[Deletion]) -> Deletion {
    match hows.contains(&Deletion::Permanent) {
        true => Deletion::Permanent,
        false => hows.first().copied().unwrap_or(Deletion::Permanent),
    }
}

/// The text of the question for several items going `hows`, and how many of them go for good:
/// all one way, that way's; to the system trash and to folders' trash, the two said; some for
/// good and the others to a trash, how many for good.
pub fn many_id(hows: &[Deletion]) -> (&'static str, usize) {
    let permanent = hows.iter().filter(|h| **h == Deletion::Permanent).count();
    let all = |how: Deletion| hows.iter().all(|h| *h == how);
    match () {
        _ if permanent == hows.len() => ("delete-confirm-many-permanent", permanent),
        _ if permanent > 0 => ("delete-confirm-many-some-permanent", permanent),
        _ if all(Deletion::SystemTrash) => ("delete-confirm-many-trash", 0),
        _ if all(Deletion::TrashFolder) => ("delete-confirm-many-folder", 0),
        _ => ("delete-confirm-many-mixed", 0),
    }
}

/// The words of the confirmation of `paths` going `hows`, by their Fluent ids.
#[derive(Debug, PartialEq)]
pub struct Words {
    pub title: &'static str,
    pub question: String,
    /// It says what happens: to a trash, or deleted for good.
    pub button: &'static str,
}

/// The title, the question and the button of the confirmation of `paths` going `hows` (the
/// window asks as `window_how`): several items by `many_id`; one trash folder chosen, emptying
/// it; else by the way and whether it is a folder.
pub fn words(paths: &[String], hows: &[Deletion]) -> Words {
    let (path, how) = (&paths[0], window_how(hows));
    let title = if crate::source::is_trash(path) && paths.len() == 1 {
        "delete-title-empty"
    } else if how == Deletion::Permanent {
        "delete-title-permanent"
    } else {
        "delete-title-trash"
    };
    let button = if how == Deletion::Permanent { "delete-yes" } else { "delete-move-to-trash" };
    let dir = if path.ends_with('/') { "-dir" } else { "" };
    let question = match how {
        _ if paths.len() > 1 => many_id(hows).0.to_string(),
        _ if crate::source::is_trash(path) => "delete-confirm-empty-trash".to_string(),
        Deletion::SystemTrash => format!("delete-confirm{dir}-trash"),
        Deletion::TrashFolder => format!("delete-confirm{dir}-folder"),
        Deletion::Permanent => format!("delete-confirm{dir}-permanent"),
    };
    Words { title, question, button }
}

/// The line that says why an item goes for good: the Recycle Bin switched off for its disk, or
/// for every disk by a policy.
pub fn off_id(off: Off) -> &'static str {
    match off {
        Off::Disk => "delete-bin-off-disk",
        Off::Policy => "delete-bin-off-computer",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Deletion::{Permanent, SystemTrash, TrashFolder};

    #[test]
    fn the_window_by_its_items() {
        assert_eq!(window_how(&[SystemTrash, TrashFolder]), SystemTrash);
        assert_eq!(window_how(&[TrashFolder, SystemTrash]), TrashFolder);
        assert_eq!(window_how(&[SystemTrash, Permanent]), Permanent);
        assert_eq!(window_how(&[TrashFolder]), TrashFolder);
        assert_eq!(many_id(&[SystemTrash, SystemTrash]), ("delete-confirm-many-trash", 0));
        assert_eq!(many_id(&[TrashFolder, TrashFolder]), ("delete-confirm-many-folder", 0));
        assert_eq!(many_id(&[Permanent, Permanent]), ("delete-confirm-many-permanent", 2));
        assert_eq!(many_id(&[SystemTrash, TrashFolder, SystemTrash]), ("delete-confirm-many-mixed", 0));
        assert_eq!(many_id(&[SystemTrash, Permanent, TrashFolder]), ("delete-confirm-many-some-permanent", 1));
        assert_eq!(off_id(Off::Disk), "delete-bin-off-disk");
        assert_eq!(off_id(Off::Policy), "delete-bin-off-computer");
    }

    /// The way of the files of a folder asked once; each folder chosen on its own.
    #[test]
    fn asked_once_for_each_folder() {
        let paths: Vec<String> = ["a/1.jpg", "a/2.jpg", "b/3.jpg", "a/4.jpg", "a/sub/", "b/sub/"].iter().map(|p| p.to_string()).collect();
        let mut asked = Vec::new();
        let hows = by_folder(&paths, |p| {
            asked.push(p.to_string());
            if p.starts_with('b') { TrashFolder } else { SystemTrash }
        });
        assert_eq!(asked, ["a/1.jpg", "b/3.jpg", "a/sub/", "b/sub/"]);
        assert_eq!(hows, [SystemTrash, SystemTrash, TrashFolder, SystemTrash, SystemTrash, TrashFolder]);
    }

    /// The texts of the questions exist in both languages, with the values they take.
    #[test]
    fn texts_in_both_languages() {
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            for id in ["delete-confirm-many-mixed", "delete-confirm-many-some-permanent"] {
                let text = i18n.t_args(id, &[("n", "3"), ("k", "1"), ("size", "1 MB"), ("folders", "")]);
                assert!(text.contains('3') && !text.contains(id), "{lang} {id}: {text}");
            }
            let some = i18n.t_args("delete-confirm-many-some-permanent", &[("n", "3"), ("k", "1"), ("size", "1 MB"), ("folders", "")]).replace(['\u{2068}', '\u{2069}'], "");
            assert!(some.contains("**1 "), "{lang}: {some}");
            for id in [off_id(Off::Disk), off_id(Off::Policy)] {
                assert_ne!(i18n.t(id), id, "{lang}");
            }
        }
    }
}
