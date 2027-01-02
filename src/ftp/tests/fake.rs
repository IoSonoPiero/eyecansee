//! A small FTP server on 127.0.0.1 for the tests of `ftp.rs`: plain threads, passive mode, no
//! TLS. What it holds (`ITEMS`):
//! - `/loop/`: the file `a.jpg` and `again`, a link to the folder itself; as on Linux, a path
//!   through more than 40 links is refused;
//! - `/move/`, for a move (#183): `a.jpg`, `sub/b.jpg`, `keep/back` (a link to `/move/`) and
//!   `out` (a link to `/loop/`);
//! - `/album/`, as a hostile server could list it (audit 2.3): `a.jpg` and `../victim.txt`, read
//!   at the path the client makes with that name;
//! - `/beach/`, with a name Windows cannot write (audit 2.4): `a.jpg` and `Mare 12:30.jpg`;
//! - `/links/`, listed as SFTPGo lists a folder (a Hetzner Storage Box, L17 of 2026-11-21, `GO`):
//!   `due.jpg`, `self` (a link to the folder itself), `uno.jpg`, and `zeta.jpg`, a link to `uno.jpg`;
//! - `/cut/`: `a.jpg`, `b.jpg`, which the server stops sending before its end, and `c.jpg`.
//! - `/shared/`: `a.jpg` and `.a.jpg.eyecansee-new`, the new version of it another computer is
//!   sending (audit 2.29 (h)), dated as LIST dates it: the server's clock, in its own time zone.
//! - `/slow/a.png`, a file of 1 MiB sent a piece each time the test says so (`Seen::steps`, audit
//!   27/11 V.7), read by RETR only;
//! - `/slow-list/`, a folder whose LIST sends its 16 lines so, one at a time, and `/mute-list/`,
//!   whose LIST sends nothing until then (audit 15/12 T.1);
//! - `/endless/`, as a hostile server could list it (audit 27/11 S.10): its LIST goes on, a line
//!   that is no item after another, for `ENDLESS` bytes or until the client stops reading;
//! - `/deep/`, `first.jpg` and folders one inside another (`deeper`), listed after it;
//! - `/long/`, as a hostile server could send a file (audit 27/11 S.10): `declared.png`, whose
//!   SIZE says 1 MiB, and any other name, with no SIZE; RETR sends 64 MiB of each;
//! - `/disk/`: the files of a folder of this computer (`Seen::disk`), for the tests on real files;
//! - for a move onto itself through a link (audit 27/11 F.1): `/photos/album/x.jpg`, `/desk/album`
//!   (a link to `/photos/album/`), `/via` (a link to `/photos/album/` too), and another folder of
//!   that name, `/other/album/y.jpg`; a level below (FCU, 19/12): `/f1-from/album/2024/x.jpg`
//!   and `/f1-to/album/`, a real folder, holding `2024`, a link to `/f1-from/album/2024/`; both listed as ProFTPD lists them (`fake/proftpd.rs`).
//!   The same in `/f2-from/` and `/f2-to/`, listed with LIST only (no MLSD nor MLST, as vsftpd).
//! - for a link to a folder as each server writes it in MLSD (audit 27/11 DS7): `/target/` with
//!   `precious.jpg`, and one folder per server (`DIALECTS`), each with `link`, a link to
//!   `/target/`; `/pyftpdlib/` holds `sub/b.jpg` and the link, the others `a.jpg` and the link.
//! - for the LIST that tells those links when it goes wrong (audit 6/12 T.2), two more folders of
//!   `DIALECTS` as pyftpdlib lists them: `/list-refused/` (`a.jpg` and `link`), whose LIST is
//!   refused ("425"), and `/list-unread/` (`sub/b.jpg` and `link`), whose LIST writes the line of
//!   the link with a date no client reads (`ls --time-style=long-iso`);
//! - for the checks of a move before anything moves (MNT, #424), each folder with a fault of its
//!   rename of an original put aside (`.name.eyecansee-moving`): in `/refuse/` (`free.jpg`,
//!   `taken.jpg`) the rename aside is always refused ("550"); in `/hush/` (`a.jpg`) the first
//!   rename aside is made, then the server closes the connection without an answer, and so in
//!   `/hush-back/` (`b.jpg`) the first rename back; in `/stuck/` (`a.jpg`) the first rename back
//!   is refused; in `/down/` (`a.jpg`) the rename aside is not made, the connection closes and
//!   the server answers no new one any more, as a server gone. `/refuse-to/`, `/hush-to/`,
//!   `/stuck-to/` and `/down-to/` hold other files with those names (`ELSE`).
//! - the same faults where LIST leaves out the names that begin with a dot, as vsftpd does with
//!   `force_dot_files` off, its default (D14 of 16/12; `DOTLESS`): in `/dotless/` (`a.jpg`) as in
//!   `/hush/`, in `/dotless-stuck/` (`a.jpg`) as in `/stuck/`; `/dotless-to/` and
//!   `/dotless-stuck-to/` hold another `a.jpg`. SIZE and CWD find a hidden item all the same.
//!   `/dotless-dir/` holds the folder `album` left aside by a move (`.album.eyecansee-moving`,
//!   with `b.jpg`), which its LIST does not show. So too `/py-dotless/` (`HIDDEN_LINK`), as
//!   pyftpdlib lists it in MLSD: `a.jpg` and `.hidden`, a link to `/target/`, a folder in MLSD;
//! - `/unsaid/` (`a.jpg`, `sub/b.jpg`): a DELE or an RMD there is done, and the connection closed
//!   instead of the answer (24/12);
//! - `/syn/`, as a Synology NAS (SYNFTP, 26/12): `fake/synology.rs`;
//! - the greeting "220 test server", or the name of a server a test sets (`Seen::greeting`);
//! - for the names a listing could mix up and for vsftpd's `LIST -a` (review of 19/12, third
//!   round; `fake/odd.rs`): `/vs-trash/` (its `.EyeCanSee-trash/` with `a.jpg` and `sub/b.jpg`),
//!   `/vs-trash-link/` (`.EyeCanSee-trash`, a link to `/target/`), `/vs-no-a/` (a trash, its
//!   `LIST -a` refused) and `/vs-hidden/` (`.album/c.jpg`), all `DOTLESS`; folders beside links
//!   with names read alike: `/sp/` (` x`, `x`), `/tsp/` (`x `, `x`), `/hsp/` (` .x`, `.x`,
//!   `DOTLESS`), `/arr/` (`a`, `a -> b`), `/arr2/` (`a -> b`, `a`), `/cs/` (`X`, `x`), `/go-odd/`
//!   (`a`, `a -> b`, listed as SFTPGo lists `GO`) and `/semi/` (`a;x`, `x`, as pyftpdlib), each
//!   link to `/target/`, each folder with `in.jpg`. `LIST -a` adds "." and ".." and the hidden
//!   names, as vsftpd does; `/lsp/` (`a.jpg`, then the folder ` x` with `in.jpg`, no `x`
//!   beside it, as pyftpdlib: MLSD with no "." nor "..");
//! - for a link whose name holds " -> " (LISTLN), with LIST only: `/arr-file/` (`x.jpg` and
//!   `x.jpg -> y.jpg`, a link to a file of `/lf-real/`), the size of the link 1, which tells nothing, as
//!   elsewhere here; `/sized/` (the same two, the folder `a` with `in.jpg` and `a -> b`, a link to
//!   `/target/`), the size of a link the length of where it leads, as a real server gives it (`SIZED`);
//!
//! - `/caps/` (`img_001.jpg` and the folder `photos`) and `/caps-dirs/` (the folder `Album` only),
//!   as a server that does not tell capitals apart (#433): a name there is found with other
//!   capitals too, as Windows finds it (`CAPS`); so in `/caps-odd/` (`gone`, a link to nothing,
//!   and `img_002.jpg`); `/caps-from/IMG_001.JPG`, to move into `/caps/`; `/caps-ren/` (`a.jpg`,
//!   `b.jpg`), for Rename (#434): RNTO onto a name found with other capitals replaces that file;
//!   in `/caps-stuck/` (`a.jpg`) RNTO from a name of a rename's step (`.eyecansee-rename-`) to any
//!   other name than `a.jpg` is refused, as a second step that fails; in `/caps-stuck-back/`
//!   (`a.jpg`) any RNTO from such a name, the way back too, and so in `/caps-stuck-dir/` (the
//!   folder `album`), for a folder (audit 15/12 F.1);
//! - `/in-refused/` (`a.jpg`, `ELSE`), for a move with Replace onto it (TFD, 16/12): RNTO into
//!   it of an item of another folder is refused ("550"), as a rename that fails, and so is STOR of
//!   any file there ("553"); renames inside it are made;
//! - for a link to a folder that ProFTPD with `ShowSymlinks off` lists as the folder itself, in
//!   MLSD and in LIST (seen on a ProFTPD 1.3.9 in podman, 16/12, FTL; `OFF`): `/proftpd-off/`
//!   above, `/Foto [2024]/` (`in.jpg` and `link`, a link to `/target/`) with `/Foto 0/`,
//!   `/Foto 2/` and `/Foto 4/` beside it, which its name read as a pattern finds, and `/a*b/`
//!   (`star.jpg` and `link`, to `/target/` too) with `/axxb/` beside it. As ProFTPD, LIST of a
//!   path reads the last name as a pattern (`*`, `?`, `[…]`, `glob.rs`); LIST with no path lists
//!   the folder of the last CWD, its name not read as a pattern;
//!   For Duplicates, `/dup-off/` (its folder `real/` with `x.jpg`, and `link`, to `real/`, so
//!   listed). Where there is MLSD (`GO`, `DIALECTS`) there is MLST, its `unique` fact the same
//!   for an item and for one reached through a link (as ProFTPD, 16/12: the device and inode);
//!   the same in `/dup-untold/`, on a server that tells nothing (FTPDUP, 23/12; `UNTOLD`), and
//!   `/dup-file/`: `x.jpg` and `l.jpg`, a link to it, which LIST shows as a link;
//! - for a link to a file shown as the file it leads to (FTPFC, 23/12): `/dup-apache/`,
//!   `/dup-apache-two/`, `/dup-big/` and `/dup-big-two/` (`fake/followed.rs`);
//! - `/pf/`, listed as ProFTPD with `ShowSymlinks off` lists a folder, the folders "." and ".."
//!   too (19/12, FCU): `fake/proftpd.rs`; so too the folders of `OFF` and where their links lead,
//!   and every folder once a test sets `Seen::tells` (B2C, 19/12: where the listings tell no link
//!   from a folder, nothing is deleted, and a test of something else needs a server that tells);
//! - for a link to a file that MLSD shows as a file with the length of the path the link holds
//!   (FTPLF, 23/12, seen on ProFTPD 1.3.8 with `ShowSymlinks off`, whose LIST and SIZE give the
//!   file's): `/lf/` (`a.jpg`, `long.jpg`, `short.jpg` and the hidden `.dot.jpg`, links to files
//!   of `/lf-real/` longer and shorter than their paths; LIST leaves the hidden one out), and
//!   `/nosize/lk/l.jpg`, a link LIST shows as one where there is no SIZE;
//! - `/ve/`, with the empty folder `empty/` and `more/` (the empty folder `deep/`), listed with LIST
//!   only (FTPVUO, 23/12);
//! - for the links that lead nowhere, in a trash and out of it (FTPRB, 23/12): `/rb/` and
//!   `/rb-off/` (`fake/broken.rs`);
//! - for the names that start with a space, with LIST only (SPX, 23/12; `fake/spaces.rs`): `/fsp/`
//!   (`x.jpg` and ` x.jpg`, another photo), `/fsp-trash/` (the same, with a trash), `/fsp-alone/` (` x.jpg` alone), `/nosize/two/`
//!   (` x.jpg` and `  x.jpg`); on a server that puts spaces of its own before the names, `/pad/`
//!   (`x.jpg`, `sub/`), `/pad-two/` (`x.jpg` and ` x.jpg`) and `/pad-years/` (`x.jpg`, `y.jpg`);
//! - for a name that ends with a space (23/12, `transfer::end_space`): `/end-space/`, listed with
//!   MLSD as pyftpdlib (`DIALECTS`), and `/end-space-list/`, with LIST only, each with `foto.jpg `;
//!   `/end-space-two/`, with MLSD too, with `foto.jpg` and `foto.jpg `, another photo;
//! - for a paste cancelled over a file there (ANNSRV): `/annsrv/slow-up.jpg`, taken slowly as below,
//!   and `held-up.jpg`: a file sent with that in its name is there from its start, and its bytes
//!   are taken when the test says so (`Seen::steps`); `answered-late`: there whole, and the answer
//!   comes when the test says so;
//! - for a name a hidden item has already, which no listing shows (#459; `DOTLESS`):
//!   `/hname/` (`x.jpg` and `.x.jpg`, another file), `/hname-from/` (`.x.jpg`), `/hname-bin/`
//!   (`.x.jpg` and `.x (2).jpg`, its trash with another `.x.jpg`), `/hname-dir/` (the folders `d`
//!   and `.album`, each with a file) and `/hname-save/` (`a.jpg` and `.a.jpg.eyecansee-old`, the
//!   original an earlier save left aside, with an empty trash; the same in `/old-left/`, whose
//!   listings show the hidden names), `/hname-again/` (the same, left by a paste), `/hname-kept/` (`.x.jpg` and its
//!   copy `.x (edited).jpg`); and for an original this process
//!   leaves aside there: in `/hname-lost/` (`a.jpg`) the first rename to a save's hidden name is
//!   made, the connection closed without an answer; in `/hname-gone/` (`a.jpg`) the first rename of
//!   a save's new file, and in `/hname-aside/` (`x.jpg`) the first into it of an item of another
//!   folder, are not made, the server gone as in `/down/`; `/hname-undo/` (`a.jpg`), with no fault,
//!   for a save undone by hand;
//! - for a Restore with Replace (D320), each with `x.jpg` (`ELSE`) and another in its trash: the
//!   rename of an item out of the trash is always refused in `/bin-no/`; the first one is made and
//!   the connection closed without an answer in `/bin-lost/`; it is not made, the server gone as in
//!   `/down/`, in `/bin-gone/`, nor is that of a sidecar in `/bin-pair/` (`r.CR2`, `r.CR2.xmp`);
//!   in `/bin-link/` (refused as in `/bin-no/`; `DOTLESS`) and `/bin-link-ok/` `x.jpg` is a link to a folder;
//! - `/nosize/`, as a server without SIZE (Q57 of 4/12): SIZE of anything there is "502 not
//!   implemented"; it lists `b.jpg` and `two/`. So in `/nosize-xmp/` (SIDFTP): `s.jpg` and `big.jpg`,
//!   each with its `.xmp`, whose contents a test sends;
//! - whatever the folder, a server that stops at a command (`Seen::stops`, FTPCOL);
//! - for the pool of connections (audit 2.31): the SIZE of `/hang-up.jpg` is answered, then the
//!   server closes the connection, as one closes an idle connection after its time; the SIZE of
//!   `/mute.jpg` closes it without an answer; the SIZE of `/meet.jpg` is answered only once the
//!   client has opened `MEET` connections, and refused after `MEET_WAIT` without them (FT).
//!
//! Files are measured (SIZE), read (RETR) and deleted (DELE), folders deleted only when empty
//! (RMD), items renamed (RNFR, RNTO: a file there is replaced, a folder is not), as a real server
//! does. A link leads nowhere once what it leads to is gone or renamed. A file sent (STOR) is kept
//! apart, by its path (`Seen::stored`), whatever the folder; DELE and a rename take that path.
//! One named `slow-up…` is taken 16 KiB every 50 ms, there from its start; `mute-up…` the same up to
//! 64 KiB, then the server never answers again (`Seen::mute`). Of one named `cut-up…` half is kept, and the
//! answer is still "226"; after the "226" of `open-up…` the data connection stays open on the server's side. STOR of a name with `refused-` and a
//! code is refused with it, with `late-` and a code only once the bytes are taken, and with
//! `unanswered` closes the connection (ALTFIL). It has no MLSD (as vsftpd) but in `GO` and in
//! the folders of `DIALECTS`: the client falls back to LIST, whose Unix lines describe the links.
//!
//! The commands of a connection and the transfers they send: `fake/session.rs`.

