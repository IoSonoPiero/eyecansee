//! An upload to a phone that failed (`Phone::upload`): what it leaves on the phone, and the
//! error said for it.

use mtp_rs::mtp::{Storage, UploadError};

use super::{Phone, error};
use crate::source::Error;

impl Phone {
    /// The error of the upload of `path` that failed with `e`: a half-written object it left on
    /// the phone goes first.
    pub(super) async fn not_uploaded(&self, storage: &Storage, path: &str, e: UploadError) -> Error {
        if let Some(h) = e.partial {
            let _ = self.queued("delete", path, storage.delete(h)).await;
        }
        error(e.source)
    }
}
