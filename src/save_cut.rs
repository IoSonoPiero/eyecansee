//! What the error bar says when a folder opened again had the rest of a change cut short (a Save, a paste
//! with Replace, a Convert over a file; the session ended, the power gone): the file is as it was before
//! (D431). Only on the disks of this computer and on USB sticks, and only when that is certain
//! (`Store::recover`): for a phone or a server the window at the start speaks (`kept`).

use crate::App;

impl App {
    /// The files `names` of the folder `dir`, just read, are as before their last change: said once, as the
    /// reading that finds them takes their rest away. Never over an error already there, nor of a folder
    /// that is not the one open: a name alone would be taken for a file of this one.
    pub(crate) fn save_cut_said(&mut self, dir: &str, names: &[String]) {
        if dir == self.dir || names.is_empty() {
            self.save_cut_told(names);
        } else {
            log!("cut short in {dir:?}, as before their last change: {names:?}");
        }
    }

    /// `save_cut_said` of what was tidied up by itself, with no folder opened (`job_log`): in any of them.
    pub(crate) fn save_cut_told(&mut self, names: &[String]) {
        let Some(name) = names.first() else { return };
        log!("cut short, as before their last change: {names:?}");
        if self.error.is_none() {
            self.error = Some(self.i18n.t_plain("save-cut-short", &[("n", &names.len().to_string()), ("name", name)]));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// The words, for one file and for more; an error already there stays; nothing of another folder.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_words_and_never_over_an_error() {
        if own_folder("save_cut::tests::the_words_and_never_over_an_error") {
            return;
        }
        let mut h = Harness::new(&folder("cut-words", &["a.png"]));
        let names = ["a*b_1.png", "b.png", "c.png"].map(String::from);
        let dir = h.app.dir.clone();
        for (lang, one, more) in [
            ("en", "The last change to a*b_1.png did not finish.\nThe file is as it was before.", "The last change to 3 files did not finish.\nThe files are as they were before."),
            ("it", "L'ultima modifica a a*b_1.png non è stata completata.\nIl file è com'era prima.", "L'ultima modifica a 3 file non è stata completata.\nI file sono com'erano prima."),
        ] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            for (names, said) in [(&names[..0], None), (&names[..1], Some(one)), (&names[..], Some(more))] {
                h.app.error = None;
                h.app.save_cut_said(&dir, names);
                assert_eq!(h.app.error.as_deref(), said, "{lang}");
            }
        }
        h.app.error = Some("Made up: cannot save.".into());
        h.app.save_cut_said(&dir, &names);
        assert_eq!(h.app.error.as_deref(), Some("Made up: cannot save."));
        h.app.error = None;
        h.app.save_cut_said(&format!("{dir}elsewhere/"), &names);
        assert_eq!(h.app.error, None, "of a folder that is not the open one");
        h.app.tx.send(crate::loader::Msg::CutShort(names.to_vec())).unwrap();
        h.app.receive(&h.ctx.clone());
        assert!(h.app.error.as_deref().is_some_and(|e| e.contains("3 file")), "found at the start, with no folder opened: {:?}", h.app.error);
    }
}