mod broken;
mod dated;
mod followed;
mod glob;
mod odd;
mod proftpd;
mod session;
mod spaces;
pub mod synology;

use std::collections::{HashMap, HashSet};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::ftp::Target;

/// Links the kernel follows in one path.
const LINKS: usize = 40;
const PHOTO: &[u8] = b"not a jpeg";
const HOSTILE: &[u8] = b"written by the server";
pub const UNO: &[u8] = b"the first photo, longer than the path of a link";
/// Another file with the name of one moved (MNT, #424).
pub const ELSE: &[u8] = b"another file, already there";

/// The folder listed as SFTPGo does (its MLSD and LIST as seen on a Storage Box, 2026-11-21):
/// MLSD tells a link as the file it is on the disk ("Type=file;Size=1" for a link to "."), LIST
/// with Go's letter "L" and no "-> where". A link to a folder read (RETR) starts a transfer with
/// no bytes, then "550 … is a directory"; SIZE of it is refused.
const GO: &str = "links";

/// Folders listed with MLSD as other servers write it (audit 27/11 DS7), each with the fact
/// `type` of `link`, a link to the folder `/target/`. Their LIST shows the link with an "l", as
/// the LIST of these servers does (`lstat`).
/// - pyftpdlib (`format_mlsx`: `os.stat`, the link followed: `type=dir`, and the `unique` of the
///   folder it leads to), ProFTPD with `ShowSymlinks off` (`mod_facts.c`: the type of the target)
///   and Pure-FTPd started with `-b` (`modernformat`: `stat` of the target): `dir`;
/// - ProFTPD (`ShowSymlinks` on, its default for MLSD): `OS.unix=symlink`, with `FactsOptions
///   UseSlink` `OS.unix=slink:/target`;
/// - Pure-FTPd (`modernformat`, `lstat`): `OS.unix=slink:`, the target written only for a guest.
const DIALECTS: &[(&str, &str)] = &[
    ("pyftpdlib", "dir"),
    ("proftpd-off", "dir"),
    ("pure-ftpd-b", "dir"),
    ("proftpd", "OS.unix=symlink"),
    ("proftpd-slink", "OS.unix=slink:/target"),
    ("pure-ftpd", "OS.unix=slink:"),
    (REFUSED, "dir"),
    (UNREAD, "dir"),
    (HIDDEN_LINK, "dir"),
    ("Foto [2024]", "dir"),
    ("a*b", "dir"),
    ("dup-off", "dir"),
    ("dup-off/real", "dir"),
    ("semi", "dir"),
    ("lsp", "dir"),
    ("end-space", "dir"),
    ("end-space-two", "dir"),
];

/// The folders whose LIST shows a link to a folder as the folder (`drwxr-xr-x`), as ProFTPD with
/// `ShowSymlinks off` (16/12, FTL: `drwxr-xr-x   1 ftptest  root   16 Dec 16 09:07 link`); their
/// MLSD (`DIALECTS`) says `type=dir` too.
const OFF: &[&str] = &["proftpd-off", "Foto [2024]", "a*b", "dup-off"];

