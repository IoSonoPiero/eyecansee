//! Links that lead nowhere, as ProFTPD lists them, read in its source (1.3.8, `mod_facts.c` and
//! `mod_ls.c`, 23/12; [Unverified] on a real one but for `ShowSymlinks off`, seen in podman):
//! MLSD leaves them out always (their `stat` fails); LIST shows them as links ("l") with
//! `ShowSymlinks on`, its default, and leaves them out with `off`, NLST and STAT too. RMD of a
//! folder that holds one is refused with "Directory not empty".
//!
//! `/rb/` (`on`) and `/rb-off/` (`off`) hold the same (FTPRB, 23/12): `keep/k.jpg`, and a trash
//! with the folder `tr/` (`t.jpg`, `gone`, a link to nothing, and `live`, a link to `keep/`),
//! `dead.jpg`, a link to a file that is not there (in `/rb/` only), and `zz.jpg`; beside the
//! trash the folder `out/`, with `gone`, a link to nothing, and `o.jpg`. In `/rb/` only, `told-no/` and
//! `told-no-link/`, the second with a link to nothing too: RMD takes them, when empty, and answers 550.
//! In `/rb-off/` only, `deep/`, with `d.jpg` and `sub/`, which holds a link to nothing.

use super::{Kind, Seen};

fn below(top: &str, dir: &str) -> bool {
    dir == top || dir.strip_prefix(top).is_some_and(|d| d.starts_with('/'))
}

/// Whether the real folder `dir` is listed as `ShowSymlinks on` lists it.
pub(super) fn on(dir: &str) -> bool {
    below("rb", dir)
}

/// Whether the real folder `dir` is listed as `ShowSymlinks off` lists it.
pub(super) fn off(dir: &str) -> bool {
    below("rb-off", dir)
}

impl Seen {
    /// Whether an item is a link that leads nowhere.
    pub(super) fn dangling(&self, kind: &Kind) -> bool {
        match kind {
            Kind::Link(to) => self.folder(to).is_none(),
            Kind::FileLink(dir, name) => self.item(dir, name).is_none(),
            _ => false,
        }
    }
}
