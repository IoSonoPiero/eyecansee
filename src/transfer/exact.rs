//! The items a paste leaves out because Windows, or a place under gvfs, would read or write them under
//! another name (`Store::exact`: `foto.jpg ` as `foto.jpg`): never copied over the other file, nor deleted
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
/// may go to the folder `dir` of `to`: not to a phone (`mtp::on_a_phone`) when its name, or a folder's on its way, ends with a dot or a
/// blank (`mtp::ends_badly`, D322). Left out as the names above are, a folder with all it holds:
/// nothing of it is asked of the phone, and in a move its original stays.
pub(super) fn for_a_phone(to: &Store, dir: &str, path: &str, rel: &str, p: &Progress) -> bool {
    if !rel.trim_end_matches('/').split('/').any(crate::mtp::ends_badly) || !crate::mtp::on_a_phone(to, dir) {
        return true;
    }
    log!("paste: {path:?} left out: a phone is not given a name that ends with a dot or a blank");
    p.refused.lock().unwrap().push(path.to_string());
    false
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Audit 30/12 T30.1: pasted into a phone reached through the file manager (gvfs), here folders of this
    /// computer with a made-up mount: a name that ends with a dot or a blank is left out, a folder with all
    /// it holds, and the original of a move stays. On another disk they go.
    #[test]
    fn names_never_given_to_a_phone_through_gvfs() {
        let dir = std::env::temp_dir().join(format!("eyecansee-gvfs-names-{}", std::process::id()));
        for (to, phone) in [("gvfs/mtp:host=made-up/Card/", true), ("disk/", false)] {
            let _ = std::fs::remove_dir_all(&dir);
            for d in ["from/trip/album.", to] {
                std::fs::create_dir_all(dir.join(d)).unwrap();
            }
            for f in ["photo.jpg.", "good.jpg", "trip/in.jpg", "trip/album./a.jpg"] {
                std::fs::write(dir.join("from").join(f), f).unwrap();
            }
            let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
            let paths = ["photo.jpg.", "good.jpg", "trip/"].map(|f| format!("from/{f}")).to_vec();
            let clip = Clip { op: op.clone(), base: "test-gvfs-a://".into(), paths, cut: true, text: String::new() };
            let p = Progress::default();
            let (_, r) = tokio::runtime::Runtime::new().unwrap().block_on(super::super::run(&clip, &op, "test-gvfs-b://", to, &Default::default(), &p));
            let mut refused = p.refused.lock().unwrap().clone();
            refused.sort();
            let there = ["good.jpg", "trip/in.jpg", "photo.jpg.", "trip/album./a.jpg"].map(|f| dir.join(to).join(f).exists());
            let stay = ["photo.jpg.", "trip/album./a.jpg"].map(|f| dir.join("from").join(f).exists());
            assert_eq!((r, there, stay), (Ok(()), [true, true, !phone, !phone], [phone; 2]), "{to}");
            assert!(if phone { refused.contains(&"from/photo.jpg.".to_string()) && refused.contains(&"from/trip/album./".to_string()) } else { refused.is_empty() }, "{to}: {refused:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
