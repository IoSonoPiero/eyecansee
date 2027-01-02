//! What only Windows can try, on its own disk (NTFS) and with its own programs, in folders of the
//! tests. Those that change the attributes of files, make links or start other programs are left out of
//! `cargo test`: one after the other in the Windows test machine (`tools/ignored-tests.md`).

use std::io::BufRead;
use std::os::windows::fs::{MetadataExt, symlink_file};
use std::process::{Command, Stdio};

use super::*;
use crate::crypt::originals::{Destroyed, Left, Promise, Why, destroy, promise};
use crate::crypt::verify::Checked;

const COMPRESSED: u32 = 0x800;
const ENCRYPTED: u32 = 0x4000;
const SPARSE: u32 = 0x200;

fn checked(items: &[PathBuf], wanted: &Path) -> Checked {
    lock(items, wanted).unwrap().checked.unwrap()
}

/// Destroyed as the program does, with what this disk says of itself.
fn gone(ok: Checked) -> Destroyed {
    destroy(ok, &Progress::default())
}

/// A program of Windows on `path`, after its other arguments; what it wrote.
fn run(program: &str, args: &[&str], path: &Path) -> String {
    let out = Command::new(program).args(args).arg(path).output().unwrap();
    format!("{program} {args:?}: {}, {}{}", out.status, String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

fn has(path: &Path, attribute: u32) -> bool {
    path.metadata().unwrap().file_attributes() & attribute != 0
}

fn read_only(path: &Path, on: bool) {
    let mut may = path.metadata().unwrap().permissions();
    may.set_readonly(on);
    std::fs::set_permissions(path, may).unwrap();
}

/// The one file `src`, the only one of its folder, refused: whole, with its own name.
fn refused(done: &Destroyed, src: &Path, data: &[u8], what: &str) {
    assert!(done.gone.is_empty() && matches!(&done.left[..], [(path, Left::Refused(why))] if path == src && !why.is_empty()), "{what}: {done:?}");
    assert_eq!(tree_names(src.parent().unwrap()), [src.file_name().unwrap().to_str().unwrap()], "{what}");
    assert!(std::fs::read(src).unwrap() == data, "{what}: its content changed");
}

/// Read-only, to be written over or, compressed, only deleted: refused, with its own name and not
/// the one that says nothing. Without the attribute it goes.
#[test]
#[ignore = "Windows: changes attributes of files, in the Windows test machine"]
fn crypt_read_only_live() {
    let d = Dir::new("win-read-only");
    let data = bytes(100_000);
    for compressed in [false, true] {
        let what = if compressed { "compressed" } else { "plain" };
        let src = d.put(&format!("{what}/a.jpg"), &data);
        if compressed {
            let said = run("compact", &["/c"], &src);
            assert!(has(&src, COMPRESSED), "{said}");
        }
        read_only(&src, true);
        let done = gone(checked(std::slice::from_ref(&src), &d.at(&format!("{what}.age"))));
        refused(&done, &src, &data, what);
        read_only(&src, false);
        let done = gone(checked(std::slice::from_ref(&src), &d.at(&format!("{what} again.age"))));
        assert!(done.left.is_empty() && tree_names(&d.at(what)).is_empty(), "{what}: {done:?}");
    }
}

/// A folder where the user may make no file, and so give no name: refused, whole, with its own. Allowed
/// again, it goes.
#[test]
#[ignore = "Windows: icacls, in the Windows test machine"]
fn crypt_name_refused_live() {
    let d = Dir::new("win-no-name");
    let data = bytes(100_000);
    let src = d.put("in/a.jpg", &data);
    let user = std::env::var("USERNAME").unwrap();
    let may = |args: &[&str]| assert!(Command::new("icacls").arg(d.at("in")).args(args).output().unwrap().status.success(), "icacls {args:?}");
    // WD: to make files in it. What is in it can still be written and deleted.
    may(&["/deny", &format!("{user}:(WD)")]);
    let made = std::fs::write(d.at("in/new"), b"new");
    let done = gone(checked(std::slice::from_ref(&src), &d.at("refused.age")));
    may(&["/remove:d", &user]);
    assert!(made.is_err(), "the folder still takes new files");
    refused(&done, &src, &data, "no new name");
    let done = gone(checked(std::slice::from_ref(&src), &d.at("allowed.age")));
    assert!(done.left.is_empty() && tree_names(&d.at("in")).is_empty(), "{done:?}");
}

/// Kept by NTFS where writing over does not help: only deleted, and so told.
fn only_deleted(d: &Dir, src: &Path) {
    let done = gone(checked(&[src.to_path_buf()], &d.at("a.age")));
    assert_eq!(done.gone, [(src.to_path_buf(), Promise::Unsure(Why::Elsewhere))], "{done:?}");
    assert!(done.left.is_empty() && tree_names(src.parent().unwrap()).is_empty());
}

#[test]
#[ignore = "Windows: compact, in the Windows test machine"]
fn crypt_compressed_live() {
    let d = Dir::new("win-compressed");
    let src = d.put("in/a.txt", &b"made up words, ".repeat(20_000));
    let said = run("compact", &["/c"], &src);
    assert!(has(&src, COMPRESSED), "{said}");
    only_deleted(&d, &src);
}

#[test]
#[ignore = "Windows: fsutil, in the Windows test machine"]
fn crypt_holes_live() {
    let d = Dir::new("win-holes");
    let src = d.put("in/a.bin", &bytes(2 << 20));
    let mut said = run("fsutil", &["sparse", "setflag"], &src);
    let out = Command::new("fsutil").args(["sparse", "setrange"]).arg(&src).args(["0", "1048576"]).output().unwrap();
    said += &String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && has(&src, SPARSE), "{said}");
    only_deleted(&d, &src);
}

/// Through SSH Windows may not open the user's key: then it is said, and is to be run in the session.
#[test]
#[ignore = "Windows: cipher (EFS, not in Windows Home), in the session of the Windows test machine"]
fn crypt_encrypted_by_windows_live() {
    let d = Dir::new("win-efs");
    let src = d.put("in/a.txt", b"made up words");
    let said = run("cipher", &["/e", "/a"], &src);
    if !has(&src, ENCRYPTED) {
        return crate::test_skip::skip(&format!("Windows did not encrypt the file: {}", said.split_whitespace().collect::<Vec<_>>().join(" ")));
    }
    only_deleted(&d, &src);
}

/// PowerShell with `path` open, until dropped.
struct Holding(std::process::Child);

impl Holding {
    /// `how`: the access and the sharing, as .NET names them.
    fn new(path: &Path, how: &str) -> Self {
        let line = format!("$f = [IO.File]::Open('{}', 'Open', {how}); [Console]::Out.WriteLine('open'); [void][Console]::In.ReadLine(); $f.Close()", path.display());
        let mut child = Command::new("powershell").args(["-NoProfile", "-Command", &line]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut said = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut said).unwrap();
        assert_eq!(said.trim(), "open", "{path:?} not opened");
        Holding(child)
    }
}

impl Drop for Holding {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

/// Open in another program: one that writes is not even encrypted; one that reads, and lets others
/// read, is encrypted, and not destroyed until it is closed.
#[test]
#[ignore = "Windows: starts PowerShell, in the Windows test machine"]
fn crypt_open_elsewhere_live() {
    let d = Dir::new("win-open");
    let data = bytes(100_000);
    let src = d.put("in/a.jpg", &data);
    let other = Holding::new(&src, "'ReadWrite', 'ReadWrite'");
    let r = lock(std::slice::from_ref(&src), &d.at("written.age"));
    drop(other);
    // ERROR_SHARING_VIOLATION.
    assert!(matches!(&r, Err(Error::Read(path, e)) if *path == src && e.raw_os_error() == Some(32)), "{r:?}");
    assert_eq!(tree_names(&d.0), ["in"], "nothing encrypted left");
    let other = Holding::new(&src, "'Read', 'Read'");
    let done = gone(checked(std::slice::from_ref(&src), &d.at("read.age")));
    refused(&done, &src, &data, "open to be read");
    drop(other);
    let done = gone(checked(std::slice::from_ref(&src), &d.at("closed.age")));
    assert_eq!(done.gone, [(src, Promise::Flash)], "{done:?}");
    assert!(done.left.is_empty() && tree_names(&d.at("in")).is_empty());
}

/// Audit 30/12 X30b.d8: open to be read in a program that lets others delete it, as the viewers and the
/// indexers do: its name goes at once, not when that program closes it, and so does its folder.
#[test]
fn one_open_elsewhere_leaves_its_folder_empty() {
    let d = Dir::new("win-shared");
    let src = d.put("in/a.jpg", b"a made-up photo");
    // Shared for everything, as the standard library opens.
    let other = std::fs::File::open(&src).unwrap();
    let done = gone(checked(&[d.at("in")], &d.at("in.zip.age")));
    assert!(done.left.is_empty() && !d.at("in").exists(), "{done:?}");
    drop(other);
}

/// Audit 30/12 X30.3: the encrypted file open to be written in another program: said with the words of the
/// system, not as gone or changed.
#[test]
fn an_encrypted_file_in_use_is_not_said_gone() {
    let d = Dir::new("win-sealed-shut");
    let (src, sealed) = (d.put("in/a.jpg", b"a made-up photo"), d.at("a.age"));
    let ok = checked(std::slice::from_ref(&src), &sealed);
    let other = std::fs::File::options().append(true).open(&sealed).unwrap();
    let done = gone(ok);
    assert!(matches!(&done.left[..], [(path, Left::Refused(why))] if *path == src && why.starts_with(sealed.to_str().unwrap()) && why.contains("os error 32")), "{done:?}");
    assert!(done.gone.is_empty() && std::fs::read(&src).unwrap() == b"a made-up photo");
    drop(other);
}

/// R15.2: the same at the start after a destruction cut short: nothing is asked and nothing deleted, as
/// the encrypted file is there; once that program closes it, the next start ends the work.
#[test]
fn an_encrypted_file_in_use_at_the_start_waits() {
    let d = Dir::new("win-sealed-in-use");
    let (hidden, note) = super::unfinished::cut(&d, &[d.put("in/a.jpg", b"a made-up photo")], "a.jpg.age", false);
    let other = std::fs::File::options().append(true).open(d.at("a.jpg.age")).unwrap();
    let left = tidy_in(&d.at("notes"));
    assert!(left.is_empty(), "asked, alone {}: {left:?}", left[0].alone());
    assert!(hidden.exists() && note.exists());
    drop(other);
    assert!(tidy_in(&d.at("notes")).is_empty() && !hidden.exists() && !note.exists());
}

/// Links put in place of the originals once they were checked: a link to a file, a junction in place
/// of a folder; and a second name given to a file, by then (which changes it) or before. What is outside
/// stays.
#[test]
#[ignore = "Windows: mklink and links to files (administrator, or developer mode), in the Windows test machine"]
fn crypt_links_put_after_the_check_live() {
    let d = Dir::new("win-links");
    // With "\\" only: `mklink` takes "/" for an option, and a link does not follow it.
    let native = |name: &str| d.at(name).components().collect::<PathBuf>();
    let (a, inner, named) = (d.put("in/Trip/a.jpg", b"first"), d.put("in/Trip/sub/x", b"x"), d.put("in/Trip/two names", b"two names"));
    let late = d.put("in/Trip/two names since", b"named since");
    let (secret, x) = (d.put("outside/secret", b"first"), d.put("outside/x", b"x"));
    std::fs::hard_link(&named, d.at("outside/other name")).unwrap();
    let ok = checked(&[d.at("in/Trip")], &d.at("Trip.zip.age"));
    std::fs::remove_file(&a).unwrap();
    symlink_file(native("outside/secret"), &a).unwrap();
    assert_eq!(std::fs::read(&a).unwrap(), b"first", "the link leads there");
    std::fs::remove_dir_all(d.at("in/Trip/sub")).unwrap();
    let junction = Command::new("cmd").args(["/c", "mklink", "/J"]).args([native("in/Trip/sub"), native("outside")]).output().unwrap();
    assert!(junction.status.success(), "{}", String::from_utf8_lossy(&junction.stderr));
    std::fs::hard_link(&late, d.at("outside/other name since")).unwrap();
    let done = gone(ok);
    assert_eq!(done.gone, [(named.clone(), Promise::Unsure(Why::OtherName))], "{done:?}");
    let left = |path: &Path| done.left.iter().find(|(p, _)| p == path).map(|(_, why)| why.clone());
    assert_eq!(left(&a), Some(Left::Changed));
    assert_eq!((left(&inner), left(&late)), (Some(Left::Changed), Some(Left::Changed)));
    assert_eq!(left(&d.at("in/Trip/sub")), Some(Left::Changed));
    assert_eq!(left(&d.at("in/Trip")), Some(Left::NotEmpty));
    assert_eq!((std::fs::read(&secret).unwrap(), std::fs::read(&x).unwrap(), std::fs::read(d.at("outside/other name")).unwrap()), (b"first".to_vec(), b"x".to_vec(), b"two names".to_vec()));
    assert_eq!(tree_names(&d.at("outside")), ["other name", "other name since", "secret", "x"]);
    assert_eq!(tree_names(&d.at("in/Trip")), ["a.jpg", "sub", "two names since"]);
}

/// There and back with paths over 260 characters, written as the program has them ("\\?\C:\"), and
/// with the work for the password that the program asks.
#[test]
#[ignore = "Windows: needs a disk with NTFS, in the Windows test machine"]
fn crypt_long_path_live() {
    let d = Dir::new("win-long");
    let deep = (0..6).fold(d.0.canonicalize().unwrap(), |dir, n| dir.join(format!("{n}{}", "d".repeat(50))));
    let src = deep.join("Trip/a.jpg");
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    std::fs::write(&src, b"made up").unwrap();
    assert!(src.as_os_str().len() > 300);
    assert_eq!(promise(&deep), Promise::Flash);
    let made = encrypt(&[deep.join("Trip")], &deep.join("Trip.zip.age"), &good(), true, &Progress::default()).unwrap();
    assert_eq!(made.path, deep.join("Trip.zip.age"));
    let done = gone(made.checked.unwrap());
    assert_eq!((done.gone, done.left), (vec![(src.clone(), Promise::Flash)], vec![]));
    assert_eq!(tree_names(&deep), ["Trip.zip.age"]);
    assert_eq!(unlock(&made.path, &deep).unwrap(), deep.join("Trip"));
    assert_eq!(std::fs::read(&src).unwrap(), b"made up");
}

/// A folder reached through the network is not promised as a disk of this computer, whatever it says.
#[test]
#[ignore = "Windows: needs the share \\\\localhost\\C$ (administrator)"]
fn crypt_network_folder_live() {
    let d = Dir::new("win-network");
    let here = d.0.to_str().unwrap();
    let there = here.strip_prefix("C:").map(|rest| format!(r"\\localhost\C${rest}")).expect("the temporary folder is on C:");
    assert!(Path::new(&there).is_dir(), "{there} not reached");
    assert_eq!((promise(&d.0), promise(Path::new(&there))), (Promise::Flash, Promise::Unsure(Why::UnknownDisk)));
}