/// A folder with LIST only (no MLSD nor MLST) that shows a link to a folder as the folder: nothing
/// tells it (FTPDUP, 23/12; a ProFTPD set up so in podman, its `unique` left out).
const UNTOLD: &str = "dup-untold";

/// A folder of `DIALECTS` whose LIST is refused, and one whose LIST has a line no client reads:
/// the line of its link (audit 6/12 T.2).
const REFUSED: &str = "list-refused";
const UNREAD: &str = "list-unread";

/// The folders whose LIST leaves out the names that begin with a dot, as vsftpd lists a folder
/// with `force_dot_files` off (D14 of 16/12).
const DOTLESS: &[&str] = &["dotless", "dotless-stuck", "dotless-dir", HIDDEN_LINK, "vs-trash", "vs-trash-link", NO_A, "vs-hidden", "hsp", "lf", "hname", "hname-from", "hname-bin", "hname-bin/.EyeCanSee-trash", "hname-dir", "hname-save", "hname-lost", "hname-gone", "hname-aside", "hname-kept", "hname-again", "hname-undo", "bin-link"];

/// A folder of `DOTLESS` whose `LIST -a` is refused.
pub(super) const NO_A: &str = "vs-no-a";

/// A folder listed as `GO` is, with a link whose name holds " -> " beside a folder `a`.
const GO_ODD: &str = "go-odd";

/// A folder whose LIST gives a link the size a real server gives it.
const SIZED: &str = "sized";

/// A folder of `DIALECTS` listed as pyftpdlib does (MLSD calls a link to a folder a folder) whose
/// LIST leaves out the names that begin with a dot (`DOTLESS`): `a.jpg` and `.hidden`, a link to
/// `/target/` that only MLSD shows, as a folder (19/12, `lists_links`).
const HIDDEN_LINK: &str = "py-dotless";

