//! A network drive changed under the folder open (C9-17 of the check of 9/12): `Z:\` open, and
//! meanwhile, outside EyeCanSee, `Z:` mapped to another share (`net use`). The place keeps the
//! share it opened (`source::on_letter` makes its root the share of that moment), titled `Z:\`,
//! and went on showing and changing the files of the share before until opened again, while the
//! watcher looked at the new one. The scan of the network (`network::watch`, every 2 s, which asks
//! Windows the share behind each letter without reading the drive) tells it: the same folder
//! opens again on the new share, or `Z:\` if it is not there (Piero, 16/12), as another place:
//! the windows of the share before close and what is remembered of it goes. Not while something is
//! going on there (the viewer, a window asking, a deletion, a copy, a move, a save, a reading of
//! the folder): it ends on the share before, then the folder opens again on the new one, as a
//! folder gone (`folder_gone`; Piero, 16/12: a copy, a move or a save started before never ends
//! in the new one).

use eframe::egui;

use crate::App;
use crate::network::Share;
use crate::opening::{Job, Opened};

/// What is followed of the drive of the place open (`App::drive_moved`).
#[derive(Default)]
pub(crate) struct Follow {
    /// The base of the place open on a drive letter ("Z:\") and the share the scan said behind it.
    record: Option<(String, String)>,
    /// The place opened again on the new share, on its way.
    step: Option<Step>,
}

/// The place open on the drive `base` that leads to another share now: its folder opened again
/// once nothing holds it (`Wait`), then the opening of the folder `dir` at `address` on its way
/// (`Opening`), at the drive's root (`root`) if the folder was not there. Another folder of the
/// drive open meanwhile is the one opened again; another place open, nothing is.
enum Step {
    Wait { base: String },
    Opening { base: String, dir: String, address: String, root: bool, job: Job },
}

/// A base on a drive letter, as `source::on_letter` gives it: "Z:\".
fn letter_base(base: &str) -> bool {
    matches!(base.as_bytes(), [l, b':', b'\\'] if l.is_ascii_alphabetic())
}

/// The share behind the drive `base` ("Z:\") in a scan of the network (`network::scan`): `None`
/// when the drive is not there or Windows does not say its share.
fn share_of<'a>(shares: &'a [Share], base: &str) -> Option<&'a str> {
    shares.iter().find(|s| s.path.eq_ignore_ascii_case(base)).and_then(|s| s.unc.as_deref())
}

/// The drives whose share is not the same in the scans `before` and `now`: another one, gone, or
/// come (`net use Z: /delete`, then a new `net use`, come as two scans): what is remembered of
/// their folders (`share_seen`) is of a share they may no longer lead to.
fn drives_changed(before: &[Share], now: &[Share]) -> Vec<String> {
    let differs = |s: &Share, other: &[Share]| s.unc.as_deref().is_some_and(|unc| !share_of(other, &s.path).is_some_and(|o| crate::network::same(unc, o)));
    let mut changed: Vec<String> = before.iter().filter(|s| letter_base(&s.path) && differs(s, now)).map(|s| s.path.clone()).collect();
    for s in now.iter().filter(|s| letter_base(&s.path) && differs(s, before)) {
        if !changed.contains(&s.path) {
            changed.push(s.path.clone());
        }
    }
    changed
}

/// What a new scan of the network (`now`, the one before `before`) says of the place open on
/// `base`: what to follow next, and whether its drive leads to another share now. The share
/// followed is the one of the scan before when the place is new (the list does not change between
/// two scans: it was so when the place opened). A drive gone, or whose share Windows does not
/// say, changes nothing: `net use Z: /delete` and then a new `net use` come as two scans.
pub(crate) fn follow(record: Option<(String, String)>, base: &str, before: &[Share], now: &[Share]) -> (Option<(String, String)>, bool) {
    if !letter_base(base) {
        return (None, false);
    }
    let followed = record.filter(|(b, _)| b == base).map(|(_, share)| share).or_else(|| share_of(before, base).map(String::from));
    match (followed, share_of(now, base)) {
        (Some(old), Some(new)) if !crate::network::same(&old, new) => (Some((base.to_string(), new.to_string())), true),
        (_, Some(new)) => (Some((base.to_string(), new.to_string())), false),
        (old, None) => (old.map(|share| (base.to_string(), share)), false),
    }
}

