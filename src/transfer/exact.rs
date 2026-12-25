//! The items a paste leaves out because this computer would read or write them under another name
//! (`Store::exact`: `foto.jpg ` as `foto.jpg`): never copied over the other file, nor deleted
//! as moved. In `Progress::refused`, as the names a phone sends that cannot be written
//! (`super::allowed`), so the end of the paste says them and a move keeps their folder.

use super::{Clip, Planned, Progress};
use crate::source::Store;

/// Whether `src` of `from` can be copied as `dest` of `to`, each under its own name; else left out.
pub(super) fn copied(from: &Store, src: &str, to: &Store, dest: &str, p: &Progress) -> bool {
    let Err((_, changed)) = from.exact(src).and_then(|()| to.exact(dest)) else { return true };
    log!("paste: {src:?} left out: {changed:?} would be read or written under another name");
    p.refused.lock().unwrap().push(src.to_string());
    false
}

/// The same of an item of the plan; sidecars whose photo moved already have none (`src` empty),
/// and a photo's have the ends of its own name.
pub(super) fn item(clip: &Clip, to: &Store, (src, dest, _, _): &Planned, p: &Progress) -> bool {
    copied(&clip.op, src, to, dest, p)
}

/// Whether the item `path`, pasted as `rel` (its path below the folder pasted, or its own name),
/// may go to `to`: not to a phone when its name, or a folder's on its way, ends with a dot or a
/// blank (`mtp::ends_badly`, D322). Left out as the names above are, a folder with all it holds:
/// nothing of it is asked of the phone, and in a move its original stays.
pub(super) fn for_a_phone(to: &Store, path: &str, rel: &str, p: &Progress) -> bool {
    if !matches!(to, Store::Mtp(_)) || !rel.trim_end_matches('/').split('/').any(crate::mtp::ends_badly) {
        return true;
    }
    log!("paste: {path:?} left out: a phone is not given a name that ends with a dot or a blank");
    p.refused.lock().unwrap().push(path.to_string());
    false
}
