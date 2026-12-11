//! The name typed for an item of a folder (Rename, New folder, the folder chooser): what is wrong
//! with it. A name another item there has with other capitals ("B.JPG" where "b.jpg" is) is taken
//! where the folder takes them for one name (Windows, FAT, exFAT, a phone, a server of Windows) or
//! where that cannot be known; where the folder surely tells capitals apart (a disk of Linux) both
//! names stay possible (#434, Piero 11/12). Whether it does is asked to the place itself
//! (`transfer::folds`, as a paste asks it), once per folder, in the background; until the answer
//! comes, it does not tell them apart.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::file_dialogs::name_problem_id;
use crate::source::{self, Store};
use crate::App;

/// Whether each folder asked takes a name with other capitals for the same item, by place and
/// folder; `None` while asked.
#[derive(Clone, Default)]
pub(crate) struct Folds(Arc<Mutex<Answers>>);

type Answers = HashMap<(String, String), Option<bool>>;

impl Folds {
    /// Whether `dir` of the place `base` takes a name with other capitals for the same item: yes
    /// until the place answers (`ask`).
    pub(crate) fn of(&self, base: &str, dir: &str) -> bool {
        self.0.lock().unwrap().get(&(base.to_string(), dir.to_string())).copied().flatten().unwrap_or(true)
    }

    /// Whether the place has answered for `dir`.
    #[cfg(test)]
    pub(crate) fn known(&self, base: &str, dir: &str) -> bool {
        self.0.lock().unwrap().get(&(base.to_string(), dir.to_string())).is_some_and(Option::is_some)
    }

    /// An answer for `dir`, as if the place had given it.
    #[cfg(test)]
    pub(crate) fn set(&self, base: &str, dir: &str, folds: bool) {
        self.0.lock().unwrap().insert((base.to_string(), dir.to_string()), Some(folds));
    }

    /// The question for `dir` of `store` (the place `base`), with the names of `dir` if known
    /// (`names`; read otherwise), to run in the background; `None` when asked already. `fresh`
    /// (a window opening): asked again, as the answer of an empty folder (no name to turn) does
    /// not hold once it has names, and a question whose task ended with its place never answers.
    pub(crate) fn ask(&self, ctx: &egui::Context, (base, store): (&str, Store), (dir, fresh): (&str, bool), names: impl FnOnce() -> Option<HashSet<String>>) -> Option<impl Future<Output = ()> + Send + 'static> {
        let key = (base.to_string(), dir.to_string());
        let mut known = self.0.lock().unwrap();
        if !fresh && known.contains_key(&key) {
            return None;
        }
        known.insert(key.clone(), None);
        drop(known);
        let names = names();
        let (all, ctx, dir) = (self.0.clone(), ctx.clone(), dir.to_string());
        Some(async move {
            let folds = crate::transfer::folds(&store, &dir, names.as_ref()).await;
            log!("capitals in {dir:?}: {}", if folds { "one name" } else { "told apart" });
            all.lock().unwrap().insert(key, Some(folds));
            ctx.request_repaint();
        })
    }
}

/// The item among `names` that `name` runs into, for an item named `old` there (Rename) or a new
/// one (`None`): one with that very name, or, where the folder takes a name with other capitals
/// for the same item (`folds`), one with other capitals. Never the item itself: a rename of its
/// capitals only goes on.
pub(crate) fn taken<'a>(names: impl IntoIterator<Item = &'a str>, name: &str, old: Option<&str>, folds: bool) -> Option<&'a str> {
    if Some(name) == old {
        return None;
    }
    let others: Vec<&str> = names.into_iter().filter(|n| Some(*n) != old).collect();
    let other_capitals = || others.iter().filter(|n| folds && source::same_name(n, name)).min();
    others.iter().find(|n| **n == name).or_else(other_capitals).copied()
}

impl App {
    /// What is wrong with `name` for an item of `dir` (`old`: its present name, when renaming).
    pub(crate) fn name_problem(&self, dir: &str, name: &str, old: Option<&str>) -> Option<String> {
        let folds = self.names.folds.of(&self.base, dir);
        // With the filter on, what it hides too (audit 6/12 F.1).
        let taken = self.names_of(dir).and_then(|l| taken(l.dirs.iter().chain(l.files.iter().map(|f| &f.path)).map(|p| source::name(p)), name, old, folds));
        let windows = self.loader.as_ref().is_some_and(|l| source::windows_folder(cfg!(windows), &l.store()));
        name_problem_id(windows, name, taken.is_some()).map(|id| self.i18n.t(id))
    }

    /// Asks the place whether `dir` tells capitals apart, once per window (`Folds::ask`; `fresh`:
    /// its first frame).
    pub(crate) fn ask_folds(&self, ctx: &egui::Context, dir: &str, fresh: bool) {
        let Some(loader) = &self.loader else { return };
        let names = || self.names_of(dir).map(|l| l.dirs.iter().chain(l.files.iter().map(|f| &f.path)).map(|p| source::name(p).to_string()).collect());
        if let Some(task) = self.names.folds.ask(ctx, (&self.base, loader.store()), (dir, fresh), names) {
            loader.spawn(task);
        }
    }
}

#[cfg(test)]
mod tests {
    /// #434: another item's name with other capitals is taken only where the folder takes it
    /// for the same name; the item itself never is.
    #[test]
    fn taken_with_other_capitals_where_they_do_not_count() {
        let names = ["a.jpg", "b.jpg", "Album"];
        let taken = |name, old, folds| super::taken(names, name, old, folds);
        assert_eq!(taken("B.JPG", Some("a.jpg"), true), Some("b.jpg"));
        assert_eq!(taken("B.JPG", Some("a.jpg"), false), None);
        assert_eq!(taken("b.jpg", Some("a.jpg"), false), Some("b.jpg"));
        assert_eq!(taken("ALBUM", None, true), Some("Album"));
        assert_eq!((taken("A.JPG", Some("a.jpg"), true), taken("a.jpg", Some("a.jpg"), true)), (None, None));
        assert_eq!(super::taken(["a.jpg", "A.jpg"], "A.jpg", Some("a.jpg"), false), Some("A.jpg"));
    }
}
