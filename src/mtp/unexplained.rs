//! What a phone did not make and did not say why (24/12): its answer said in words, with the name,
//! not as "device error: GeneralError". A paste leaves the item out, a folder with all it holds, and
//! goes on (`transfer::left_out`), as with a name refused before it is asked for
//! (`Phone::takes_name`). GeneralError (0x2002) was seen for a name; for a full disk or a folder
//! Android keeps for itself it is expected, not seen [Inference].

use super::Phone;
use crate::source::{self, Error};

/// The phone did not make an item and named no reason: said with its name.
pub(crate) const UNEXPLAINED: &str = "error-phone-not-made";

/// Under this many free bytes a storage is taken as full: a folder takes a block of it, up to
/// 64 KiB on a FAT32 card.
const FULL: u64 = 1 << 20;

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
