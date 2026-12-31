//! An upload to a phone that failed (`Phone::upload`): what it leaves on the phone, and the
//! error said for it. Android refuses a file onto a name its folder has, before any byte
//! (`SendObjectInfo` answered GeneralError [from its sources; seen on a Redmi Note 9 Pro, P2 of
//! 7/12]): a name taken on the phone after the paste read the folder, which the phone told
//! nothing of. Said "already exists", as when the paste finds it (`Phone::still_free`), not the
//! phone's "device error: GeneralError" (212C). And a name the phone does not take, asked before
//! the file is sent (`Phone::takes_name`), or is never given (`ends_badly`, `Phone::named`).

use mtp_rs::mtp::{NewObjectInfo, ObjectHandle, Storage, UploadPacing};

use super::{Phone, UNEXPLAINED, cache, error, gone};
use crate::source::{self, Error, NOT_FOUND};

/// The phone does not take the name of a file (`Phone::takes_name`): said with the name; a paste
/// leaves that file out and goes on with the others (`transfer::name_refused`).
pub(crate) const NAME_REFUSED: &str = "error-phone-name-refused";

/// Whether the phone refused an upload that failed with `e` for a reason it does not name (mtp-rs
/// gives a response code it has no meaning for as `Other`): it may be the name. Not a timeout, a
/// phone gone or busy, a full storage: only here is the folder read again.
fn refused_unnamed(e: &mtp_rs::Error) -> bool {
    matches!(e, mtp_rs::Error::Other { .. }) && !gone(e)
}

/// Whether `name` ends with a dot or a blank: a name no item of a phone is given (D322, 24/12).
/// A memory card drops them and writes the item as the name without them, over the item of that
/// name if there is one (`Phone::named`); alone, the phone then lists the file under either name,
/// by turns, and takes no new file of that name until its file transfer is started again.
pub(crate) fn ends_badly(name: &str) -> bool {
    name.ends_with(['.', ' '])
}

/// Whether `name`, typed for an item of the folder `dir` of `store` (Rename, New folder), is one a phone
/// is never given (`ends_badly`): "not a valid name" there, on each of its storages.
pub(crate) fn typed_badly(store: &crate::source::Store, dir: &str, name: &str) -> bool {
    ends_badly(name) && on_a_phone(store, dir)
}

/// Whether the folder `dir` of `store` is a phone's: opened as one, or through the file manager (gvfs), which
/// writes to the same memory card (audit 30/12 T30.1).
pub(crate) fn on_a_phone(store: &crate::source::Store, dir: &str) -> bool {
    matches!(store, crate::source::Store::Mtp(_)) || store.local_file(dir).is_some_and(|dir| crate::devices::gvfs_device(&dir.to_string_lossy()))
}

/// Whether `name` is a hidden name this program gives an item for a moment (a save's new file and
/// its original, a step of a rename): never one typed, nor a hidden file of someone else.
fn ours(name: &str) -> bool {
    name.starts_with('.') && name.to_ascii_lowercase().contains(".eyecansee-")
}

impl Phone {
    /// Whether an item may be named `to`. A name that ends with a dot or a blank (`ends_badly`)
    /// is refused (`NAME_REFUSED`), nothing asked of the phone: for a new file or folder, and for
    /// an item renamed, moved or copied inside the phone (`from`) whose own name does not end so.
    /// Android looks for the new name in its own list of the folder, finds none, and its memory
    /// card writes the item over the one named without them: a file renamed "photo.jpg." took the
    /// place of "photo.jpg", and so one moved or copied inside the phone, from its own storage
    /// too; a folder renamed so took the place of an empty one; a new folder was refused and
    /// listed all the same, and a file then copied into it was written over the one in the folder
    /// there (Redmi Note 9 Pro, Android 12, FAT32 card, 24/12; with a blank the card refused each;
    /// its own storage keeps both names). On every storage: a phone does not tell which of them
    /// drops the dots.
    /// An item under a hidden name of ours (`ours`) takes back the name its item had (a save,
    /// `Store::recover`), next to the one without the dot too: refused, the item would stay
    /// hidden. An item that has such a name already (a phone's own storage holds them) keeps it
    /// where a name is derived from its own (to the trash and back, a folder put aside to be
    /// deleted), but never onto the name without the dots and blanks, capitals aside: "already
    /// exists", naming the item there.
    pub(super) async fn named(&self, to: &str, from: Option<&str>) -> Result<(), Error> {
        let own = source::name(to);
        let from = from.map(source::name);
        if !ends_badly(own) || from.is_some_and(ours) {
            return Ok(());
        }
        let plain = own.trim_end_matches(['.', ' ']);
        if !from.is_some_and(ends_badly) || plain.is_empty() {
            return Err((NAME_REFUSED, own.to_string()));
        }
        match self.still_free(&format!("{}{plain}", source::parent(to))).await {
            // The folder a move is about to make.
            Err((NOT_FOUND, _)) => Ok(()),
            free => free,
        }
    }

