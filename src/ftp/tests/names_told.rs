//! The two faults of the review of 19/12 (third round) on servers whose LIST writes every link as
//! one (`tree::lists_links`), and the names a listing could mix up. On vsftpd with its default
//! (`force_dot_files` off) LIST leaves out the trash `.EyeCanSee-trash`: emptying it stopped with
//! "delete-folder-or-link"; `LIST -a` tells it. A folder ` x` beside a link `x` was read as a
//! second "x", and the deletion went down the link: the files where it leads were deleted. A name
//! not read for sure (a space in front, " -> ", twice in a listing) stops a
//! deletion; nothing goes. Server: `fake.rs` (`fake/odd.rs`), greetings with made-up versions, the
//! files made-up too.

use super::super::Server;
use super::fake;

pub(crate) const VSFTPD: &str = "(vsFTPd 3.0.5)";
pub(super) const PYFTPDLIB: &str = "pyftpdlib 1.5.10 ready.";
pub(super) const SFTPGO: &str = "SFTPGo_2.7.5";

/// The fake server, greeting as `greeting`.
pub(crate) fn server(greeting: &'static str) -> (std::sync::Arc<Server>, std::sync::Arc<fake::Seen>) {
    let (target, seen) = fake::start();
    *seen.greeting.lock().unwrap() = Some(greeting);
    (Server::shared(target), seen)
}

/// Delete for good of `path`, as the error's id; with what the server saw.
async fn delete(s: &Server, seen: &fake::Seen, path: &str) -> Result<(), &'static str> {
    let r = s.delete(path).await;
    println!("delete of {path}: {r:?}; DELE: {:?}; listed: {:?}", seen.deles.lock().unwrap(), seen.listed.lock().unwrap());
    r.map_err(|e| e.0)
}

/// The file where every link of these folders leads.
pub(super) fn precious_kept(seen: &fake::Seen) -> bool {
    !seen.deleted("target", "precious.jpg") && !seen.deleted("", "target")
}

/// Fault 1: emptying the trash on vsftpd (its `.EyeCanSee-trash/`, which LIST leaves out): it
/// goes, with what it holds, a folder too.
#[test]
fn vsftpd_trash_emptied() {
    let (s, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(delete(&s, &seen, "vs-trash/.EyeCanSee-trash/").await, Ok(()));
        assert!(seen.deleted("vs-trash/.EyeCanSee-trash", "a.jpg") && seen.deleted("vs-trash/.EyeCanSee-trash/sub", "b.jpg"));
        assert!(seen.deleted("vs-trash/.EyeCanSee-trash", "sub") && seen.deleted("vs-trash", ".EyeCanSee-trash"), "the trash still there");
    });
}

/// A trash that is a link to a folder: only the link goes, where it leads stays.
#[test]
fn vsftpd_trash_a_link_only_the_link_goes() {
    let (s, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(delete(&s, &seen, "vs-trash-link/.EyeCanSee-trash/").await, Ok(()));
        assert!(precious_kept(&seen), "where the link leads was touched");
        assert_eq!(*seen.deles.lock().unwrap(), ["/vs-trash-link/.EyeCanSee-trash"]);
    });
}

/// A server that refuses `LIST -a`: the trash is not told, nothing goes.
#[test]
fn vsftpd_trash_list_a_refused_stops() {
    let (s, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(delete(&s, &seen, "vs-no-a/.EyeCanSee-trash/").await, Err("delete-folder-or-link"));
        assert!(!seen.deleted("vs-no-a/.EyeCanSee-trash", "a.jpg") && seen.deles.lock().unwrap().is_empty());
    });
}