enum Kind {
    Dir,
    File(&'static [u8]),
    /// A link to this folder (its real path).
    Link(&'static str),
    /// A link to this file (its real folder and name), as `GO` lists it: SIZE and RETR follow it.
    FileLink(&'static str, &'static str),
    /// A file of this size that cannot be read: RETR starts, sends nothing, then refuses.
    Broken(usize),
}

/// What the server holds: real folder (no slash at its ends, "" for "/"), name, kind.
const ITEMS: &[(&str, &str, Kind)] = &[
    ("", "loop", Kind::Dir),
    ("loop", "a.jpg", Kind::File(PHOTO)),
    ("loop", "again", Kind::Link("loop")),
    ("", "move", Kind::Dir),
    ("move", "a.jpg", Kind::File(PHOTO)),
    ("move", "keep", Kind::Dir),
    ("move/keep", "back", Kind::Link("move")),
    ("move", "out", Kind::Link("loop")),
    ("move", "sub", Kind::Dir),
    ("move/sub", "b.jpg", Kind::File(PHOTO)),
    ("", "album", Kind::Dir),
    ("album", "a.jpg", Kind::File(PHOTO)),
    ("album", "../victim.txt", Kind::File(HOSTILE)),
    ("", "beach", Kind::Dir),
    ("beach", "a.jpg", Kind::File(PHOTO)),
    ("beach", "Mare 12:30.jpg", Kind::File(PHOTO)),
    ("", "links", Kind::Dir),
    ("links", "uno.jpg", Kind::File(UNO)),
    ("links", "self", Kind::Link("links")),
    ("links", "due.jpg", Kind::File(PHOTO)),
    ("links", "zeta.jpg", Kind::FileLink("links", "uno.jpg")),
    ("", "cut", Kind::Dir),
    ("cut", "a.jpg", Kind::File(PHOTO)),
    ("cut", "b.jpg", Kind::Broken(10)),
    ("cut", "c.jpg", Kind::File(PHOTO)),
    ("", "shared", Kind::Dir),
    ("shared", "a.jpg", Kind::File(PHOTO)),
    ("shared", ".a.jpg.eyecansee-new", Kind::File(b"being sent")),
    ("", "photos", Kind::Dir),
    ("photos", "album", Kind::Dir),
    ("photos/album", "x.jpg", Kind::File(PHOTO)),
    ("", "desk", Kind::Dir),
    ("desk", "album", Kind::Link("photos/album")),
    ("", "via", Kind::Link("photos/album")),
    ("", "other", Kind::Dir),
    ("other", "album", Kind::Dir),
    ("other/album", "y.jpg", Kind::File(PHOTO)),
    ("", "f1-from", Kind::Dir),
    ("f1-from", "album", Kind::Dir),
    ("f1-from/album", "2024", Kind::Dir),
    ("f1-from/album/2024", "x.jpg", Kind::File(PHOTO)),
    ("", "f1-to", Kind::Dir),
    ("f1-to", "album", Kind::Dir),
    ("f1-to/album", "2024", Kind::Link("f1-from/album/2024")),
    ("", "f2-from", Kind::Dir),
    ("f2-from", "album", Kind::Dir),
    ("f2-from/album", "2024", Kind::Dir),
    ("f2-from/album/2024", "x.jpg", Kind::File(PHOTO)),
    ("", "f2-to", Kind::Dir),
    ("f2-to", "album", Kind::Dir),
    ("f2-to/album", "2024", Kind::Link("f2-from/album/2024")),
    ("", "target", Kind::Dir),
    ("target", "precious.jpg", Kind::File(PHOTO)),
    ("", "pyftpdlib", Kind::Dir),
    ("pyftpdlib", "sub", Kind::Dir),
    ("pyftpdlib/sub", "b.jpg", Kind::File(PHOTO)),
    ("pyftpdlib", "link", Kind::Link("target")),
    ("", "proftpd-off", Kind::Dir),
    ("proftpd-off", "a.jpg", Kind::File(PHOTO)),
    ("proftpd-off", "link", Kind::Link("target")),
    ("", HIDDEN_LINK, Kind::Dir),
    (HIDDEN_LINK, "a.jpg", Kind::File(PHOTO)),
    (HIDDEN_LINK, ".hidden", Kind::Link("target")),
    ("", "pure-ftpd-b", Kind::Dir),
    ("pure-ftpd-b", "a.jpg", Kind::File(PHOTO)),
    ("pure-ftpd-b", "link", Kind::Link("target")),
    ("", "proftpd", Kind::Dir),
    ("proftpd", "a.jpg", Kind::File(PHOTO)),
    ("proftpd", "link", Kind::Link("target")),
    ("", "proftpd-slink", Kind::Dir),
    ("proftpd-slink", "a.jpg", Kind::File(PHOTO)),
    ("proftpd-slink", "link", Kind::Link("target")),
    ("", "pure-ftpd", Kind::Dir),
    ("pure-ftpd", "a.jpg", Kind::File(PHOTO)),
    ("pure-ftpd", "link", Kind::Link("target")),
    ("", REFUSED, Kind::Dir),
    (REFUSED, "a.jpg", Kind::File(PHOTO)),
    (REFUSED, "link", Kind::Link("target")),
    ("", UNREAD, Kind::Dir),
    (UNREAD, "sub", Kind::Dir),
    ("list-unread/sub", "b.jpg", Kind::File(PHOTO)),
    (UNREAD, "link", Kind::Link("target")),
    ("", "Foto [2024]", Kind::Dir),
    ("Foto [2024]", "in.jpg", Kind::File(PHOTO)),
    ("Foto [2024]", "link", Kind::Link("target")),
    ("", "Foto 0", Kind::Dir),
    ("Foto 0", "decoy0.jpg", Kind::File(PHOTO)),
    ("", "Foto 2", Kind::Dir),
    ("Foto 2", "decoy2.jpg", Kind::File(PHOTO)),
    ("", "Foto 4", Kind::Dir),
    ("Foto 4", "decoy4.jpg", Kind::File(PHOTO)),
    ("", "a*b", Kind::Dir),
    ("a*b", "star.jpg", Kind::File(PHOTO)),
    ("a*b", "link", Kind::Link("target")),
    ("", "axxb", Kind::Dir),
    ("axxb", "decoyx.jpg", Kind::File(PHOTO)),
    ("", "dup-off", Kind::Dir),
    ("dup-off", "real", Kind::Dir),
    ("dup-off/real", "x.jpg", Kind::File(PHOTO)),
    ("dup-off", "link", Kind::Link("dup-off/real")),
    ("", UNTOLD, Kind::Dir),
    (UNTOLD, "real", Kind::Dir),
    ("dup-untold/real", "x.jpg", Kind::File(PHOTO)),
    (UNTOLD, "link", Kind::Link("dup-untold/real")),
    ("", "dup-file", Kind::Dir),
    ("dup-file", "x.jpg", Kind::File(PHOTO)),
    ("dup-file", "l.jpg", Kind::FileLink("dup-file", "x.jpg")),
    ("", "dup-apache", Kind::Dir),
    ("dup-apache", "photo.jpg", Kind::File(followed::BIG)),
    ("dup-apache", "link.jpg", Kind::FileLink("dup-apache", "photo.jpg")),
    ("dup-apache", "copy.jpg", Kind::File(followed::BIG)),
    ("", "dup-apache-two", Kind::Dir),
    ("dup-apache-two", "photo.jpg", Kind::File(followed::BIG)),
    ("dup-apache-two", "link.jpg", Kind::FileLink("dup-apache-two", "photo.jpg")),
    ("", "dup-big", Kind::Dir),
    ("dup-big", "photo.jpg", Kind::File(followed::BIG)),
    ("dup-big", "link.jpg", Kind::FileLink("dup-big", "photo.jpg")),
    ("dup-big", "twin.jpg", Kind::File(followed::BIG)),
    ("", "dup-big-two", Kind::Dir),
    ("dup-big-two", "photo.jpg", Kind::File(followed::BIG)),
    ("dup-big-two", "link.jpg", Kind::FileLink("dup-big-two", "photo.jpg")),
    ("", "refuse", Kind::Dir),
    ("refuse", "free.jpg", Kind::File(PHOTO)),
    ("refuse", "taken.jpg", Kind::File(PHOTO)),
    ("", "refuse-to", Kind::Dir),
    ("refuse-to", "taken.jpg", Kind::File(ELSE)),
    ("", "unsaid", Kind::Dir),
    ("unsaid", "a.jpg", Kind::File(PHOTO)),
    ("unsaid", "sub", Kind::Dir),
    ("unsaid/sub", "b.jpg", Kind::File(PHOTO)),
    ("", "hush", Kind::Dir),
    ("hush", "a.jpg", Kind::File(PHOTO)),
    ("", "hush-back", Kind::Dir),
    ("hush-back", "b.jpg", Kind::File(PHOTO)),
    ("", "hush-to", Kind::Dir),
    ("hush-to", "a.jpg", Kind::File(ELSE)),
    ("hush-to", "b.jpg", Kind::File(ELSE)),
    ("", "stuck", Kind::Dir),
    ("stuck", "a.jpg", Kind::File(PHOTO)),
    ("", "stuck-to", Kind::Dir),
    ("stuck-to", "a.jpg", Kind::File(ELSE)),
    ("", "down", Kind::Dir),
    ("down", "a.jpg", Kind::File(PHOTO)),
    ("", "down-to", Kind::Dir),
    ("down-to", "a.jpg", Kind::File(ELSE)),
    ("", "dotless", Kind::Dir),
    ("dotless", "a.jpg", Kind::File(PHOTO)),
    ("", "dotless-to", Kind::Dir),
    ("dotless-to", "a.jpg", Kind::File(ELSE)),
    ("", "dotless-stuck", Kind::Dir),
    ("dotless-stuck", "a.jpg", Kind::File(PHOTO)),
    ("", "dotless-stuck-to", Kind::Dir),
    ("dotless-stuck-to", "a.jpg", Kind::File(ELSE)),
    ("", "dotless-dir", Kind::Dir),
    ("dotless-dir", ".album.eyecansee-moving", Kind::Dir),
    ("dotless-dir/.album.eyecansee-moving", "b.jpg", Kind::File(PHOTO)),
    ("", "caps", Kind::Dir),
    ("caps", "img_001.jpg", Kind::File(PHOTO)),
    ("caps", "photos", Kind::Dir),
    ("", "caps-dirs", Kind::Dir),
    ("caps-dirs", "Album", Kind::Dir),
    ("", "caps-odd", Kind::Dir),
    ("caps-odd", "gone", Kind::Link("nowhere")),
    ("caps-odd", "img_002.jpg", Kind::File(PHOTO)),
    ("", "caps-from", Kind::Dir),
    ("caps-from", "IMG_001.JPG", Kind::File(ELSE)),
    ("", "caps-ren", Kind::Dir),
    ("caps-ren", "a.jpg", Kind::File(PHOTO)),
    ("caps-ren", "b.jpg", Kind::File(ELSE)),
    ("", "caps-stuck", Kind::Dir),
    ("caps-stuck", "a.jpg", Kind::File(PHOTO)),
    ("", "caps-stuck-back", Kind::Dir),
    ("caps-stuck-back", "a.jpg", Kind::File(PHOTO)),
    ("", "caps-stuck-dir", Kind::Dir),
    ("caps-stuck-dir", "album", Kind::Dir),
    ("", IN_REFUSED, Kind::Dir),
    (IN_REFUSED, "a.jpg", Kind::File(ELSE)),
    ("", "pf", Kind::Dir),
    ("pf", "walk", Kind::Dir),
    ("pf/walk", "a.jpg", Kind::File(PHOTO)),
    ("pf/walk", "sub", Kind::Dir),
    ("pf/walk/sub", "b.jpg", Kind::File(PHOTO)),
    ("pf/walk", "sib", Kind::Dir),
    ("pf/walk/sib", "s.jpg", Kind::File(PHOTO)),
    ("pf/walk/sib", "deep", Kind::Link("pf/walk/sub")),
    ("pf/walk", "out", Kind::Link("pf/keep")),
    ("pf/walk", "self", Kind::Link("pf/walk")),
    ("pf/walk", "up", Kind::Link("pf")),
    ("pf/walk", "zsib", Kind::Link("pf/walk/sib")),
    ("pf", "keep", Kind::Dir),
    ("pf/keep", "k.jpg", Kind::File(PHOTO)),
    ("pf", "locked", Kind::Dir),
    ("pf/locked", "a.jpg", Kind::File(PHOTO)),
    ("pf/locked", "link", Kind::Link("pf/keep")),
    ("pf", "bits", Kind::Dir),
    ("pf/bits", "a.jpg", Kind::File(PHOTO)),
    ("pf/bits", "uid.jpg", Kind::File(PHOTO)),
    ("pf/bits", "gid", Kind::Dir),
    ("pf/bits/gid", "in.jpg", Kind::File(PHOTO)),
    ("pf/bits", "sticky", Kind::Dir),
    ("pf/bits/sticky", "in.jpg", Kind::File(PHOTO)),
    ("", "lf", Kind::Dir),
    ("lf", "a.jpg", Kind::File(PHOTO)),
    ("lf", "long.jpg", Kind::FileLink("lf-real", "long.jpg")),
    ("lf", "short.jpg", Kind::FileLink("lf-real", "short.jpg")),
    ("lf", ".dot.jpg", Kind::FileLink("lf-real", "long.jpg")),
    ("", "lf-real", Kind::Dir),
    ("lf-real", "long.jpg", Kind::File(UNO)),
    ("lf-real", "short.jpg", Kind::File(PHOTO)),
    ("nosize", "lk", Kind::Dir),
    ("nosize/lk", "l.jpg", Kind::FileLink("lf-real", "long.jpg")),
    ("", "ve", Kind::Dir),
    ("ve", "empty", Kind::Dir),
    ("ve", "more", Kind::Dir),
    ("ve/more", "deep", Kind::Dir),
    ("", "rb", Kind::Dir),
    ("rb", "keep", Kind::Dir),
    ("rb/keep", "k.jpg", Kind::File(PHOTO)),
    ("rb", "out", Kind::Dir),
    ("rb/out", "gone", Kind::Link("nowhere")),
    ("rb/out", "o.jpg", Kind::File(PHOTO)),
    ("rb", ".EyeCanSee-trash", Kind::Dir),
    ("rb/.EyeCanSee-trash", "tr", Kind::Dir),
    ("rb/.EyeCanSee-trash/tr", "t.jpg", Kind::File(PHOTO)),
    ("rb/.EyeCanSee-trash/tr", "gone", Kind::Link("nowhere")),
    ("rb/.EyeCanSee-trash/tr", "live", Kind::Link("rb/keep")),
    ("rb/.EyeCanSee-trash", "dead.jpg", Kind::FileLink("nowhere", "x.jpg")),
    ("rb/.EyeCanSee-trash", "zz.jpg", Kind::File(PHOTO)),
    ("rb", "told-no", Kind::Dir),
    ("rb/told-no", "n.jpg", Kind::File(PHOTO)),
    ("rb", "told-no-link", Kind::Dir),
    ("rb/told-no-link", "n.jpg", Kind::File(PHOTO)),
    ("rb/told-no-link", "gone", Kind::Link("nowhere")),
    ("", "rb-off", Kind::Dir),
    ("rb-off", "keep", Kind::Dir),
    ("rb-off/keep", "k.jpg", Kind::File(PHOTO)),
    ("rb-off", "out", Kind::Dir),
    ("rb-off/out", "gone", Kind::Link("nowhere")),
    ("rb-off/out", "o.jpg", Kind::File(PHOTO)),
    ("rb-off", "deep", Kind::Dir),
    ("rb-off/deep", "d.jpg", Kind::File(PHOTO)),
    ("rb-off/deep", "sub", Kind::Dir),
    ("rb-off/deep/sub", "gone", Kind::Link("nowhere")),
    ("rb-off", ".EyeCanSee-trash", Kind::Dir),
    ("rb-off/.EyeCanSee-trash", "tr", Kind::Dir),
    ("rb-off/.EyeCanSee-trash/tr", "t.jpg", Kind::File(PHOTO)),
    ("rb-off/.EyeCanSee-trash/tr", "gone", Kind::Link("nowhere")),
    ("rb-off/.EyeCanSee-trash/tr", "live", Kind::Link("rb-off/keep")),
    ("rb-off/.EyeCanSee-trash", "zz.jpg", Kind::File(PHOTO)),
    ("", "nosize", Kind::Dir),
    ("nosize", "b.jpg", Kind::File(PHOTO)),
    ("", "nosize-xmp", Kind::Dir),
    ("nosize-xmp", "s.jpg", Kind::File(PHOTO)),
    ("nosize-xmp", "s.jpg.xmp", Kind::File(b"")),
    ("nosize-xmp", "big.jpg", Kind::File(PHOTO)),
    ("nosize-xmp", "big.jpg.xmp", Kind::File(b"")),
    ("", "syn", Kind::Dir),
    ("syn", "keep", Kind::Dir),
    ("syn/keep", "target", Kind::Dir),
    ("syn/keep/target", "precious.jpg", Kind::File(PHOTO)),
    ("syn", "top", Kind::Dir),
    ("syn/top", "a.jpg", Kind::File(PHOTO)),
    ("syn/top", "link", Kind::Link("syn/keep/target")),
    ("syn/top", "relative-link", Kind::Link("syn/keep/target")),
    ("syn/top", "self", Kind::Link("syn/top")),
    ("syn/top", "real", Kind::Dir),
    ("syn/top/real", "r.jpg", Kind::File(PHOTO)),
    ("syn/top/real", "relative-up", Kind::Link("syn/top")),
    ("syn", "pair", Kind::Dir),
    ("syn/pair", "real", Kind::Dir),
    ("syn/pair/real", "p.jpg", Kind::File(PHOTO)),
    ("syn/pair", "twin", Kind::Link("syn/pair/real")),
    ("syn", "plain", Kind::Dir),
    ("syn/plain", "sub", Kind::Dir),
    ("syn/plain/sub", "s.jpg", Kind::File(PHOTO)),
    ("syn", ".EyeCanSee-trash", Kind::Dir),
    ("syn/.EyeCanSee-trash", "gone", Kind::Dir),
    ("syn/.EyeCanSee-trash/gone", "g.jpg", Kind::File(PHOTO)),
    ("syn/.EyeCanSee-trash/gone", "link", Kind::Link("syn/keep/target")),
    ("syn/.EyeCanSee-trash", "link", Kind::Link("syn/keep/target")),
    ("", "vs-trash", Kind::Dir),
    ("vs-trash", ".EyeCanSee-trash", Kind::Dir),
    ("vs-trash/.EyeCanSee-trash", "a.jpg", Kind::File(PHOTO)),
    ("vs-trash/.EyeCanSee-trash", "sub", Kind::Dir),
    ("vs-trash/.EyeCanSee-trash/sub", "b.jpg", Kind::File(PHOTO)),
    ("", "vs-trash-link", Kind::Dir),
    ("vs-trash-link", ".EyeCanSee-trash", Kind::Link("target")),
    ("", NO_A, Kind::Dir),
    (NO_A, ".EyeCanSee-trash", Kind::Dir),
    ("vs-no-a/.EyeCanSee-trash", "a.jpg", Kind::File(PHOTO)),
    ("", "vs-hidden", Kind::Dir),
    ("vs-hidden", ".album", Kind::Dir),
    ("vs-hidden/.album", "c.jpg", Kind::File(PHOTO)),
    ("", "hname", Kind::Dir),
    ("hname", "x.jpg", Kind::File(PHOTO)),
    ("hname", ".x.jpg", Kind::File(ELSE)),
    ("", "hname-from", Kind::Dir),
    ("hname-from", ".x.jpg", Kind::File(PHOTO)),
    ("", "hname-bin", Kind::Dir),
    ("hname-bin", ".x.jpg", Kind::File(ELSE)),
    ("hname-bin", ".x (2).jpg", Kind::File(ELSE)),
    ("hname-bin", ".EyeCanSee-trash", Kind::Dir),
    ("hname-bin/.EyeCanSee-trash", ".x.jpg", Kind::File(PHOTO)),
    ("", "hname-dir", Kind::Dir),
    ("hname-dir", "d", Kind::Dir),
    ("hname-dir/d", "a.jpg", Kind::File(PHOTO)),
    ("hname-dir", ".album", Kind::Dir),
    ("hname-dir/.album", "in.jpg", Kind::File(ELSE)),
    ("", "hname-save", Kind::Dir),
    ("hname-save", "a.jpg", Kind::File(PHOTO)),
    ("hname-save", ".a.jpg.eyecansee-old", Kind::File(ELSE)),
    ("hname-save", ".EyeCanSee-trash", Kind::Dir),
    ("", "hname-again", Kind::Dir),
    ("hname-again", "a.jpg", Kind::File(PHOTO)),
    ("hname-again", ".a.jpg.eyecansee-aside", Kind::File(ELSE)),
    ("", "old-left", Kind::Dir),
    ("old-left", "a.jpg", Kind::File(PHOTO)),
    ("old-left", ".a.jpg.eyecansee-old", Kind::File(ELSE)),
    ("old-left", ".EyeCanSee-trash", Kind::Dir),
    ("", "hname-kept", Kind::Dir),
    ("hname-kept", ".x.jpg", Kind::File(ELSE)),
    ("hname-kept", ".x (edited).jpg", Kind::File(ELSE)),
    ("", "hname-lost", Kind::Dir),
    ("hname-lost", "a.jpg", Kind::File(PHOTO)),
    ("", "hname-undo", Kind::Dir),
    ("hname-undo", "a.jpg", Kind::File(PHOTO)),
    ("", "hname-gone", Kind::Dir),
    ("hname-gone", "a.jpg", Kind::File(PHOTO)),
    ("", "bin-no", Kind::Dir),
    ("bin-no", "x.jpg", Kind::File(ELSE)),
    ("bin-no", ".EyeCanSee-trash", Kind::Dir),
    ("bin-no/.EyeCanSee-trash", "x.jpg", Kind::File(PHOTO)),
    ("", "bin-lost", Kind::Dir),
    ("bin-lost", "x.jpg", Kind::File(ELSE)),
    ("bin-lost", ".EyeCanSee-trash", Kind::Dir),
    ("bin-lost/.EyeCanSee-trash", "x.jpg", Kind::File(PHOTO)),
    ("", "bin-gone", Kind::Dir),
    ("bin-gone", "x.jpg", Kind::File(ELSE)),
    ("bin-gone", ".EyeCanSee-trash", Kind::Dir),
    ("bin-gone/.EyeCanSee-trash", "x.jpg", Kind::File(PHOTO)),
    ("", "bin-link", Kind::Dir),
    ("bin-link", "x.jpg", Kind::Link("photos/album")),
    ("bin-link", ".EyeCanSee-trash", Kind::Dir),
    ("bin-link/.EyeCanSee-trash", "x.jpg", Kind::File(PHOTO)),
    ("", "bin-link-ok", Kind::Dir),
    ("bin-link-ok", "x.jpg", Kind::Link("photos/album")),
    ("bin-link-ok", ".EyeCanSee-trash", Kind::Dir),
    ("bin-link-ok/.EyeCanSee-trash", "x.jpg", Kind::File(PHOTO)),
    ("", "bin-pair", Kind::Dir),
    ("bin-pair", "r.CR2", Kind::File(ELSE)),
    ("bin-pair", "r.CR2.xmp", Kind::File(ELSE)),
    ("bin-pair", ".EyeCanSee-trash", Kind::Dir),
    ("bin-pair/.EyeCanSee-trash", "r.CR2", Kind::File(PHOTO)),
    ("bin-pair/.EyeCanSee-trash", "r.CR2.xmp", Kind::File(PHOTO)),
    ("", "hname-aside", Kind::Dir),
    ("hname-aside", "x.jpg", Kind::File(ELSE)),
    ("", "sp", Kind::Dir),
    ("sp", " x", Kind::Dir),
    ("sp/ x", "in.jpg", Kind::File(PHOTO)),
    ("sp", "x", Kind::Link("target")),
    ("", "tsp", Kind::Dir),
    ("tsp", "x", Kind::Link("target")),
    ("tsp", "x ", Kind::Dir),
    ("tsp/x ", "in.jpg", Kind::File(PHOTO)),
    ("", "hsp", Kind::Dir),
    ("hsp", " .x", Kind::Dir),
    ("hsp/ .x", "in.jpg", Kind::File(PHOTO)),
    ("hsp", ".x", Kind::Link("target")),
    ("", "arr", Kind::Dir),
    ("arr", "a", Kind::Dir),
    ("arr/a", "in.jpg", Kind::File(PHOTO)),
    ("arr", "a -> b", Kind::Link("target")),
    ("", "arr2", Kind::Dir),
    ("arr2", "a", Kind::Link("target")),
    ("arr2", "a -> b", Kind::Dir),
    ("arr2/a -> b", "in.jpg", Kind::File(PHOTO)),
    ("", "arr-file", Kind::Dir),
    ("arr-file", "x.jpg", Kind::File(PHOTO)),
    ("arr-file", "x.jpg -> y.jpg", Kind::FileLink("lf-real", "short.jpg")),
    ("", SIZED, Kind::Dir),
    (SIZED, "a", Kind::Dir),
    ("sized/a", "in.jpg", Kind::File(PHOTO)),
    (SIZED, "a -> b", Kind::Link("target")),
    (SIZED, "x.jpg", Kind::File(PHOTO)),
    (SIZED, "x.jpg -> y.jpg", Kind::FileLink("lf-real", "short.jpg")),
    ("", "cs", Kind::Dir),
    ("cs", "X", Kind::Dir),
    ("cs/X", "in.jpg", Kind::File(PHOTO)),
    ("cs", "x", Kind::Link("target")),
    ("", GO_ODD, Kind::Dir),
    (GO_ODD, "a", Kind::Dir),
    ("go-odd/a", "in.jpg", Kind::File(PHOTO)),
    (GO_ODD, "a -> b", Kind::Link("target")),
    ("", "semi", Kind::Dir),
    ("semi", "a;x", Kind::Dir),
    ("semi/a;x", "in.jpg", Kind::File(PHOTO)),
    ("semi", "x", Kind::Link("target")),
    ("", "lsp", Kind::Dir),
    ("lsp", "a.jpg", Kind::File(PHOTO)),
    ("lsp", " x", Kind::Dir),
    ("lsp/ x", "in.jpg", Kind::File(PHOTO)),
    ("", "fsp", Kind::Dir),
    ("fsp", "x.jpg", Kind::File(PHOTO)),
    ("fsp", " x.jpg", Kind::File(UNO)),
    ("", "fsp-trash", Kind::Dir),
    ("fsp-trash", "x.jpg", Kind::File(PHOTO)),
    ("fsp-trash", " x.jpg", Kind::File(UNO)),
    ("fsp-trash", ".EyeCanSee-trash", Kind::Dir),
    ("", "fsp-alone", Kind::Dir),
    ("fsp-alone", " x.jpg", Kind::File(UNO)),
    ("", "pad", Kind::Dir),
    ("pad", "x.jpg", Kind::File(PHOTO)),
    ("pad", "sub", Kind::Dir),
    ("", "pad-two", Kind::Dir),
    ("pad-two", "x.jpg", Kind::File(PHOTO)),
    ("pad-two", " x.jpg", Kind::File(UNO)),
    ("", "pad-years", Kind::Dir),
    ("pad-years", "x.jpg", Kind::File(PHOTO)),
    ("pad-years", "y.jpg", Kind::File(PHOTO)),
    ("nosize", "two", Kind::Dir),
    ("nosize/two", " x.jpg", Kind::File(PHOTO)),
    ("nosize/two", "  x.jpg", Kind::File(UNO)),
    ("", "end-space", Kind::Dir),
    ("end-space", "foto.jpg ", Kind::File(UNO)),
    ("", "end-space-list", Kind::Dir),
    ("end-space-list", "foto.jpg ", Kind::File(UNO)),
    ("", "end-space-two", Kind::Dir),
    ("end-space-two", "foto.jpg", Kind::File(PHOTO)),
    ("end-space-two", "foto.jpg ", Kind::File(UNO)),
    ("", "deep", Kind::Dir),
    ("deep", "first.jpg", Kind::File(PHOTO)),
    ("", "annsrv", Kind::Dir),
    ("annsrv", "slow-up.jpg", Kind::File(UNO)),
    ("annsrv", "held-up.jpg", Kind::File(UNO)),
];

/// The folders one inside another in `/deep/`, each named "a", here and on the fake SFTP server
/// (audit 30/12 T30c.2): a hostile server has no end of them, these end so that a client that goes
/// down them all harms nothing.
const DEEP: usize = 100;

/// Whether the real folder `dir` is `/deep/` or one below it, with another "a" in it.
pub(crate) fn deeper(dir: &str) -> bool {
    dir.strip_prefix("deep").is_some_and(|below| below.len() < DEEP * 2 && below.split("/a").all(str::is_empty))
}

/// The folder where a move from elsewhere and a file sent are refused (TFD).
pub const IN_REFUSED: &str = "in-refused";

/// The greeting of a server that refuses an RMD without saying why, as vsftpd (FTPDETTO).
pub const NO_REASON: &str = "made-up server of few words";

/// The folders whose names are found with other capitals too (#433).
const CAPS: &[&str] = &["caps", "caps-dirs", "caps-odd", "caps-ren", "caps-stuck", "caps-stuck-back", "caps-stuck-dir"];

/// What the rename of an original put aside meets in the folders of MNT (`fault`).
enum Fault {
    /// "550 not renamed".
    Refused,
    /// Renamed, then the connection closed without an answer.
    HungUp,
    /// Not renamed, the connection closed without an answer, and no new one answered.
    Gone,
}

/// What a server does in place of an answer (`Seen::stops`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop {
    /// Nothing, the connection left open.
    Silent,
    /// It closes the connection, and lets no new one in (`Seen::gone`).
    Gone,
}

/// An item as `ITEMS` has it: its real folder and its name.
type Key = (String, String);

/// The real path of an item of `ITEMS`.
fn real_path((dir, name): &Key) -> String {
    if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") }
}

/// What the client did: the folders listed, in order, and the items deleted.
#[derive(Default)]
pub struct Seen {
    pub listed: Mutex<Vec<String>>,
    /// Each item of `ITEMS` deleted.
    removed: Mutex<HashSet<Key>>,
    /// The items renamed: where each is now (real folder, name), and which item of `ITEMS` it is.
    moved: Mutex<HashMap<Key, Key>>,
    /// The path of every STOR, in order.
    pub stors: Mutex<Vec<String>>,
    /// The files sent and not deleted, by path, with what arrived of them.
    pub stored: Mutex<HashMap<String, Vec<u8>>>,
    /// A folder of this computer whose files the server gives as `/disk/<name>` (SIZE, RETR).
    pub disk: Mutex<Option<std::path::PathBuf>>,
    /// `/disk/` has MLSD and MLST, with the dates of its files.
    pub disk_dated: std::sync::atomic::AtomicBool,
    /// Control connections the client opened.
    pub connections: AtomicUsize,
    /// The folders of MNT whose fault came once already (`fault`).
    faulted: Mutex<HashSet<&'static str>>,
    /// The server is gone (`Fault::Gone`): a new connection is closed at once. Set to false by a
    /// test, it is back.
    pub gone: std::sync::atomic::AtomicBool,
    /// As a server over a network: every answer waits this long (a round trip), and the files of
    /// `disk` are sent at these bytes a second.
    pub pace: Mutex<Option<(std::time::Duration, u64)>>,
    /// RETR of the files of `disk`, and their bytes sent.
    pub retrs: AtomicUsize,
    pub sent: std::sync::atomic::AtomicU64,
    /// Not 0: of a file of `disk` no more than these bytes are sent until the client closes the data
    /// connection, as one that wants no more of it does.
    pub hold: std::sync::atomic::AtomicU64,
    /// The transfers of `disk` the client cut before their end ("426").
    pub cuts: AtomicUsize,
    /// Every SIZE and CWD, with its path, in order.
    pub asked: Mutex<Vec<String>>,
    /// The server stopped answering (a STOR of `mute-up`): neither the connections open nor new ones.
    pub mute: std::sync::atomic::AtomicBool,
    /// The path of every DELE, in order.
    pub deles: Mutex<Vec<String>>,
    /// QUIT is never answered.
    pub no_bye: std::sync::atomic::AtomicBool,
    /// The command (SIZE or CWD) that is not answered, and what happens instead (FTPCOL).
    pub stops: Mutex<Option<(&'static str, Stop)>>,
    /// Every folder listed as ProFTPD lists it, "." and ".." too (`fake/proftpd.rs`), as a server
    /// whose listings tell a link from a folder (B2C, 19/12).
    pub tells: std::sync::atomic::AtomicBool,
    /// What the server says after "220" on a new connection, its name ("test server" if none):
    /// one that names a server whose LIST writes every link as one (`tree::lists_links`).
    pub greeting: Mutex<Option<&'static str>>,
    /// How `/syn/` answers (`fake/synology.rs`).
    pub syn: Mutex<synology::Syn>,
    /// The pieces of `/slow/a.png`, `/slow-list/` and `/mute-list/`, given by the test.
    pub steps: crate::test_wait::Steps,
    /// The lines of FEAT; none, the server does not know it (`fake/dated.rs`).
    pub features: Mutex<&'static [&'static str]>,
    /// The date MFMT gave to each file sent, as it was written, by path.
    pub dated: Mutex<HashMap<String, String>>,
    /// Every FEAT and MFMT asked, in order.
    pub date_asks: Mutex<Vec<String>>,
}

impl Seen {
    /// The names in the folder `path` (links followed), as LIST gives them.
    pub fn names(&self, path: &str) -> Vec<String> {
        self.folder(path).map(|dir| self.children(&dir).into_iter().map(|(n, _)| n).collect()).unwrap_or_default()
    }

