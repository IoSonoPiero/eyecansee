//! Files sent to the trash of a FAT or exFAT disk together (`together`): the order of what is written, an error at each
//! step, a file that fails among the others. In a trash of their own (`own_folder`), on a folder said to be such a
//! disk. Made-up names and contents.

use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use super::copied_tests::{THERE, trash_made};
use super::tests::{held, work};
use crate::audit_family_1::own_folder;
use crate::source::{Store, fat_names::{HIDDEN_READ, steps}};

const NAMES: [&str; 3] = ["a.jpg", "b.jpg", "c.jpg"];

/// "work/" with the files of `NAMES`, and an empty trash that is there.
struct Disk {
    run: PathBuf,
    op: Store,
    rt: tokio::runtime::Runtime,
}

/// What is in the file `own`.
fn data(own: &str) -> String {
    format!("{own}, made up")
}

impl Disk {
    fn of(kind: &'static str) -> Self {
        let (run, op) = work(&[]);
        crate::crypt::pretend::mount(&run, kind);
        if kind == "exfat" {
            steps::no_swap(&run);
        }
        steps::watch(&run);
        let disk = Self { run, op, rt: tokio::runtime::Runtime::new().unwrap() };
        disk.anew();
        disk
    }

    fn anew(&self) {
        let _ = (std::fs::remove_dir_all(self.run.join("work")), std::fs::remove_dir_all(self.run.join("data/Trash")));
        for d in ["work", "data/Trash/files", "data/Trash/info"] {
            std::fs::create_dir_all(self.run.join(d)).unwrap();
        }
        for own in NAMES {
            std::fs::write(self.work(own), data(own)).unwrap();
            // Long before the test: the date of a photo is not that of its deletion.
            File::options().write(true).open(self.work(own)).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)).unwrap();
        }
        steps::taken(&self.run);
    }

    fn work(&self, own: &str) -> PathBuf {
        self.run.join("work").join(own)
    }

    fn trash(&self, path: &str) -> PathBuf {
        self.run.join("data/Trash").join(path)
    }

    /// The files sent together: "ok", "itself" (to be sent by itself), or the code of the error.
    fn send(&self) -> [String; 3] {
        let items: Vec<PathBuf> = NAMES.iter().map(|own| self.work(own)).collect();
        let sent = super::together::send(&items).into_iter().map(|r| match r {
            None => "itself".to_string(),
            Some(Ok(())) => "ok".into(),
            Some(Err(e)) => format!("{:?}", e.raw_os_error()),
        });
        sent.collect::<Vec<_>>().try_into().unwrap()
    }

    /// Whether `own` is whole in its place, and in the trash with its note.
    fn whole(&self, own: &str) -> (bool, bool) {
        let is = |file: PathBuf| std::fs::read_to_string(file).is_ok_and(|b| b == data(own));
        (is(self.work(own)), is(self.trash("files").join(own)) && self.trash("info").join(format!("{own}.trashinfo")).exists())
    }

    fn hidden(&self) -> usize {
        std::fs::read_dir(self.trash("")).unwrap().count() - 2
    }

    /// The folder opened, as when the disk is back.
    fn opened(&self) -> usize {
        self.rt.block_on(self.op.list("")).unwrap().files.len()
    }
}

/// Each step is made for all the files before the next: no file goes until all the copies and their notes are on the
/// disk, each asked for by itself too; the names of the whole disk are written once for them all.
fn all_steps() -> Vec<String> {
    let each = |what: &str, end: &str| NAMES.map(|own| format!("{what}{own}{end}")).to_vec();
    let hidden = |what: &str| vec![format!("{what} data/Trash/(hidden)"); 3];
    let one = |steps: &[&str]| steps.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    [
        one(&THERE),
        hidden("made"),
        one(&["folder data/Trash"]),
        hidden("copied"),
        one(&["folder data/Trash/files", "disk data/Trash", "folder data/Trash"]),
        hidden("item"),
        one(&["folder data/Trash/info", "disk data/Trash/info", "folder data/Trash/info"]),
        each("item data/Trash/info/", ".trashinfo"),
        each("named data/Trash/files/", ""),
        one(&["folder data/Trash", "disk data/Trash/files", "folder data/Trash/files"]),
        each("item data/Trash/files/", ""),
        each("removed work/", ""),
        one(&["disk work", "folder work"]),
    ]
    .concat()
}

