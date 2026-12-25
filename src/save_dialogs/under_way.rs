//! A save under way, wherever it was started from (Piero, 24/12/2026: a photo turned in the grid,
//! opened while it was saved, looked as if nothing was happening to it): the viewer's status bar
//! says it, and until it ends the photo, or a folder it is in, is not deleted, renamed, moved nor
//! replaced by a paste.

use std::collections::HashMap;

use eframe::egui;

use super::{Notice, md};
use crate::transfer::{Choice, Clip, Dest};
use crate::{App, source};

impl App {
    /// The file `path` of the place `base` is being saved. `App::saving` holds paths alone: those
    /// of another place are told by `GridSave::elsewhere`.
    pub(crate) fn being_saved_in(&self, base: &str, path: &str) -> bool {
        let bare = crate::address::without_password;
        self.saving.contains(path) && bare(self.grid_save.elsewhere.get(path).unwrap_or(&self.base)) == bare(base)
    }

    /// A save of `path` begins, of the place `base`, which may not be the one open.
    pub(crate) fn save_begins(&mut self, base: &str, path: String) {
        let bare = crate::address::without_password;
        if bare(base) != bare(&self.base) {
            self.grid_save.elsewhere.insert(path.clone(), base.to_string());
        }
        self.saving.insert(path);
    }

    /// Another place is about to open: the saves under way are of this one.
    pub(crate) fn saves_stay_behind(&mut self) {
        self.forget_saves_done();
        for path in &self.saving {
            self.grid_save.elsewhere.entry(path.clone()).or_insert_with(|| self.base.clone());
        }
    }

    /// In every frame: the next save of a path is not taken for one of another place; and where an
    /// original left by a save cut short goes, as the Options say now.
    pub(crate) fn forget_saves_done(&mut self) {
        crate::save_left::follow(&self.settings);
        self.grid_save.elsewhere.retain(|path, _| self.saving.contains(path));
    }

    /// In the status bar of the viewer: `path`, shown, is being saved, with the circle of the
    /// grid's bar, or has changes not saved.
    pub(crate) fn save_status(&self, ui: &mut egui::Ui, path: &str) {
        let saving = self.being_saved_in(&self.base, path);
        if !saving && !self.turn_changed() {
            return;
        }
        ui.separator();
        if saving {
            ui.add(egui::Spinner::new().color(egui::Color32::WHITE));
        }
        ui.label(crate::theme::alert(self.i18n.t(match saving {
            true if self.preparing.as_deref() == Some(path) => "status-preparing",
            true => "status-saving",
            false => "status-modified",
        })));
    }

    /// Something in `path` of the place `base` is being saved: the file itself, or, of a folder
    /// (ending in "/"), a file in it at any depth.
    pub(crate) fn saves_in(&self, base: &str, path: &str) -> bool {
        match path.ends_with('/') {
            true => self.saving.iter().any(|p| p.starts_with(path) && self.being_saved_in(base, p)),
            false => self.being_saved_in(base, path),
        }
    }

    /// Those of `paths` of the place `base` that can be deleted, renamed or moved now. What is
    /// still being saved is left out, as by a turn of many (`batch_turn_window`): the save would
    /// find its photo gone, and the turn would be lost with an error about a file not found. When
    /// nothing is left it is told, and `None`.
    pub(crate) fn not_being_saved(&mut self, base: &str, paths: Vec<String>) -> Option<Vec<String>> {
        let (busy, free): (Vec<String>, Vec<String>) = paths.into_iter().partition(|p| self.saves_in(base, p));
        if !busy.is_empty() {
            log!("still being saved, left as they are: {busy:?}; {} others", free.len());
        }
        if free.is_empty() && !busy.is_empty() {
            self.tell_saves_under_way(base, &busy);
            return None;
        }
        Some(free)
    }

    /// The message of a photo still being saved, about the files in `busy` that are.
    fn tell_saves_under_way(&mut self, base: &str, busy: &[String]) {
        let saved = |p: &&String| self.being_saved_in(base, p) && busy.iter().any(|b| b == *p || (b.ends_with('/') && p.starts_with(b.as_str())));
        let mut files: Vec<&String> = self.saving.iter().filter(saved).collect();
        files.sort();
        let name = files.first().map_or(String::new(), |p| md(source::name(p)));
        let text = self.i18n.t_args("batch-busy", &[("n", &files.len().to_string()), ("name", &name)]);
        self.tell_notice(Notice::new(self.i18n.t("save-title"), text));
    }

    /// A paste about to begin: skipped (`Choice::Skip`, which the message at its end counts) what
    /// is still being saved, moved away or replaced by it. `true`, and told, when nothing else of
    /// it goes.
    pub(crate) fn paste_waits_for_saves(&mut self, clip: &Clip, to: &Dest, choices: &mut HashMap<String, Choice>) -> bool {
        let mut busy = Vec::new();
        for p in &clip.paths {
            let choice = choices.get(p).copied();
            if choice == Some(Choice::Skip) {
                continue;
            }
            let over = (choice == Some(Choice::Replace)).then(|| self.replaced_while_saved(&to.base, &to.dir, p)).flatten();
            let from = clip.cut && self.saves_in(&clip.base, p);
            if from || over.is_some() {
                choices.insert(p.clone(), Choice::Skip);
                busy.push(if from { (clip.base.clone(), p.clone()) } else { (to.base.clone(), over.unwrap_or_default()) });
            }
        }
        let Some((base, first)) = busy.first().cloned() else { return false };
        log!("paste: left out, being saved: {busy:?}");
        if clip.paths.iter().any(|p| choices.get(p) != Some(&Choice::Skip)) {
            return false;
        }
        let same: Vec<String> = busy.into_iter().filter(|(b, p)| *b == base || *p == first).map(|(_, p)| p).collect();
        self.tell_saves_under_way(&base, &same);
        true
    }

    /// The item of the folder `dir` of `base` that `from` would replace, or merge into, if it is, or
    /// holds, a file being saved. With other capitals too, which some places take for one name.
    fn replaced_while_saved(&self, base: &str, dir: &str, from: &str) -> Option<String> {
        self.saving.iter().filter(|p| self.being_saved_in(base, p)).find_map(|p| {
            let rest = p.strip_prefix(dir)?;
            let (first, folder) = rest.split_once('/').map_or((rest, ""), |(first, _)| (first, "/"));
            (from.ends_with('/') != folder.is_empty() && source::same_name(first, source::name(from))).then(|| format!("{dir}{first}{folder}"))
        })
    }
}
