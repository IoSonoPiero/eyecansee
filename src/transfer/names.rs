//! The names in a destination folder, compared as the destination compares them (#204): on
//! Windows, on FAT and exFAT, on phones, on a server that ignores capitals (SFTP, and FTP: #433)
//! "IMG_001.JPG" and "img_001.jpg" are one file, and a paste that took the second for a free name
//! wrote over the first without a question.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::source::stamp::Stamp;
use crate::source::{Error, Store, taken_as};

#[derive(Clone)]
pub(super) struct Names {
    exact: HashSet<String>,
    /// Each name without capitals, with the name as it is there.
    lower: HashMap<String, String>,
    /// The destination ignores capitals (`ignores_case`).
    folds: bool,
    /// The files as the listing that gave the names has them; of `read_there` alone.
    listed: Arc<HashMap<String, Option<Stamp>>>,
}

fn lower(n: &str) -> String {
    n.chars().flat_map(char::to_lowercase).collect()
}

impl Names {
    /// `read` of the folder a paste goes into. On this computer a folder no longer there reads as an
    /// empty one (OpenDAL), and the first file written into it makes it again: said instead, before
    /// anything is written. Not for the folders of a merge (`Present`), which the paste makes.
    pub(super) async fn read_there(to: &Store, dir: &str) -> Result<Names, Error> {
        if matches!(to, Store::Dal(op) if op.info().scheme() == "fs") && !dir.is_empty() {
            to.check_dir(dir).await?;
        }
        let listed = to.listed(dir).await?;
        let names = listed.keys().cloned().collect();
        let folds = ignores_case(to, dir, &names).await;
        Ok(Names { listed: Arc::new(listed), ..Names::new(names, folds) })
    }

    /// The file `n`, by its name as it is there, as it was listed (`read_there`).
    pub(super) fn listed(&self, n: &str) -> Option<&Stamp> {
        self.listed.get(n)?.as_ref()
    }

    /// The names of `dir` of `to`, and whether it ignores capitals.
    pub(super) async fn read(to: &Store, dir: &str) -> Result<Names, Error> {
        let names = to.names(dir).await?;
        let folds = ignores_case(to, dir, &names).await;
        Ok(Names::new(names, folds))
    }

    pub(super) fn new(exact: HashSet<String>, folds: bool) -> Names {
        let lower = exact.iter().map(|n| (lower(n), n.clone())).collect();
        Names { exact, lower, folds, listed: Arc::default() }
    }

    /// Every name, as it is there.
    pub(super) fn all(&self) -> &HashSet<String> {
        &self.exact
    }

    /// The names of a folder about to be made, on the same destination.
    pub(super) fn empty(&self) -> Names {
        Names::new(HashSet::new(), self.folds)
    }

    /// The item that `n` names there, as the destination tells names: its name as it is there.
    pub(super) fn get<'a>(&'a self, n: &'a str) -> Option<&'a str> {
        match self.exact.contains(n) {
            true => Some(n),
            false if self.folds => self.lower.get(&lower(n)).map(String::as_str),
            false => None,
        }
    }

    pub(super) fn contains(&self, n: &str) -> bool {
        self.get(n).is_some()
    }

    /// Taken for a new name: also with other capitals, on any destination (as `source::free_name`).
    pub(super) fn taken(&self, n: &str) -> bool {
        self.exact.contains(n) || self.lower.contains_key(&lower(n))
    }

    /// The item there that a pasted item named `n` runs into, or one of its sidecars named
    /// `sides`, by its name as it is there (`taken_as`, as Restore tells it): the photo's first,
    /// else the first sidecar's; `None`: nothing in the way.
    pub(super) fn in_the_way(&self, n: &str, sides: &[&str]) -> Option<String> {
        let there = |m: &str| self.contains(m).then(|| taken_as(&self.exact, m)).flatten();
        std::iter::once(n).chain(sides.iter().copied()).find_map(there).map(str::to_string)
    }

    pub(super) fn insert(&mut self, n: String) {
        self.lower.insert(lower(&n), n.clone());
        self.exact.insert(n);
    }
}

