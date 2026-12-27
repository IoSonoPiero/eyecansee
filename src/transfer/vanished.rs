//! The items of a paste that went away before their copy began (D436.1, 27/12): deleted or moved by
//! another program after Ctrl+C or Ctrl+X. Each is left out, as a file that goes away during the copy
//! (`left_out`), and the paste goes on with the others; one of them stopped it before anything was copied.

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use super::left_out::{not_to_come, reached};
use super::{Error, Progress, Store, name, parent};
use crate::source::{NOT_FOUND, is_gone};

/// The items gone, each with why.
#[derive(Default)]
pub(super) struct Vanished {
    items: Vec<(String, Error)>,
    /// The names in the folder of the last one, read once for those after it.
    names: Option<(String, HashSet<String>)>,
}

impl Vanished {
    /// `r`, what `from` answered about its item `src` before the copy; `None` when that went away and
    /// the paste goes on without it. An error as ever for any other answer, with the folder of the item
    /// gone too, its disk or phone unplugged (`reached`), or its name still in the folder: an FTP server
    /// says "not there" for a refusal too.
    pub(super) async fn look<T>(&mut self, from: &Store, src: &str, r: Result<T, Error>) -> Result<Option<T>, Error> {
        let e = match r {
            Err(e) if is_gone(&e) => reached(from, src, e).await?,
            r => return r.map(Some),
        };
        let dir = parent(src);
        if self.names.as_ref().is_none_or(|(of, _)| *of != dir) {
            let Ok(names) = from.names(&dir).await else { return Err(e) };
            self.names = Some((dir, names));
        }
        if self.names.as_ref().is_some_and(|(_, names)| names.contains(name(src))) {
            return Err(e);
        }
        log!("paste: {src:?} left out, gone before its copy: {e:?}");
        self.items.push((src.to_string(), e));
        Ok(None)
    }

    /// The items gone told with the files not copied, and counted as those left out. With nothing else
    /// to paste (`alone`) the paste stops at the first one instead.
    pub(super) fn tell(self, alone: bool, p: &Progress) -> Result<(), Error> {
        if let Some((_, e)) = self.items.first().filter(|_| alone) {
            return Err(e.clone());
        }
        for (src, e) in self.items {
            let file = !src.ends_with('/');
            p.files_total.fetch_add(usize::from(file), Ordering::Relaxed);
            not_to_come(p, file, 0, p.done.load(Ordering::Relaxed));
            // A phone says only that its number for the file is an old one.
            let e = if e.0 == NOT_FOUND { e } else { (NOT_FOUND, src.clone()) };
            p.failed.lock().unwrap().push((src, e));
        }
        Ok(())
    }
}