    /// The object `h`, at `path`, given the name `new_name`. Refused for no reason the phone names
    /// ("device error: HRESULT 0x80004005" for "what?.jpg", Redmi Note 9 Pro on Windows, 26/12), it
    /// is the name when it is one a phone may refuse (`part::may_be_refused`), said as for a new
    /// file or folder (`takes_name`), unless the phone, asked for its free space, is gone.
    pub(super) async fn give_name(&self, (storage, h): (&Storage, ObjectHandle), path: &str, new_name: &str) -> Result<(), Error> {
        let Err(cause) = self.queued("rename", path, storage.rename(h, new_name)).await else { return Ok(()) };
        if !refused_unnamed(&cause) || !super::part::may_be_refused(new_name) {
            return Err(error(cause));
        }
        log!("phone {}: {path:?} not renamed {new_name:?} ({cause})", self.serial);
        self.free_space(path).await?;
        Err((NAME_REFUSED, new_name.to_string()))
    }

    /// The error of the upload of `path` that failed with `cause`: a half-written object it
    /// left on the phone (`partial`) goes first. Refused for no named reason (`refused_unnamed`): its
    /// folder read again, and a name there like it, capitals and small letters alike, is "already
    /// exists", or that object, which did not go: the paste stops. With nothing there the phone
    /// did not make the file (`unexplained`), and a paste goes on without it.
    pub(super) async fn not_uploaded(&self, storage: &Storage, path: &str, cause: mtp_rs::Error, partial: Option<ObjectHandle>) -> Error {
        if let Some(h) = partial {
            let _ = self.queued("delete", path, storage.delete(h)).await;
        }
        if !refused_unnamed(&cause) {
            log!("phone {}: upload of {path:?} failed ({cause}), half-written object: {partial:?}", self.serial);
            return error(cause);
        }
        let dir = source::parent(path);
        let listed = self.names(&dir).await;
        let taken = listed.is_ok() && cache::same_name(&self.handles.lock().unwrap(), &dir, source::name(path));
        log!("phone {}: upload of {path:?} refused ({cause}), its folder read again: {}", self.serial, listed.map_or_else(|l| format!("ERROR {l:?}"), |_| format!("name taken {taken}")));
        match (taken, partial) {
            (true, None) => ("error-exists", source::name(path).to_string()),
            (true, Some(_)) => error(cause),
            (false, _) => self.unexplained(path, error(cause)).await,
        }
    }