impl App {
    /// A new scan of the network (`on_network`, before the list kept changes): if the drive of
    /// the place open leads to another share now, its folder opens again (`poll_drive_moved`).
    /// What is remembered of the folders of every drive that changed goes, also of a drive not
    /// open now: entered again by its address, it was entered on the share before (`seen_place`).
    pub(crate) fn follow_drive(&mut self, shares: &[Share]) {
        for drive in drives_changed(&self.shares.network, shares) {
            log!("drive {drive:?} changed: what is remembered of its folders forgotten");
            self.forget_seen(&drive);
        }
        let (record, moved) = follow(self.drive_moved.record.take(), &self.base, &self.shares.network, shares);
        self.drive_moved.record = record;
        if moved {
            log!("drive {:?} leads to another share now: its folder {:?} opened again there", self.base, self.dir);
            let base = self.base.clone();
            self.forget_seen(&base);
            self.drive_moved.step = Some(Step::Wait { base });
        }
    }

    /// Every frame: the place whose drive leads to another share opened again there, once nothing
    /// holds it; at the drive's root if its folder is not there, the home folder if the share does
    /// not open.
    pub(crate) fn poll_drive_moved(&mut self, ctx: &egui::Context) {
        let Some(step) = self.drive_moved.step.take() else { return };
        let (Step::Wait { base } | Step::Opening { base, .. }) = &step;
        if *base != self.base {
            // Left with the listings of the share before, kept by `opened` (`keep_seen`).
            log!("drive changed: another place open, {base:?} not opened again; what is remembered of it forgotten");
            let base = base.clone();
            return self.forget_seen(&base);
        }
        if self.drive_held() {
            self.drive_moved.step = Some(step);
            return;
        }
        match step {
            Step::Wait { base } => {
                let (dir, address) = (self.dir.clone(), self.display(&self.dir));
                let job = self.drive_opening(&address, ctx);
                self.drive_moved.step = Some(Step::Opening { base, dir, address, root: false, job });
            }
            // Another folder of the drive open meanwhile: that one.
            Step::Opening { base, dir, .. } if dir != self.dir => {
                log!("drive changed: {:?} open now instead of {dir:?}", self.dir);
                self.drive_moved.step = Some(Step::Wait { base });
                ctx.request_repaint();
            }
            Step::Opening { base, dir, address, root, job } => match job.ready() {
                None => self.drive_moved.step = Some(Step::Opening { base, dir, address, root, job }),
                Some(Err((id, _))) if !root => {
                    let address = self.base.clone();
                    log!("drive changed: the folder is not on the new share ({id}), {address:?} opened");
                    let job = self.drive_opening(&address, ctx);
                    self.drive_moved.step = Some(Step::Opening { base, dir, address, root: true, job });
                }
                // Nor its root: staying, the listings of the share before were shown under the drive's
                // name, and copies and deletions went there (audit 30/12 N26.2). Not where home is.
                Some(Err((id, _))) if !crate::navigation::home_or("/").starts_with(&base) => {
                    log!("drive changed: the new share does not open ({id}), the home folder");
                    self.go_home_lost(ctx, &self.place_name());
                    // What is remembered of it goes once home is open.
                    self.drive_moved.step = Some(Step::Wait { base });
                    ctx.request_repaint();
                }
                Some(opened) => self.reopen_moved(ctx, &address, opened),
            },
        }
    }

    /// The opening of `address` on the new share, on a thread (`opening::start`); tests give it.
    fn drive_opening(&self, address: &str, ctx: &egui::Context) -> Job {
        #[cfg(test)]
        if let Some(opened) = tests::GIVEN.with(|g| g.borrow_mut().remove(address)) {
            return Job::done(opened);
        }
        crate::opening::start(address, self.rt.handle(), ctx)
    }

    /// The place open on another share (`poll_drive_moved`): as another place, though its base is
    /// the same "Z:\" (`opened` closes the windows of a place left only when the base changes):
    /// its windows close, and its listings and what is remembered of it go, so that nothing of the
    /// share before is shown or opened again for the new one. Failing, the error is said and the
    /// place stays, as any address that does not open.
    fn reopen_moved(&mut self, ctx: &egui::Context, address: &str, opened: Opened) {
        if opened.is_ok() {
            self.leave_source();
            self.listings.clear();
            let base = self.base.clone();
            self.forget_seen(&base);
        }
        self.opened(ctx, address, false, opened);
    }