/// What `moved` gives back: the local folder, the result, the originals left and kept, the
/// names left out (`Progress::refused`), and the server.
pub(super) type Moved = (std::path::PathBuf, Result<(), &'static str>, usize, usize, Vec<String>, std::sync::Arc<fake::Seen>);

/// Cut and Paste to this computer, `paths` of the server (`Moved`).
fn moved(greeting: &'static str, paths: &[&str], tag: &str) -> Moved {
    moved_with(greeting, paths, tag, &crate::transfer::Progress::default())
}

/// `moved`, told to `p`.
pub(super) fn moved_with(greeting: &'static str, paths: &[&str], tag: &str, p: &crate::transfer::Progress) -> Moved {
    use crate::transfer::{Clip, run};
    let dir = std::env::temp_dir().join(format!("eyecansee-names-told-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let (s, seen) = server(greeting);
    let clip = Clip { op: crate::source::Store::Ftp(s), base: "ftp://test-names-told/".into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut: true, text: String::new() };
    let (_, r) = tokio::runtime::Runtime::new().unwrap().block_on(run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), p));
    let (left, kept) = (p.left.lock().unwrap().len(), p.kept.load(std::sync::atomic::Ordering::Relaxed));
    let refused = p.refused.lock().unwrap().clone();
    println!("move of {paths:?}: {r:?}; left {left}; kept {kept}; refused {refused:?}; DELE: {:?}", seen.deles.lock().unwrap());
    (dir, r.map_err(|e| e.0), left, kept, refused, seen)
}

/// Fault 1 at the end of a move: a hidden folder on vsftpd (`.album`, which LIST leaves out) is
/// told by `LIST -a`, and goes once copied, as on `main`.
#[test]
fn vsftpd_hidden_folder_moved() {
    let (dir, r, left, kept, _, seen) = moved(VSFTPD, &["vs-hidden/.album/"], "hidden");
    assert_eq!(r, Ok(()));
    assert_eq!(std::fs::read(dir.join(".album/c.jpg")).unwrap(), b"not a jpeg", "the copy");
    assert_eq!((left, kept), (0, 0), "an original said not moved");
    assert!(seen.deleted("vs-hidden/.album", "c.jpg") && seen.deleted("vs-hidden", ".album"), "the original still there");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Fault 2: on vsftpd the folder ` x` beside the link `x` (to `/target/`): Delete for good of `x/`,
/// of the folder holding both and the end of a move of it stop; no DELE, and neither the files of
/// ` x` nor those where the link leads go.
#[test]
fn space_before_a_name_beside_a_link() {
    let (s, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for path in ["sp/x/", "sp/"] {
            assert_eq!(delete(&s, &seen, path).await, Err("delete-name-unsure"), "{path}");
        }
        assert!(precious_kept(&seen), "where the link leads was touched");
        assert!(!seen.deleted("sp/ x", "in.jpg") && seen.deles.lock().unwrap().is_empty());
    });
    let (dir, _, _, _, _, seen) = moved(VSFTPD, &["sp/"], "space");
    assert!(precious_kept(&seen), "move: where the link leads was touched");
    assert!(!seen.deleted("sp/ x", "in.jpg") && seen.deles.lock().unwrap().is_empty(), "move: DELE sent");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The folder `x ` beside the link `x`: its line of LIST ends with the space, and the name is read
/// whole (21/12: the stop on a space at a name's end taken out, after the tests on vsftpd, ProFTPD,
/// pyftpdlib and a Storage Box). Delete for good of `x/` takes the link alone; of `x /`, that
/// folder with what it holds and not the link; of the folder holding both, the folder `x ` and the
/// link only as a link; a move of it ends with the folder copied and gone. Where the link leads is
/// never touched. On Windows, where a name cannot end with a space, the move leaves `x ` and what
/// it holds on the server and names them at the end (audit 2.4, as a name with `:`): nothing
/// goes, and `tsp` is made on the disk empty.
#[test]
fn space_after_a_name_beside_a_link() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (s, seen) = server(VSFTPD);
        assert_eq!(delete(&s, &seen, "tsp/x/").await, Ok(()));
        assert_eq!(*seen.deles.lock().unwrap(), ["/tsp/x"], "only the link");
        assert!(precious_kept(&seen) && !seen.deleted("tsp/x ", "in.jpg"));
        let (s, seen) = server(VSFTPD);
        assert_eq!(delete(&s, &seen, "tsp/x /").await, Ok(()));
        assert!(seen.deleted("tsp/x ", "in.jpg") && seen.deleted("tsp", "x ") && !seen.deleted("tsp", "x"), "x / and only it");
        assert!(precious_kept(&seen));
        let (s, seen) = server(VSFTPD);
        assert_eq!(delete(&s, &seen, "tsp/").await, Ok(()));
        assert!(seen.deleted("tsp/x ", "in.jpg") && seen.deleted("tsp", "x") && seen.deleted("", "tsp"), "tsp/ still there");
        assert!(precious_kept(&seen));
    });
    let (dir, r, left, kept, refused, seen) = moved(VSFTPD, &["tsp/"], "tail-space");
    assert_eq!(r, Ok(()));
    if cfg!(windows) {
        assert_eq!(refused, ["tsp/x /", "tsp/x /in.jpg"], "the names Windows cannot hold");
        assert!(seen.deles.lock().unwrap().is_empty(), "move: DELE sent");
        let on_disk: Vec<_> = std::fs::read_dir(dir.join("tsp")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert!(on_disk.is_empty(), "tsp on the disk holds {on_disk:?}");
    } else {
        assert_eq!(std::fs::read(dir.join("tsp/x /in.jpg")).unwrap(), b"not a jpeg", "the copy");
        assert_eq!((left, kept, refused.len()), (0, 0, 0), "an original said not moved");
        assert!(seen.deleted("tsp/x ", "in.jpg") && seen.deleted("tsp", "x "), "the original still there");
    }
    assert!(precious_kept(&seen), "move: where the link leads was touched");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The folder ` .x` beside the hidden link `.x`, on vsftpd (`LIST -a` shows both, read as ".x"):
/// Delete for good of `.x/` and of the folder holding it stop, nothing goes.
#[test]
fn space_before_a_hidden_name() {
    let (s, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for path in ["hsp/.x/", "hsp/"] {
            assert_eq!(delete(&s, &seen, path).await, Err("delete-name-unsure"), "{path}");
        }
        assert!(precious_kept(&seen) && !seen.deleted("hsp/ .x", "in.jpg") && seen.deles.lock().unwrap().is_empty());
    });
}

