//! What a phone does not make and gives no reason for (`mtp::UNEXPLAINED`), and a save over a name
//! almost as long as a phone takes, on a real one (24/12). Every name and byte is made up. Not run by
//! `cargo test` (`#[ignore]`), each by its name, the phone not mounted by the desktop:
//!
//! `EYECANSEE_MTP=<serial> [EYECANSEE_MTP_STORAGE=<n>] [EYECANSEE_MTP_DIR=<folder>] cargo test not_made_live -- --ignored --nocapture`
//!
//! Each works in a new folder of its own, `EyeCanSee-<test>-test/`, in `EYECANSEE_MTP_DIR` (a folder
//! that is there, with the final "/"; default `DCIM/`) of the storage `EYECANSEE_MTP_STORAGE` (0,
//! the first, or 1, the memory card), and deletes only that at the end. The refusal is of a path
//! over the 4096 bytes Android's disks take, its names good ones [Inference: not seen on a phone].
//! Only small files: refused with many bytes on their way, Android answered nothing more until its
//! file transfer was switched off and on (`Phone::takes_name`).

use super::end_space::{Folder, PC, names, rt, store_of, virtual_phone};
use super::*;
use crate::mtp::{Phone, UNEXPLAINED};
use crate::source::{Deletion, TRASH_DIR};

/// Where a check works: the phone, and a folder of it that is there, whose storage is a folder of
/// the phone's disk with a path of `disk` bytes, the final "/" too.
struct At {
    serial: String,
    under: String,
    disk: usize,
}

impl At {
    fn real() -> Self {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let storage = std::env::var("EYECANSEE_MTP_STORAGE").map_or(0_usize, |n| n.parse().expect("EYECANSEE_MTP_STORAGE: a number"));
        let under = std::env::var("EYECANSEE_MTP_DIR").unwrap_or_else(|_| "DCIM/".to_string());
        let storage = rt().block_on(async { open(&serial).list("").await }).unwrap().dirs.swap_remove(storage);
        At { serial, under: format!("{storage}{under}"), disk: "/storage/emulated/0/".len() }
    }
}

/// The phone in a session of its own, as EyeCanSee opened anew.
fn open(serial: &str) -> Store {
    Store::Mtp(std::sync::Arc::new(Phone::new(serial)))
}

/// `check` on a new folder of the phone, deleted at the end, passed or not.
fn in_a_folder(at: &At, test: &str, check: impl FnOnce(&str)) {
    let dir = format!("{}EyeCanSee-{test}-test/", at.under);
    rt().block_on(async {
        let phone = open(&at.serial);
        assert!(!phone.exists(&dir).await, "{dir} already exists");
        phone.create_dir(&dir).await.unwrap();
    });
    let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&dir)));
    let deleted = rt().block_on(async { open(&at.serial).delete(&dir, Deletion::Permanent).await });
    println!("{dir} deleted: {deleted:?}");
    checked.unwrap_or_else(|e| std::panic::resume_unwind(e));
    deleted.unwrap();
}

/// The names in `dir` as the phone gives them.
async fn listed(phone: &Store, dir: &str) -> Vec<String> {
    let mut names: Vec<String> = phone.names(dir).await.unwrap().into_iter().collect();
    names.sort();
    names
}

