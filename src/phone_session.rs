//! The session of the phone open (#40). On Windows a phone whose connection broke (its USB
//! interface disabled from the computer) stays in the list of devices, so nothing took the
//! session that broke away from the folder open (`Phone::forget` on unplugging, `on_devices`):
//! every reading said the phone was disconnected, also after F5, after opening the phone again
//! from the left panel, and after a "Try again" of a kept image that went well, until EyeCanSee
//! was started again. On Linux the same, if the phone is back before the list of devices (read
//! every 2 s) sees it gone.

use crate::App;
use crate::source::{self, Store};

/// Whether `new` is another session of the phone `open` holds.
fn other_session(open: &Store, new: &Store) -> bool {
    matches!((open, new), (Store::Mtp(a), Store::Mtp(b)) if !std::sync::Arc::ptr_eq(a, b))
}

impl Store {
    /// Of a phone, the session in use now with its serial (`Phone::shared`, as the grid opens it): the
    /// one held since a copy, a page or a print was begun is dead for ever once the phone was
    /// unplugged, also with the phone back (TELRIA, 26/12). Any other place, itself. Nothing is asked
    /// of the phone: one not back does not open at the first request.
    pub(crate) fn in_use(&self) -> Store {
        let Store::Mtp(held) = self else { return self.clone() };
        let phone = crate::mtp::Phone::shared(held.serial());
        if !std::sync::Arc::ptr_eq(held, &phone) {
            log!("phone {}: the session in use now, not the one held from before", phone.serial());
        }
        Store::Mtp(phone)
    }

    /// The error `e` of a work done with the session `in_use`, as it is said: a phone not back does not
    /// open, and is one unplugged (`mtp::stops`), as with the session of before; one that is there and
    /// does not open is not said to be tried again by itself, which only the grid does.
    pub(crate) async fn told(&self, e: source::Error) -> source::Error {
        let (id, detail) = crate::mtp::stops(&[self], &e).await.unwrap_or(e);
        (crate::fault::tried_once(id), detail)
    }

    /// The same of a save that keeps its image (`kept`), for its window too.
    pub(crate) async fn told_kept<T>(&self, r: Result<T, NotSent>) -> Result<T, NotSent> {
        match r {
            Err((e, kept)) => {
                let e = self.told(e).await;
                let kept = kept.map(|k| Box::new(crate::kept::Kept { error: e.clone(), ..*k }));
                Err((e, kept))
            }
            sent => sent,
        }
    }
}

/// Why a save was not sent, with the image kept on this computer.
type NotSent = (source::Error, Option<Box<crate::kept::Kept>>);

impl App {
    /// "Try again" sent a kept image through the phone opened anew (`kept::retried`): the folder
    /// open on that phone takes the new session and stays where it is (folder, viewer, selection);
    /// what the old one could not read is read again: the folder, its thumbnails and pictures, the
    /// folders whose reading failed.
    pub(crate) fn on_renewed(&mut self, base: String, store: Store) {
        let Some(loader) = &self.loader else { return };
        if base != self.base || !other_session(&loader.store(), &store) {
            return;
        }
        log!("phone: the open folder takes the session of Try again");
        self.loader = Some(loader.with_store(store));
        self.drop_images();
        self.listings.retain(|_, l| l.is_ok());
        self.relist(self.dir.clone());
    }

    /// A listing of the place open came (`on_listed`). The folder open, from a phone that said it
    /// was disconnected: `phone_broke`; `true` once it is read again, the listing dropped (as F5:
    /// the viewer stays).
    pub(crate) fn phone_listed(&mut self, dir: &str, r: &Result<source::Listing, source::Error>) -> bool {
        match r {
            // The phone answered the folder open: a break after this one is new.
            Ok(_) if dir == self.dir => self.phone_reread = None,
            Err((id, _)) if *id == crate::mtp::DISCONNECTED && dir == self.dir => return self.phone_broke(),
            _ => {}
        }
        false
    }