/// The link `a -> b` beside the folder `a` (its line "a -> b -> /target" read as "a"): stops.
#[test]
fn arrow_in_a_link_name() {
    let (s, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for path in ["arr/a/", "arr/"] {
            assert_eq!(delete(&s, &seen, path).await, Err("delete-name-unsure"), "{path}");
        }
        assert!(precious_kept(&seen) && !seen.deleted("arr/a", "in.jpg") && seen.deles.lock().unwrap().is_empty());
    });
}

/// The folder `a -> b` beside the link `a`: a folder's line has no " -> " of a link, its name is
/// read whole. The link goes alone; then the folder holding the other goes, the folder with it.
#[test]
fn arrow_in_a_folder_name() {
    let (s, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(delete(&s, &seen, "arr2/a/").await, Ok(()));
        assert_eq!(*seen.deles.lock().unwrap(), ["/arr2/a"]);
        assert_eq!(delete(&s, &seen, "arr2/").await, Ok(()));
        assert!(seen.deleted("arr2/a -> b", "in.jpg") && seen.deleted("", "arr2"));
        assert!(precious_kept(&seen));
    });
}

/// The folder `X` beside the link `x`: told apart, capitals not folded. `X/` goes with its file;
/// the folder holding both goes, the link only as a link.
#[test]
fn capitals_told_apart() {
    let (s, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(delete(&s, &seen, "cs/X/").await, Ok(()));
        assert!(seen.deleted("cs/X", "in.jpg") && seen.deleted("cs", "X") && !seen.deleted("cs", "x"));
        assert_eq!(delete(&s, &seen, "cs/").await, Ok(()));
        assert!(seen.deleted("cs", "x") && seen.deleted("", "cs"));
        assert!(precious_kept(&seen));
    });
}

