//! An upload to a phone that failed (`Phone::upload`): what it leaves on the phone, and the
//! error said for it. Android refuses a file onto a name its folder has, before any byte
//! (`SendObjectInfo` answered GeneralError [from its sources; seen on a Redmi Note 9 Pro, P2 of
//! 7/12]): a name taken on the phone after the paste read the folder, which the phone told
//! nothing of. Said "already exists", as when the paste finds it (`Phone::still_free`), not the
//! phone's "device error: GeneralError" (212C). And a name the phone does not take, asked before
//! the file is sent (`Phone::takes_name`), or takes as the name of another item (`Phone::plain_free`).

use mtp_rs::mtp::{NewObjectInfo, ObjectHandle, Storage, UploadPacing};

use super::{Phone, cache, error};
use crate::source::{self, Error, NOT_FOUND};

/// The phone does not take the name of a file (`Phone::takes_name`): said with the name; a paste
/// leaves that file out and goes on with the others (`transfer::name_refused`).
pub(crate) const NAME_REFUSED: &str = "error-phone-name-refused";

/// Whether the phone refused an upload that failed with `e` before taking any of it (no
/// half-written object, `partial`), for a reason it does not name (mtp-rs gives a response code
/// it has no meaning for as `Other`): it may be the name. Not a timeout, a phone gone or busy, a
/// full storage: only here is the folder read again.
fn refused_unnamed(e: &mtp_rs::Error, partial: Option<ObjectHandle>) -> bool {
    partial.is_none() && matches!(e, mtp_rs::Error::Other { .. })
}

/// `name` as a memory card writes it, without the dots and blanks at its end: when it has some,
/// and something before them.
fn on_a_card(name: &str) -> Option<&str> {
    let plain = name.trim_end_matches(['.', ' ']);
    (plain != name && !plain.is_empty()).then_some(plain)
}

impl Phone {
    /// Nothing in the folder of `to`, a name an item is about to get, is named as `to` without the
    /// dots and blanks at its end (`on_a_card`), capitals and small letters alike: "already
    /// exists", naming that item. Android looks for the new name in its own list of the folder,
    /// finds none, and its memory card writes the item over the one named without them: a file
    /// renamed "photo.jpg." took the place of "photo.jpg", and so one moved or copied inside the
    /// phone, from its own storage too; a folder renamed so took the place of an empty one; a new
    /// folder was refused and listed all the same, and a file then copied into it was written
    /// over the one in the folder there (Redmi Note 9 Pro, Android 12, FAT32 card, 24/12; with a
    /// blank it refused each of them; its own storage keeps both names). On every storage, as
    /// `takes_name`: a phone does not tell which of them drops the dots.
    /// `from`, the item given the name by a rename or a move. It is itself the one named without
    /// them ("a.jpg" to "a.jpg."): no other item. Or it has a hidden name, one of ours taking back
    /// the name its item had (a save, a rename of the capitals alone, `Store::recover`), on a
    /// storage that keeps both names: refused, the item would stay hidden.
    pub(super) async fn plain_free(&self, to: &str, from: Option<&str>) -> Result<(), Error> {
        let dir = source::parent(to);
        let Some(plain) = on_a_card(source::name(to)) else { return Ok(()) };
        let own = |from: &str| source::name(from).starts_with('.') || (source::parent(from) == dir && source::same_name(source::name(from), plain));
        if from.is_some_and(own) {
            return Ok(());
        }
        match self.still_free(&format!("{dir}{plain}")).await {
            // The folder a move is about to make.
            Err((NOT_FOUND, _)) => Ok(()),
            free => free,
        }
    }

    /// The error of the upload of `path` that failed with `cause`: a half-written object it
    /// left on the phone (`partial`) goes first. Refused at once (`refused_unnamed`): its folder
    /// read again, and a name there like it, capitals and small letters alike, is "already exists".
    pub(super) async fn not_uploaded(&self, storage: &Storage, path: &str, cause: mtp_rs::Error, partial: Option<ObjectHandle>) -> Error {
        if let Some(h) = partial {
            let _ = self.queued("delete", path, storage.delete(h)).await;
        }
        if !refused_unnamed(&cause, partial) {
            log!("phone {}: upload of {path:?} failed ({cause}), half-written object: {partial:?}", self.serial);
            return error(cause);
        }
        let dir = source::parent(path);
        let listed = self.names(&dir).await;
        let taken = listed.is_ok() && cache::same_name(&self.handles.lock().unwrap(), &dir, source::name(path));
        log!("phone {}: upload of {path:?} refused ({cause}), its folder read again: {}", self.serial, listed.map_or_else(|l| format!("ERROR {l:?}"), |_| format!("name taken {taken}")));
        if taken { ("error-exists", source::name(path).to_string()) } else { error(cause) }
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
    /// A dot or a blank at the end, which a card drops, writing the file over the one named
    /// without them (seen there): "already exists" when there is one (`plain_free`).
    pub(super) async fn takes_name(&self, (storage, parent): (&Storage, Option<ObjectHandle>), path: &str) -> Result<(), Error> {
        let own = source::name(path);
        self.plain_free(path, None).await?;
        let asked = match self.start_paced(storage, parent, NewObjectInfo::file(own, 0), path, UploadPacing::HeldOpen).await {
            Ok(empty) => self.feed(empty, path, futures_util::stream::empty()).await,
            Err(e) => Err(e),
        };
        let (cause, partial) = match asked {
            Ok(h) => return self.queued("delete", path, storage.delete(h)).await.map_err(error),
            Err(e) => e,
        };
        // Refused for no named reason: the name, unless the folder has it (`not_uploaded`).
        let unnamed = matches!(cause, mtp_rs::Error::Other { .. });
        match self.not_uploaded(storage, path, cause, partial).await {
            ("error-detail", _) if unnamed => Err((NAME_REFUSED, own.to_string())),
            e => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 212C: only a refusal before any byte, for no named reason, reads the folder again.
    #[test]
    fn i212c_which_refusals_read_the_folder_again() {
        let other = || mtp_rs::Error::Other { detail: "GeneralError".into() };
        assert!(refused_unnamed(&other(), None));
        assert!(!refused_unnamed(&other(), Some(ObjectHandle(7))), "half-written");
        for named in [mtp_rs::Error::Timeout, mtp_rs::Error::Disconnected, mtp_rs::Error::Busy, mtp_rs::Error::StorageFull, mtp_rs::Error::NoAnswerAfterData] {
            assert!(!refused_unnamed(&named, None), "{named}");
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