    /// The phone open lost for `place_watch` (Piero, 11/12: "disconnected" is no answer, but the
    /// home folder opens only once a new session failed too): first `phone_broke`; `false` once
    /// that was done (its reading again failed as well: that session is forgotten too, and the
    /// phone from the left panel opens a new one), or not a phone: the place is left.
    pub(crate) fn phone_lost(&mut self) -> bool {
        if self.phone_reread.as_deref() != Some(self.dir.as_str()) {
            return self.phone_broke();
        }
        if let Some(Store::Mtp(phone)) = self.loader.as_ref().map(|l| l.store()) {
            log!("phone {}: disconnected also with a new session", phone.serial());
            phone.forget_session();
        }
        false
    }

    /// The session of the phone open broke: forgotten, the place takes a new one (F5 and the phone
    /// from the left panel open it, `Phone::shared`), and the folder open is read again once with
    /// it as F5 reads it: `place_watch` sees it, and nothing of before is shown until the phone
    /// answers (F5's viewer stays, on the image it shows). Once that reading again failed too,
    /// nothing more: a listing does not say which session it came from (a late one of the session
    /// before must not drop the new one), `place_watch` does and leaves the place (`phone_lost`).
    /// `false` then, or for a place that is not a phone.
    fn phone_broke(&mut self) -> bool {
        let Some(loader) = &self.loader else { return false };
        let Store::Mtp(phone) = loader.store() else { return false };
        let dir = self.dir.clone();
        if self.phone_reread.as_deref() == Some(dir.as_str()) {
            return false;
        }
        phone.forget_session();
        let new = crate::mtp::Phone::shared(phone.serial());
        log!("phone {}: disconnected, the open folder read again with a new session", phone.serial());
        let new = Store::Mtp(new);
        if let Some(place) = new.place(&dir) {
            crate::place_watch::renewed(place);
        }
        self.loader = Some(loader.with_store(new));
        // A reading of the old session still on its way would hold the new one back.
        self.listing_pending.remove(&dir);
        self.refresh();
        self.phone_reread = Some(dir);
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::loader::{Loader, Msg};
    use crate::source::Store;

    /// The session in use of a phone never unplugged is the one held; once it was forgotten
    /// (`App::on_devices`), the one the grid gets. A place that is no phone is itself.
    #[test]
    fn the_session_in_use_is_the_one_of_the_grid() {
        use crate::mtp::Phone;
        use std::sync::Arc;
        // A made-up serial: no phone is asked anything.
        let serial = "TESTPHONE0048";
        let is = |store: &Store, phone: &Arc<Phone>| matches!(store, Store::Mtp(p) if Arc::ptr_eq(p, phone));
        let held = Phone::shared(serial);
        let store = Store::Mtp(held.clone());
        assert!(is(&store.in_use(), &held), "another session of a phone never unplugged");
        Phone::forget(serial);
        let now = store.in_use();
        assert!(!is(&now, &held) && is(&now, &Phone::shared(serial)), "not the session of the grid");

        let rt = tokio::runtime::Runtime::new().unwrap();
        let here = Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        rt.block_on(crate::replace::write_whole(&here, "made-up.txt", b"made up".to_vec())).unwrap();
        assert_eq!(rt.block_on(here.in_use().read("made-up.txt")).unwrap(), b"made up");
    }

    /// #40, in the app (no screen): on Windows a phone whose connection broke stays in the list of
    /// devices, and the open folder kept the session that broke after a "Try again" that went well:
    /// it said the phone was disconnected until EyeCanSee was started again. The new session takes
    /// the place of the old one in the open folder, which stays where it was (folder, viewer,
    /// selection), its errors gone; for another place open, or the same session, nothing changes.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_open_folder_of_the_phone_takes_its_new_session() {
        if own_folder("phone_session::tests::the_open_folder_of_the_phone_takes_its_new_session") {
            return;
        }
        let mut h = Harness::new(&folder("phone-renewed", &["a.png", "b.png"]));
        let (serial, base) = ("TESTPHONE0040", "mtp://TESTPHONE0040/");
        let old = crate::mtp::Phone::shared(serial);
        h.app.base = base.into();
        h.app.loader = Some(Loader::new(h.app.rt.handle().clone(), Store::Mtp(old.clone()), base.into(), h.app.tx.clone(), h.ctx.clone()));
        h.app.listings.insert("DCIM/".into(), Err("The phone was disconnected.".into()));
        let dir = h.app.dir.clone();
        (h.app.viewing, h.app.selected) = (Some(1), 1);
        let held = |h: &Harness| match h.app.loader.as_ref().map(|l| l.store()) {
            Some(Store::Mtp(p)) => p,
            _ => panic!("no phone open"),
        };
        crate::mtp::Phone::forget(serial);
        let new = crate::mtp::Phone::shared(serial);
        h.app.tx.send(Msg::Renewed("mtp://OTHERPHONE/".into(), Store::Mtp(new.clone()))).unwrap();
        h.app.tx.send(Msg::Renewed(base.into(), Store::Mtp(old.clone()))).unwrap();
        h.frame(Vec::new());
        assert!(std::sync::Arc::ptr_eq(&held(&h), &old), "the session of another phone taken");
        assert!(h.app.listings.contains_key("DCIM/"), "the folders read again for nothing");
        h.app.tx.send(Msg::Renewed(base.into(), Store::Mtp(new.clone()))).unwrap();
        h.frame(Vec::new());
        assert!(std::sync::Arc::ptr_eq(&held(&h), &new), "the open folder kept the session that broke");
        assert!(!h.app.listings.contains_key("DCIM/"), "the folder that said the phone was disconnected still says it");
        assert_eq!((h.app.dir.as_str(), h.app.viewing, h.app.selected), (dir.as_str(), Some(1), 1), "the folder, the viewer or the selection left");
    }

