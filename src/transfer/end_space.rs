//! A name that ends with a space (`foto.jpg `), and a folder with a space in front at the top of
//! a place (review of 23/12). `opendal` takes the blanks off both ends of every path it is given
//! (`normalize_path`: ` abc/def ` is `abc/def`), so what this computer reads and writes through it
//! (`Store::read`, `size`, `exists`, `write_chunks`, Delete for good of a file) goes to `foto.jpg`,
//! while what goes through `std::fs` (the listings, `claim`, the renames, the trash) keeps the name
//! as it is. The grid never shows such a file (`jpg ` is no extension it knows): it travels inside a
//! folder copied or moved, where every file goes.
//!
//! Each test says what should happen. Those that fail today are `#[ignore]`, with why: nothing of
//! the program was changed for them (Piero decides); `cargo test end_space -- --ignored` shows them. Made-up names and contents, in folders of
//! these tests; the servers are the fake ones of the other tests, the phone mtp-rs's virtual one.

use std::path::{Path, PathBuf};

use super::*;

// Made-up contents: no real file.
const PLAIN: &str = "the photo named without the space";
const SPACED: &str = "the photo named with the space";
const THEIRS: &str = "a photo already on this computer";
/// What the fake FTP server holds as `foto.jpg` and as `foto.jpg ` (`ftp::tests::fake`).
const FTP_PLAIN: &str = "not a jpeg";
const FTP_SPACED: &str = "the first photo, longer than the path of a link";

/// A folder of this computer for one test, gone at its end.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Folder {
    fn new(what: &str, files: &[(&str, &str)]) -> Folder {
        let dir = Folder(std::env::temp_dir().join(format!("eyecansee-end-space-{}-{what}", std::process::id())));
        let _ = std::fs::remove_dir_all(&dir.0);
        std::fs::create_dir_all(&dir.0).unwrap();
        dir.put(files);
        dir
    }

    /// The files `files` (path, content) put there; a path that ends with "/" is a folder.
    fn put(&self, files: &[(&str, &str)]) {
        for (path, content) in files {
            let full = self.0.join(path);
            if path.ends_with('/') {
                std::fs::create_dir_all(&full).unwrap();
            } else {
                std::fs::create_dir_all(full.parent().unwrap()).unwrap();
                std::fs::write(&full, content).unwrap();
            }
        }
    }

    /// The place of this folder, as the program opens a folder of this computer.
    fn store(&self) -> Store {
        store_of(&self.0)
    }

    /// Every file below `below` (a folder of it, "" for all), with its content, as the disk holds
    /// them, by path; an empty folder with "/" at its end.
    fn holds(&self, below: &str) -> Held {
        fn walk(top: &Path, dir: &Path, found: &mut Vec<(String, String)>) {
            let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            if entries.is_empty() && dir != top {
                found.push((format!("{}/", dir.strip_prefix(top).unwrap().display()), String::new()));
            }
            for e in entries {
                if e.path().is_dir() {
                    walk(top, &e.path(), found);
                } else {
                    found.push((e.path().strip_prefix(top).unwrap().display().to_string(), String::from_utf8_lossy(&std::fs::read(e.path()).unwrap()).into_owned()));
                }
            }
        }
        let (top, mut found) = (self.0.join(below), Vec::new());
        walk(&top, &top, &mut found);
        found
    }
}

fn store_of(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
}

/// Files by path, with their content (`Folder::holds`).
type Held = Vec<(String, String)>;
/// A paste: the questions asked, how it ended, what arrived, and what is left where it came from.
type Pasted<Left> = (usize, Result<(), Error>, Held, Left);

