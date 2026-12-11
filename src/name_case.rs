//! The name typed for an item of a folder (Rename, New folder): what is wrong with it.

use crate::file_dialogs::name_problem_id;
use crate::{App, source};

impl App {
    /// What is wrong with `name` for an item of `dir` (`old`: its present name, when renaming).
    pub(crate) fn name_problem(&self, dir: &str, name: &str, old: Option<&str>) -> Option<String> {
        // With the filter on, what it hides too (audit 6/12 F.1).
        let taken = self.names_of(dir).is_some_and(|l| l.dirs.iter().chain(l.files.iter().map(|f| &f.path)).any(|p| source::name(p) == name));
        let windows = self.loader.as_ref().is_some_and(|l| source::windows_folder(cfg!(windows), &l.store()));
        name_problem_id(windows, name, Some(name) != old && taken).map(|id| self.i18n.t(id))
    }
}