    /// Whether the item `name` of the real folder `dir` of `ITEMS` was deleted.
    pub fn deleted(&self, dir: &str, name: &str) -> bool {
        self.removed.lock().unwrap().contains(&(dir.to_string(), name.to_string()))
    }

    /// What is at `name` of the real folder `dir`, unless deleted or renamed away: its kind and
    /// which item of `ITEMS` it is.
    fn found(&self, dir: &str, name: &str) -> Option<(&'static Kind, Key)> {
        let key = (dir.to_string(), self.as_there(dir, name));
        let original = {
            let moved = self.moved.lock().unwrap();
            match moved.get(&key) {
                Some(original) => original.clone(),
                None if moved.values().any(|o| *o == key) => return None,
                None => key,
            }
        };
        if self.removed.lock().unwrap().contains(&original) {
            return None;
        }
        if deeper(&original.0) && original.1 == "a" {
            return Some((&Kind::Dir, original));
        }
        let kind = ITEMS.iter().find(|(d, n, _)| *d == original.0 && *n == original.1).map(|(_, _, k)| k)?;
        Some((kind, original))
    }

    /// `name` as the real folder `dir` has it: in `CAPS` the name there with other capitals. The
    /// name itself first, and a name renamed in comes before one of `ITEMS` renamed away (#434:
    /// "a.jpg" renamed "A.JPG" is there as "A.JPG").
    fn as_there(&self, dir: &str, name: &str) -> String {
        if !CAPS.contains(&dir) {
            return name.to_string();
        }
        let moved = self.moved.lock().unwrap();
        let away = |n: &str| moved.values().any(|o| o.0 == dir && o.1 == n) && !moved.contains_key(&(dir.to_string(), n.to_string()));
        let keys = moved.keys().filter(|k| k.0 == dir).map(|k| k.1.clone());
        let there: Vec<String> = keys.chain(ITEMS.iter().filter(|(d, n, _)| *d == dir && !away(n)).map(|(_, n, _)| n.to_string())).collect();
        let found = there.iter().find(|n| *n == name).or_else(|| there.iter().find(|n| n.eq_ignore_ascii_case(name)));
        found.cloned().unwrap_or_else(|| name.to_string())
    }

