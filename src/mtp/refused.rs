//! An upload to a phone that failed (`Phone::upload`): what it leaves on the phone, and the
//! error said for it. Android refuses a file onto a name its folder has, before any byte
//! (`SendObjectInfo` answered GeneralError [from its sources; seen on a Redmi Note 9 Pro, P2 of
//! 7/12]): a name taken on the phone after the paste read the folder, which the phone told
//! nothing of. Said "already exists", as when the paste finds it (`Phone::still_free`), not the
//! phone's "device error: GeneralError" (212C).

use mtp_rs::mtp::{ObjectHandle, Storage};

use super::{Phone, cache, error};
use crate::source::{self, Error};

/// Whether the phone refused an upload that failed with `e` before taking any of it (no
/// half-written object, `partial`), for a reason it does not name (mtp-rs gives a response code
/// it has no meaning for as `Other`): it may be the name. Not a timeout, a phone gone or busy, a
/// full storage: only here is the folder read again.
fn refused_unnamed(e: &mtp_rs::Error, partial: Option<ObjectHandle>) -> bool {
    partial.is_none() && matches!(e, mtp_rs::Error::Other { .. })
}

impl Phone {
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
}
