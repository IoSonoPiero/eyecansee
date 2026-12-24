//! A folder a phone did not make and did not say why (24/12): a paste leaves it out, with all it
//! holds, and goes on (`transfer::left_out`), as with a folder whose name is refused before it is
//! asked for (`Phone::takes_name`). GeneralError (0x2002) was seen for a name; for a full disk or a
//! folder Android keeps for itself it is expected, not seen [Inference].

use super::Phone;
use crate::source::{self, Error};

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
    /// Whether the folder `dir`, not made for `e`, is refused by the phone for no reason it names:
    /// it is there still, with free space. Otherwise the error that stops the paste: the phone's,
    /// asked for its free space, or that there is none.
    pub(crate) async fn refuses_folder(&self, dir: &str, e: &Error) -> Result<bool, Error> {
        if !unnamed(e) {
            return Ok(false);
        }
        let free = self.free_space(dir).await?;
        log!("phone {}: folder {dir:?} not made ({e:?}), {free} bytes free", self.serial);
        if free < FULL { Err(("error-phone-space", source::name(dir).to_string())) } else { Ok(true) }
    }
}

#[cfg(test)]
mod tests {
    /// Only an answer that names no reason leaves a folder out: the others stop the paste.
    #[test]
    fn which_refusals_leave_a_folder_out() {
        use mtp_rs::Error;
        assert!(super::unnamed(&super::super::error(Error::Other { detail: "GeneralError".into() })));
        for named in [Error::Timeout, Error::Disconnected, Error::NoDevice, Error::Busy, Error::StorageFull, Error::AccessDenied, Error::NotFound, Error::StaleHandle] {
            assert!(!super::unnamed(&super::super::error(named)));
        }
    }
}