    /// The item `name` of the real folder `dir`, unless deleted or renamed away.
    fn item(&self, dir: &str, name: &str) -> Option<&'static Kind> {
        self.found(dir, name).map(|(kind, _)| kind)
    }

    /// The files of `/disk/`, with their sizes now, and of `/long/`, with the size it declares
    /// (SPG, 24/12); `None` of any other folder.
    fn live(&self, dir: &str) -> Option<Vec<(String, u64)>> {
        match dir {
            "disk" => {
                let files = std::fs::read_dir(self.disk.lock().unwrap().as_ref()?).ok()?.flatten();
                Some(files.filter_map(|f| Some((f.file_name().into_string().ok()?, f.metadata().ok().filter(|m| m.is_file())?.len()))).collect())
            }
            "long" => Some(vec![(session::LONG.rsplit('/').next()?.to_string(), session::DECLARED as u64)]),
            _ => None,
        }
    }

    /// The names and kinds of what the real folder `dir` holds, renamed items too.
    fn children(&self, dir: &str) -> Vec<(String, &'static Kind)> {
        let moved: Vec<String> = self.moved.lock().unwrap().keys().filter(|k| k.0 == dir).map(|k| k.1.clone()).collect();
        let mut seen = HashSet::new();
        let names = ITEMS.iter().filter(|(d, _, _)| *d == dir).map(|(_, n, _)| n.to_string()).chain(deeper(dir).then(|| "a".to_string())).chain(moved);
        // A name of `ITEMS` that is there with other capitals (renamed) is listed as it is there.
        names.filter(|n| seen.insert(n.clone()) && self.as_there(dir, n) == *n).filter_map(|n| self.item(dir, &n).map(|k| (n, k))).collect()
    }

