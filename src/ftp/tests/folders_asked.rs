//! Folders told from links by asking the server (`asked.rs`; SYNFTP, 26/12): on a server that
//! answers as a Synology NAS, Delete for good, Empty the trash and the end of a move work, and what a
//! link leads to is never touched; on one whose answers could be those of a link too, everything
//! stops as before, nothing deleted. Server: `fake/synology.rs`, every name and value made up.

use std::sync::Arc;

use super::super::Server;
use super::fake::{self, Seen, synology::Syn};
use crate::source::Error;

const STOPS: Result<(), &str> = Err("delete-folder-or-link");

fn run<F: Future>(f: F) -> F::Output {
    tokio::runtime::Runtime::new().unwrap().block_on(f)
}

/// Nothing where the links of `/syn/` lead went, whatever else did.
fn kept(seen: &Seen, case: &str) {
    for (dir, name) in [("syn/keep/target", "precious.jpg"), ("syn/keep", "target"), ("syn", "keep")] {
        assert!(!seen.deleted(dir, name), "{case}: {dir}/{name} went, behind a link");
    }
    assert_eq!(seen.names("/syn/keep/target"), ["precious.jpg"], "{case}");
}

/// The fake server, answering as `syn`, and the client of it.
fn server(syn: Syn) -> (Arc<Server>, Arc<Seen>) {
    let (target, seen) = fake::start();
    *seen.syn.lock().unwrap() = syn;
    (Server::shared(target), seen)
}

/// Delete for good of `path` on a server answering as `syn`.
fn delete(syn: Syn, path: &str) -> (Result<(), Error>, Arc<Seen>) {
    let (server, seen) = server(syn);
    let r = run(server.delete(path));
    println!("delete of {path}: {r:?}; DELE: {:?}; asked: {:?}", seen.deles.lock().unwrap(), seen.asked.lock().unwrap());
    (r, seen)
}

/// Delete for good of `path` stops, with the message of B2C, and nothing at all goes.
fn stops(syn: Syn, path: &str, case: &str) {
    let (r, seen) = delete(syn, path);
    kept(&seen, case);
    assert!(seen.deles.lock().unwrap().is_empty(), "{case}: DELE sent: {:?}", seen.deles.lock().unwrap());
    assert_eq!(r.map_err(|e| e.0), STOPS, "{case}");
}