    /// Asks the phone whether it takes the name of `path`, one it may refuse
    /// (`part::may_be_refused`), before any byte of the file is sent: with an empty file of that
    /// name, deleted at once. Android says yes to the description of a file whatever its name and
    /// opens it only as its bytes come: a name it cannot write is refused then, the bytes unread,
    /// which it goes on to read as commands ("Malformed MTP request packet"), and its file transfer
    /// answers nothing more until switched off and on. Seen on a Redmi Note 9 Pro (Android 12,
    /// 24/12), on its own storage and on its FAT32 card alike, with a file of 48 MiB named with
    /// more than 255 bytes, or with one of `"*:<>?\|`; a file of a few bytes is refused cleanly,
    /// and so is an empty one, which has no bytes to misread: `NAME_REFUSED`, nothing left there.
    /// An empty file taken and not seen to go (the phone unplugged right then) is written down
    /// and removed when the phone is seen again (`asked_left`).
    /// A dot or a blank at the end, which a card drops, writing the file over the one named
    /// without them (seen there), is not asked: refused (`named`).
    pub(super) async fn takes_name(&self, (storage, parent): (&Storage, Option<ObjectHandle>), path: &str) -> Result<(), Error> {
        let own = source::name(path);
        self.named(path, None).await?;
        let asked = match self.start_paced(storage, parent, NewObjectInfo::file(own, 0), path, UploadPacing::HeldOpen).await {
            Ok(empty) => self.feed(empty, path, futures_util::stream::empty()).await,
            Err(e) => Err(e),
        };
        let (cause, partial) = match asked {
            Ok(h) => {
                // In the tests: what happens meanwhile (the phone unplugged).
                #[cfg(test)]
                super::part::answered(path).await;
                let gone = self.queued("delete", path, storage.delete(h)).await.map_err(error);
                // Taken and not seen to go: it would keep the name (`Left::asked`).
                if gone.is_err() {
                    self.asked_left(path);
                }
                return gone;
            }
            Err(e) => e,
        };
        // Refused for no named reason: the name, unless the folder has it (`not_uploaded`); of a
        // good name, it is the place that is refused: "not made", as by the phone.
        let why = if super::part::may_be_refused(own) { NAME_REFUSED } else { UNEXPLAINED };
        let unnamed = matches!(cause, mtp_rs::Error::Other { .. });
        match self.not_uploaded(storage, path, cause, partial).await {
            ("error-detail" | UNEXPLAINED, _) if unnamed => Err((why, own.to_string())),
            e => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// D322: the names no item of a phone is given, on every storage; the others are the phone's
    /// to take or refuse.
    #[test]
    fn d322_names_that_end_with_a_dot_or_a_blank() {
        for bad in ["photo.jpg.", "photo.jpg..", "photo.jpg ", "photo.jpg. .", "album.", "album ", "...", " "] {
            assert!(ends_badly(bad), "{bad:?}");
        }
        for good in ["photo.jpg", "a.b.jpg", ".hidden", "album", "a b", " in front", "what?"] {
            assert!(!ends_badly(good), "{good:?}");
        }
        // Made-up names: those of a save and of a rename in two steps, and three of someone else.
        assert!(ours(".photo.jpg..eyecansee-new") && ours(".eyecansee-rename-1-2") && ours(".EyeCanSee-part-1-2-3-4"));
        assert!(!ours(".hidden") && !ours("photo.eyecansee-new") && !ours(".nomedia"));
    }

    /// D323 (24/12): the words of a name a phone does not take, in both languages: why, what to
    /// do, and that nothing was written on the phone (it said "nothing was copied", also of a new
    /// folder and of a save).
    #[test]
    fn d323_the_words_of_a_name_refused() {
        let (en, it) = (crate::i18n::I18n::new("en"), crate::i18n::I18n::new("it"));
        assert_eq!(
            en.error(NAME_REFUSED, "photo.jpg."),
            "The phone does not accept the name \"photo.jpg.\": it is too long, it ends with a dot or a space, or it has a character a phone cannot write, such as ? or :.\nChange the name and try again; nothing was written to the phone."
        );
        assert_eq!(
            it.error(NAME_REFUSED, "foto.jpg."),
            "Il telefono non accetta il nome \"foto.jpg.\": è troppo lungo, finisce con un punto o uno spazio, oppure ha un carattere che un telefono non può scrivere, come ? o :.\nCambia il nome e riprova; sul telefono non è stato scritto niente."
        );
        assert_eq!(
            en.error("error-name-too-long", "255"),
            "The name is too long for the phone: 255 characters, while a phone takes at most 254 (an emoji counts as two).\nShorten it and try again; nothing was written to the phone."
        );
        assert_eq!(
            it.error("error-name-too-long", "255"),
            "Il nome è troppo lungo per il telefono: 255 caratteri, mentre un telefono ne accetta al massimo 254 (un'emoji conta per due).\nAccorcialo e riprova; sul telefono non è stato scritto niente."
        );
    }

    /// 212C: only a refusal for no named reason reads the folder again.
    #[test]
    fn i212c_which_refusals_read_the_folder_again() {
        let other = || mtp_rs::Error::Other { detail: "GeneralError".into() };
        assert!(refused_unnamed(&other()));
        for named in [mtp_rs::Error::Timeout, mtp_rs::Error::Disconnected, mtp_rs::Error::Busy, mtp_rs::Error::StorageFull, mtp_rs::Error::NoAnswerAfterData] {
            assert!(!refused_unnamed(&named), "{named}");
        }
        // Unplugged, in the words of Windows (26/12).
        assert!(!refused_unnamed(&mtp_rs::Error::Other { detail: "HRESULT 0x800701b1: made up".into() }));
    }

    /// Rename with a name the phone does not take (26/12) said "device error: HRESULT 0x80004005"
    /// on the bar: it is said as for a new file or folder, for a file, a folder, and a copy or a
    /// move inside the phone that gives a new name, and everything stays as it was. A good name
    /// refused keeps the phone's error; with the phone unplugged it is not the name. The virtual
    /// phone answers GeneralError to each: to a name this computer's disk does not hold, and to one
    /// with ".." in it.
    #[test]
    fn a_rename_the_phone_refuses_says_the_name() {
        use std::sync::atomic::AtomicBool;
        let _one = super::super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-rename-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["DCIM/album", "DCIM/other"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("DCIM/a.jpg"), "made up for the tests").unwrap();
        let (location, op) = crate::mtp::tests::virtual_phone(&root, "rename-refused");
        let crate::source::Store::Mtp(phone) = &op else { unreachable!() };
        let names = |dir: &str| {
            let mut v: Vec<String> = std::fs::read_dir(root.join(dir)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            v.sort();
            v
        };
        let bad = if cfg!(windows) { "what?.jpg".to_string() } else { "\u{e8}".repeat(200) };
        let (file, folder, other) = ("Internal storage/DCIM/a.jpg", "Internal storage/DCIM/album/", "Internal storage/DCIM/other/");
        let refused = Err((NAME_REFUSED, bad.clone()));
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for path in [file, folder] {
                assert_eq!(op.rename(path, &bad).await.map(|_| ()), refused, "{path}");
                let good = op.rename(path, "a..b.jpg").await.unwrap_err();
                assert_eq!(good.0, "error-detail", "{path}: a name with nothing a phone refuses: {good:?}");
            }
            assert_eq!(phone.move_into(file, other, &bad).await, refused, "moved");
            for dir in ["Internal storage/DCIM/", other] {
                assert_eq!(phone.copy_inside(file, &format!("{dir}{bad}"), &AtomicBool::new(false)).await, refused, "copied into {dir}");
            }
            assert_eq!((names("DCIM"), names("DCIM/other")), (["a.jpg", "album", "other"].map(String::from).to_vec(), Vec::new()));
            super::super::turn::PULLED.lock().unwrap().push(phone.serial.clone());
            mtp_rs::virtual_device::unregister_virtual_device(location);
            let unplugged = op.rename(file, &bad).await.unwrap_err();
            assert_eq!(unplugged.0, super::super::DISCONNECTED, "unplugged: {unplugged:?}");
        });
        super::super::turn::PULLED.lock().unwrap().retain(|s| *s != phone.serial);
        drop(op);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A copy inside the phone that gets a new name is made under its original's first (`copy_free`).
    /// With no room left as it is named, the phone is said full, and the copy goes. With the cable out
    /// by then the phone is asked nothing more, and the copy stays under that name, whole.
    #[test]
    fn a_copy_inside_the_phone_not_named_goes() {
        let _one = super::super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let made_up = b"made up for the tests";
        for (what, id, left) in [("name-full", "error-phone-full", &[][..]), ("name-gone", super::super::DISCONNECTED, &["a.jpg"])] {
            let plugged = super::super::unplugged::Plugged::new(what, &[("DCIM/a.jpg", made_up.to_vec())]);
            std::fs::create_dir_all(plugged.file("Arrived")).unwrap();
            match id {
                "error-phone-full" => plugged.refuses_once("rename", || mtp_rs::Error::StorageFull),
                _ => plugged.goes_when(|call, _| call == "rename"),
            }
            let crate::source::Store::Mtp(phone) = &plugged.store else { unreachable!() };
            let (from, to) = (plugged.path("DCIM/a.jpg"), plugged.path("Arrived/b.jpg"));
            let r = tokio::runtime::Runtime::new().unwrap().block_on(phone.copy_inside(&from, &to, &std::sync::atomic::AtomicBool::new(false)));
            assert_eq!(r.map_err(|e| e.0), Err(id), "{what}");
            let gone = id == super::super::DISCONNECTED;
            assert_eq!(plugged.asked(), if gone { vec![format!("rename {to}")] } else { Vec::new() }, "{what}: asked with the cable out");
            assert_eq!(plugged.names("Arrived"), left, "{what}");
            for file in left.iter().map(|f| format!("Arrived/{f}")).chain(["DCIM/a.jpg".to_string()]) {
                assert_eq!(std::fs::read(plugged.file(&file)).unwrap(), made_up, "{what}: {file}");
            }
        }
    }

    /// TFS (19/12): a copy to a phone whose reader stops halfway leaves nothing there: a new file
    /// goes (the half-written object deleted, `not_uploaded`), a file it was replacing stays as it
    /// was, nothing hidden is left; then a whole write over it replaces it. Checked by hand until
    /// now (`mtp_copy_replace_live`). On mtp-rs's virtual phone, made of a folder of this computer,
    /// which reports a capacity and never fills up: no full phone here.
    #[test]
    fn a_failed_copy_to_a_phone_leaves_nothing() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = super::super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-tfs-phone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("DCIM")).unwrap();
        std::fs::write(root.join("DCIM/a.jpg"), "original, made up for the tests").unwrap();
        let serial = format!("eyecansee-test-tfs-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let op = crate::source::Store::Mtp(std::sync::Arc::new(Phone::new(&serial)));
        let names = || {
            let mut v: Vec<String> = std::fs::read_dir(root.join("DCIM")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        };
        let broken = || {
            let (tx, rx) = tokio::sync::mpsc::channel(2);
            tx.try_send(Ok(bytes::Bytes::from(vec![1u8; 4096]))).unwrap();
            tx.try_send(Err(std::io::Error::other("the reader stopped"))).unwrap();
            rx
        };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let mut seen = Vec::new();
        for path in ["Internal storage/DCIM/new.jpg", "Internal storage/DCIM/a.jpg"] {
            for existed in [None, Some(path.ends_with("a.jpg"))] {
                let r = rt.block_on(crate::replace::write_file(&op, path, 8192, broken(), existed));
                seen.push((path, existed, r, names(), std::fs::read(root.join("DCIM/a.jpg")).ok()));
            }
        }
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        tx.try_send(Ok(bytes::Bytes::from_static(b"second"))).unwrap();
        drop(tx);
        let replaced = rt.block_on(crate::replace::write_file(&op, "Internal storage/DCIM/a.jpg", 6, rx, Some(true)));
        let after = (names(), std::fs::read(root.join("DCIM/a.jpg")).ok());
        drop(op);
        drop(rt);
        unregister_virtual_device(device.location_id);
        std::fs::remove_dir_all(&root).unwrap();
        for (path, existed, r, left, original) in seen {
            println!("{path} {existed:?}: {r:?}, DCIM {left:?}");
            assert!(r.is_err(), "{path} {existed:?}: the copy did not fail");
            assert_eq!(left, ["a.jpg"], "{path} {existed:?}: left on the phone");
            assert_eq!(original.as_deref(), Some(&b"original, made up for the tests"[..]), "{path} {existed:?}: the file replaced changed");
        }
        assert_eq!(replaced, Ok(()));
        assert_eq!(after, (vec!["a.jpg".to_string()], Some(b"second".to_vec())), "a whole write over it");
    }
}