/// Whether `dir` of `to` takes a name with other capitals for the same item. Asked to the
/// destination itself, on this computer (Windows, FAT, exFAT, a folder of Linux that ignores
/// capitals) and on SFTP (a Windows server): one of its names with the capitals turned, not among
/// its names, is there all the same. Phones: yes, as Android's storage [Unverified on every
/// phone; one question more where it does not]. FTP: `ftp_ignores_case`. A folder with no name to
/// turn: no, and the new files of this computer are written only onto a free name (`claim`).
async fn ignores_case(to: &Store, dir: &str, names: &HashSet<String>) -> bool {
    match to {
        Store::Mtp(_) => true,
        Store::Ftp(server) => ftp_ignores_case(server, dir, names).await,
        Store::Dal(op) if op.info().scheme() != "fs" => false,
        _ => {
            let Some(turned) = names.iter().map(|n| turn(n)).find(|t| !names.contains(t)) else { return false };
            to.exists(&format!("{dir}{turned}")).await
        }
    }
}

/// `ignores_case` for a name typed in `dir` (#434: Rename, New folder), with the names of `dir`,
/// read when not given; a folder that cannot be read: yes, as where it cannot be known.
pub(crate) async fn folds(to: &Store, dir: &str, names: Option<&HashSet<String>>) -> bool {
    match names {
        Some(names) => ignores_case(to, dir, names).await,
        None => match to.names(dir).await {
            Ok(names) => ignores_case(to, dir, &names).await,
            Err(_) => true,
        },
    }
}

/// `ignores_case` on FTP (#433), whose `exists` reads the names only as listed: the first name of
/// `dir` (in order) with other capitals not among its names is asked to the server itself, as a
/// file (SIZE) or, where it is not one, as a folder (CWD), first as it is listed, then with the
/// capitals turned. Capitals count only where the server answers for the name listed and says
/// the turned one is not there ("550"); anything else (a server without SIZE, an item it answers
/// nothing for, a refusal, no answer) and a folder with no name to turn count as ignoring them
/// (Piero, 11/12: one question more harms nothing, a file written over does). Replace then writes
/// onto the item there, by its name as it is there (`Names::get`): on a server that does tell
/// capitals apart, the item the question named, and no other. Two commands for a folder, three
/// where the name is a folder's.
async fn ftp_ignores_case(server: &crate::ftp::Server, dir: &str, names: &HashSet<String>) -> bool {
    let Some(listed) = names.iter().filter(|n| !names.contains(&turn(n))).min() else { return true };
    let missing = |r: &Result<(), Error>| matches!(r, Err((crate::source::NOT_FOUND, _)));
    let (listed, turned) = (format!("{dir}{listed}"), format!("{dir}{}", turn(listed)));
    let file = server.size(&listed).await.map(drop);
    let other = if file.is_ok() {
        server.size(&turned).await.map(drop)
    } else if missing(&file) && server.check_dir(&format!("{listed}/")).await.is_ok() {
        server.check_dir(&format!("{turned}/")).await
    } else {
        return true;
    };
    !missing(&other)
}

