//! What a phone did not make and did not say why (24/12): its answer said in words, with the name,
//! not as "device error: GeneralError". A paste leaves the item out, a folder with all it holds, and
//! goes on (`transfer::left_out`), as with a name refused before it is asked for
//! (`Phone::takes_name`). GeneralError (0x2002) was seen for a name; for a full disk or a folder
//! Android keeps for itself it is expected, not seen [Inference].
//! A folder it did not make, a phone goes on listing, empty: seen with a name it does not take
//! (Redmi Note 9 Pro, 24/12) and with a path over what its disks take, there also in a new session
//! of ours (25/12): until its file transfer starts again [Inference]. A second paste took it for one
//! that is there, and asked whether to merge. So a folder that may be refused for either is not
//! asked for before the phone has taken an empty file in its place (`Phone::create_dir`). One
//! refused for another reason is kept in mind (`Phone::not_made`), and left out of the listings
//! while nothing is in it, in this session only.

use mtp_rs::mtp::{ObjectInfo, Storage};

use super::Phone;
use crate::source::{self, Error};

/// The phone did not make an item and named no reason: said with its name.
pub(crate) const UNEXPLAINED: &str = "error-phone-not-made";

/// Under this many free bytes a storage is taken as full: a folder takes a block of it, up to
/// 64 KiB on a FAT32 card.
const FULL: u64 = 1 << 20;

#[cfg(test)]
thread_local! {
    /// The folder the phone makes and answers it did not: listed and empty, as one refused by Android.
    pub(crate) static LISTED_ONLY: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// `made`, the answer for the folder `dir`, or a refusal with no reason for that of `LISTED_ONLY`.
#[cfg(test)]
pub(super) fn answer<T>(dir: &str, made: Result<T, mtp_rs::Error>) -> Result<T, mtp_rs::Error> {
    if LISTED_ONLY.with(|l| l.borrow().as_deref() == Some(dir)) { Err(mtp_rs::Error::Other { detail: "GeneralError".into() }) } else { made }
}

/// Whether `e` is an answer of the phone that names no reason (mtp-rs gives a response code it has
/// no meaning for as `Other`): never a phone gone or busy, a full or a read-only storage.
fn unnamed(e: &Error) -> bool {
    let other = mtp_rs::Error::Other { detail: String::new() }.to_string();
    e.0 == "error-detail" && e.1.starts_with(&other)
}

impl Phone {
    /// The error of `path`, not made for `e`: as it is when it names a reason (`unnamed`).
    /// Otherwise `UNEXPLAINED`, from a phone that is there still, with free space: asked for it, one
    /// that does not answer, or has none, says that instead, and a paste stops.
    pub(crate) async fn unexplained(&self, path: &str, e: Error) -> Error {
        if !unnamed(&e) {
            return e;
        }
        let free = self.free_space(path).await;
        log!("phone {}: {path:?} not made ({e:?}), bytes free: {free:?}", self.serial);
        match free {
            Err(gone) => gone,
            Ok(free) => (if free < FULL { "error-phone-space" } else { UNEXPLAINED }, source::name(path).to_string()),
        }
    }

    /// The folder `dir`, not made for `e`. For no reason the phone names, its folder is read
    /// again: `dir` with something in it was made meanwhile by someone else, and is there.
    pub(super) async fn folder_not_made(&self, dir: &str, e: Error) -> Result<(), Error> {
        let e = self.unexplained(dir, e).await;
        if e.0 != UNEXPLAINED {
            return Err(e);
        }
        self.not_made.lock().unwrap().insert(dir.to_string());
        if self.names(&source::parent(dir)).await?.contains(source::name(dir)) { Ok(()) } else { Err(e) }
    }

    /// `objects`, the listing of `dir`, without the folders the phone did not make (`not_made`):
    /// each still listed is asked for what it holds, and one with something in it is there after
    /// all, made since. One made since and still empty is not told from them: a paste tries to
    /// make it again. Nothing is asked while there is none. Within the phone's turn, as `children`.
    pub(super) async fn without_not_made(&self, dir: &str, storage: &Storage, objects: &mut Vec<ObjectInfo>) {
        let not_made: Vec<String> = self.not_made.lock().unwrap().iter().filter(|path| source::parent(path) == dir).cloned().collect();
        for path in not_made {
            let Some(at) = objects.iter().position(|o| o.is_folder() && o.filename == source::name(&path)) else { continue };
            let held = storage.list_objects(Some(objects[at].handle)).await;
            log!("phone {}: {path:?}, not made before, is listed, with {:?} items in it", self.serial, held.as_ref().map(Vec::len));
            if held.is_ok_and(|held| !held.is_empty()) {
                self.not_made.lock().unwrap().remove(&path);
            } else {
                objects.remove(at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// Only an answer that names no reason leaves an item out: the others stop the paste.
    #[test]
    fn which_refusals_name_no_reason() {
        use mtp_rs::Error;
        assert!(super::unnamed(&super::super::error(Error::Other { detail: "GeneralError".into() })));
        for named in [Error::Timeout, Error::Disconnected, Error::NoDevice, Error::Busy, Error::StorageFull, Error::AccessDenied, Error::NotFound, Error::StaleHandle] {
            assert!(!super::unnamed(&super::super::error(named)));
        }
    }
}
