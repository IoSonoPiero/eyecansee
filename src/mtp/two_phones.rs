//! Files copied and moved from a phone to another, both mtp-rs's virtual phones made of folders of
//! this computer (24/12, SPT): what arrives is compared with what was sent, and an original goes
//! only when all of it arrived. Never tried on two real phones. Made-up names and contents.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::source::{Error, Store};
use crate::transfer::{Clip, Progress, run};

const DCIM: &str = "Internal storage/DCIM/";

/// The two phones, taken away when dropped.
struct Phones {
    root: PathBuf,
    ids: [u64; 2],
    ops: [Store; 2],
    _one: std::sync::MutexGuard<'static, ()>,
}

impl Phones {
    fn new(what: &str) -> Self {
        let _one = super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-spt-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let [a, b] = ["a", "b"].map(|phone| {
            std::fs::create_dir_all(root.join(phone).join("DCIM")).unwrap();
            super::tests::virtual_phone(&root.join(phone), &format!("spt-{what}-{phone}"))
        });
        Phones { root, ids: [a.0, b.0], ops: [a.1, b.1], _one }
    }

    fn file(&self, phone: &str, name: &str) -> PathBuf {
        self.root.join(phone).join("DCIM").join(name)
    }

    /// The names in DCIM of `phone`, hidden ones too, with the sizes.
    fn there(&self, phone: &str) -> Vec<(String, u64)> {
        let mut all: Vec<_> = std::fs::read_dir(self.root.join(phone).join("DCIM")).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().into_string().unwrap(), e.metadata().unwrap().len())).collect();
        all.sort();
        all
    }

    /// The files `names` of the first phone pasted into the second; `then` is done, on the last,
    /// once the first began to be read, before it ends.
    fn pasted(&self, names: &[&str], cut: bool, then: impl FnOnce(&Path)) -> (Vec<String>, Result<(), Error>, Vec<&'static str>) {
        let name = names[names.len() - 1];
        let clip = Clip { op: self.ops[0].clone(), base: "mtp://a/".into(), paths: names.iter().map(|n| format!("{DCIM}{n}")).collect(), cut, text: String::new() };
        let (p, choices) = (Progress::default(), HashMap::new());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (gone, r) = rt.block_on(async {
            let mut pasting = Box::pin(run(&clip, &self.ops[1], "mtp://b/", DCIM, &choices, &p));
            tokio::select! {
                biased;
                () = async { while p.done.load(std::sync::atomic::Ordering::Relaxed) == 0 { tokio::task::yield_now().await } } => {}
                r = &mut pasting => panic!("ended before its start: {r:?}"),
            }
            assert_eq!(p.files.load(std::sync::atomic::Ordering::Relaxed), 0, "the first file is under way");
            then(&self.file("a", name));
            pasting.await
        });
        let failed: Vec<_> = p.failed.lock().unwrap().iter().map(|(_, e)| e.0).collect();
        println!("{name}, cut {cut}: {r:?}, gone {gone:?}, not read {failed:?}; there {:?}", self.there("b"));
        (gone, r, failed)
    }
}

