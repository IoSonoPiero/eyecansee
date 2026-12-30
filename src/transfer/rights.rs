//! E.51 (D585): what a paste makes has the permissions and the attributes of its original (`replace::rights`): a private
//! file copied, or moved to another disk, was open to others. The other disk is `/dev/shm`. Made-up names and contents.

use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::file_undo::{Last, Undoing, seal, undo};
use crate::replace::private_tests::linux::{attribute, mode, private};

/// The items of `original`, and their modes.
const ITEMS: [(&str, u32); 6] = [("private.jpg", 0o600), ("read-only.jpg", 0o444), ("run.sh", 0o755), ("sub/in.jpg", 0o640), ("sub/deep", 0o700), ("sub", 0o700)];

fn set(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
}

/// `root` with the items in "from/", and an empty "to/".
fn original(root: &Path) {
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root.join("from/sub/deep")).unwrap();
    std::fs::create_dir_all(root.join("to")).unwrap();
    for (item, mode) in ITEMS {
        let at = root.join("from").join(item);
        if !at.is_dir() {
            private(&at);
        }
        set(&at, mode);
    }
}

fn store(root: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&root.to_string_lossy())).unwrap())
}

/// `paths` of "from/" in `a` pasted into "to/" of `b`.
async fn pasted(a: &Path, b: &Path, paths: &[&str], cut: bool) -> Progress {
    let base = |root: &Path| format!("test-rights://{}", root.display());
    let clip = Clip { op: store(a), base: base(a), paths: paths.iter().map(|p| format!("from/{p}")).collect(), cut, text: String::new() };
    let (to, p) = (store(b), Progress::default());
    run(&clip, &to, &base(b), "to/", &HashMap::new(), &p).await.1.unwrap();
    seal(&clip, &to, &base(b), &p).await;
    p
}

/// The items in `dir`, with their modes and attributes.
fn seen(dir: &Path) -> Vec<(&'static str, String, String)> {
    ITEMS.map(|(item, _)| dir.join(item).metadata().map(|_| (item, format!("{:o}", mode(&dir.join(item))), attribute(&dir.join(item)))).unwrap_or((item, "none".into(), String::new()))).into()
}

/// Two folders, the second on another disk, gone at the end.
struct Two(PathBuf, PathBuf);

impl Two {
    fn new(name: &str) -> Self {
        use std::os::unix::fs::MetadataExt;
        let own = format!("eyecansee-rights-{name}-{}", std::process::id());
        let two = Two(std::env::temp_dir().join(&own), Path::new("/dev/shm").join(own));
        original(&two.0);
        original(&two.1);
        assert_ne!(two.0.metadata().unwrap().dev(), two.1.metadata().unwrap().dev(), "one disk only: point TMPDIR to a folder that is not on the one of /dev/shm");
        two
    }
}

impl Drop for Two {
    fn drop(&mut self) {
        for root in [&self.0, &self.1] {
            // A folder closed to writing keeps what it holds.
            let _ = std::process::Command::new("chmod").args(["-R", "u+rwX"]).arg(root).status();
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

const ALL: [&str; 4] = ["private.jpg", "read-only.jpg", "run.sh", "sub/"];

/// Copied on the same disk and to another one: also a folder that can be read only, with what is in it, and never setuid.
#[test]
fn a_copy_has_the_permissions_of_its_original() {
    let two = Two::new("copy");
    set(&two.0.join("from/sub"), 0o500);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let expected = seen(&two.0.join("from"));
    set(&two.0.join("from/run.sh"), 0o4755);
    for to in [&two.0, &two.1] {
        rt.block_on(pasted(&two.0, to, &ALL, false));
        assert_eq!(seen(&to.join("to")), expected, "{to:?}");
        assert_eq!(std::fs::read(to.join("to/sub/in.jpg")).unwrap(), std::fs::read(two.0.join("from/sub/in.jpg")).unwrap());
    }
}

/// Moved to another disk, and put back by Undo.
#[test]
fn a_move_to_another_disk_and_its_undo_keep_the_permissions() {
    let two = Two::new("move");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let before = seen(&two.0.join("from"));
    let p = rt.block_on(pasted(&two.0, &two.1, &ALL, true));
    assert_eq!(seen(&two.1.join("to")), before, "moved");
    assert!(seen(&two.0.join("from")).iter().all(|item| item.1 == "none"), "the originals");
    let Some(Last::Local(rec)) = p.undo.get().cloned() else { panic!("no undo") };
    let report = rt.block_on(undo(rec, None, Arc::new(Undoing::default())));
    assert!(report.left.is_empty() && report.rest.is_empty(), "{report:?}");
    assert_eq!(seen(&two.0.join("from")), before, "put back");
}

/// A disk that shows one permission for all: the copy is as any new file, never one that can be run. Only that it is
/// closed to others is believed. Copied to such a disk, as before.
#[test]
fn a_disk_without_permissions_gives_none() {
    let two = Two::new("none");
    let real = two.1.canonicalize().unwrap();
    crate::crypt::pretend::mount(&real, "exfat");
    for (item, mode) in [("run.sh", 0o777), ("sub/in.jpg", 0o755), ("sub/deep", 0o777), ("sub", 0o755), ("private.jpg", 0o700)] {
        set(&two.1.join("from").join(item), mode);
    }
    std::fs::write(two.0.join("any"), b"").unwrap();
    std::fs::create_dir(two.0.join("any-folder")).unwrap();
    let [file, folder] = ["any", "any-folder"].map(|new| format!("{:o}", mode(&two.0.join(new))));
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(pasted(&two.1, &two.0, &["private.jpg", "run.sh", "sub/"], false));
    let modes: Vec<_> = seen(&two.0.join("to")).into_iter().map(|(item, mode, _)| (item, mode)).collect();
    assert_eq!(modes, [("private.jpg", "600".into()), ("read-only.jpg", "none".into()), ("run.sh", file.clone()), ("sub/in.jpg", file), ("sub/deep", folder.clone()), ("sub", folder)]);
    rt.block_on(pasted(&two.0, &two.1, &ALL, false));
    let there = seen(&two.1.join("to"));
    assert!(there.iter().all(|item| item.1 != "none"), "{there:?}");
    assert_eq!(there[1].1, "644", "a disk without permissions made it read-only");
}
