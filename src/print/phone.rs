//! The phone the files of a print are on, unplugged or answering nothing while they are read (D411;
//! 120 photos, the cable out with the system's print window open: each was tried, and the message
//! did not name the phone). Nothing more is asked of it, what was read already prints, and why is
//! said before how many sheets are missing. Plugged in again before the files are read, it is read
//! as the grid would: with a new session.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::mtp;
use crate::source::{Error, File, Store};
use crate::view_memory::{self, NotRead, Use};

/// The errors of a phone that is there and does not open: locked, charging only, or held by the
/// desktop or another program. Only opening a phone gives them (`Phone::storages`, `mtp::release`),
/// never one of its files.
pub(super) const NOT_OPENED: [&str; 7] = ["error-no-device", "error-not-ready", "error-no-storage", "error-use-mount", "error-device-busy", "error-device-kde", "error-device-kde-back"];

/// One for each time the files are gone through, counted or printed: plugged in again meanwhile, the
/// phone is asked again by the next one. Its clones are the same one.
#[derive(Clone, Default)]
pub(crate) struct PhoneGone(Arc<Mutex<Found>>);

#[derive(Default)]
struct Found {
    /// The id of what is said of the phone.
    why: Option<&'static str>,
    /// Nothing more is asked of it.
    stop: bool,
    /// The phone as it is reached now (`place`).
    now: Option<Store>,
}

impl PhoneGone {
    /// What is said of the phone (a Fluent id), once a sheet is missing because of it.
    pub(super) fn why(&self) -> Option<&'static str> {
        self.found().why
    }

    /// Whether nothing more is asked of the phone.
    pub(super) fn stopped(&self) -> bool {
        self.found().stop
    }

    /// The read of a file of `store` failed with `e`: the last one, when it is of a phone gone or
    /// answering nothing (`mtp::stops`), or back and not opening (`NOT_OPENED`); never so for a file
    /// damaged, or for a server.
    pub(super) async fn failed(&self, store: &Store, e: &Error) {
        let id = match mtp::stops(&[store], e).await {
            Some((id, _)) => id,
            // Nothing opens it again by itself for a print.
            None if matches!(store, Store::Mtp(_)) && NOT_OPENED.contains(&e.0) => crate::fault::tried_once(e.0),
            None => return,
        };
        log!("print: nothing more read from the phone: {id}");
        self.gone(id, true);
    }

    /// A sheet of a PDF not read when the pages were counted, with the error `e` of then
    /// ("id\u{1}detail"): said if it was for the phone, which may be back for the other files.
    #[cfg(feature = "pdf")]
    pub(super) fn not_counted(&self, e: &str) {
        let id = e.split_once('\u{1}').map_or(e, |(id, _)| id);
        if let Some(id) = [mtp::DISCONNECTED, "error-phone-timeout"].into_iter().find(|known| *known == id) {
            self.gone(id, false);
        }
    }

    /// A sheet is missing because of the phone, said with `id`; `stop`: nothing more is asked of it.
    pub(super) fn gone(&self, id: &'static str, stop: bool) {
        let mut found = self.found();
        found.why.get_or_insert(id);
        found.stop |= stop;
    }

    /// Where the files of `store` are read from now: of a phone, the session in use with its serial
    /// (`Phone::shared`, as the grid takes it), kept for the whole print. The one of when the print was
    /// asked is dead for ever once the phone was unplugged, also with the phone back (TELRIA, 26/12).
    fn place(&self, store: &Store) -> Store {
        let Store::Mtp(asked) = store else { return store.clone() };
        let now = || {
            let phone = mtp::Phone::shared(asked.serial());
            if !Arc::ptr_eq(asked, &phone) {
                log!("print: phone {}: read with the session in use now, not with the one the print was asked with", phone.serial());
            }
            Store::Mtp(phone)
        };
        self.found().now.get_or_insert_with(now).clone()
    }

    /// The bytes of `path` (`listed`: as its folder lists it) to print; `None` when it cannot be read.
    /// With the phone gone, only from the copy on this computer of a file read before. Blocking.
    pub(super) fn read(&self, rt: &tokio::runtime::Handle, store: &Store, path: &str, listed: Option<&File>) -> Option<Vec<u8>> {
        let store = &self.place(store);
        rt.block_on(async {
            let read = if self.stopped() { view_memory::read_kept(store, path, listed, Use::Whole).await? } else { view_memory::read(store, path, listed, Use::Whole, false).await };
            let e = match read {
                Ok(bytes) => return Some(bytes),
                Err(e) => e,
            };
            if let NotRead::Failed(e) = &e {
                self.failed(store, e).await;
            }
            log!("print: {path} not read: {}", e.message(|e| format!("{e:?}")));
            None
        })
    }

    fn found(&self) -> MutexGuard<'_, Found> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