/// A folder and a file moved to the phone, which it does not make, and one it does: the first two
/// left out with that reason, their originals there, the third moved. Again in the same session,
/// when the phone may list the folder it did not make: not asked about, and left out again.
fn not_made(at: &At) {
    let dashes = "-".repeat(200);
    let (album, photo) = (format!("album{dashes}/"), format!("photo{dashes}.jpg"));
    let pc = Folder::new("not-made-live", &[(&format!("pc/{album}a.jpg"), "in the folder"), (&format!("pc/{photo}"), "the file"), ("pc/z.jpg", "the other")]);
    in_a_folder(at, "not-made", |dir| {
        let (runtime, phone, base) = (rt(), open(&at.serial), format!("mtp://{}/", at.serial));
        let storage = dir.find('/').unwrap() + 1;
        let mut far = dir.to_string();
        // Room below it for the hidden name of a file being written, not for the two.
        while let left @ 1.. = (4096 - 120_usize).saturating_sub(at.disk + far.len() - storage) {
            far += &format!("{}/", "d".repeat((left - 1).clamp(1, 200)));
            runtime.block_on(phone.create_dir(&far)).unwrap();
        }
        let out = [&album, &photo].map(|n| (n.clone(), (UNEXPLAINED, n.trim_end_matches('/').to_string())));
        for (paste, paths, came) in [("first", &[&album, &photo, "z.jpg"][..], &["z.jpg"][..]), ("second", &[&album, &photo], &[])] {
            let clip = Clip { op: store_of(&pc.0.join("pc")), base: PC.into(), paths: names(paths), cut: true, text: String::new() };
            let asked = runtime.block_on(conflicts(&clip, &phone, &base, &far)).unwrap();
            assert!(asked.is_empty(), "{paste}: asked about {asked:?}");
            let p = Progress::default();
            let (gone, r) = runtime.block_on(run(&clip, &phone, &base, &far, &HashMap::new(), &p));
            println!("{paste}: {r:?}, gone {gone:?}, not copied {:?}", p.failed.lock().unwrap().iter().map(|(_, e)| e.0).collect::<Vec<_>>());
            assert_eq!((r, gone, p.failed.into_inner().unwrap()), (Ok(()), names(came), out.to_vec()), "{paste}");
            assert_eq!(runtime.block_on(listed(&phone, &far)), ["z.jpg"], "{paste}: on the phone");
        }
        let original = |path: &str| std::fs::read_to_string(pc.0.join("pc").join(path)).unwrap();
        assert_eq!((original(&format!("{album}a.jpg")), original(&photo)), ("in the folder".to_string(), "the file".to_string()));
        drop((phone, runtime));
        assert_eq!(rt().block_on(async { listed(&open(&at.serial), &far).await }), ["z.jpg"], "in a new session");
    });
}

/// A file with a name of 250 characters saved over, to go for good and to the trash: the hidden
/// names of a save, made longer, were over what a phone takes.
fn saved_over(at: &At) {
    in_a_folder(at, "long-save", |dir| {
        let name = format!("{}.jpg", "s".repeat(246));
        let path = format!("{dir}{name}");
        rt().block_on(async {
            let phone = open(&at.serial);
            crate::replace::write_whole(&phone, &path, b"first".to_vec()).await.unwrap();
            for (data, how, there) in [("second", Deletion::Permanent, vec![name.clone()]), ("third", Deletion::TrashFolder, vec![TRASH_DIR.to_string(), name.clone()])] {
                assert_eq!(crate::replace::replace(&phone, &path, data.into(), how).await, Ok(()), "{data}");
                assert_eq!(phone.read(&path).await.unwrap().to_vec(), data.as_bytes(), "{data}");
                assert_eq!(listed(&phone, dir).await, there, "{data}: nothing hidden left");
            }
        });
    });
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn not_made_live() {
    not_made(&At::real());
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn long_name_saved_over_live() {
    saved_over(&At::real());
}

/// The same checks on mtp-rs's virtual phone, made of a folder of this computer.
#[test]
fn not_made_checks_on_the_virtual_phone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = Folder::new("not-made-virtual", &[("phone/DCIM/", "")]);
    let (location, phone, base) = virtual_phone(&dir, "not-made", 1 << 30);
    drop(phone);
    let serial = base.strip_prefix("mtp://").unwrap().trim_end_matches('/').to_string();
    let at = At { serial, under: "Internal storage/DCIM/".into(), disk: dir.0.join("phone/").as_os_str().len() };
    not_made(&at);
    saved_over(&at);
    mtp_rs::virtual_device::unregister_virtual_device(location);
}