    /// Whether the place open waits before it opens again on the new share: the viewer, the
    /// editor or Save as, a window asking, an opening, a deletion, a restore, a move, a copy, a
    /// save, an undo of files or a reading of a folder on their way (`folder_held`, as a folder
    /// gone).
    fn drive_held(&self) -> bool {
        let writing = self.transfer.is_some() || !self.saving.is_empty();
        self.viewing.is_some() || self.holds_outside() || self.folder_held() || writing || !self.listing_pending.is_empty()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::audit_family_1::{Harness, folder};
    use crate::source::{Source, Store};

    thread_local! {
        /// The openings of this thread's tests on a new share, by address (`drive_opening`).
        pub(super) static GIVEN: RefCell<HashMap<String, Opened>> = RefCell::new(HashMap::new());
    }

    /// A made-up scan of the network: each drive letter with the made-up share behind it.
    fn scan(drives: &[(&str, &str)]) -> Vec<Share> {
        drives.iter().map(|(path, unc)| Share { name: format!("{unc} ({path})"), path: path.to_string(), unc: Some(unc.to_string()) }).collect()
    }

    fn record(base: &str, share: &str) -> Option<(String, String)> {
        Some((base.to_string(), share.to_string()))
    }

    /// C9-17 (9/12): `Z:` mapped to another share while `Z:\` is open is seen at the next scan,
    /// also when the place was opened before any scan said its share, and when the drive was
    /// taken away first (`net use Z: /delete`, then `net use Z: \\nas-prova\other`).
    #[test]
    fn a_drive_mapped_to_another_share_is_seen() {
        let a = scan(&[("Z:\\", r"\\nas-prova\photos"), ("Y:\\", r"\\nas-prova\films")]);
        let b = scan(&[("Z:\\", r"\\nas-prova\other"), ("Y:\\", r"\\nas-prova\films")]);
        let gone = scan(&[("Y:\\", r"\\nas-prova\films")]);
        assert_eq!(follow(None, "Z:\\", &a, &b), (record("Z:\\", r"\\nas-prova\other"), true));
        assert_eq!(follow(record("Z:\\", r"\\nas-prova\photos"), "Z:\\", &a, &b), (record("Z:\\", r"\\nas-prova\other"), true));
        let (kept, moved) = follow(None, "Z:\\", &a, &gone);
        assert_eq!((kept.clone(), moved), (record("Z:\\", r"\\nas-prova\photos"), false));
        assert_eq!(follow(kept, "Z:\\", &gone, &b), (record("Z:\\", r"\\nas-prova\other"), true));
    }

    /// The same share written otherwise (capitals, "/" or a "\" at the end), another drive
    /// changed, a drive whose share Windows does not say, or a place not on a drive letter: no
    /// change. A share followed of a place left is not the one of the place open now.
    #[test]
    fn the_same_share_or_another_place_is_no_change() {
        let a = scan(&[("Z:\\", r"\\nas-prova\photos"), ("Y:\\", r"\\nas-prova\films")]);
        for same in [r"\\NAS-PROVA\Photos", r"\\nas-prova\photos\", "//nas-prova/photos"] {
            assert!(!follow(None, "Z:\\", &a, &scan(&[("Z:\\", same)])).1, "{same}");
        }
        assert!(!follow(None, "Z:\\", &a, &scan(&[("Z:\\", r"\\nas-prova\photos"), ("Y:\\", r"\\nas-prova\other")])).1);
        let unknown = vec![Share { name: "Z:".into(), path: "Z:\\".into(), unc: None }];
        assert_eq!(follow(None, "Z:\\", &a, &unknown), (record("Z:\\", r"\\nas-prova\photos"), false));
        let b = scan(&[("Z:\\", r"\\nas-prova\other")]);
        for base in ["C:\\", "/", r"\\nas-prova\photos\", "sftp://me@nas-prova/", "", "Z:\\foto\\"] {
            assert_eq!(follow(None, base, &a, &b), (None, false), "{base}");
        }
        assert_eq!(follow(record("Y:\\", r"\\nas-prova\films"), "Z:\\", &a, &a), (record("Z:\\", r"\\nas-prova\photos"), false));
    }

    /// The drives whose share changed, that are gone or that came: what is remembered of their
    /// folders goes.
    #[test]
    fn the_drives_changed_in_a_scan() {
        let a = scan(&[("Z:\\", r"\\nas-prova\photos"), ("Y:\\", r"\\nas-prova\films"), ("X:\\", r"\\nas-prova\music")]);
        let b = scan(&[("Z:\\", r"\\NAS-PROVA\Photos\"), ("Y:\\", r"\\nas-prova\other")]);
        assert_eq!(drives_changed(&a, &b), ["Y:\\", "X:\\"]);
        assert!(drives_changed(&a, &a).is_empty());
        assert_eq!(drives_changed(&[], &a), ["Z:\\", "Y:\\", "X:\\"], "drives come");
        let unknown = vec![Share { name: "Z:".into(), path: "Z:\\".into(), unc: None }];
        assert_eq!(drives_changed(&unknown, &b), ["Z:\\", "Y:\\"]);
        assert!(drives_changed(&a, &unknown).contains(&"Z:\\".to_string()));
    }

    /// The place `Z:\<dir>` as `source::on_letter` opens it on a network drive, its share here a
    /// folder of this run (`root`).
    fn on_drive(root: &Path, dir: &str) -> Opened {
        let op = opendal::Operator::new(opendal::services::Fs::default().root(&root.to_string_lossy())).unwrap();
        Ok(Source { op: Store::Dal(op), base: "Z:\\".into(), dir: dir.into(), start: None, home: false })
    }

    fn names(h: &Harness) -> Vec<String> {
        let listed = h.app.listings.get(&h.app.dir).and_then(|l| l.as_ref().ok());
        let mut names: Vec<String> = listed.map(|l| l.files.iter().map(|f| crate::source::name(&f.path).to_string()).collect()).unwrap_or_default();
        names.sort();
        names
    }

    /// `Z:` mapped to the share `to` (`unc`), whose folder `foto/` the window opens: the folder
    /// open shows it.
    fn remap(h: &mut Harness, unc: &str, to: &Path) {
        GIVEN.with(|g| g.borrow_mut().insert("Z:\\foto\\".into(), on_drive(to, "foto/")));
        h.app.on_network(scan(&[("Z:\\", unc)]));
    }

    /// C9-17 in the window, with made-up shares (two folders of this run) behind a made-up `Z:`:
    /// mapped to another share, the folder open shows the new share without opening it again;
    /// if that folder is not there, `Z:\`. A copy, a move and a save started before end on the
    /// share before, never on the new one, and the folder opens again only after them (Piero,
    /// 16/12). The user gone elsewhere meanwhile, nothing opens again.
    #[test]
    fn the_folder_of_a_drive_mapped_elsewhere_opens_on_the_new_share() {
        use crate::transfer::{Clip, Dest, Progress};
        if crate::audit_family_1::own_folder("drive_moved::tests::the_folder_of_a_drive_mapped_elsewhere_opens_on_the_new_share") {
            return;
        }
        let run = folder("drive-moved", &["c.png", "d.png", "e.png"]);
        let (one, two) = (run.join("one"), run.join("two"));
        for (share, file) in [(&one, "a.png"), (&two, "b.png")] {
            std::fs::create_dir_all(share.join("foto")).unwrap();
            std::fs::copy(run.join("c.png"), share.join("foto").join(file)).unwrap();
        }
        let (unc_one, unc_two) = (r"\\nas-prova\photos", r"\\nas-prova\other");
        let mut h = Harness::start(&format!("{}/", run.display()));
        h.until(|a| a.listing_pending.is_empty() && a.listings.contains_key(&a.dir), "listed");
        let ctx = h.ctx.clone();
        h.app.opened(&ctx, "Z:\\foto\\", false, on_drive(&one, "foto/"));
        h.until(|a| a.listing_pending.is_empty() && a.listings.contains_key("foto/"), "Z:\\foto\\ listed");
        assert_eq!(names(&h), ["a.png"]);
        h.app.on_network(scan(&[("Z:\\", unc_one)]));
        let here = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&run.to_string_lossy())).unwrap());
        // A copy, a move and a save into the folder open, each on its way when `Z:` changes.
        let steps = [("c.png", Some(false), unc_two, &one, &two, "b.png"), ("d.png", Some(true), unc_one, &two, &one, "a.png"), ("e.png", None, unc_two, &one, &two, "b.png")];
        for (file, cut, unc, before, after, shown) in steps {
            let loader = h.app.loader.as_ref().unwrap();
            match cut {
                Some(cut) => {
                    let clip = Clip { op: here.clone(), base: "/".into(), paths: vec![file.into()], cut, text: String::new() };
                    let to = Dest { op: loader.store(), base: "Z:\\".into(), dir: "foto/".into(), home: false };
                    let progress = Arc::new(Progress::default());
                    loader.paste(clip, to.clone(), HashMap::new(), progress.clone());
                    h.app.transfer = Some((progress, cut, to.base, to.dir));
                }
                None => {
                    // The end of a save takes it out of `saving` (`on_replaced`): here the test.
                    h.app.saving.begin(&h.app.base, format!("foto/{file}"));
                    loader.save(format!("foto/{file}"), Arc::new(std::fs::read(run.join(file)).unwrap()), Default::default());
                }
            }
            remap(&mut h, unc, after);
            h.until(|a| a.transfer.is_none() && before.join("foto").join(file).exists(), "the copy, the move or the save ended");
            if cut.is_none() {
                h.frame(vec![]);
                assert!(!names(&h).iter().any(|n| n == shown), "opened again on the new share before the save ended");
            }
            h.app.saving.clear();
            h.until(|a| a.listing_pending.is_empty() && matches!(a.listings.get("foto/"), Some(Ok(l)) if l.files.iter().any(|f| f.path.ends_with(shown))), "the new share shown");
            assert_eq!((h.app.base.as_str(), h.app.dir.as_str()), ("Z:\\", "foto/"));
            assert!(before.join("foto").join(file).exists() && !after.join("foto").join(file).exists(), "{file} not on the share before");
        }
        assert!(!run.join("d.png").exists(), "the move took its file away");
        // Mapped back, the folder not on that share: the drive's root.
        GIVEN.with(|g| g.borrow_mut().insert("Z:\\".into(), on_drive(&one, "")));
        GIVEN.with(|g| g.borrow_mut().insert("Z:\\foto\\".into(), Err((crate::source::ADDRESS_MISSING, "Z:\\foto\\".into()))));
        h.app.on_network(scan(&[("Z:\\", unc_one)]));
        h.until(|a| a.dir.is_empty() && a.listing_pending.is_empty() && a.listings.contains_key(""), "Z:\\ open");
        assert_eq!(h.app.error, None);
        // Another folder of the drive entered while it waits: that one opens on the new share.
        GIVEN.with(|g| g.borrow_mut().insert("Z:\\foto\\".into(), on_drive(&two, "foto/")));
        h.app.listing_pending.insert(String::new());
        h.app.on_network(scan(&[("Z:\\", unc_two)]));
        h.frame(vec![]);
        h.app.set_dir("foto/".into());
        h.app.listing_pending.remove("");
        h.until(|a| a.listing_pending.is_empty() && matches!(a.listings.get("foto/"), Some(Ok(l)) if l.files.iter().any(|f| f.path.ends_with("b.png"))), "the folder entered meanwhile, on the new share");
        assert_eq!((h.app.base.as_str(), h.app.dir.as_str(), h.app.drive_moved.step.is_none()), ("Z:\\", "foto/", true));
        let _ = std::fs::remove_dir_all(&run);
    }

    /// Audit 30/12 N26.2 (D489): `Z:` mapped to a share that does not open: the home folder, and the bar says why. The
    /// window stayed on the share before under the name `Z:\`, and copies and deletions went there.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_drive_mapped_to_a_share_that_does_not_open_leaves_it() {
        if crate::audit_family_1::own_folder("drive_moved::tests::a_drive_mapped_to_a_share_that_does_not_open_leaves_it") {
            return;
        }
        crate::devices::UNWATCHED.store(true, std::sync::atomic::Ordering::Relaxed);
        let run = folder("drive-moved-off", &["c.png"]);
        let one = run.join("one");
        std::fs::create_dir_all(one.join("foto")).unwrap();
        std::fs::copy(run.join("c.png"), one.join("foto/a.png")).unwrap();
        let mut h = Harness::start(&format!("{}/", run.display()));
        h.until(|a| a.listing_pending.is_empty() && a.listings.contains_key(&a.dir), "listed");
        let ctx = h.ctx.clone();
        h.app.opened(&ctx, "Z:\\foto\\", false, on_drive(&one, "foto/"));
        h.until(|a| a.listing_pending.is_empty() && a.listings.contains_key("foto/"), "Z:\\foto\\ listed");
        h.app.on_network(scan(&[("Z:\\", r"\\nas-prova\photos")]));
        for address in ["Z:\\foto\\", "Z:\\"] {
            GIVEN.with(|g| g.borrow_mut().insert(address.into(), Err((crate::source::NETWORK_UNREACHED, address.into()))));
        }
        h.app.on_network(scan(&[("Z:\\", r"\\nas-prova\other")]));
        h.until(|a| a.base != "Z:\\" && a.drive_moved.step.is_none(), "the share before left");
        h.until(crate::place_watch::tests::at_home, "the home folder");
        let said = h.app.i18n.t_plain("place-unreached-home", &[("place", r"\\nas-prova\other (Z:\)")]);
        assert_eq!(h.app.error, Some(said));
        assert!(h.app.seen_place("Z:\\foto\\").is_none(), "Z:\\foto\\ entered again on the share before");
        let _ = std::fs::remove_dir_all(&run);
    }