/// `path` cut and pasted to this computer from a server answering as `syn`: whether the originals
/// all went, what was copied (paths below the folder pasted into), what the server saw.
fn moved(syn: Syn, path: &str, name: &str) -> (bool, Vec<String>, Arc<Seen>) {
    use crate::transfer::{Clip, Progress, run as transfer};
    let dir = std::env::temp_dir().join(format!("eyecansee-synftp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let (server, seen) = server(syn);
    let clip = Clip { op: crate::source::Store::Ftp(server), base: "ftp://test-synftp/".into(), paths: vec![path.into()], cut: true, text: String::new() };
    let p = Progress::default();
    let (gone, r) = run(transfer(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p));
    println!("move of {path}: {r:?}, gone {gone:?}; DELE: {:?}", seen.deles.lock().unwrap());
    assert_eq!(r, Ok(()));
    let mut copied = Vec::new();
    let mut todo = vec![dir.clone()];
    while let Some(d) = todo.pop() {
        for path in std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                todo.push(path);
            } else {
                copied.push(path.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    copied.sort();
    let _ = std::fs::remove_dir_all(&dir);
    (gone == [path], copied, seen)
}

/// Delete for good of a folder with a folder and links in it, whole and relative, to a folder outside,
/// to itself, to the one above: all of it goes, only the links by DELE, never a folder; before, it
/// stopped at once. Two commands for each folder, one more for the one holding the first, one more
/// for each server; no CWD: every connection stays in the folder it was in.
#[test]
fn synftp_delete_of_a_real_folder() {
    let (r, seen) = delete(Syn::default(), "syn/top/");
    kept(&seen, "faithful");
    assert_eq!(r, Ok(()));
    assert!(seen.deleted("syn", "top") && seen.deleted("syn/top/real", "r.jpg"), "still there");
    let mut deles = seen.deles.lock().unwrap().clone();
    deles.sort();
    assert_eq!(deles, ["/syn/top/a.jpg", "/syn/top/link", "/syn/top/real/r.jpg", "/syn/top/real/relative-up", "/syn/top/relative-link", "/syn/top/self"]);
    let asked = ["/syn/top/.", "/syn/top/..", "/syn/.", "/syn/top/.eyecansee-not-there/..", "/syn/top/real/.", "/syn/top/real/.."].map(|p| format!("MLST {p}"));
    assert_eq!(*seen.asked.lock().unwrap(), asked);
}

/// A link itself chosen, whole, relative, to the folder holding it, to a folder beside it: what
/// the listing says is a link is one, nothing more asked, and only the link goes.
#[test]
fn synftp_delete_of_a_link() {
    for (dir, name) in [("syn/top", "link"), ("syn/top", "relative-link"), ("syn/top", "self"), ("syn/top/real", "relative-up"), ("syn/pair", "twin")] {
        let (r, seen) = delete(Syn::default(), &format!("{dir}/{name}/"));
        kept(&seen, name);
        assert_eq!(r, Ok(()), "{name}");
        assert!(seen.deleted(dir, name), "{name}: still there");
        assert_eq!(*seen.deles.lock().unwrap(), [format!("/{dir}/{name}")], "{name}");
        assert!(seen.asked.lock().unwrap().is_empty(), "{name}: {:?}", seen.asked.lock().unwrap());
        assert!(!seen.deleted("syn/pair/real", "p.jpg") && !seen.deleted("syn/top", "a.jpg"), "{name}: a file went");
    }
}

/// Empty the trash, with links in it and in a folder of it: the trash goes, where they lead stays.
/// With ".." as text it stops, and nothing goes.
#[test]
fn synftp_empty_the_trash() {
    let (r, seen) = delete(Syn::default(), "syn/.EyeCanSee-trash/");
    kept(&seen, "trash");
    assert_eq!(r, Ok(()));
    assert!(seen.deleted("syn", ".EyeCanSee-trash") && seen.deleted("syn/.EyeCanSee-trash/gone", "g.jpg"), "still there");
    for followed in [false, true] {
        stops(Syn { by_text: true, followed, ..Syn::default() }, "syn/.EyeCanSee-trash/", "trash, by text");
    }
}

/// Cut and Paste to this computer: a folder with no link goes whole; of one with links what was
/// copied goes, the links stay in their folders, and where they lead nothing goes. With ".." as text
/// it is copied and nothing goes; nor, however ".." is followed, where `twin`, a link to the folder
/// beside it, is listed as a folder.
#[test]
fn synftp_move_to_this_computer() {
    let (gone, copied, seen) = moved(Syn::default(), "syn/plain/", "plain");
    assert_eq!((gone, copied), (true, vec!["plain/sub/s.jpg".to_string()]));
    assert!(seen.deleted("syn", "plain") && seen.deleted("syn/plain/sub", "s.jpg"), "still there");
    let asked: Vec<String> = seen.asked.lock().unwrap().iter().filter(|a| a.starts_with("MLST") && a.ends_with('.')).cloned().collect();
    assert_eq!(asked, ["/syn/plain/.", "/syn/plain/..", "/syn/.", "/syn/plain/.eyecansee-not-there/..", "/syn/plain/sub/.", "/syn/plain/sub/.."].map(|p| format!("MLST {p}")));

    let (gone, copied, seen) = moved(Syn::default(), "syn/top/", "top");
    kept(&seen, "move");
    assert_eq!((gone, copied), (false, vec!["top/a.jpg".to_string(), "top/real/r.jpg".to_string()]));
    assert!(seen.deleted("syn/top", "a.jpg") && seen.deleted("syn/top/real", "r.jpg"), "what was copied is still there");
    assert!(!seen.deleted("syn/top", "link") && !seen.deleted("syn/top", "self") && !seen.deleted("syn/top/real", "relative-up"), "a link went");

    for (by_text, followed, path) in [(true, false, "syn/top/"), (true, true, "syn/pair/"), (false, true, "syn/pair/")] {
        let (gone, _, seen) = moved(Syn { by_text, followed, ..Syn::default() }, path, "untold");
        kept(&seen, "move, not told");
        assert!(!gone && seen.deles.lock().unwrap().is_empty(), "{path}: DELE sent: {:?}", seen.deles.lock().unwrap());
    }
}

/// A server that lists a link as the folder it leads to and follows ".." on the disk: a link itself
/// chosen stops, whatever it leads to: a folder elsewhere, the folder holding it, the one beside
/// it (whose ".." is that of a real one: told by its `unique`, which two items have). Down a folder
/// told as real, the deletion stops at the link.
#[test]
fn synftp_links_listed_as_folders() {
    let syn = Syn { followed: true, ..Syn::default() };
    for path in ["syn/top/link/", "syn/top/relative-link/", "syn/top/self/", "syn/top/real/relative-up/", "syn/pair/twin/", "syn/pair/real/"] {
        stops(syn, path, path);
    }
    for path in ["syn/top/", "syn/pair/", "syn/.EyeCanSee-trash/"] {
        let (r, seen) = delete(syn, path);
        kept(&seen, path);
        assert_eq!(r.map_err(|e| e.0), STOPS, "{path}");
        assert!(!seen.deleted("syn/pair/real", "p.jpg"), "{path}: the file behind twin went");
    }
}

/// So, but with the `unique` of the link itself: `twin` has the ".." of a real folder and no other
/// item has its `unique`; its "." is not the item listed.
#[test]
fn synftp_links_listed_as_folders_with_their_own_unique() {
    let (r, seen) = delete(Syn { own: true, ..Syn::default() }, "syn/pair/twin/");
    assert!(!seen.deleted("syn/pair/real", "p.jpg"), "the file behind twin went");
    assert_eq!(r.map_err(|e| e.0), STOPS);
    stops(Syn { own: true, ..Syn::default() }, "syn/top/link/", "link");
}

/// A server that takes ".." off the path as text gives a link the ".." of a real folder: nothing is
/// told by it, neither a link listed as a folder nor a real folder. So too where it does not say
/// whether it does ("450" for the name that is not there).
#[test]
fn synftp_up_by_text() {
    for twist in [None, Some((|path, _| path.contains("not-there").then(|| "450 try later".to_string())) as fn(&str, &str) -> Option<String>)] {
        for followed in [false, true] {
            let syn = Syn { by_text: true, followed, twist, ..Syn::default() };
            for path in ["syn/top/", "syn/plain/"] {
                stops(syn, path, path);
            }
            if followed {
                stops(syn, "syn/top/link/", "link");
                stops(syn, "syn/top/relative-link/", "relative-link");
            }
        }
    }
}

/// As text, but only below a name that is there, so that the name that is not tells nothing: such a
/// server is told by its facts, which are not those of a Synology NAS.
#[test]
fn synftp_other_facts_are_of_a_server_not_known() {
    let twist: fn(&str, &str) -> Option<String> = |_, said| Some(said.replace(";type=", ";perm=flcdmpe;type="));
    for path in ["syn/top/link/", "syn/top/", "syn/plain/"] {
        stops(Syn { followed: true, by_steps: true, twist: Some(twist), ..Syn::default() }, path, path);
    }
}

/// One answer of MLST that is refused, of another kind or not as expected, and nothing goes: never
/// a folder "in doubt". The answers changed are those for `syn/plain/`, a real folder.
#[test]
fn synftp_an_answer_missing_or_odd() {
    type Twist = fn(&str, &str) -> Option<String>;
    fn unique(said: &str, new: &str) -> Option<String> {
        let (before, rest) = said.split_once("unique=")?;
        Some(format!("{before}{new}{}", rest.split_once(';')?.1))
    }
    let cases: [(&str, Twist); 13] = [
        ("no MLST", |_, _| Some("500 unknown command".into())),
        ("MLST refused", |_, _| Some("550 can't be listed".into())),
        (". refused", |path, _| (path == "/syn/plain/.").then(|| "550 can't be listed".into())),
        (".. refused", |path, _| (path == "/syn/plain/..").then(|| "550 can't be listed".into())),
        ("the folder holding it refused", |path, _| (path == "/syn/.").then(|| "550 can't be listed".into())),
        ("no line of facts", |path, _| (path == "/syn/plain/..").then(|| "250 fine".into())),
        ("no unique", |_, said| unique(said, "")),
        ("an empty unique", |_, said| unique(said, "unique=;")),
        ("one unique for every folder", |_, said| unique(said, "unique=F3U1;")),
        (". and .. alike", |path, said| path.starts_with("/syn/plain/").then(|| unique(said, "unique=F3U1;")).flatten()),
        (". of another folder", |path, said| (path == "/syn/plain/.").then(|| unique(said, "unique=F3U1;")).flatten()),
        (".. of another folder", |path, said| (path == "/syn/plain/..").then(|| unique(said, "unique=F3U1;")).flatten()),
        (". a link", |path, said| (path == "/syn/plain/.").then(|| said.replace("type=dir", "type=Os.unix=slink:/syn/keep"))),
    ];
    for (case, twist) in cases {
        let (r, seen) = delete(Syn { twist: Some(twist), ..Syn::default() }, "syn/plain/");
        assert_eq!(r.map_err(|e| e.0), STOPS, "{case}");
        assert!(seen.deles.lock().unwrap().is_empty() && !seen.deleted("syn", "plain"), "{case}: something went");
    }
}

/// The same on a server of a test container on this computer, the only one a test connects to
/// (`test_live`): a link itself chosen, a folder, the trash, a cut pasted to this computer; after each,
/// the file the links lead to is as it was. Written for a Synology NAS, which no test connects to any
/// more: its answers are tried only against `fake/synology.rs`. The data, made up, is made before
/// over SFTP, the only way to make links there: in the folder of the address, `keep/target/kept.txt`,
/// `link` to `keep/target`, `plain/sub/a.txt`, and `gone/`, `cut/` and `.EyeCanSee-trash/`, each with
/// `a.txt`, `sub/b.txt` and the links `whole` and `relative` to `keep/target`, `beside` to `sub`.
/// `EYECANSEE_FTP=ftp://user:password@127.0.0.1:port/folder/ cargo test synftp_live -- --ignored --nocapture`
#[test]
#[ignore = "needs the FTP server of a test container with the data made: EYECANSEE_FTP"]
fn synftp_live() {
    use crate::source::{Deletion, Store};
    use crate::transfer::{Clip, Progress, run as transfer};
    let url = crate::test_live::address("EYECANSEE_FTP");
    let here = super::spaces::Folder(std::env::temp_dir().join(format!("eyecansee-synftp-live-{}", std::process::id())));
    std::fs::create_dir_all(&here.0).unwrap();
    run(async {
        let s = crate::source::open(&url).unwrap();
        let (op, top) = (&s.op, s.dir.as_str());
        let kept = async |step: &str| {
            let data = op.read(&format!("{top}keep/target/kept.txt")).await;
            assert!(data.as_ref().is_ok_and(|d| !d.is_empty()), "{step}: the file behind the links: {:?}", data.map(|d| d.len()));
            println!("{step}: the file behind the links is there");
        };
        kept("before").await;
        for path in ["link/", "gone/", ".EyeCanSee-trash/"] {
            let r = crate::sidecar_follow::delete(op, &format!("{top}{path}"), Deletion::Permanent, &mut Default::default()).await;
            println!("delete of {path}: {r:?}");
            kept(path).await;
            assert_eq!(r.map(|_| ()), Ok(()), "{path}");
            let left = op.names(top).await.unwrap();
            assert!(!left.contains(path.trim_end_matches('/')), "{path}: still there");
        }
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(here.0.to_str().unwrap())).unwrap());
        for (path, whole) in [("plain/", true), ("cut/", false)] {
            let from = format!("{top}{path}");
            let clip = Clip { op: op.clone(), base: s.base.clone(), paths: vec![from.clone()], cut: true, text: String::new() };
            let (gone, r) = transfer(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &Progress::default()).await;
            println!("move of {path}: {r:?}, all gone {}, still there {:?}", gone == [from.clone()], op.names(&from).await);
            kept(path).await;
            assert_eq!((r, gone == [from]), (Ok(()), whole), "{path}");
        }
        assert!(["plain/sub/a.txt", "cut/a.txt", "cut/sub/b.txt"].iter().all(|f| here.0.join(f).is_file()), "not all copied");
    });
}