    /// An item listed with a name that holds a path (audit 2.3), at the path the client makes
    /// with it ("/album/../victim.txt").
    fn verbatim(&self, path: &str) -> Option<&'static Kind> {
        ITEMS.iter().find(|(d, n, _)| n.contains('/') && format!("/{d}/{n}") == path).map(|(_, _, k)| k)
    }

    /// The real path of the folder `path`, links followed; `None`: not a folder, or through too
    /// many links.
    fn folder(&self, path: &str) -> Option<String> {
        if self.live(path.trim_matches('/')).is_some() {
            return Some(path.trim_matches('/').to_string());
        }
        let (mut real, mut links) = (String::new(), 0);
        for part in path.split('/').filter(|p| !p.is_empty() && *p != ".") {
            real = match self.found(&real, part)? {
                (Kind::Dir, original) => real_path(&original),
                // Only to what is there.
                (Kind::Link(to), _) => {
                    links += 1;
                    self.folder(to)?
                }
                (Kind::File(_) | Kind::FileLink(..) | Kind::Broken(_), _) => return None,
            };
        }
        (links <= LINKS).then_some(real)
    }

    /// The real folder holding the last item of `path`, and its name.
    fn split<'a>(&self, path: &'a str) -> Option<(String, &'a str)> {
        let (parent, name) = path.trim_end_matches('/').rsplit_once('/')?;
        Some((self.folder(parent)?, name))
    }

    /// The lines of LIST for a folder; in `GO` as SFTPGo writes them; in `UNREAD` a link with a
    /// date in another form; in `OFF` a link to a folder as a folder.
    fn listing(&self, path: &str) -> Option<String> {
        let dir = self.folder(path)?;
        if let Some(files) = self.live(&dir) {
            return Some(files.iter().map(|(name, size)| format!("-rw-r--r--    1 me       users    {size:>10} Oct 30 09:10 {name}\r\n")).collect());
        }
        if synology::here(&dir) {
            return Some(self.list_synology(&dir));
        }
        let dotless = DOTLESS.contains(&dir.as_str());
        let lines = self.children(&dir).into_iter().filter(|(name, kind)| !(dotless && name.starts_with('.') || broken::off(&dir) && self.dangling(kind))).map(|(name, kind)| line(&dir, &name, kind));
        Some(lines.collect())
    }

    /// The answer to LIST `path`, as ProFTPD gives it (16/12, FTL): the last name read as a
    /// pattern. The other items of its folder it finds come as items, with their paths ("/Foto 0"
    /// for "/Foto [2024]"); then, if the name finds itself ("a*b"), its folder, under a line with
    /// its path. A pattern that finds nothing else lists the folder of that name ("Solo [7]").
    pub(super) fn list_answer(&self, path: &str) -> Option<String> {
        let whole = path.trim_end_matches('/');
        let (parent, name) = whole.rsplit_once('/').unwrap_or(("", whole));
        let Some(dir) = self.folder(parent).filter(|_| glob::pattern(name)) else { return self.listing(path) };
        let others: Vec<String> = self.children(&dir).into_iter().filter(|(n, _)| n != name && glob::finds(name, n)).map(|(n, k)| line(&dir, &format!("{parent}/{n}"), k)).collect();
        if others.is_empty() {
            return self.listing(path);
        }
        let own = glob::finds(name, name).then(|| self.listing(path)).flatten().map(|l| format!("\r\n{whole}:\r\n{l}"));
        Some(others.concat() + &own.unwrap_or_default())
    }

    /// The lines of MLSD for a folder of `GO` or of `DIALECTS`; `None` elsewhere (no MLSD there).
    fn mlsd(&self, path: &str) -> Option<String> {
        let dir = self.folder(path)?;
        if dir == "disk" && self.disk_dated.load(Ordering::SeqCst) {
            let files: String = self.live(&dir)?.iter().filter_map(|(name, _)| self.disk_facts(&format!("/disk/{name}"), name)).collect();
            return Some(self.mlsd_proftpd(&dir) + &files);
        }
        if synology::here(&dir) {
            return Some(self.mlsd_synology(&dir));
        }
        if proftpd::faithful(&dir) || self.tells.load(Ordering::SeqCst) {
            return Some(self.mlsd_proftpd(&dir));
        }
        if followed::here(&dir) {
            return Some(self.mlsd_followed(&dir));
        }
        if let Some((_, link)) = DIALECTS.iter().find(|(d, _)| *d == dir) {
            return Some(self.mlsd_as(&dir, link));
        }
        let dir = Some(dir).filter(|d| d == GO || d == GO_ODD)?;
        let lines = self.children(&dir).into_iter().map(|(name, kind)| match kind {
            Kind::Dir => format!("Type=dir;Size=0;Modify=20261121082501; {name}\r\n"),
            Kind::File(c) => format!("Type=file;Size={};Modify=20261121082501; {name}\r\n", c.len()),
            Kind::Broken(size) => format!("Type=file;Size={size};Modify=20261121082501; {name}\r\n"),
            Kind::Link(_) | Kind::FileLink(..) => format!("Type=file;Size={};Modify=20261121082504; {name}\r\n", link_size(kind)),
        });
        Some(lines.collect())
    }

    /// The lines of MLSD of a folder of `DIALECTS`, as its server writes them: `link` the fact
    /// `type` of a link to a folder; a link followed (`dir`) has the `unique` of where it leads.
    fn mlsd_as(&self, dir: &str, link: &str) -> String {
        let line = |kind: &Kind, name: &str| match kind {
            Kind::Dir => format!("modify=20261203100000;perm=elcmdf;type=dir;unique=803g{:x}; {name}\r\n", name.len()),
            Kind::File(c) => format!("modify=20261203100000;perm=radfw;size={};type=file;unique=803g1{:x}; {name}\r\n", c.len(), name.len()),
            Kind::Link(to) if link == "dir" => format!("modify=20261203100000;perm=elcmdf;type=dir;unique=803g{:x}; {name}\r\n", to.len()),
            Kind::Link(to) => format!("modify=20261203100000;size={};type={link};unique=803g2{:x};UNIX.mode=0777; {name}\r\n", to.len() + 1, name.len()),
            Kind::FileLink(..) | Kind::Broken(_) => unreachable!("not in the folders of DIALECTS"),
        };
        self.children(dir).into_iter().map(|(name, kind)| line(kind, &name)).collect()
    }

    /// The answer to MLST `path` where it or its folder has MLSD (`has_mlst`): the facts of the item, its
    /// `unique` that of where it really is (a link followed, as ProFTPD gives it). `None`: no
    /// MLST there, or nothing at `path`.
    pub(super) fn mlst(&self, path: &str) -> Option<String> {
        if let Some(answer) = self.mlst_synology(path) {
            return Some(answer);
        }
        let (dir, name) = self.split(path)?;
        if !self.has_mlst(path) {
            return None;
        }
        if let Some(facts) = self.disk_facts(path, path) {
            return Some(format!("250-Start of list for {path}\r\n {facts}250 End of list"));
        }
        if followed::here(&dir) {
            let lines = self.mlsd_followed(&dir);
            let facts = lines.lines().find(|l| l.ends_with(&format!("; {name}")))?;
            return Some(format!("250-Start of list for {path}\r\n {facts}\r\n250 End of list"));
        }
        let unique = match self.folder(path) {
            Some(real) => format!("d{real}"),
            None => format!("f{}", real_path(&self.found(&dir, name)?.1)),
        };
        let unique: String = unique.bytes().map(|b| format!("{b:02x}")).collect();
        Some(format!("250-Start of list for {path}\r\n modify=20261203100000;type=file;unique={unique}; {path}\r\n250 End of list"))
    }

    /// The facts of the file `path` of `disk`, under `name`.
    fn disk_facts(&self, path: &str, name: &str) -> Option<String> {
        let meta = self.disk_file(path)?.metadata().ok()?;
        let date = jiff::Timestamp::try_from(meta.modified().ok()?).ok()?.strftime("%Y%m%d%H%M%S");
        Some(format!("type=file;size={};modify={date}; {name}\r\n", meta.len()))
    }

    /// Whether `path`, or the folder holding it, has MLSD, and so MLST (`mlst`).
    pub(super) fn has_mlst(&self, path: &str) -> bool {
        let parent = path.trim_end_matches('/').rsplit_once('/').map_or("", |(d, _)| d);
        self.mlsd(parent).is_some() || self.mlsd(path).is_some()
    }

    /// The size of a file that cannot be read (`Kind::Broken`).
    fn broken(&self, path: &str) -> Option<usize> {
        match self.split(path).and_then(|(dir, name)| self.item(&dir, name))? {
            Kind::Broken(size) => Some(*size),
            _ => None,
        }
    }

    /// The file an item is, a link to a file followed; `None`: not a file.
    /// The bytes of a file: one sent (`stored`), one of `ITEMS` (`content`) or one of `disk`.
    fn bytes(&self, path: &str) -> Option<std::borrow::Cow<'static, [u8]>> {
        if let Some(sent) = self.stored.lock().unwrap().get(path) {
            return Some(sent.clone().into());
        }
        if let Some(c) = self.content(path) {
            return Some(c.into());
        }
        std::fs::read(self.disk_file(path)?).ok().map(Into::into)
    }

    /// The file of `disk` a path names.
    fn disk_file(&self, path: &str) -> Option<std::path::PathBuf> {
        let name = path.trim_start_matches('/').strip_prefix("disk/")?;
        Some(self.disk.lock().unwrap().as_ref()?.join(name))
    }

    fn content(&self, path: &str) -> Option<&'static [u8]> {
        let kind = self.split(path).and_then(|(dir, name)| self.item(&dir, name)).or_else(|| self.verbatim(path))?;
        match kind {
            Kind::File(c) => Some(c),
            Kind::FileLink(d, n) => match self.item(d, n)? {
                Kind::File(c) => Some(c),
                _ => None,
            },
            _ => None,
        }
    }

    /// DELE of a file or a link, RMD of an empty folder: whether it went.
    fn delete(&self, path: &str, folder: bool) -> bool {
        if let Some(file) = self.disk_file(path) {
            return !folder && std::fs::remove_file(file).is_ok();
        }
        if !folder && self.stored.lock().unwrap().remove(path).is_some() {
            return true;
        }
        let Some((dir, name)) = self.split(path) else { return false };
        let empty = || self.folder(path).is_some_and(|real| self.children(&real).is_empty());
        let Some((kind, original)) = self.found(&dir, name) else { return false };
        let deletable = match kind {
            Kind::Dir => folder && empty(),
            _ => !folder,
        };
        deletable && self.removed.lock().unwrap().insert(original)
    }

    /// The answer to RNFR `path`; `renaming`: the item to rename, if it is there.
    fn rename_from(&self, path: &str, renaming: &mut Option<String>) -> &'static str {
        let there = self.split(path).is_some_and(|(dir, name)| self.item(&dir, name).is_some()) || self.stored.lock().unwrap().contains_key(path);
        *renaming = there.then(|| path.to_string());
        if there { "350 ready for the new name" } else { "550 no such item" }
    }

    /// The answer to RNTO `path`, after RNFR (`renaming`).
    fn rename_to(&self, path: &str, renaming: &mut Option<String>) -> &'static str {
        match renaming.take() {
            Some(from) if self.rename(&from, path) => "250 renamed",
            _ => "550 not renamed",
        }
    }

    /// The fault RNTO `to` meets after RNFR `from` in the folders of MNT (#424), aside: the name
    /// `to` that of an original put aside; back: the name `from` that one.
    fn fault(&self, from: &str, to: &str) -> Option<Fault> {
        let aside = |p: &str| p.ends_with(".eyecansee-moving");
        let folder = |p: &str| p.trim_start_matches('/').split('/').next().unwrap_or("").to_string();
        if folder(to) == IN_REFUSED && folder(from) != IN_REFUSED {
            return Some(Fault::Refused);
        }
        if folder(to) == "caps-stuck" && from.contains(".eyecansee-rename-") && !to.ends_with("/a.jpg") {
            return Some(Fault::Refused);
        }
        if matches!(folder(to).as_str(), "caps-stuck-back" | "caps-stuck-dir") && from.contains(".eyecansee-rename-") {
            return Some(Fault::Refused);
        }
        let from_bin = from.contains("/.EyeCanSee-trash/");
        let (always, once) = match folder(to).as_str() {
            "refuse" if aside(to) => (true, Fault::Refused),
            "hush" if aside(to) => (false, Fault::HungUp),
            "hush-back" if aside(from) => (false, Fault::HungUp),
            "stuck" if aside(from) => (false, Fault::Refused),
            "down" if aside(to) => (false, Fault::Gone),
            "dotless" if aside(to) => (false, Fault::HungUp),
            "dotless-stuck" if aside(from) => (false, Fault::Refused),
            "hname-lost" if to.ends_with(".eyecansee-old") => (false, Fault::HungUp),
            "hname-gone" if from.ends_with(".eyecansee-new") => (false, Fault::Gone),
            "hname-aside" if folder(from) != "hname-aside" => (false, Fault::Gone),
            "bin-no" | "bin-link" if from_bin => (true, Fault::Refused),
            "bin-lost" if from_bin => (false, Fault::HungUp),
            "bin-gone" if from_bin => (false, Fault::Gone),
            "bin-pair" if from_bin && to.ends_with(".xmp") => (false, Fault::Gone),
            _ => return None,
        };
        let key = ["refuse", "hush", "hush-back", "stuck", "down", "dotless", "dotless-stuck", "hname-lost", "hname-gone", "hname-aside", "bin-no", "bin-link", "bin-lost", "bin-gone", "bin-pair"].into_iter().find(|f| *f == folder(to))?;
        (always || self.faulted.lock().unwrap().insert(key)).then_some(once)
    }

    /// RNFR `from`, RNTO `to`: whether it was renamed. A file at `to` is replaced, a folder is not.
    fn rename(&self, from: &str, to: &str) -> bool {
        let sent = self.stored.lock().unwrap().remove(from);
        if let Some(data) = sent {
            // One of `ITEMS` it was sent over goes with it.
            if let Some((dir, name)) = self.split(from)
                && let Some((_, original)) = self.found(&dir, name)
            {
                self.removed.lock().unwrap().insert(original);
            }
            self.stored.lock().unwrap().insert(to.to_string(), data);
            self.date_follows(from, to);
            return true;
        }
        let (Some((from_dir, from_name)), Some((to_dir, to_name))) = (self.split(from), self.split(to)) else { return false };
        let (old, new) = ((from_dir, from_name.to_string()), (to_dir, to_name.to_string()));
        let Some((_, original)) = self.found(&old.0, &old.1) else { return false };
        if old == new {
            return true;
        }
        match self.found(&new.0, &new.1) {
            Some((Kind::Dir, _)) => return false,
            Some((_, there)) => {
                self.removed.lock().unwrap().insert(there);
            }
            None => {}
        }
        let mut moved = self.moved.lock().unwrap();
        moved.remove(&old);
        if new != original {
            moved.insert(new, original);
        }
        true
    }
}

