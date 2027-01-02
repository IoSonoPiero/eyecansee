//! CADX: the CAD engine may work on a model for two minutes (`occt_engine::Use::wait`), and holds one of the
//! two places of the pictures read for the viewer: it is stopped when the model is no longer the file
//! shown. Only the reads of `Loader::load_full`: an export, a thumbnail or the conversion of a folder
//! have an engine of their own, and go on. The slideshow, which prepares its next files, stops none until the
//! viewer is back.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use super::Loader;

/// The CAD models being read for the viewer, each with its place among the files and what stops it.
pub(super) type Reads = Arc<Mutex<Vec<(usize, Weak<AtomicBool>)>>>;

impl Loader {
    /// What stops the read of the file `index`, at `path`, that is about to begin: raised only for a CAD model,
    /// by `stop_cad`.
    pub(super) fn stop_of(&self, index: usize, path: &str) -> Arc<AtomicBool> {
        let stop = Arc::default();
        if crate::occt::occt_name(path) {
            self.cad.lock().unwrap().push((index, Arc::downgrade(&stop)));
        }
        stop
    }

    /// Stops the reads of CAD models but that of the file `shown`: those stopped, of which nothing comes.
    fn stop_cad(&self, shown: Option<usize>) -> Vec<usize> {
        let mut stopped = Vec::new();
        self.cad.lock().unwrap().retain(|(index, stop)| {
            let Some(stop) = stop.upgrade() else { return false };
            if Some(*index) != shown {
                stop.store(true, Ordering::Relaxed);
                stopped.push(*index);
            }
            Some(*index) == shown
        });
        stopped
    }
}

impl crate::App {
    /// The CAD models being read for the viewer, but the file `shown`, stopped: read anew when shown again.
    pub(crate) fn stop_cad_but(&mut self, shown: Option<usize>) {
        for i in self.loader.as_ref().map(|l| l.stop_cad(shown)).unwrap_or_default() {
            self.pending.remove(&i);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