    /// #40 without "Try again": a reading of the phone open said it was disconnected while the
    /// phone stayed in the list of devices. Every reading after it, F5 too, went to the session
    /// that broke. The open folder takes a new session and is read again once with it, as any
    /// reading: a phone that does not answer shows nothing of before meanwhile (Piero, 10/12
    /// evening: a place is seen only if it answers now). A reading again that fails as well is not
    /// repeated, nor is the session changed again: `place_watch` decides (the next test).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_phone_that_broke_is_read_again_once_with_a_new_session() {
        use crate::place_watch::{Held, hold};
        if own_folder("phone_session::tests::a_phone_that_broke_is_read_again_once_with_a_new_session") {
            return;
        }
        let mut h = Harness::new(&folder("phone-broke", &["a.png", "b.png"]));
        let (serial, base) = ("TESTPHONE0041", "mtp://TESTPHONE0041/");
        let old = crate::mtp::Phone::shared(serial);
        h.app.base = base.into();
        h.app.loader = Some(Loader::new(h.app.rt.handle().clone(), Store::Mtp(old.clone()), base.into(), h.app.tx.clone(), h.ctx.clone()));
        let dir = h.app.dir.clone();
        assert!(!h.app.files().is_empty());
        // The next session, made here to hold it silent: the phone does not answer it.
        crate::mtp::Phone::forget(serial);
        let next = crate::mtp::Phone::shared(serial);
        let place = format!("phone {:p}", std::sync::Arc::as_ptr(&next));
        let _silent = hold(std::path::Path::new(&place), Held::Silent);
        let broke = || Msg::Listed(base.into(), dir.clone(), Err(("error-phone-disconnected", "HRESULT 0x802a0002".into())));
        h.app.tx.send(broke()).unwrap();
        h.frame(Vec::new());
        let held = |h: &Harness| match h.app.loader.as_ref().map(|l| l.store()) {
            Some(Store::Mtp(p)) => p,
            _ => panic!("no phone open"),
        };
        assert!(std::sync::Arc::ptr_eq(&held(&h), &next), "the open folder kept the session that broke");
        assert!(h.app.listing_pending.contains(&dir), "the folder not read again with the new session");
        for _ in 0..20 {
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(50));
            assert!(h.app.files().is_empty(), "the files of before shown while the phone does not answer");
        }
        // The reading again said the same: no other reading by itself, no other session.
        h.app.tx.send(broke()).unwrap();
        h.frame(Vec::new());
        assert!(std::sync::Arc::ptr_eq(&held(&h), &next), "the session changed again");
        assert!(!h.app.listing_pending.contains(&dir), "read again by itself once more");
    }

    /// The phone `serial` open in a harness, and the next session made here (`Phone::shared` hands
    /// it to the window): the harness, the address of the phone, the folder, the new session, and
    /// the places (`place_watch`) of the session open and of the new one, to hold.
    fn broken_phone(name: &str, serial: &str) -> (Harness, String, String, std::sync::Arc<crate::mtp::Phone>, [String; 2]) {
        let mut h = Harness::new(&folder(name, &["a.png", "b.png"]));
        let base = format!("mtp://{serial}/");
        let place = |p: &std::sync::Arc<crate::mtp::Phone>| format!("phone {:p}", std::sync::Arc::as_ptr(p));
        let old = crate::mtp::Phone::shared(serial);
        crate::mtp::Phone::forget(serial);
        let new = crate::mtp::Phone::shared(serial);
        let places = [place(&old), place(&new)];
        h.app.base = base.clone();
        h.app.loader = Some(Loader::new(h.app.rt.handle().clone(), Store::Mtp(old), base.clone(), h.app.tx.clone(), h.ctx.clone()));
        let dir = h.app.dir.clone();
        (h, base, dir, new, places)
    }

    /// #40 (Piero, 11/12): "disconnected" counts as no answer for `place_watch`, but the home
    /// folder opens only once the reading again with a new session fails as well: then with the
    /// message of the rule of 10/12. Here the session breaks with nothing asked (found by the
    /// check of the folder shown), and the new one says "disconnected" too.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_phone_disconnected_also_with_a_new_session_goes_home() {
        use crate::place_watch::tests::{at_home, said_unreached};
        if own_folder("phone_session::tests::a_phone_disconnected_also_with_a_new_session_goes_home") {
            return;
        }
        use crate::place_watch::{Held, hold};
        let (mut h, base, _, new, [old, next]) = broken_phone("phone-gone", "TESTPHONE0042");
        // Any reading of either session says "disconnected", as Windows says it at every call on a
        // session that broke.
        let (_old, _next) = (hold(std::path::Path::new(&old), Held::Disconnected), hold(std::path::Path::new(&next), Held::Disconnected));
        h.until(|a| matches!(a.loader.as_ref().map(|l| l.store()), Some(Store::Mtp(p)) if std::sync::Arc::ptr_eq(&p, &new)) || a.base != base, "a new session, or the place left");
        assert_eq!(h.app.base, base, "left for the home folder before trying a new session");
        h.until(at_home, "back home");
        assert!(said_unreached(&h.app), "not said: {:?} {:?}", h.app.status.status_note, h.app.error);
        // The new session failed too: forgotten, the phone from the left panel opens it anew.
        assert!(!std::sync::Arc::ptr_eq(&crate::mtp::Phone::shared("TESTPHONE0042"), &new), "the session that failed handed out again");
    }

    /// #40: the session breaks with nothing asked, the phone answers the new one: the folder comes
    /// back, read with it, and the home folder does not open.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_phone_that_answers_a_new_session_comes_back() {
        if own_folder("phone_session::tests::a_phone_that_answers_a_new_session_comes_back") {
            return;
        }
        use crate::place_watch::{Held, hold};
        let (mut h, base, dir, new, [old, next]) = broken_phone("phone-back", "TESTPHONE0043");
        // The new session's reading waits: the test gives its answer.
        let (_old, _next) = (hold(std::path::Path::new(&old), Held::Disconnected), hold(std::path::Path::new(&next), Held::Silent));
        let listing = match h.app.listings.get(&dir) {
            Some(Ok(l)) => l.clone(),
            _ => panic!("the folder not listed"),
        };
        h.until(|a| a.listing_pending.contains(&dir) && matches!(a.loader.as_ref().map(|l| l.store()), Some(Store::Mtp(p)) if std::sync::Arc::ptr_eq(&p, &new)) || a.base != base, "the folder read again with a new session");
        assert_eq!(h.app.base, base, "left for the home folder before trying a new session");
        h.frame(Vec::new());
        assert!(h.app.files().is_empty(), "the files of before shown while the new session is not answered");
        // A late reading of the old session, said "disconnected": it tells nothing of the new one,
        // which stays in use.
        h.app.tx.send(Msg::Listed(base.clone(), dir.clone(), Err((crate::mtp::DISCONNECTED, "HRESULT 0x802a0002".into())))).unwrap();
        h.frame(Vec::new());
        assert!(std::sync::Arc::ptr_eq(&crate::mtp::Phone::shared("TESTPHONE0043"), &new), "the new session forgotten for a reading of the old one");
        // The phone answers the reading again.
        h.app.tx.send(Msg::Listed(base.clone(), dir.clone(), Ok(listing))).unwrap();
        h.frame(Vec::new());
        assert_eq!((h.app.base.as_str(), h.app.files().len()), (base.as_str(), 2), "the folder not back");
        assert!(h.app.error.is_none(), "{:?}", h.app.error);
    }

    /// #40 (Piero, 11/12): the folder is read again with the new session as F5 reads it, also
    /// with the viewer open: the viewer stays on its image, with its turn not saved, while the
    /// phone is asked.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_viewer_stays_while_the_phone_is_read_again() {
        use crate::place_watch::{Held, hold};
        if own_folder("phone_session::tests::the_viewer_stays_while_the_phone_is_read_again") {
            return;
        }
        let (mut h, base, dir, new, [_, next]) = broken_phone("phone-viewer", "TESTPHONE0045");
        let _next = hold(std::path::Path::new(&next), Held::Silent);
        (h.app.viewing, h.app.selected) = (Some(1), 1);
        h.app.turn = h.app.turn.then(crate::transform::Op::Cw);
        let turn = h.app.turn;
        h.app.tx.send(Msg::Listed(base, dir.clone(), Err((crate::mtp::DISCONNECTED, "HRESULT 0x802a0002".into())))).unwrap();
        h.frame(Vec::new());
        assert!(matches!(h.app.loader.as_ref().map(|l| l.store()), Some(Store::Mtp(p)) if std::sync::Arc::ptr_eq(&p, &new)), "the open folder kept the session that broke");
        assert!(h.app.listing_pending.contains(&dir), "the folder not read again with the new session");
        assert_eq!((h.app.viewing, h.app.turn), (Some(1), turn), "the viewer closed, or its turn lost");
    }

    /// #40 (Piero, 11/12): the viewer open, the phone says "disconnected" also to the new
    /// session: back to the home folder with the message of the rule of 10/12, the viewer closed,
    /// nothing of the phone's folder left on screen.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_viewer_closes_when_the_new_session_fails_too() {
        use crate::place_watch::tests::{at_home, said_unreached};
        use crate::place_watch::{Held, hold};
        if own_folder("phone_session::tests::the_viewer_closes_when_the_new_session_fails_too") {
            return;
        }
        let (mut h, _, dir, _new, [old, next]) = broken_phone("phone-viewer-gone", "TESTPHONE0046");
        let (_old, _next) = (hold(std::path::Path::new(&old), Held::Disconnected), hold(std::path::Path::new(&next), Held::Disconnected));
        (h.app.viewing, h.app.selected) = (Some(1), 1);
        h.until(at_home, "back home");
        assert!(said_unreached(&h.app), "not said: {:?} {:?}", h.app.status.status_note, h.app.error);
        assert_eq!(h.app.viewing, None, "the viewer still open");
        assert!(!h.app.listings.contains_key(&dir) && !h.app.files().iter().any(|f| f.path.starts_with(&dir)), "the phone's folder still held");
    }

    /// #40 (Piero, 11/12): the new session finds no phone (WPD with the phone's interface off, or
    /// the phone switched off): "no device" counts as no answer once the session was changed, so
    /// the home folder opens with the message of the rule of 10/12 and the viewer closes; the
    /// reading again every 2 s ("the device was not found") no longer keeps the folder.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_new_session_that_finds_no_phone_goes_home() {
        use crate::place_watch::tests::{at_home, said_unreached};
        use crate::place_watch::{GIVE_UP, Held, hold};
        if own_folder("phone_session::tests::a_new_session_that_finds_no_phone_goes_home") {
            return;
        }
        // The new session is not held: its phone (a serial no device has) is not found.
        let (mut h, _, dir, _new, [old, _]) = broken_phone("phone-none", "TESTPHONE0047");
        let _old = hold(std::path::Path::new(&old), Held::Disconnected);
        (h.app.viewing, h.app.selected) = (Some(1), 1);
        h.until_within(GIVE_UP.as_secs() + 5, at_home, "back home");
        assert!(said_unreached(&h.app), "not said: {:?} {:?}", h.app.status.status_note, h.app.error);
        assert_eq!(h.app.viewing, None, "the viewer still open");
        assert!(!h.app.listings.contains_key(&dir), "the phone's folder still held");
    }
}