/// Whether the file `src` of `from`, its folder holding `names`, went away.
pub(super) async fn went(from: &Store, src: &str, names: &HashSet<String>) -> bool {
    !names.contains(name(src)) && from.size(src).await.is_err_and(|e| is_gone(&e))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    use super::super::{Choice, Clip, run};
    use super::*;
    use crate::save_dialogs::plain;

    /// "from/" and "to/" in a folder of this computer, gone when dropped. Made-up names and contents.
    struct Pc(PathBuf);

    impl Pc {
        fn new(what: &str, files: &[&str]) -> Pc {
            let dir = std::env::temp_dir().join(format!("eyecansee-vanished-{what}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("from")).unwrap();
            std::fs::create_dir_all(dir.join("to")).unwrap();
            let pc = Pc(dir.canonicalize().unwrap());
            files.iter().for_each(|f| pc.put(f));
            pc
        }

        /// The file `path`, its content its own path.
        fn put(&self, path: &str) {
            std::fs::create_dir_all(self.0.join(path).parent().unwrap()).unwrap();
            std::fs::write(self.0.join(path), path).unwrap();
        }

        fn store(&self) -> Store {
            Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(self.0.to_str().unwrap())).unwrap())
        }

        /// Everything below `dir`, folders with "/": each file with its content.
        fn below(&self, dir: &str) -> Vec<(String, String)> {
            fn walk(top: &Path, dir: &Path, found: &mut Vec<(String, String)>) {
                for e in std::fs::read_dir(dir).unwrap().flatten() {
                    let rel = e.path().strip_prefix(top).unwrap().to_string_lossy().replace('\\', "/");
                    if e.path().is_dir() {
                        found.push((format!("{rel}/"), String::new()));
                        walk(top, &e.path(), found);
                    } else {
                        found.push((rel, std::fs::read_to_string(e.path()).unwrap()));
                    }
                }
            }
            let mut found = Vec::new();
            walk(&self.0.join(dir), &self.0.join(dir), &mut found);
            found.sort();
            found
        }

        fn names(&self, dir: &str) -> Vec<String> {
            self.below(dir).into_iter().map(|(n, _)| n).collect()
        }
    }

    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A copy, a move to another device (copied, then deleted) and one on the same (renamed).
    const WAYS: [(&str, bool, &str); 3] = [("copy", false, "test-to://"), ("move", true, "test-to://"), ("rename", true, "test-from://")];
    const FIVE: [&str; 5] = ["from/a.jpg", "from/b.jpg", "from/c.jpg", "from/d.jpg", "from/e.jpg"];

    type End = (Vec<String>, Result<(), Error>, Progress);

    /// `paths` pasted into "to/", with Replace for every name already there.
    fn paste(from: (&Store, &str), paths: &[&str], cut: bool, to: (&Store, &str, &str)) -> End {
        let paths: Vec<String> = paths.iter().map(|s| s.to_string()).collect();
        let choices: HashMap<String, Choice> = paths.iter().map(|s| (s.clone(), Choice::Replace)).collect();
        let clip = Clip { op: from.0.clone(), base: from.1.into(), paths, cut, text: String::new() };
        let p = Progress::default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (gone, r) = rt.block_on(run(&clip, to.0, to.1, to.2, &choices, &p));
        (gone, r, p)
    }

    fn here(pc: &Pc, paths: &[&str], (_, cut, base): (&str, bool, &str)) -> End {
        paste((&pc.store(), "test-from://"), paths, cut, (&pc.store(), base, "to/"))
    }

    fn left_out(p: &Progress) -> Vec<(String, &'static str)> {
        p.failed.lock().unwrap().iter().map(|(path, e)| (path.clone(), e.0)).collect()
    }

    /// The files gone by, and all of them; those left out; the items Undo knows of.
    fn counts(p: &Progress) -> [usize; 4] {
        [p.counted().0, p.files_total.load(Ordering::Relaxed), p.left_files.load(Ordering::Relaxed), p.did.lock().unwrap().len()]
    }

    /// One of five deleted by another program: the four others arrive, and the message names it with why.
    #[test]
    fn d436_one_of_five_gone_is_left_out() {
        for way in WAYS {
            let (what, cut, _) = way;
            // One with the name of the file gone was already there, and stays.
            let pc = Pc::new(&format!("one-{what}"), &[&FIVE[..], &["to/c.jpg"]].concat());
            std::fs::remove_file(pc.0.join(FIVE[2])).unwrap();
            let (gone, r, p) = here(&pc, &FIVE, way);
            assert_eq!((r.clone(), left_out(&p)), (Ok(()), vec![(FIVE[2].into(), NOT_FOUND)]), "{what}");
            let there = [("a.jpg", FIVE[0]), ("b.jpg", FIVE[1]), ("c.jpg", "to/c.jpg"), ("d.jpg", FIVE[3]), ("e.jpg", FIVE[4])];
            assert_eq!(pc.below("to"), there.map(|(n, c)| (n.to_string(), c.to_string())), "{what}");
            let four = [FIVE[0], FIVE[1], FIVE[3], FIVE[4]];
            assert_eq!(gone, if cut { four.to_vec() } else { Vec::new() }, "{what}");
            assert_eq!(pc.names("from").len(), if cut { 0 } else { 4 }, "{what}");
            assert_eq!(counts(&p), [5, 5, 1, 4], "{what}");
            let (title, first, list) = if cut { ("Partly moved", "4 files moved to /to/.", "1 file not moved") } else { ("Partly copied", "4 files copied to /to/.", "1 item not copied") };
            let told = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new("en"), cut, ["/to/"; 2], &r, &p).unwrap();
            assert_eq!((told.title.as_str(), told.warning), (title, true));
            assert!(plain(&told.text).starts_with(&format!("{first}\n\n{list}\n- c.jpg: no longer there")), "{what}: {}", plain(&told.text));
            // D437: it did not stay where it was; one not read for another reason did.
            assert!(!told.text.contains("stayed where"), "{what}: {}", plain(&told.text));
            p.failed.lock().unwrap().push((FIVE[3].into(), ("error-permission", "made up".into())));
            let told = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new("en"), cut, ["/to/"; 2], &r, &p).unwrap();
            assert!(told.text.contains("stayed where"), "{what}: {}", plain(&told.text));
        }
    }

    /// All of them gone, or the only one: the paste stops, as before, with no list.
    #[test]
    fn d436_all_gone_stops_the_paste() {
        for way in WAYS {
            for paths in [&FIVE[..], &FIVE[..1]] {
                let pc = Pc::new(&format!("all-{}-{}", way.0, paths.len()), &["from/other.jpg", "to/a.jpg"]);
                let (gone, r, p) = here(&pc, paths, way);
                let (id, detail) = r.unwrap_err();
                assert!(id == NOT_FOUND && detail.contains("a.jpg"), "{}: {id} {detail}", way.0);
                assert_eq!((gone, left_out(&p), counts(&p)), (Vec::new(), Vec::new(), [0; 4]), "{}", way.0);
                assert_eq!(pc.below("to"), [("a.jpg".to_string(), "to/a.jpg".to_string())], "{}", way.0);
            }
        }
    }

    /// The folder they were in gone, or its disk pulled out: the paste stops, as before.
    #[test]
    fn d436_the_folder_or_the_disk_gone_stops_the_paste() {
        for way in WAYS {
            let pc = Pc::new(&format!("folder-{}", way.0), &FIVE);
            std::fs::rename(pc.0.join("from"), pc.0.join("elsewhere")).unwrap();
            let (gone, r, p) = here(&pc, &FIVE, way);
            assert_eq!((r.map_err(|e| e.0), gone.len(), left_out(&p).len()), (Err(NOT_FOUND), 0, 0), "{}", way.0);
            assert_eq!((pc.names("to").len(), pc.names("elsewhere").len()), (0, 5), "{}", way.0);

            let pc = Pc::new(&format!("disk-{}", way.0), &FIVE);
            std::fs::remove_file(pc.0.join(FIVE[0])).unwrap();
            crate::stick::pretend::pull(&pc.0.join("from"));
            let (gone, r, p) = here(&pc, &FIVE, way);
            assert_eq!((r, gone.len(), left_out(&p).len()), (Err(("error-detail", crate::stick::GONE.into())), 0, 0), "{}", way.0);
            assert_eq!((pc.names("to").len(), pc.names("from.away").len()), (0, 4), "{}", way.0);
        }
    }

    /// A folder gone among other items: left out, and not made there empty; alone, the paste stops.
    #[test]
    fn d436_a_folder_gone_is_not_made_empty() {
        for way in WAYS {
            let pc = Pc::new(&format!("dir-{}", way.0), &["from/a.jpg", "from/trip/b.jpg"]);
            let (gone, r, p) = here(&pc, &["from/lost/", "from/a.jpg", "from/trip/"], way);
            assert_eq!((r, left_out(&p)), (Ok(()), vec![("from/lost/".into(), NOT_FOUND)]), "{}", way.0);
            assert_eq!(pc.names("to"), ["a.jpg", "trip/", "trip/b.jpg"], "{}", way.0);
            assert_eq!((gone.len(), pc.names("from").len(), p.left_files.load(Ordering::Relaxed)), if way.1 { (2, 0, 0) } else { (0, 3, 0) }, "{}", way.0);

            let (_, r, p) = here(&pc, &["from/lost/"], way);
            assert_eq!((r.map_err(|e| e.0), left_out(&p).len(), pc.names("to").len()), (Err(NOT_FOUND), 0, 3), "{}", way.0);
        }
    }

    /// The sidecar of a photo gone stays where it is; one it shared with a photo still there goes with that.
    #[test]
    fn d436_the_sidecars_of_a_photo_gone() {
        for way in WAYS {
            let pc = Pc::new(&format!("xmp-{}", way.0), &["from/a.jpg.xmp", "from/b.jpg", "from/b.jpg.xmp", "from/c.png", "from/c.xmp"]);
            let (gone, r, p) = here(&pc, &["from/a.jpg", "from/b.jpg", "from/c.jpg", "from/c.png"], way);
            assert_eq!((r, left_out(&p)), (Ok(()), vec![("from/a.jpg".into(), NOT_FOUND), ("from/c.jpg".into(), NOT_FOUND)]), "{}", way.0);
            assert_eq!(pc.names("to"), ["b.jpg", "b.jpg.xmp", "c.png", "c.xmp"], "{}", way.0);
            assert_eq!((gone.len(), pc.names("from")), if way.1 { (2, vec!["a.jpg.xmp".to_string()]) } else { (0, ["a.jpg.xmp", "b.jpg", "b.jpg.xmp", "c.png", "c.xmp"].map(String::from).to_vec()) }, "{}", way.0);
        }
    }

    /// On a phone, copied to this computer and moved inside it: the gallery deleted the second of three,
    /// before the folder was read or after it.
    #[test]
    fn d436_a_photo_gone_from_a_phone() {
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (inside, read) in [(false, false), (false, true), (true, false), (true, true)] {
            let what = format!("phone-{inside}-{read}");
            let photos = ["DCIM/a.jpg", "DCIM/b.jpg", "DCIM/c.jpg"];
            let phone = crate::mtp::unplugged::Plugged::new(&what, &photos.map(|f| (f, f.as_bytes().to_vec())));
            std::fs::create_dir_all(phone.file("Arrivo")).unwrap();
            if read {
                tokio::runtime::Runtime::new().unwrap().block_on(phone.store.list(&phone.path("DCIM/"))).unwrap();
            }
            std::fs::remove_file(phone.file(photos[1])).unwrap();
            let (pc, paths) = (Pc::new(&what, &[]), photos.map(|f| phone.path(f)));
            let (store, base, dir) = if inside { (phone.store.clone(), phone.base(), phone.path("Arrivo/")) } else { (pc.store(), "test-to://".into(), "to/".into()) };
            let (_, r, p) = paste((&phone.store, &phone.base()), &paths.each_ref().map(String::as_str), inside, (&store, &base, &dir));
            assert_eq!((r.clone(), left_out(&p)), (Ok(()), vec![(paths[1].clone(), NOT_FOUND)]), "{what}");
            let there = if inside { phone.names("Arrivo") } else { pc.names("to") };
            assert_eq!(there, ["a.jpg", "c.jpg"], "{what}");
            let told = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new("en"), inside, ["/to/"; 2], &r, &p).unwrap();
            assert!(plain(&told.text).ends_with("- b.jpg: no longer there"), "{what}: {}", plain(&told.text));
        }
    }

    /// On an FTP server: a move with Replace, whose first item, gone, cannot be put aside to be told from
    /// the file there (`originals::not_onto_itself`): that stays, and the other one moves.
    #[test]
    fn d436_a_photo_gone_from_an_ftp_server() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let server = Store::Ftp(crate::ftp::Server::shared(target));
        let (gone, r, p) = paste((&server, "ftp://test-d436/"), &["loop/b.jpg", "loop/a.jpg"], true, (&server, "ftp://test-d436/", "hush-to/"));
        assert_eq!((r, left_out(&p)), (Ok(()), vec![("loop/b.jpg".into(), NOT_FOUND)]));
        assert_eq!(gone, ["loop/a.jpg"]);
        assert!(!seen.deleted("hush-to", "b.jpg"), "the file there deleted");
        let mut there = seen.names("hush-to");
        there.sort();
        assert_eq!(there, ["a.jpg", "b.jpg"]);
    }
}