/// A line of LIST for the item `name` of the real folder `dir` (`Seen::listing`).
fn line(dir: &str, name: &str, kind: &Kind) -> String {
    if let Some(line) = followed::line(dir, name, kind).or_else(|| spaces::line(dir, name, kind)) {
        return line;
    }
    let to = match kind {
        Kind::Link(to) => Some(format!("/{to}")),
        Kind::FileLink(d, n) => Some(format!("/{d}/{n}")),
        _ => None,
    };
    if let Some(to) = to.filter(|_| dir == SIZED) {
        return format!("lrwxrwxrwx    1 me       users {:>11} Oct 30 09:10 {name} -> {to}\r\n", to.len());
    }
    let (go, unread, off) = (dir == GO || dir == GO_ODD, dir == UNREAD, OFF.contains(&dir) || dir == UNTOLD || (proftpd::faithful(dir) && !broken::on(dir)));
    match kind {
        Kind::Dir => format!("drwxr-xr-x    2 me       users        4096 Oct 30 09:10 {name}\r\n"),
        Kind::Link(_) if off => format!("drwxr-xr-x    1 me       users          16 Oct 30 09:10 {name}\r\n"),
        Kind::File(c) => format!("-rw-r--r--    1 me       users {:>11} Oct 30 09:10 {name}\r\n", c.len()),
        Kind::Broken(size) => format!("-rw-r--r--    1 me       users {size:>11} Oct 30 09:10 {name}\r\n"),
        Kind::Link(_) | Kind::FileLink(..) if go => format!("Lrwxrwxrwx 1 ftp ftp {:>12} Nov 21 08:25 {name}\r\n", link_size(kind)),
        Kind::Link(to) if unread => format!("lrwxrwxrwx    1 me       users           1 2026-10-30 09:10 {name} -> /{to}\r\n"),
        Kind::Link(to) => format!("lrwxrwxrwx    1 me       users           1 Oct 30 09:10 {name} -> /{to}\r\n"),
        Kind::FileLink(d, n) if off => {
            let size = ITEMS.iter().find_map(|(dir, name, k)| match k {
                Kind::File(c) if dir == d && name == n => Some(c.len()),
                _ => None,
            });
            format!("-rw-r--r--    1 me       users {:>11} Oct 30 09:10 {name}\r\n", size.unwrap_or_default())
        }
        Kind::FileLink(d, n) => format!("lrwxrwxrwx    1 me       users           1 Oct 30 09:10 {name} -> /{d}/{n}\r\n"),
    }
}

/// The size a link has on the disk: the length of the path it holds.
fn link_size(kind: &Kind) -> usize {
    match kind {
        Kind::Link(to) if *to == GO => 1,
        Kind::Link(to) => to.len() + 1,
        Kind::FileLink(_, n) => n.len(),
        _ => 0,
    }
}

/// Starts the server on a free port of 127.0.0.1. Where to connect, and what the server saw.
pub fn start() -> (Target, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let control = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = control.local_addr().unwrap().port();
    let shared = seen.clone();
    std::thread::spawn(move || {
        for connection in control.incoming().flatten() {
            let seen = shared.clone();
            if seen.gone.load(Ordering::SeqCst) {
                continue;
            }
            seen.connections.fetch_add(1, Ordering::SeqCst);
            // A client that leaves in the middle of a command ends its session, nothing more.
            std::thread::spawn(move || session::session(connection, &seen));
        }
    });
    (Target { host: "127.0.0.1".into(), port, user: "tester".into(), password: "x".into(), secure: false }, seen)
}