/// The order, and the disk failing at each step in turn, once or from there on, as when it is pulled out: a file is said
/// deleted only if it is whole in the trash, and is whole in its place otherwise, but where its name erased is not
/// known to be written; nothing shows in the trash by half. An error of one file leaves the others deleted. What is
/// left goes when the folder is opened, but a copy that is whole there.
#[test]
fn an_error_at_each_step_of_a_group_loses_nothing() {
    if own_folder("trash::system::together_tests::an_error_at_each_step_of_a_group_loses_nothing") {
        return;
    }
    let disk = Disk::of("vfat");
    for kind in ["vfat", "exfat"] {
        if kind == "exfat" {
            steps::no_swap(&disk.run);
        }
        disk.anew();
        assert_eq!(disk.send(), ["ok"; 3]);
        let all = all_steps();
        assert_eq!(steps::taken(&disk.run), all, "{kind}");
        assert!(NAMES.iter().all(|own| disk.whole(own) == (false, true)) && disk.hidden() == 0);
        let at = |step: &str| all.iter().position(|s| s == step).unwrap();
        let (first, off) = (at("removed work/a.jpg"), at("disk work"));
        for (n, on) in (0..all.len()).flat_map(|n| [(n, false), (n, true)]) {
            disk.anew();
            steps::fail(&disk.run, n, on);
            let sent = disk.send();
            steps::fail(&disk.run, usize::MAX, false);
            let did = steps::taken(&disk.run);
            assert_eq!(did[..=n], all[..=n], "the steps up to the error");
            let what = format!("{kind}: {:?} fails, those after it too: {on}: {sent:?}, {did:?}, {:?}", all[n], held(&disk.run));
            assert!(sent.iter().any(|s| s != "ok"), "{what}");
            for (own, said) in NAMES.iter().zip(&sent) {
                let (here, there) = disk.whole(own);
                // Gone, and its name not known to be off the disk.
                let not_known = n >= off || on && n > first;
                assert!(if here { said != "ok" } else { there && (said == "ok" || not_known) }, "{what}: {own}: {here} {there}");
            }
            // An error of one file is its own.
            let own = ["made", "copied", "item", "named", "removed"].iter().any(|s| all[n].starts_with(s));
            assert!(on || !own || sent.iter().filter(|s| *s == "ok").count() == 2, "{what}");
            let whole = |own: &String| disk.whole(own).1;
            assert!(held(&disk.run)[0].iter().all(whole), "{what}: by half");
            if !on {
                let gone = NAMES.iter().filter(|own| !disk.whole(own).0).count();
                assert_eq!((held(&disk.run).map(|names| names.len()), disk.hidden()), ([gone; 2], 0), "{what}");
            }
            let left = NAMES.iter().filter(|own| disk.whole(own).0).count();
            assert_eq!(disk.opened(), left, "{what}");
            let [files, info] = held(&disk.run);
            assert_eq!((disk.hidden(), files.len()), (0, info.len()), "{what}: then {info:?}");
        }
    }
}

/// The mount table and the hidden files of the folder are read once for a group, not for each file; the table once for a
/// file deleted by itself too.
#[test]
fn the_mounts_and_the_folder_are_read_once_for_a_group() {
    if own_folder("trash::system::together_tests::the_mounts_and_the_folder_are_read_once_for_a_group") {
        return;
    }
    let disk = Disk::of("vfat");
    let reads = |job: &dyn Fn()| {
        crate::mounts::READ.set(0);
        HIDDEN_READ.set(0);
        job();
        (crate::mounts::READ.get(), HIDDEN_READ.get())
    };
    assert_eq!(reads(&|| assert_eq!(disk.send(), ["ok"; 3])), (1, 1), "a group");
    disk.anew();
    assert_eq!(reads(&|| super::delete(&disk.work("a.jpg")).unwrap()), (1, 1), "a file");
    assert_eq!(disk.whole("a.jpg"), (false, true));
}

