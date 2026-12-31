//! The files next to a 3D model or a drawing (`model::Sibling`): a glTF's `.bin`, the pictures of
//! the materials, a drawing's fonts.

use tokio::runtime::Handle;

use crate::model::{UNREAD, Unread};
use crate::source::{NOT_FOUND, Store, parent};

/// The files next to a 3D model (`model::Sibling`), read from its source. Called from a blocking
/// thread (`spawn_blocking`), which may wait for the runtime.
pub(crate) fn siblings(op: Store, model: String) -> impl Fn(&str) -> Option<Vec<u8>> + Send + 'static {
    siblings_told(op, model, |_| ())
}

/// `siblings`, with `before` told the size of each file before it is read.
pub(crate) fn siblings_told<F: Fn(u64)>(op: Store, model: String, before: F) -> impl Fn(&str) -> Option<Vec<u8>> + use<F> {
    siblings_within(op, model, MOST.min(crate::thumb_memory::ram() / 2), before)
}

/// The most bytes the files next to one model may have in all, or half of the computer's memory: a
/// GLB, which holds them inside, has no more.
const MOST: u64 = 4 << 30;

/// `siblings_told`, at most `most` bytes in all. Not a file of more, nor a link that leads out of
/// the model's folder (audit 30/12, L30.8): why is in `UNREAD`.
fn siblings_within<F: Fn(u64)>(op: Store, model: String, most: u64, before: F) -> impl Fn(&str) -> Option<Vec<u8>> + use<F> {
    let rt = Handle::current();
    let windows = crate::source::windows_folder(cfg!(windows), &op);
    let left = std::cell::Cell::new(most);
    let folders = std::cell::OnceCell::new();
    move |rel| {
        UNREAD.set(None);
        let path = crate::model::sibling_on(windows, &model, rel)?;
        let size = match rt.block_on(op.size(&path)) {
            Ok(size) => size,
            Err((NOT_FOUND, _)) => return None,
            // A server that does not tell sizes: read as before, counted after.
            Err(_) => 0,
        };
        if size > left.get() {
            log!("{model}: {path} not read, {size} bytes, {} left for the files next to it", left.get());
            UNREAD.set(Some(Unread::TooLarge(most)));
            return None;
        }
        if !rt.block_on(stays(&op, &path, folders.get_or_init(|| rt.block_on(real_folders(&op, &model))))) {
            log!("{model}: {path} not read, a link out of its folder");
            UNREAD.set(Some(Unread::Outside));
            return None;
        }
        before(size);
        let bytes = rt.block_on(op.read(&path)).ok()?;
        left.set(left.get().saturating_sub(bytes.len() as u64));
        Some(bytes)
    }
}

/// Where the folder of `model` really is, and that of its file when the model is a link.
async fn real_folders(op: &Store, model: &str) -> Vec<String> {
    let (folder, file) = (op.real_path(&parent(model)).await, op.real_path(model).await);
    folder.into_iter().chain(file.map(|f| parent(&f).trim_end_matches('/').to_string())).collect()
}

/// Whether the file `path` really is in one of `folders`; where a real path is not known (a phone,
/// which has no links, or FTP), whether it is not a link as far as is known.
async fn stays(op: &Store, path: &str, folders: &[String]) -> bool {
    match op.real_path(path).await {
        Some(real) if !folders.is_empty() => folders.iter().any(|f| holds(f, &real)),
        _ => op.is_link(path).await.is_ok_and(|link| !link),
    }
}

/// Whether the real path `real` is in `folder`, as `Store::real_path` writes them: "" is the top of
/// the source, and a path out of it starts from the top of the disk.
fn holds(folder: &str, real: &str) -> bool {
    match folder {
        "" => !real.starts_with('/') && !(cfg!(windows) && real.starts_with('\\')),
        _ => real.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/')),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folders::Scratch;

    fn store(dir: &std::path::Path) -> Store {
        Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap())
    }

    /// Audit 30/12, L30.8: the files a model names next to it were read whole whatever their size,
    /// also for its thumbnail: a `.gltf` of a few bytes beside a file of tens of GB filled the
    /// memory. Scaled: 300 bytes for a model, two files of 200. The second is not read, and is said as
    /// too large, not as missing.
    #[test]
    fn a_file_too_large_next_to_a_model_is_not_read() {
        let dir = Scratch::new("eyecansee-siblings-large");
        ["b.bin", "c.bin"].iter().for_each(|f| std::fs::write(dir.join(f), [7u8; 200]).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _rt = rt.enter();
        let told = std::cell::RefCell::new(Vec::new());
        let next = siblings_within(store(&dir), "a.gltf".into(), 300, |n| told.borrow_mut().push(n));
        assert_eq!(next("b.bin").map(|b| b.len()), Some(200));
        assert_eq!(next("c.bin").map(|b| b.len()), None, "beyond what is left of the 300 bytes");
        assert!(crate::model_gltf::unread_file("c.bin").starts_with(&format!("{}\u{1}", crate::model_limit::MEMORY)));
        assert_eq!(*told.borrow(), [200], "the size told before each read");
        assert!(next("d.bin").is_none());
        assert_eq!(crate::model_gltf::unread_file("d.bin"), format!("{}\u{1}d.bin", crate::model_gltf::MISSING_BIN));
    }

    /// Audit 30/12, L30.8: a link next to a model that leads out of its folder is not followed: a
    /// folder made by others took a private file into the model exported. One that stays in the folder is,
    /// and so are the files next to a model that is itself a link, there or where the model really is.
    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_folder_is_not_followed() {
        use std::os::unix::fs::symlink;
        let dir = Scratch::new("eyecansee-siblings-links");
        ["model/tex", "private", "links"].iter().for_each(|d| std::fs::create_dir_all(dir.join(d)).unwrap());
        ["model/a.gltf", "model/b.bin", "model/tex/c.png", "private/d.bin"].iter().for_each(|f| std::fs::write(dir.join(f), f).unwrap());
        symlink(dir.join("private/d.bin"), dir.join("model/out.bin")).unwrap();
        symlink(dir.join("private"), dir.join("model/folder")).unwrap();
        symlink("tex/c.png", dir.join("model/in.png")).unwrap();
        symlink(dir.join("model/a.gltf"), dir.join("links/a.gltf")).unwrap();
        symlink(dir.join("model/b.bin"), dir.join("links/b.bin")).unwrap();
        symlink(dir.join("private/d.bin"), dir.join("links/d.bin")).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _rt = rt.enter();
        let read = |root: &str, model: &str, rel: &str| siblings(store(&dir.join(root)), model.into())(rel).map(|b| String::from_utf8(b).unwrap());
        // The model in a folder of its source, and at the top of it.
        for (root, folder) in [("", "model/"), ("model", "")] {
            let read = |rel: &str| read(root, &format!("{folder}a.gltf"), rel);
            assert_eq!(read("b.bin").as_deref(), Some("model/b.bin"));
            assert_eq!(read("in.png").as_deref(), Some("model/tex/c.png"));
            for out in ["out.bin", "folder/d.bin"] {
                assert_eq!(read(out), None, "{out} followed, the source at {root:?}");
                assert_eq!(crate::model_gltf::unread_file(out), format!("{}\u{1}{out}", crate::model_gltf::OUTSIDE_BIN));
            }
        }
        assert_eq!(read("", "links/a.gltf", "b.bin").as_deref(), Some("model/b.bin"));
        assert_eq!(read("", "links/a.gltf", "d.bin"), None);
    }
}
