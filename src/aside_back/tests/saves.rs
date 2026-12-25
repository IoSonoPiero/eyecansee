//! SALEDI: where the original of a Save goes when EyeCanSee is closed by force in the middle of it, and
//! of a paste or a restore with Replace on the same photo before or after it (D353), or when another
//! program puts its file there. An original not surely replaced is never deleted, whatever the
//! Options. Each job, and each time the folder is opened again, is a process of its own, killed or
//! ended; on a disk, on mtp-rs's virtual phone and on the fake SFTP server. All the files are made up.

use super::*;
use crate::audit_family_1::{guard, own_folder};
use crate::recycle_bin::Check;
use crate::save_left::{Goes, set};
use crate::settings::RemoteDelete;

/// After the name of a job: the Options delete for good.
const FOR_GOOD: &str = " for good";
const SERIAL: &str = "eyecansee-test-saves";

/// The place a job works in, "disk:<folder>", "phone:<folder>" or "fake-sftp:…"; a
/// phone is there as long as the second is kept.
fn there(place: &str) -> (Store, Option<Phone>) {
    match place.split_once(':').unwrap() {
        ("disk", root) => (open(root), None),
        ("phone", root) => {
            let phone = Phone::with(root, SERIAL.into());
            (phone.op.clone(), Some(phone))
        }
        _ => (open(place), None),
    }
}

/// Nothing, but in the copy of the test program `run` makes.
#[test]
fn job() {
    let Ok(job) = std::env::var(JOB) else { return };
    let (place, dir) = (std::env::var(WHERE).unwrap(), std::env::var(FOLDER).unwrap());
    let (op, _phone) = there(&place);
    let (job, for_good) = job.strip_suffix(FOR_GOOD).map_or((job.as_str(), false), |j| (j, true));
    let remote = if for_good { RemoteDelete::Permanent } else { RemoteDelete::TrashFolder };
    set(Goes::AsSet { local_permanent: for_good, remote });
    let photo = format!("{dir}x.jpg");
    let as_set = op.deletion(&photo, for_good, remote, Check::Keep);
    let save = async |how, strict| crate::replace::replace_seen(&op, &photo, b"saved".to_vec(), how, strict, None).await.unwrap();
    // On the thread of the test: `STEP` is of it alone.
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        match job {
            "save" => save(as_set, false).await,
            // The original has left its name, the new file not come to it.
            "save early" => {
                let mut steps = 0;
                STEP.set(Some(Box::new(move || {
                    steps += 1;
                    if steps == 2 {
                        in_place();
                    }
                })));
                save(as_set, false).await
            }
            // The editor's "Overwrite the original": to a trash, whatever the Options say.
            "overwrite" => save(op.deletion(&photo, false, RemoteDelete::TrashFolder, Check::Keep), true).await,
            "paste" => crate::replace::write_file(&op, &photo, 6, crate::replace::whole(b"pasted".to_vec()), Some(true)).await.unwrap(),
            "restore" => drop(restore(&op, &format!("{dir}{TRASH_DIR}/x.jpg"), Conflict::Replace, &mut Folders::new()).await.unwrap()),
            // On a server what may be another computer's waits for five minutes.
            "open" => {
                let l = op.list(&dir).await.unwrap();
                let later = Instant::now() + std::time::Duration::from_secs(5 * 60 + 1);
                op.recover_at(&dir, &l.leftovers, later).await;
            }
            _ => panic!("{job}"),
        }
    });
}

/// `job` in a process of its own: killed halfway, or, "open", to its end.
fn run(job: &str, for_good: bool, place: &str, dir: &str) -> Result<(), String> {
    let name = format!("{job}{}", if for_good { FOR_GOOD } else { "" });
    match Cut::of("aside_back::tests::saves::job", &name, place, dir) {
        Ok(copy) => copy.kill(),
        Err(said) if job == "open" && said.iter().any(|l| l.contains("1 passed")) => {}
        Err(said) => return Err(format!("{name}: {said:?}")),
    }
    Ok(())
}

/// A folder to work in, as a job reaches it and as the test looks at it.
struct Work {
    rt: tokio::runtime::Runtime,
    /// `there`, and the folder there.
    place: String,
    dir: &'static str,
    /// The same, for the test.
    op: Store,
    at: &'static str,
    /// The job of a paste or a restore stopped with the item it replaces aside.
    paste: &'static str,
    wrong: Vec<String>,
}

impl Work {
    fn put(&self, name: &str, text: &str) {
        self.rt.block_on(write_whole(&self.op, &format!("{}{name}", self.at), text.into())).unwrap();
    }

    /// The files of the photo in the folder and in its trash: their path in it.
    fn names(&self) -> Vec<String> {
        let mut all = Vec::new();
        for dir in [String::new(), format!("{TRASH_DIR}/")] {
            let names = self.rt.block_on(self.op.names(&format!("{}{dir}", self.at))).unwrap_or_default();
            all.extend(names.iter().filter(|n| *n != TRASH_DIR && n.contains('x')).map(|n| format!("{dir}{n}")));
        }
        all
    }