    /// C9-17: `Z:` mapped to another share while another place is open, or left before its folder
    /// opened again there: `Z:\foto\` typed again was entered on the share before, from what was
    /// remembered of it (`seen_place`).
    #[test]
    fn a_drive_mapped_elsewhere_is_not_entered_again_on_the_share_before() {
        if crate::audit_family_1::own_folder("drive_moved::tests::a_drive_mapped_elsewhere_is_not_entered_again_on_the_share_before") {
            return;
        }
        crate::watch::AS_NETWORK.set(true);
        let run = folder("drive-moved-seen", &["c.png"]);
        let one = run.join("one");
        std::fs::create_dir_all(one.join("foto")).unwrap();
        std::fs::copy(run.join("c.png"), one.join("foto/a.png")).unwrap();
        let mut h = Harness::start(&format!("{}/", run.display()));
        h.until(|a| a.listing_pending.is_empty() && a.listings.contains_key(&a.dir), "listed");
        // The base of this computer's folders: "/" on Linux, the disk's letter on Windows.
        let home = h.app.base.clone();
        let ctx = h.ctx.clone();
        let (photos, other) = (scan(&[("Z:\\", r"\\nas-prova\photos")]), scan(&[("Z:\\", r"\\nas-prova\other")]));
        // Left, then mapped elsewhere; mapped elsewhere while its folder waits to open again, then
        // left; taken away (`net use Z: /delete`), left, then mapped elsewhere.
        for case in ["left first", "left while waiting", "gone, left, mapped again"] {
            h.app.opened(&ctx, "Z:\\foto\\", false, on_drive(&one, "foto/"));
            h.until(|a| a.listing_pending.is_empty() && a.listings.contains_key("foto/"), "Z:\\foto\\ listed");
            h.app.on_network(photos.clone());
            match case {
                "left while waiting" => {
                    h.app.listing_pending.insert("foto/".into());
                    h.app.on_network(other.clone());
                }
                "gone, left, mapped again" => h.app.on_network(Vec::new()),
                _ => {}
            }
            h.app.open_source(&ctx, &format!("{}/", run.display()));
            assert_eq!(h.app.base, home, "the drive not left ({case})");
            assert!(h.app.seen_place("Z:\\foto\\").is_some(), "remembered when left ({case})");
            if case != "left while waiting" {
                h.app.on_network(other.clone());
            }
            h.frame(vec![]);
            assert!(h.app.seen_place("Z:\\foto\\").is_none(), "Z:\\foto\\ entered again on the share before ({case})");
            h.app.on_network(Vec::new());
        }
        let _ = std::fs::remove_dir_all(&run);
    }
}
