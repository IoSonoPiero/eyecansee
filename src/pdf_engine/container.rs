//! Where the engine is started: in a box of the system's when there is one, otherwise as a plain
//! child behind the fence it puts up by itself (`pdf-engine/src/fence_*.rs`).
//!
//! The box is Windows' AppContainer (REC, #396: no network, none of the user's files; the files
//! are given, protocol 2). It is not here yet: it comes with REC's second round, in winvm, which
//! fills `boxed`. When the system will not box the engine (a job of somebody else's, the Store, an
//! antivirus), the engine starts all the same behind its own fence, and the log says so: nobody is
//! kept from the PDF they want to see (Piero's choice as the report of 19/12 advised it). Without
//! its own fence the engine still does not start (`super::UNSAFE`).

use std::process::{Child, Command};

/// What `boxed` says: `None` where the system has no box for the engine; `Some(Err(why))` when it
/// has one and could not put the engine in it.
pub(super) type Boxed = Option<Result<Child, String>>;

/// Starts `cmd`: in the box `boxed` puts it in when it can, otherwise as it is.
pub(super) fn spawn(cmd: &mut Command, boxed: impl FnOnce(&mut Command) -> Boxed) -> std::io::Result<Child> {
    match boxed(cmd) {
        Some(Ok(child)) => Ok(child),
        Some(Err(why)) => {
            log!("pdf engine: not in its box ({why}): started behind its own fence only");
            cmd.spawn()
        }
        None => cmd.spawn(),
    }
}

/// The box of this system for the engine: none yet, on every system (Windows' AppContainer comes
/// with REC's second round).
pub(super) fn boxed(_cmd: &mut Command) -> Boxed {
    None
}