/// SFTPGo: the link `a -> b` (Go's "L" line has no " -> where", so it is read as "a") beside the
/// folder `a`; MLSD names both apart, but which line of LIST is which cannot be told: stops, and
/// no DELE of the folder `a`.
#[test]
fn go_link_with_an_arrow() {
    let (s, seen) = server(SFTPGO);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for path in ["go-odd/a/", "go-odd/"] {
            assert_eq!(delete(&s, &seen, path).await, Err("delete-name-unsure"), "{path}");
        }
        assert!(precious_kept(&seen) && !seen.deleted("go-odd/a", "in.jpg") && seen.deles.lock().unwrap().is_empty());
    });
}

/// pyftpdlib: the folder `a;x` beside the link `x`, which its MLSD calls a folder. Up to suppaftp 10
/// MLSD was read up to the ";" ("x" twice) and both deletions stopped; since 13 the name is read
/// whole: the link goes alone (its LIST says it is one), then the folder with what it holds, and
/// nothing behind the link.
#[test]
fn mlsd_name_with_a_semicolon() {
    let (s, seen) = server(PYFTPDLIB);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(delete(&s, &seen, "semi/x/").await, Ok(()));
        assert_eq!(*seen.deles.lock().unwrap(), ["/semi/x"], "only the link");
        assert!(precious_kept(&seen) && !seen.deleted("semi/a;x", "in.jpg"));
        assert_eq!(delete(&s, &seen, "semi/").await, Ok(()));
        assert!(precious_kept(&seen) && seen.deleted("semi/a;x", "in.jpg") && seen.names("semi").is_empty());
    });
}

/// The folder ` x` with no `x` beside it, where MLSD has no "." nor ".." (pyftpdlib, SFTPGo):
/// MLSD writes the name whole, LIST drops its space. Delete for good of the folder holding it and
/// `a.jpg`, listed first, stops before anything goes (review of 21/12: `a.jpg` went, then the
/// deletion stopped at ` x`); so too of ` x/` itself.
#[test]
fn space_before_a_name_alone() {
    for greeting in [PYFTPDLIB, SFTPGO] {
        let (s, seen) = server(greeting);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for path in ["lsp/", "lsp/ x/"] {
                assert_eq!(delete(&s, &seen, path).await, Err("delete-name-unsure"), "{greeting}: {path}");
            }
            assert!(!seen.deleted("lsp", "a.jpg") && !seen.deleted("lsp/ x", "in.jpg"), "{greeting}: a file went");
            assert!(seen.deles.lock().unwrap().is_empty(), "{greeting}: DELE sent");
        });
    }
}

/// FTPAVV: the same folder moved to this computer. Both files arrive, `a.jpg` goes from the
/// server, ` x` stays with its file, which is counted as copied but not moved and in no list: the
/// end of the move says it from that count alone (`transfer_end`).
#[test]
fn space_before_a_name_alone_moved() {
    for (greeting, tag) in [(PYFTPDLIB, "alone-py"), (SFTPGO, "alone-go")] {
        let (dir, r, left, kept, refused, seen) = moved(greeting, &["lsp/"], tag);
        let arrived = dir.join("lsp/a.jpg").exists() && dir.join("lsp/ x/in.jpg").exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(r.is_ok() && arrived && refused.is_empty(), "{greeting}: {r:?}, arrived {arrived}, {refused:?}");
        assert!(seen.deleted("lsp", "a.jpg") && !seen.deleted("lsp/ x", "in.jpg"), "{greeting}: a.jpg stayed, or in.jpg went");
        assert_eq!((left, kept), (0, 1), "{greeting}");
    }
}