/// `files` as `Folder::holds` gives them.
fn files(files: &[(&str, &str)]) -> Held {
    files.iter().map(|(p, c)| (p.to_string(), c.to_string())).collect()
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

/// The paste of `paths` of `from` (`cut`: a move) into `to_dir` of `to`, as the program does it:
/// the questions it would ask first (`conflicts`), answered Replace, then the paste. How many
/// questions, and how the paste ended.
async fn paste(from: (&Store, &str), paths: &[&str], cut: bool, to: (&Store, &str), to_dir: &str) -> (usize, Result<(), Error>) {
    let clip = Clip { op: from.0.clone(), base: from.1.into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut, text: String::new() };
    let asked = match conflicts(&clip, to.0, to.1, to_dir).await {
        Ok(asked) => asked,
        Err(e) => return (0, Err(e)),
    };
    let choices = asked.iter().map(|(src, _)| (src.clone(), Choice::Replace)).collect();
    let p = Progress::default();
    let (_, r) = run(&clip, to.0, to.1, to_dir, &choices, &p).await;
    let left_out: Vec<String> = p.failed.lock().unwrap().iter().map(|(f, e)| format!("{f}: {}", e.0)).collect();
    println!("paste of {paths:?} (cut: {cut}): {} questions, {r:?}; not read: {left_out:?}; refused: {:?}", asked.len(), p.refused.lock().unwrap());
    (asked.len(), r)
}

const PC: &str = "test-end-space-pc://";

/// The folder `src` of the fake FTP server pasted into `to/` of a folder of this computer that
/// holds `there`: the questions asked, how it ended, what `to/` holds after, and the names the
/// server still has in `src`.
fn from_ftp(src: &str, cut: bool, there: &[(&str, &str)]) -> Pasted<Vec<String>> {
    let dir = Folder::new(&format!("ftp-{}-{cut}-{}", src.trim_end_matches('/'), there.len()), &[("to/", "")]);
    dir.put(there);
    let (target, seen) = crate::ftp::tests::fake::start();
    // A server whose listings tell a link from a folder (as ProFTPD): one a move deletes from.
    seen.tells.store(true, Ordering::SeqCst);
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    let (asked, r) = rt().block_on(paste((&server, "ftp://test-end-space/"), &[src], cut, (&dir.store(), PC), "to/"));
    let mut left = seen.names(src);
    left.sort();
    (asked, r, dir.holds("to"), left)
}

/// The names of `dir` of the fake FTP server as the program reads them (all of them, and those
/// the grid shows), and each file read through its name.
fn ftp_names(dir: &str) -> (Vec<String>, Vec<String>, Held) {
    let (target, _seen) = crate::ftp::tests::fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    rt().block_on(async {
        let mut names: Vec<String> = server.names(dir).await.unwrap().into_iter().collect();
        names.sort();
        let grid = server.list(dir).await.unwrap().files.into_iter().map(|f| f.path).collect();
        let mut read = Vec::new();
        for n in &names {
            let content = server.read(&format!("{dir}{n}")).await.map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_else(|e| format!("error: {}", e.0));
            read.push((n.clone(), content));
        }
        (names, grid, read)
    })
}

/// `foto.jpg ` of a fake SFTP server pasted (as a folder's copy pastes each file) into `to/` of a
/// folder of this computer that holds `foto.jpg`: how it ended, what `to/` holds, and the names
/// left on the server.
fn from_sftp(cut: bool) -> Pasted<Vec<String>> {
    let dir = Folder::new(&format!("sftp-{cut}"), &[("to/foto.jpg", THEIRS)]);
    rt().block_on(async {
        let (server, _world) = crate::sftp::tests::fake::start(&[("foto.jpg ", SPACED.len() as u64, SPACED.as_bytes())]).await;
        let server = Store::Sftp(server);
        let (asked, r) = paste((&server, "sftp://test-end-space/"), &["foto.jpg "], cut, (&dir.store(), PC), "to/").await;
        let mut left: Vec<String> = server.names("").await.unwrap_or_default().into_iter().filter(|n| n.starts_with("foto")).collect();
        left.sort();
        (asked, r, dir.holds("to"), left)
    })
}

/// The folder `DCIM/album/` of mtp-rs's virtual phone, with `foto.jpg` and `foto.jpg `, pasted
/// into `pc/` of this computer: how it ended, what `pc/` holds, and what the phone's folder
/// holds after.
fn from_phone(cut: bool) -> Pasted<Held> {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = Folder::new(&format!("phone-{cut}"), &[("phone/DCIM/album/foto.jpg", PLAIN), ("phone/DCIM/album/foto.jpg ", SPACED), ("pc/", "")]);
    // A made-up serial.
    let serial = format!("eyecansee-test-end-space-{}-{cut}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: dir.0.join("phone"), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (asked, r) = rt.block_on(paste((&phone, &format!("mtp://{serial}/")), &["Internal storage/DCIM/album/"], cut, (&store_of(&dir.0.join("pc")), PC), ""));
    let (on_pc, on_phone) = (dir.holds("pc"), dir.holds("phone/DCIM"));
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    (asked, r, on_pc, on_phone)
}

/// The folder `album/` of a disk of this computer, with `foto.jpg ` (`spaced`) and, with `plain`,
/// `foto.jpg`, pasted into another disk of it (two places: a copy, never a rename), or with
/// `same` into `to/` of its own disk: how it ended, what arrived, and what the folder holds after.
fn from_disk(plain: Option<&str>, spaced: &str, cut: bool, same: bool) -> Pasted<Held> {
    let what = format!("{}-{}-{cut}-{same}", plain.is_some(), spaced.len());
    let from = Folder::new(&format!("disk-{what}"), &[("album/foto.jpg ", spaced), ("to/", "")]);
    if let Some(plain) = plain {
        from.put(&[("album/foto.jpg", plain)]);
    }
    let to = Folder::new(&format!("disk-to-{what}"), &[]);
    let (to_store, to_base, to_dir) = if same { (from.store(), PC, "to/") } else { (to.store(), "test-end-space-other://", "") };
    let (asked, r) = rt().block_on(paste((&from.store(), PC), &["album/"], cut, (&to_store, to_base), to_dir));
    let arrived = if same { from.holds("to") } else { to.holds("") };
    (asked, r, arrived, from.holds("album"))
}

/// `album/foto.jpg ` of this computer, with `both` beside `foto.jpg`, pasted (as a folder's copy
/// pastes each file: the fake server makes no folder) into `/loop/` of the fake FTP server: how it
/// ended, what the server received (path, content), and what the folder holds after.
fn to_ftp(both: bool, cut: bool) -> (Result<(), Error>, Held, Held) {
    let from = Folder::new(&format!("to-ftp-{both}-{cut}"), &[("album/foto.jpg ", SPACED)]);
    if both {
        from.put(&[("album/foto.jpg", PLAIN)]);
    }
    let (target, seen) = crate::ftp::tests::fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    let (_, r) = rt().block_on(paste((&from.store(), PC), &["album/foto.jpg "], cut, (&server, "ftp://test-end-space/"), "loop/"));
    let mut sent: Vec<(String, String)> = seen.stored.lock().unwrap().iter().map(|(p, c)| (p.clone(), String::from_utf8_lossy(c).into_owned())).collect();
    sent.sort();
    (r, sent, from.holds("album"))
}

/// What one request about `d/foto.jpg ` of this computer, beside `d/foto.jpg`, did: its answer,
/// and what `d/` holds after.
fn asked_of_the_spaced<T: std::fmt::Debug>(what: &str, ask: impl AsyncFnOnce(Store) -> T) -> (T, Held) {
    let dir = Folder::new(what, &[("d/foto.jpg", PLAIN), ("d/foto.jpg ", SPACED)]);
    let answer = rt().block_on(ask(dir.store()));
    println!("{what}: {answer:?}");
    (answer, dir.holds("d"))
}

/// A name that ends with a space comes whole from an FTP server (MLSD and LIST), and is read as
/// itself there; the grid does not show it, on a server or on this computer (`jpg ` is no
/// extension of a picture): it is never chosen alone, it travels with its folder.
#[test]
fn the_grid_does_not_show_it() {
    for dir in ["end-space/", "end-space-list/"] {
        assert_eq!(ftp_names(dir), (vec!["foto.jpg ".to_string()], Vec::new(), files(&[("foto.jpg ", FTP_SPACED)])), "{dir}");
    }
    let (listed, _) = asked_of_the_spaced("listed", async |op| {
        let l = op.list("d/").await.unwrap();
        (l.files.into_iter().map(|f| f.path).collect::<Vec<_>>(), l.unseen)
    });
    assert_eq!(listed, (vec!["d/foto.jpg".to_string()], vec!["foto.jpg ".to_string()]));
}

/// A folder copied from an FTP server brings `foto.jpg ` under its name. Today: its content
/// arrives as `foto.jpg`, beside an empty `foto.jpg `.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): copied from FTP, `foto.jpg ` is written as `foto.jpg`, beside an empty `foto.jpg `"]
fn a_folder_copied_from_ftp_keeps_the_name() {
    let (asked, r, arrived, _) = from_ftp("end-space/", false, &[]);
    assert_eq!((asked, r, arrived), (0, Ok(()), files(&[("end-space/foto.jpg ", FTP_SPACED)])));
}

/// The same from a server with LIST only, moved: the file arrives under its name, then leaves the
/// server. Today: it leaves the server and is `foto.jpg` here.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): moved from FTP, `foto.jpg ` is written as `foto.jpg` and leaves the server"]
fn a_folder_moved_from_ftp_with_list_only_keeps_the_name() {
    let (asked, r, arrived, left) = from_ftp("end-space-list/", true, &[]);
    assert_eq!((asked, r, arrived, left), (0, Ok(()), files(&[("end-space-list/foto.jpg ", FTP_SPACED)]), Vec::new()));
}

/// A folder from an FTP server merged into one of this computer that holds `foto.jpg`: the one
/// question is about the folder, and `foto.jpg `, another name, lands beside `foto.jpg`. Today,
/// copied or moved: `foto.jpg` is written over with it, not sent to the trash, and nothing says it.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): a folder merged from FTP writes `foto.jpg ` over the `foto.jpg` there, without a question"]
fn a_folder_merged_from_ftp_never_writes_over_the_other_name() {
    let there = [("to/end-space/foto.jpg", THEIRS)];
    let after = files(&[("end-space/foto.jpg", THEIRS), ("end-space/foto.jpg ", FTP_SPACED)]);
    let outcomes = [false, true].map(|cut| from_ftp("end-space/", cut, &there));
    assert_eq!(outcomes, [(1, Ok(()), after.clone(), vec!["foto.jpg ".to_string()]), (1, Ok(()), after, Vec::new())]);
}

/// A folder of an FTP server with `foto.jpg` and `foto.jpg `, two photos, moved to this computer:
/// both arrive. Today: the second is written over the first, both leave the server, and the
/// photo `foto.jpg` is nowhere any more.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): data lost: a folder with `foto.jpg` and `foto.jpg ` moved from FTP keeps one photo"]
fn a_folder_moved_from_ftp_with_both_names_loses_none() {
    let (asked, r, arrived, left) = from_ftp("end-space-two/", true, &[]);
    assert_eq!((asked, r, arrived, left), (0, Ok(()), files(&[("end-space-two/foto.jpg", FTP_PLAIN), ("end-space-two/foto.jpg ", FTP_SPACED)]), Vec::new()));
}

/// `foto.jpg ` of an SFTP server, copied and moved to a folder of this computer that holds
/// `foto.jpg`: nothing to ask, two names. Today: `foto.jpg` is written over, without a question.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): from SFTP, `foto.jpg ` is written over the `foto.jpg` there, without a question"]
fn a_file_from_sftp_never_writes_over_the_other_name() {
    let after = files(&[("foto.jpg", THEIRS), ("foto.jpg ", SPACED)]);
    let outcomes = [false, true].map(from_sftp);
    assert_eq!(outcomes, [(0, Ok(()), after.clone(), vec!["foto.jpg ".to_string()]), (0, Ok(()), after, Vec::new())]);
}

/// A folder of a phone with both names, copied and moved to this computer: both photos arrive.
/// Today: one file with the content of `foto.jpg `; moved, the photo `foto.jpg` is nowhere.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): data lost: a folder with `foto.jpg` and `foto.jpg ` moved from a phone keeps one photo"]
fn a_folder_from_a_phone_with_both_names_loses_none() {
    let both = files(&[("album/foto.jpg", PLAIN), ("album/foto.jpg ", SPACED)]);
    let outcomes = [false, true].map(from_phone);
    assert_eq!(outcomes, [(0, Ok(()), both.clone(), both.clone()), (0, Ok(()), both, Vec::new())]);
}

/// A folder of this computer with both names, copied and moved to another disk of it: both
/// arrive. Today `foto.jpg ` is read as `foto.jpg`, for as many bytes as its own size: the copy of
/// `foto.jpg` is cut to that size, and moved, its original goes.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): data lost: between two disks `foto.jpg ` is read as `foto.jpg`, whose copy is cut short"]
fn a_folder_of_a_disk_with_both_names_goes_whole_to_another_disk() {
    let both = files(&[("album/foto.jpg", PLAIN), ("album/foto.jpg ", SPACED)]);
    let outcomes = [false, true].map(|cut| from_disk(Some(PLAIN), SPACED, cut, false));
    assert_eq!(outcomes, [(0, Ok(()), both.clone(), files(&[("foto.jpg", PLAIN), ("foto.jpg ", SPACED)])), (0, Ok(()), both, Vec::new())]);
}

/// The same with `foto.jpg ` the longer of the two. Today its read fails ("became shorter"), and
/// what the failed write removes is the copy of `foto.jpg` just made: moved, `foto.jpg` is on
/// neither disk.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): data lost: between two disks the failed copy of `foto.jpg ` removes the copy of `foto.jpg`"]
fn a_folder_of_a_disk_with_the_spaced_one_longer_goes_whole_to_another_disk() {
    // Made up, longer than `PLAIN`.
    const LONGER: &str = "the photo named with the space, the longer of the two by far";
    let both = files(&[("album/foto.jpg", PLAIN), ("album/foto.jpg ", LONGER)]);
    let outcomes = [false, true].map(|cut| from_disk(Some(PLAIN), LONGER, cut, false));
    assert_eq!(outcomes, [(0, Ok(()), both.clone(), files(&[("foto.jpg", PLAIN), ("foto.jpg ", LONGER)])), (0, Ok(()), both, Vec::new())]);
}

/// A folder of this computer with `foto.jpg ` alone, copied and moved to another disk: it
/// arrives. Today it is not read ("not found"), an empty `foto.jpg ` is left where it would go,
/// and the original stays.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): between two disks `foto.jpg ` alone is not found, and an empty file is left"]
fn a_folder_of_a_disk_with_the_spaced_one_alone_goes_to_another_disk() {
    let alone = files(&[("album/foto.jpg ", SPACED)]);
    let outcomes = [false, true].map(|cut| from_disk(None, SPACED, cut, false));
    assert_eq!(outcomes, [(0, Ok(()), alone.clone(), files(&[("foto.jpg ", SPACED)])), (0, Ok(()), alone, Vec::new())]);
}

/// On one disk a move is a rename by `std::fs`: both names arrive as they are.
#[test]
fn a_folder_moved_on_one_disk_keeps_both_names() {
    let both = files(&[("album/foto.jpg", PLAIN), ("album/foto.jpg ", SPACED)]);
    assert_eq!(from_disk(Some(PLAIN), SPACED, true, true), (0, Ok(()), both, Vec::new()));
}

/// `foto.jpg ` of this computer copied to an FTP server, alone and beside `foto.jpg`, then moved:
/// the server receives it, with its content. Today: alone it is "not found"; beside `foto.jpg`
/// the server receives the content of `foto.jpg`, and moved, `foto.jpg` is the one that goes.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): to FTP, `foto.jpg ` is not found, or the content of `foto.jpg` is sent in its place"]
fn a_file_of_this_computer_goes_to_ftp_as_itself() {
    let sent = files(&[("/loop/foto.jpg ", SPACED)]);
    let outcomes = [(false, false), (true, false), (true, true)].map(|(both, cut)| to_ftp(both, cut));
    let expected = [
        (Ok(()), sent.clone(), files(&[("foto.jpg ", SPACED)])),
        (Ok(()), sent.clone(), files(&[("foto.jpg", PLAIN), ("foto.jpg ", SPACED)])),
        (Ok(()), sent, files(&[("foto.jpg", PLAIN)])),
    ];
    assert_eq!(outcomes, expected);
}

fn text(r: Result<Vec<u8>, Error>) -> Result<String, Error> {
    r.map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Read, measured and looked for, `foto.jpg ` of this computer is itself. Today it is `foto.jpg`.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): `foto.jpg ` of this computer is read, measured and looked for as `foto.jpg`"]
fn a_file_of_this_computer_is_read_as_itself() {
    let (read, _) = asked_of_the_spaced("read", async |op| (text(op.read("d/foto.jpg ").await), op.size("d/foto.jpg ").await, op.exists("d/foto.jpg ").await));
    assert_eq!(read, (Ok(SPACED.to_string()), Ok(SPACED.len() as u64), true));
}

/// Deleted for good, `foto.jpg ` of this computer goes, `foto.jpg` stays. Today `foto.jpg` goes.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): data lost: Delete for good of `foto.jpg ` deletes `foto.jpg`"]
fn delete_for_good_takes_the_file_named() {
    let (r, left) = asked_of_the_spaced("delete-for-good", async |op| op.delete("d/foto.jpg ", Deletion::Permanent).await);
    assert_eq!((r, left), (Ok(()), files(&[("foto.jpg", PLAIN)])));
}

/// A new file written as `foto.jpg ` (Save as…, a copy under a new name) takes that name, free or
/// just left free, and `foto.jpg` beside it stays. Today its content goes to the name without the
/// space, over the file there, and the name asked holds an empty file.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): a new file `foto.jpg ` is written over `foto.jpg`, and an empty `foto.jpg ` is left"]
fn a_new_file_takes_the_name_asked() {
    let free = asked_of_the_spaced("new-file", async |op| crate::replace::write_new(&op, "d/nuova.jpg ", b"new".to_vec()).await);
    let left = asked_of_the_spaced("new-file-over", async |op| {
        op.delete("d/foto.jpg ", Deletion::TrashFolder).await.unwrap();
        crate::replace::write_new(&op, "d/foto.jpg ", b"new".to_vec()).await
    });
    let expected = [
        (Ok(()), files(&[("foto.jpg", PLAIN), ("foto.jpg ", SPACED), ("nuova.jpg ", "new")])),
        (Ok(()), files(&[(".EyeCanSee-trash/foto.jpg ", SPACED), ("foto.jpg", PLAIN), ("foto.jpg ", "new")])),
    ];
    assert_eq!([free, left], expected);
}

/// What goes through `std::fs` keeps the name: Rename from it, to it and onto the other one, the
/// trash folder, a folder deleted for good with it inside, a file saved over it (its new content
/// written under a hidden name, then renamed) and one written over it.
#[test]
fn renames_trash_and_saves_keep_the_name() {
    let both = |spaced: &str| files(&[("foto.jpg", PLAIN), ("foto.jpg ", spaced)]);
    let (r, left) = asked_of_the_spaced("rename", async |op| op.rename("d/foto.jpg ", "nuova.jpg").await);
    assert_eq!((r, left), (Ok("d/nuova.jpg".to_string()), files(&[("foto.jpg", PLAIN), ("nuova.jpg", SPACED)])));
    let (r, left) = asked_of_the_spaced("rename-to-spaced", async |op| op.rename("d/foto.jpg", "altra.jpg ").await);
    assert_eq!((r, left), (Ok("d/altra.jpg ".to_string()), files(&[("altra.jpg ", PLAIN), ("foto.jpg ", SPACED)])));
    let (r, left) = asked_of_the_spaced("rename-onto", async |op| op.rename("d/foto.jpg ", "foto.jpg").await);
    assert_eq!((r.map_err(|e| e.0), left), (Err("error-exists"), both(SPACED)));
    let (r, left) = asked_of_the_spaced("delete-trash-folder", async |op| op.delete("d/foto.jpg ", Deletion::TrashFolder).await);
    assert_eq!((r, left), (Ok(()), files(&[(".EyeCanSee-trash/foto.jpg ", SPACED), ("foto.jpg", PLAIN)])));
    let (r, left) = asked_of_the_spaced("delete-folder", async |op| op.delete("d/", Deletion::Permanent).await);
    assert_eq!((r, left), (Ok(()), Vec::new()));
    let (r, left) = asked_of_the_spaced("save", async |op| crate::replace::replace(&op, "d/foto.jpg ", b"saved".to_vec(), Deletion::Permanent).await);
    assert_eq!((r, left), (Ok(()), both("saved")));
    let (r, left) = asked_of_the_spaced("save-trash-folder", async |op| crate::replace::replace(&op, "d/foto.jpg ", b"saved".to_vec(), Deletion::TrashFolder).await);
    assert_eq!((r, left), (Ok(()), files(&[(".EyeCanSee-trash/foto.jpg ", SPACED), ("foto.jpg", PLAIN), ("foto.jpg ", "saved")])));
    let (r, left) = asked_of_the_spaced("write-over", async |op| crate::replace::write_whole(&op, "d/foto.jpg ", b"over".to_vec()).await);
    assert_eq!((r, left), (Ok(()), both("over")));
}

/// At the top of a place (the root of a disk of Windows or of a share; here the folder of the
/// test) a folder with a space in front, ` album`, beside `album`: a file of it is read as
/// itself, a new file goes into it, and deleted for good, its file goes. Today each goes to
/// `album`: its file is read, the new file is written there (an empty one in ` album`), and its
/// file is the one deleted.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): at the top of a place ` album/` is read, written and deleted as `album/`"]
fn a_folder_with_a_space_in_front_at_the_top_is_itself() {
    let top = Folder::new("top", &[(" album/a.jpg", SPACED), ("album/a.jpg", PLAIN)]);
    let op = top.store();
    let asked = rt().block_on(async { (text(op.read(" album/a.jpg").await), crate::replace::write_new(&op, " album/b.jpg", b"new".to_vec()).await, op.delete(" album/a.jpg", Deletion::Permanent).await) });
    assert_eq!((asked, top.holds("")), ((Ok(SPACED.to_string()), Ok(()), Ok(())), files(&[(" album/b.jpg", "new"), ("album/a.jpg", PLAIN)])));
}

/// A folder ` album` pasted at the top of a place that holds `album`: it arrives beside it. Today
/// the paste stops at its first file with "No such file or directory": the folder was made as
/// `album`. Nothing is written over.
#[test]
#[ignore = "defect found on 23/12, not corrected (Piero decides): a folder ` album` pasted at the top of a place stops with an error"]
fn a_folder_with_a_space_in_front_is_pasted_at_the_top() {
    let from = Folder::new("top-from", &[(" album/c.jpg", SPACED)]);
    let to = Folder::new("top-to", &[("album/c.jpg", THEIRS)]);
    let pasted = rt().block_on(paste((&from.store(), PC), &[" album/"], false, (&to.store(), "test-end-space-other://"), ""));
    assert_eq!((pasted, to.holds("")), ((0, Ok(())), files(&[(" album/c.jpg", SPACED), ("album/c.jpg", THEIRS)])));
}