/// A file that cannot go, or was written to while it was copied or just before it goes, stays whole as it is now, to
/// be deleted by itself; nothing of it is in the trash, and the others go.
#[test]
fn a_file_that_fails_leaves_the_others() {
    if own_folder("trash::system::together_tests::a_file_that_fails_leaves_the_others") {
        return;
    }
    let disk = Disk::of("vfat");
    let b = disk.work("b.jpg");
    let changed = Arc::new(Mutex::new(""));
    for (at, step) in [(disk.trash(""), "copied"), (b.clone(), "removed")] {
        let (b, changed) = (b.clone(), changed.clone());
        steps::then(&at.components().collect::<PathBuf>(), step, move || {
            if *changed.lock().unwrap() == step {
                std::fs::write(&b, "written meanwhile, made up").unwrap();
            }
        });
    }
    for step in ["copied", "removed"] {
        disk.anew();
        *changed.lock().unwrap() = step;
        assert_eq!(disk.send(), ["ok", "itself", "ok"], "{step}");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "written meanwhile, made up", "{step}");
        assert_eq!((held(&disk.run)[0].clone(), held(&disk.run)[1].len(), disk.hidden()), (vec!["a.jpg".to_string(), "c.jpg".into()], 2, 0), "{step}");
    }
    *changed.lock().unwrap() = "";
    // Refused as it goes; then its name taken as the copy takes it.
    for (at, step, code) in [(b.clone(), "removed", libc::EACCES), (disk.trash("files/b.jpg"), "named", libc::EEXIST)] {
        disk.anew();
        steps::never(&at, step, code);
        assert_eq!(disk.send(), ["ok", "itself", "ok"], "{step}");
        assert_eq!((disk.whole("b.jpg"), held(&disk.run)[0].len(), held(&disk.run)[1].len(), disk.hidden()), ((true, false), 2, 2, 0), "{step}");
    }
}

/// The files are open until their names are off the disk, all of them: their clusters are given back as they are closed.
/// And of each no more than three are open at a time.
#[test]
fn the_files_are_held_until_their_names_are_off_the_disk() {
    if own_folder("trash::system::together_tests::the_files_are_held_until_their_names_are_off_the_disk") {
        return;
    }
    let disk = Disk::of("vfat");
    let open = |below: PathBuf| std::fs::read_dir("/proc/self/fd").unwrap().flatten().filter(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| to.starts_with(&below))).count();
    let work = disk.run.canonicalize().unwrap().join("work");
    let at_the_end: Arc<Mutex<Vec<usize>>> = Default::default();
    let most: Arc<Mutex<usize>> = Default::default();
    for step in ["disk", "folder"] {
        let (seen, work) = (at_the_end.clone(), work.clone());
        // The folder itself is not open yet.
        steps::then(&work.clone(), step, move || seen.lock().unwrap().push(open(work.clone())));
    }
    for step in ["copied", "item", "named", "disk"] {
        let (most, run) = (most.clone(), disk.run.canonicalize().unwrap());
        steps::then(&disk.run, step, move || {
            let mut most = most.lock().unwrap();
            *most = open(run.clone()).max(*most);
        });
    }
    assert_eq!(disk.send(), ["ok"; 3]);
    assert_eq!(*at_the_end.lock().unwrap(), [3, 3]);
    assert_eq!(*most.lock().unwrap(), 9);
    assert_eq!(open(disk.run.canonicalize().unwrap()), 0);
}

/// A trash not there yet is made as for one file, once for them all, and before anything else.
#[test]
fn a_new_trash_is_made_once_for_all() {
    if own_folder("trash::system::together_tests::a_new_trash_is_made_once_for_all") {
        return;
    }
    let disk = Disk::of("vfat");
    std::fs::remove_dir_all(disk.trash("")).unwrap();
    assert_eq!(disk.send(), ["ok"; 3]);
    assert_eq!(steps::taken(&disk.run), [trash_made("a.jpg"), all_steps()[2..].to_vec()].concat());
}

/// Names taken in the trash are not written over: the next name of each, as for one file. And the desktop finds the files
/// and puts them back, as after a deletion one by one.
#[test]
fn the_names_are_those_of_the_trash_and_restore_puts_them_back() {
    if own_folder("trash::system::together_tests::the_names_are_those_of_the_trash_and_restore_puts_them_back") {
        return;
    }
    let disk = Disk::of("vfat");
    std::fs::write(disk.trash("files/a.jpg"), "there before").unwrap();
    std::fs::write(disk.trash("info/b.jpg.trashinfo"), "there before").unwrap();
    assert_eq!(disk.send(), ["ok"; 3]);
    assert_eq!(held(&disk.run)[0], ["a.jpg", "a.jpg.2", "b.jpg.2", "c.jpg"]);
    assert_eq!(std::fs::read_to_string(disk.trash("files/a.jpg")).unwrap(), "there before");
    let real = disk.run.canonicalize().unwrap().join("work");
    let items: Vec<_> = ::trash::os_limited::list().unwrap().into_iter().filter(|i| i.original_parent == real).collect();
    assert_eq!(items.len(), 3, "{items:?}");
    ::trash::os_limited::restore_all(items).unwrap();
    assert!(NAMES.iter().all(|own| disk.whole(own).0));
}