    /// Where each content is, as "original: trash".
    fn found(&self) -> String {
        let mut all = Vec::new();
        for n in self.names() {
            let text = self.rt.block_on(self.op.read(&format!("{}{n}", self.at))).unwrap();
            let place = if n.contains('/') { "trash" } else if source::leftover(&n) { "hidden" } else { &n };
            all.push(format!("{}: {place}", String::from_utf8_lossy(&text)));
        }
        for file in std::fs::read_dir(guard().join("data/Trash/files")).into_iter().flatten().flatten() {
            all.push(format!("{}: trash", std::fs::read_to_string(file.path()).unwrap()));
        }
        all.sort();
        all.join(", ")
    }

    /// `jobs` one after the other on a photo "original", then the folder opened three times.
    fn after(&mut self, jobs: &[&str], for_good: bool, expected: &str) {
        if let Err(e) = self.tried(jobs, for_good, expected) {
            self.wrong.push(format!("{jobs:?}{}: {e}", if for_good { FOR_GOOD } else { "" }));
        }
    }

    fn tried(&self, jobs: &[&str], for_good: bool, expected: &str) -> Result<(), String> {
        let _ = std::fs::remove_dir_all(guard().join("data/Trash"));
        for n in self.names() {
            self.rt.block_on(self.op.delete(&format!("{}{n}", self.at), Deletion::Permanent)).unwrap();
        }
        self.put("x.jpg", "original");
        for job in jobs {
            match *job {
                "another program" => self.put("x.jpg", "another"),
                // As a save of before this version left it: nothing says how it went.
                "left before" => {
                    self.put("x.jpg", "another");
                    self.put(".x.jpg.eyecansee-old", "original");
                }
                _ => {
                    if *job == "restore" {
                        // Emptied, it may be gone.
                        let _ = self.rt.block_on(self.op.create_dir(&format!("{}{TRASH_DIR}/", self.at)));
                        self.put(&format!("{TRASH_DIR}/x.jpg"), "pasted");
                    }
                    run(job, for_good, &self.place, self.dir)?;
                }
            }
        }
        let halfway = self.found();
        for time in 1..=3 {
            run("open", for_good, &self.place, self.dir)?;
            let found = self.found();
            // What waits beside something else goes at the time after.
            if found != expected && !(time == 1 && found.contains("original")) {
                return Err(format!("opened {time} times: {found}\n  not: {expected}\n  before: {halfway}"));
            }
        }
        Ok(())
    }

    /// Every case, with both values of the Options.
    #[track_caller]
    fn all(mut self) {
        self.after(&["save"], false, "original: trash, saved: x.jpg");
        self.after(&["save"], true, "saved: x.jpg");
        for good in [false, true] {
            self.after(&["overwrite"], good, "original: trash, saved: x.jpg");
            self.after(&["left before"], good, "another: x.jpg, original: trash");
            self.after(&["save", self.paste], good, "original: trash, pasted: x.jpg, saved: x (2).jpg");
            self.after(&[self.paste, "save"], good, "original: x (2).jpg, pasted: trash, saved: x.jpg");
            // One left by a save of before too: this save puts it out of its way.
            self.after(&["left before", "save"], good, if good { "original: trash, saved: x.jpg" } else { "another: trash, original: trash, saved: x.jpg" });
            // The trash of the system has it from before it leaves its name.
            let twice = !good && self.place.starts_with("disk:");
            self.after(&["save early"], good, if twice { "original: trash, original: x.jpg" } else { "original: x.jpg" });
        }
        self.after(&["save early", "another program"], false, "another: x.jpg, original: trash");
        self.after(&["save early", "another program"], true, "another: x.jpg, original: x (2).jpg, saved: hidden");
        assert!(self.wrong.is_empty(), "{}:\n{}", self.place, self.wrong.join("\n"));
    }
}

fn folder(name: &str) -> (PathBuf, Store) {
    let root = guard().join(name);
    std::fs::create_dir_all(root.join("p").join(TRASH_DIR)).unwrap();
    (root.clone(), open(&root.to_string_lossy()))
}

#[test]
fn an_original_in_doubt_is_never_deleted_on_a_disk() {
    if own_folder("aside_back::tests::saves::an_original_in_doubt_is_never_deleted_on_a_disk") {
        return;
    }
    let (root, op) = folder("disk");
    Work { rt: runtime(), place: format!("disk:{}", root.display()), dir: "p/", op, at: "p/", paste: "restore", wrong: Vec::new() }.all();
}

#[test]
fn an_original_in_doubt_is_never_deleted_on_a_phone() {
    if own_folder("aside_back::tests::saves::an_original_in_doubt_is_never_deleted_on_a_phone") {
        return;
    }
    let (root, op) = folder("phone");
    Work { rt: runtime(), place: format!("phone:{}", root.display()), dir: "Internal storage/p/", op, at: "p/", paste: "restore", wrong: Vec::new() }.all();
}

#[test]
fn an_original_in_doubt_is_never_deleted_on_a_server() {
    if own_folder("aside_back::tests::saves::an_original_in_doubt_is_never_deleted_on_a_server") {
        return;
    }
    let rt = runtime();
    let (server, world) = rt.block_on(crate::sftp::tests::fake::start(&[]));
    world.trash.store(true, std::sync::atomic::Ordering::SeqCst);
    let place = crate::sftp::tests::fake::address(&server, &world);
    Work { rt, place, dir: "up/", op: Store::Sftp(server), at: "up/", paste: "paste", wrong: Vec::new() }.all();
}
