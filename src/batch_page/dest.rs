//! Where the files of Convert go: the place chosen in its window, opened when the work starts.

use super::*;
use crate::convert::folder::{Found, open_folder, opened_later};

/// Where the files go: the store and folder, how it is shown, and the folder to read again at the end
/// when it is on the source open.
pub(super) type To = (Dest, (String, Option<String>));

impl App {
    /// The place of the files, once Convert is pressed (`asked`) and it is there: another folder on a
    /// share that does not answer is waited for (`Window::opening`), the window free meanwhile, and
    /// given up when another is chosen or nothing can start any longer (`ready`).
    pub(super) fn batch_place(&self, ctx: &egui::Context, w: &mut Window, f: &Form, asked: bool, ready: bool) -> Option<Result<To, source::Error>> {
        let other = (f.place == Place::Other).then(|| f.other_address());
        w.opening = w.opening.take().filter(|o| ready && other.as_ref() == Some(&o.address));
        let found = match other {
            None if asked => None,
            Some(address) if asked => Some(open_folder(address, &mut w.opening, self.rt.handle(), ctx)?),
            _ => Some(opened_later(&mut w.opening, ctx)?),
        };
        Some(self.batch_dest(f, &w.dir, found))
    }

    /// The place `f` says for the files of `dir`; `other`: the other folder, opened.
    pub(super) fn batch_dest(&self, f: &Form, dir: &str, other: Option<Found>) -> Result<To, source::Error> {
        let Some(loader) = &self.loader else { return Err(("error-source", String::new())) };
        let here = |dir: String, create: bool| (Dest { op: loader.store(), dir: dir.clone(), create, home: false }, (self.display(&dir), Some(dir)));
        match (f.place, other) {
            (Place::Next, _) => Ok(here(dir.to_string(), false)),
            (Place::Sub, _) => Ok(here(format!("{dir}{}/", f.sub_name.trim()), true)),
            (Place::Other, None) => Err(("batch-no-dest", String::new())),
            (Place::Other, Some((address, opened))) => {
                let s = opened?;
                if s.start.is_some() {
                    return Err(("batch-not-folder", address));
                }
                let again = (s.base == self.base).then(|| s.dir.clone());
                Ok((Dest { op: s.op, dir: s.dir.clone(), create: false, home: s.home }, (crate::navigation::shown(&s.base, &s.dir), again)))
            }
        }
    }
}