impl Drop for Phones {
    fn drop(&mut self) {
        self.ids.iter().for_each(|id| mtp_rs::virtual_device::unregister_virtual_device(*id));
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A file whose reading goes on for a while: 20 MiB.
fn long() -> Vec<u8> {
    (0..20 << 20).map(|i| (i % 251) as u8).collect()
}

/// Files nobody touches, a small one and one of many windows: whole there, and moved, gone here.
#[test]
fn spt_a_file_arrives_whole() {
    let v = Phones::new("whole");
    let all = [("long.mp4", long()), ("small.jpg", b"photo".to_vec())];
    for (cut, names) in [(false, ["long.mp4", "small.jpg"]), (true, ["moved long.mp4", "moved small.jpg"])] {
        for (name, (_, data)) in names.iter().zip(&all) {
            std::fs::write(v.file("a", name), data).unwrap();
        }
        let (gone, r, failed) = v.pasted(&names, cut, |_| {});
        assert_eq!((gone.len(), r, failed), (if cut { 2 } else { 0 }, Ok(()), vec![]));
        for (name, (_, data)) in names.iter().zip(&all) {
            assert!(std::fs::read(v.file("b", name)).unwrap() == *data, "{name} differs");
            assert_eq!(v.file("a", name).exists(), !cut, "{name}");
        }
    }
}

/// A file moved, longer once its copy ended, while the one after it is copied: it stays, named, and
/// nothing of it is left on the other phone (D330); the other goes. One as long as before goes too:
/// on a phone the size alone tells (D334).
#[test]
fn spt_a_file_grown_after_its_copy_stays() {
    grown_after("after", b"photo, more", true);
    grown_after("after-same", b"PHOTO", false);
}

fn grown_after(what: &str, now: &[u8], stays: bool) {
    let v = Phones::new(what);
    std::fs::create_dir(v.root.join("a/DCIM/f")).unwrap();
    std::fs::write(v.file("a", "f/a.jpg"), b"photo").unwrap();
    std::fs::write(v.file("a", "f/b.mp4"), long()).unwrap();
    let clip = Clip { op: v.ops[0].clone(), base: "mtp://a/".into(), paths: vec![format!("{DCIM}f/")], cut: true, text: String::new() };
    let (p, choices) = (Progress::default(), HashMap::new());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (_, r) = rt.block_on(async {
        let mut pasting = Box::pin(run(&clip, &v.ops[1], "mtp://b/", DCIM, &choices, &p));
        tokio::select! {
            biased;
            () = async { while p.files.load(std::sync::atomic::Ordering::Relaxed) == 0 { tokio::task::yield_now().await } } => {}
            r = &mut pasting => panic!("ended before its start: {r:?}"),
        }
        std::fs::write(v.file("a", "f/a.jpg"), now).unwrap();
        pasting.await
    });
    let failed: Vec<_> = p.failed.lock().unwrap().iter().map(|(path, e)| (path.clone(), e.0)).collect();
    assert_eq!((r, failed), (Ok(()), if stays { vec![(format!("{DCIM}f/a.jpg"), "error-file-grew")] } else { vec![] }));
    assert_eq!(std::fs::read(v.file("a", "f/a.jpg")).ok().as_deref(), stays.then_some(now));
    assert!(!v.file("a", "f/b.mp4").exists() && v.file("b", "f/b.mp4").exists() && v.file("b", "f/a.jpg").exists() != stays);
}

/// A file that became larger, or smaller, after its size was read, while the one before it is
/// copied: nothing of it is left on the other phone, and it stays where it was. Larger while it
/// is read itself: the same.
#[test]
fn spt_a_file_changed_meanwhile_stays() {
    let v = Phones::new("changed");
    let resize = |size: u64| move |f: &Path| std::fs::OpenOptions::new().write(true).open(f).unwrap().set_len(size).unwrap();
    for cut in [false, true] {
        for (name, size) in [("grown.mp4", 3u64 << 20), ("shrunk.mp4", 1 << 20)] {
            let first = format!("first {cut} {name}");
            std::fs::write(v.file("a", &first), long()).unwrap();
            std::fs::write(v.file("a", name), vec![7u8; 2 << 20]).unwrap();
            let (_, r, failed) = v.pasted(&[&first, name], cut, resize(size));
            assert_eq!(v.there("b").iter().filter(|(n, _)| !n.starts_with("first ")).count(), 0, "{name}, cut {cut}");
            assert_eq!(std::fs::metadata(v.file("a", name)).unwrap().len(), size, "{name}");
            assert_eq!((r, failed), (Ok(()), vec![if name == "grown.mp4" { "error-file-grew" } else { "error-file-shrank" }]), "{name}");
        }
        let name = format!("reading {cut}.mp4");
        std::fs::write(v.file("a", &name), long()).unwrap();
        let (gone, r, failed) = v.pasted(&[&name], cut, resize(21 << 20));
        assert_eq!((gone.len(), r, failed), (0, Ok(()), vec!["error-file-grew"]));
        assert!(!v.file("b", &name).exists() && v.file("a", &name).exists());
    }
}

/// A file shorter than the size read before the copy: it alone is left out, on another phone and on
/// this computer, and stays; the one after it goes. It stopped the paste (GVFSCO, 25/12).
#[test]
fn gvc_a_file_shorter_is_left_out() {
    let v = Phones::new("shorter");
    std::fs::create_dir(v.root.join("here")).unwrap();
    let here = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(v.root.join("here").to_str().unwrap())).unwrap());
    for (cut, to, dir, place) in [(false, &v.ops[1], DCIM, "b/DCIM"), (true, &v.ops[1], DCIM, "b/DCIM"), (false, &here, "", "here"), (true, &here, "", "here")] {
        let names = ["long.mp4", "shorter.jpg", "whole.jpg"].map(|n| format!("{} {cut} {n}", &place[..1]));
        for (name, data) in names.iter().zip([long(), b"photo".to_vec(), b"photo".to_vec()]) {
            std::fs::write(v.file("a", name), data).unwrap();
        }
        let clip = Clip { op: v.ops[0].clone(), base: "mtp://a/".into(), paths: names.iter().map(|n| format!("{DCIM}{n}")).collect(), cut, text: String::new() };
        let (p, choices) = (Progress::default(), HashMap::new());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (gone, r) = rt.block_on(async {
            let mut pasting = Box::pin(run(&clip, to, "test-gvc://", dir, &choices, &p));
            tokio::select! {
                biased;
                () = async { while p.done.load(std::sync::atomic::Ordering::Relaxed) == 0 { tokio::task::yield_now().await } } => {}
                r = &mut pasting => panic!("ended before its start: {r:?}"),
            }
            std::fs::write(v.file("a", &names[1]), b"ph").unwrap();
            pasting.await
        });
        let failed: Vec<_> = p.failed.lock().unwrap().iter().map(|(path, e)| (path.clone(), e.0)).collect();
        assert_eq!((r, failed), (Ok(()), vec![(format!("{DCIM}{}", names[1]), "error-file-shrank")]), "{place}, cut {cut}");
        assert_eq!(gone.len(), if cut { 2 } else { 0 });
        let there: Vec<String> = std::fs::read_dir(v.root.join(place)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert!(names.iter().all(|n| there.contains(n) == (*n != names[1])) && !there.iter().any(|n| n.starts_with('.')), "{there:?}");
        assert_eq!(names.each_ref().map(|n| v.file("a", n).exists()), [!cut, true, !cut]);
    }
}