/// `n` with its capitals turned (ASCII letters); a name without any stays the same.
fn turn(n: &str) -> String {
    n.chars().map(|c| if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where capitals do not count, a name with other capitals is the item there, under its own
    /// name; where they do, it is free for a paste. A new name is never one of them with other
    /// capitals.
    #[test]
    fn names_with_other_capitals() {
        let names = |folds| Names::new(["img_001.jpg", "Album"].map(String::from).into(), folds);
        let folding = names(true);
        assert_eq!(folding.get("IMG_001.JPG"), Some("img_001.jpg"));
        assert_eq!(folding.get("album"), Some("Album"));
        assert_eq!(folding.get("img_002.jpg"), None);
        let exact = names(false);
        assert_eq!(exact.get("IMG_001.JPG"), None);
        assert_eq!(exact.get("img_001.jpg"), Some("img_001.jpg"));
        assert!(exact.taken("IMG_001.JPG") && folding.taken("IMG_001.JPG") && !exact.taken("x.jpg"));
        let mut more = folding.empty();
        more.insert("A.JPG".into());
        assert_eq!(more.get("a.jpg"), Some("A.JPG"));
        assert_eq!(turn("IMG_001.jpg"), "img_001.JPG");
        assert_eq!(turn("123"), "123");
    }

    /// RN2 (4/12): the question of a paste names the item that is there, as it is there:
    /// "a.jpg" pasted where "A.JPG" is (Windows, FAT, a phone) told "a.jpg", a name the folder
    /// does not show. Where capitals count nothing is in the way.
    #[test]
    fn the_item_in_the_way_is_told_as_it_is_there() {
        let names = |folds| Names::new(["A.JPG", "b.jpg"].map(String::from).into(), folds);
        assert_eq!(names(true).in_the_way("a.jpg", &[]).as_deref(), Some("A.JPG"));
        assert_eq!(names(true).in_the_way("b.jpg", &[]).as_deref(), Some("b.jpg"));
        assert_eq!(names(true).in_the_way("c.jpg", &[]), None);
        assert_eq!(names(false).in_the_way("a.jpg", &[]), None);
        assert_eq!(names(false).in_the_way("A.JPG", &[]).as_deref(), Some("A.JPG"));
    }

    /// RN2 (4/12): only a sidecar in the way of a photo: the question names that sidecar, as it is
    /// there, as Restore does, not the photo the folder does not have. Both there: the photo.
    #[test]
    fn only_a_sidecar_in_the_way_is_told() {
        let names = |there: &[&str], folds| Names::new(there.iter().map(|n| n.to_string()).collect(), folds);
        assert_eq!(names(&["p.CR2.xmp"], false).in_the_way("p.CR2", &["p.CR2.xmp", "p.xmp"]).as_deref(), Some("p.CR2.xmp"));
        assert_eq!(names(&["P.CR2.XMP"], true).in_the_way("p.CR2", &["p.CR2.xmp"]).as_deref(), Some("P.CR2.XMP"));
        assert_eq!(names(&["P.CR2", "p.CR2.xmp"], true).in_the_way("p.CR2", &["p.CR2.xmp"]).as_deref(), Some("P.CR2"));
        assert_eq!(names(&["P.CR2.XMP"], false).in_the_way("p.CR2", &["p.CR2.xmp"]), None);
    }

    /// A folder of this computer: asked to the disk itself. A temporary folder of Linux tells
    /// capitals apart; on Windows (NTFS) it does not.
    #[test]
    fn asked_to_the_disk() {
        let dir = std::env::temp_dir().join(format!("eyecansee-capitals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("img_001.jpg"), b"there").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let names = tokio::runtime::Runtime::new().unwrap().block_on(Names::read(&op, "")).unwrap();
        assert_eq!(names.folds, cfg!(windows));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #433: an FTP server asked as a disk is, a name there as listed and with the capitals
    /// turned, as a file (SIZE) or as a folder (CWD). They count only where the server answers
    /// for the name listed and says the other is not there ("550"); a server without SIZE ("502")
    /// cannot tell, nor can one that answers nothing for the name listed, and the paste asks.
    #[test]
    fn asked_to_an_ftp_server() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let read = |dir: &str| {
            seen.asked.lock().unwrap().clear();
            let names = rt.block_on(Names::read(&op, dir)).unwrap();
            (names, std::mem::take(&mut *seen.asked.lock().unwrap()))
        };
        let (caps, asked) = read("caps/");
        let words = |w: &[&str]| w.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!((caps.folds, asked), (true, words(&["SIZE /caps/img_001.jpg", "SIZE /caps/IMG_001.JPG"])));
        assert_eq!((caps.get("IMG_001.JPG"), caps.get("PHOTOS")), (Some("img_001.jpg"), Some("photos")));
        let (dirs, asked) = read("caps-dirs/");
        assert_eq!((dirs.folds, asked), (true, words(&["SIZE /caps-dirs/Album", "CWD /caps-dirs/Album", "CWD /caps-dirs/aLBUM"])));
        let (exact, asked) = read("loop/");
        assert_eq!((exact.folds, asked), (false, words(&["SIZE /loop/a.jpg", "SIZE /loop/A.JPG"])));
        let (no_size, asked) = read("nosize/");
        assert_eq!((no_size.folds, asked), (true, words(&["SIZE /nosize/b.jpg"])));
        // An item the server answers nothing for, as listed (`gone`, a link to nothing: "550" to
        // SIZE and to CWD): a "550" for it with other capitals says nothing.
        let (odd, _) = read("caps-odd/");
        assert!(odd.folds, "a 550 taken for capitals that count");
    }

    /// What was asked, the paste, and the files the server received, by their paths.
    type Pasted = (Result<Vec<(String, String)>, Error>, Result<(), Error>, Vec<(String, Vec<u8>)>);

    /// `own`, a file of this computer, pasted with Replace into `to_dir` of the FTP server of
    /// `ftp::tests::fake`.
    fn pasted_onto_ftp(to_dir: &str, own: &str) -> Pasted {
        use crate::transfer::{Choice, Clip, Progress, conflicts, run};
        let dir = std::env::temp_dir().join(format!("eyecansee-ftp-capitals-{}-{own}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(own), b"the new photo").unwrap();
        let from = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let (target, seen) = crate::ftp::tests::fake::start();
        let to = Store::Ftp(crate::ftp::Server::shared(target));
        let clip = Clip { op: from, base: format!("test-ftp-capitals-{}://", std::process::id()), paths: vec![own.into()], cut: false, text: String::new() };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let asked = rt.block_on(conflicts(&clip, &to, "ftp://test-caps/", to_dir));
        let replace = std::collections::HashMap::from([(own.to_string(), Choice::Replace)]);
        let (_, r) = rt.block_on(run(&clip, &to, "ftp://test-caps/", to_dir, &replace, &Progress::default()));
        let _ = std::fs::remove_dir_all(&dir);
        let stored = seen.stored.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        (asked, r, stored)
    }

    /// #433: `IMG_001.JPG` pasted onto an FTP server that ignores capitals, into a folder with
    /// `img_001.jpg`: nothing was asked, and the paste stopped with "already exists" where the
    /// server answers SIZE (Q57), or wrote over the file there where it does not. Now it is
    /// asked, as elsewhere, and Replace writes onto the name there: one file, never a second name.
    #[test]
    fn pasted_onto_an_ftp_server_that_ignores_capitals() {
        let (asked, r, stored) = pasted_onto_ftp("caps/", "IMG_001.JPG");
        assert_eq!(asked, Ok(vec![("IMG_001.JPG".to_string(), "img_001.jpg".to_string())]), "not asked");
        assert_eq!(r, Ok(()));
        assert_eq!(stored, [("/caps/img_001.jpg".to_string(), b"the new photo".to_vec())], "a second name for the file");
    }

    /// #433 (Piero, 11/12): a server that cannot say whether capitals count (no SIZE) is asked
    /// about too. Where it does tell them apart, Replace writes onto the item the question named,
    /// by its name there, and leaves any other alone: no `B.JPG` beside it.
    #[test]
    fn pasted_onto_an_ftp_server_that_cannot_say() {
        let (asked, r, stored) = pasted_onto_ftp("nosize/", "B.JPG");
        assert_eq!(asked, Ok(vec![("B.JPG".to_string(), "b.jpg".to_string())]), "not asked");
        assert_eq!(r, Ok(()));
        assert_eq!(stored, [("/nosize/b.jpg".to_string(), b"the new photo".to_vec())]);
    }

    /// #433: `IMG_001.JPG` moved with Replace into a folder of the same FTP server that ignores
    /// capitals, where `img_001.jpg` is: asked, and renamed onto the item there, by its name
    /// there; the folder keeps one file, the one moved.
    #[test]
    fn moved_on_an_ftp_server_that_ignores_capitals() {
        use crate::transfer::{Choice, Clip, Progress, conflicts, run};
        let (target, seen) = crate::ftp::tests::fake::start();
        let server = Store::Ftp(crate::ftp::Server::shared(target));
        let paths = vec!["caps-from/IMG_001.JPG".to_string()];
        let replace = std::collections::HashMap::from([(paths[0].clone(), Choice::Replace)]);
        let clip = Clip { op: server.clone(), base: "ftp://test-caps/".into(), paths, cut: true, text: String::new() };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let asked = rt.block_on(conflicts(&clip, &server, "ftp://test-caps/", "caps/"));
        let (gone, r) = rt.block_on(run(&clip, &server, "ftp://test-caps/", "caps/", &replace, &Progress::default()));
        assert_eq!(asked, Ok(vec![("caps-from/IMG_001.JPG".to_string(), "img_001.jpg".to_string())]), "not asked");
        assert_eq!((r, gone), (Ok(()), vec!["caps-from/IMG_001.JPG".to_string()]));
        let mut there = seen.names("caps");
        there.sort();
        assert_eq!((there, seen.names("caps-from")), (vec!["img_001.jpg".to_string(), "photos".to_string()], Vec::new()));
        assert!(seen.deleted("caps", "img_001.jpg"), "the file there not replaced");
    }
}
