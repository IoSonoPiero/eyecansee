//! Tests only: what the tests on a real server, a folder of gvfs or the trash may touch, asked in one
//! place (audit 0.80.0). Those tests delete, and log in with what they are given: a variable left set for
//! another server, or a filter too wide, must not take them to anything of the user's. So, in the tests:
//! - a connection goes only to this computer (`LOCAL`), where the test container is: `sftp::connect` and
//!   `ftp::Server::connect` ask it for every one, whatever the test, and the variables with an address
//!   are read here, where a wrong one stops the test before anything;
//! - `~/.ssh` is never read nor written: a folder of its own is in its place (`ssh_dir`);
//! - of the trash only what comes from a folder of the test is seen (`trashed`);
//! - a folder made on a server or a phone goes at the end, passed or not (`in_a_folder`);
//! - a made-up disk is mounted only where the computer does not see it (`own_mounts`).
//!
//! A refusal is a failure that says why, never a test passed.

use std::path::{Path, PathBuf};

use crate::source::{Deletion, Error, Store};

const LOCAL: [&str; 4] = ["127.0.0.1", "localhost", "::1", "[::1]"];

/// Why a test may not connect to `host`, if it may not.
pub(crate) fn host(host: &str) -> Result<(), Error> {
    if LOCAL.contains(&host) {
        return Ok(());
    }
    Err(("error-detail", format!("a test connects only to the test container on this computer ({}), not to {host:?}", LOCAL.join(", "))))
}

/// The folder in place of `~/.ssh` in the tests: `EYECANSEE_SSH_DIR`, or one that is not there.
pub(crate) fn ssh_dir() -> PathBuf {
    let own = || std::env::temp_dir().join(format!("eyecansee-test-ssh-{}", std::process::id()));
    std::env::var_os("EYECANSEE_SSH_DIR").map_or_else(own, PathBuf::from)
}

/// Why a test may not use the folder `ssh` (`None`: `~/.ssh`) or the key files `keys`, if it may not.
pub(crate) fn own_keys<'a>(ssh: Option<&Path>, keys: impl IntoIterator<Item = &'a PathBuf>) -> Result<(), Error> {
    own_keys_of(std::env::home_dir().as_deref(), ssh, keys)
}

/// `path` with no link in it, in one form whether it is there or not (E.49): what is there of it as the
/// system has it (on Windows "\\?\C:\…", with its own capitals), then the rest, on Windows in small letters.
fn real(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let there = path.ancestors().find_map(|a| Some(a.canonicalize().ok()?.join(path.strip_prefix(a).ok()?)));
    let real = there.unwrap_or(path);
    if cfg!(windows) { real.to_string_lossy().to_lowercase().into() } else { real }
}

/// `own_keys` for a user whose folder is `home`. A link to `~/.ssh` is `~/.ssh`.
fn own_keys_of<'a>(home: Option<&Path>, ssh: Option<&Path>, keys: impl IntoIterator<Item = &'a PathBuf>) -> Result<(), Error> {
    let theirs = home.map(|h| real(&h.join(".ssh")));
    let refused = |p: &Path| theirs.as_ref().is_some_and(|t| real(p).starts_with(t));
    let why = |what: String| Err(("error-detail", format!("a test never uses the user's own SSH folder: {what}")));
    match ssh {
        None => return why("no folder in its place (EYECANSEE_SSH_DIR)".into()),
        Some(ssh) if refused(ssh) => return why(format!("EYECANSEE_SSH_DIR is {ssh:?}")),
        Some(_) => {}
    }
    match keys.into_iter().find(|k| refused(k)) {
        Some(key) => why(format!("the key {key:?} is in it")),
        None => Ok(()),
    }
}

#[track_caller]
fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} not set"))
}

/// The address of the test server in the variable `name` (`EYECANSEE_SFTP`, `EYECANSEE_FTP`).
#[track_caller]
pub(crate) fn address(name: &str) -> String {
    let url = var(name);
    usable(&url, std::env::var_os("EYECANSEE_SSH_DIR").is_some()).unwrap_or_else(|why| panic!("{name}: {why}"));
    url
}

/// Why the address `url` is not one for the tests, `ssh_dir` saying whether there is a folder in place
/// of `~/.ssh`. The address is not repeated: it holds the password.
fn usable(url: &str, ssh_dir: bool) -> Result<(), String> {
    let url = url::Url::parse(url).map_err(|e| format!("not an address: {e}"))?;
    host(url.host_str().unwrap_or_default()).map_err(|e| e.1)?;
    if url.scheme() == "sftp" && !ssh_dir {
        return Err("EYECANSEE_SSH_DIR not set (a folder in place of ~/.ssh, with the server in its known_hosts)".into());
    }
    Ok(())
}

/// The FTP server of `EYECANSEE_FTP_HOST`, `_PORT`, `_USER` and `_PASSWORD`.
#[track_caller]
pub(crate) fn ftp_target() -> crate::ftp::Target {
    let name = var("EYECANSEE_FTP_HOST");
    host(&name).unwrap_or_else(|why| panic!("EYECANSEE_FTP_HOST: {}", why.1));
    crate::ftp::Target { host: name, port: var("EYECANSEE_FTP_PORT").parse().unwrap(), user: var("EYECANSEE_FTP_USER"), password: var("EYECANSEE_FTP_PASSWORD"), secure: false }
}

/// The folder or the file of a gvfs mount in the variable `name` (`EYECANSEE_GVFS_DIR`, `_FILE`): of a
/// phone, or of the test server.
#[track_caller]
pub(crate) fn gvfs(name: &str) -> PathBuf {
    let path = PathBuf::from(var(name));
    mounted(&path).unwrap_or_else(|why| panic!("{name}: {why}"));
    path
}

/// Why `path` is not one for the tests: only below `gvfs/<kind>:host=<host>,…/` (a phone has a kind of
/// its own; a Windows share says `server=`).
fn mounted(path: &Path) -> Result<(), String> {
    let mount = path.iter().skip_while(|c| *c != "gvfs" && *c != ".gvfs").nth(1).and_then(|m| m.to_str()).and_then(|m| m.split_once(':'));
    let Some((kind, rest)) = mount else { return Err(format!("{path:?} is not on a gvfs mount")) };
    if matches!(kind, "mtp" | "gphoto2") {
        return Ok(());
    }
    let server = rest.split(',').find_map(|part| part.strip_prefix("host=").or_else(|| part.strip_prefix("server=")));
    host(server.unwrap_or_default()).map_err(|e| e.1)
}

/// What the trash of the system has from below `dir`, a folder of the test: the only way a test takes
/// items of the trash to put them back or delete them. The list of the system has those of every disk,
/// a stick's too, and a name alone tells nothing of whose they are.
#[track_caller]
pub(crate) fn trashed(dir: &Path) -> Vec<::trash::TrashItem> {
    // Windows' Recycle Bin gives "C:\…", `canonicalize` "\\?\C:\…".
    let real = |p: &Path| PathBuf::from(p.canonicalize().unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().trim_start_matches(r"\\?\"));
    let dir = real(dir);
    let own = dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with("eyecansee-"));
    let run = std::env::var_os("AUDIT_ENV").is_some_and(|run| dir.starts_with(real(Path::new(&run))));
    assert!(own || run, "{dir:?} is not a folder of a test: what the trash has from it may be the user's");
    ::trash::os_limited::list().unwrap().into_iter().filter(|i| i.original_path().starts_with(&dir)).collect()
}

/// `check` on the new folder `dir` of `op`, deleted at the end, passed or not. One already there is not
/// the test's: the test stops, and it stays.
pub(crate) async fn in_a_folder<T>(op: &Store, dir: &str, check: impl Future<Output = T>) -> T {
    make(op, dir).await;
    // On the heap: these are long, and a debug build keeps each on the stack of the test.
    let checked = futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(Box::pin(check))).await;
    unmake(op, dir, checked).await
}

/// `in_a_folder` for a test that runs its own steps on `rt`.
pub(crate) fn in_a_folder_of<T>(rt: &tokio::runtime::Runtime, op: &Store, dir: &str, check: impl FnOnce() -> T) -> T {
    rt.block_on(make(op, dir));
    let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check));
    rt.block_on(unmake(op, dir, checked))
}

async fn make(op: &Store, dir: &str) {
    assert!(!op.is_dir(dir).await, "{dir} already exists");
    op.create_dir(dir).await.unwrap();
}

/// The failure of the test before that of the deletion, which is printed.
async fn unmake<T>(op: &Store, dir: &str, checked: std::thread::Result<T>) -> T {
    let deleted = op.delete(dir, Deletion::Permanent).await;
    println!("{dir} deleted: {deleted:?}");
    let checked = checked.unwrap_or_else(|e| std::panic::resume_unwind(e));
    deleted.unwrap();
    checked
}

/// Stops a test that mounts made-up disks where the whole computer would see them: started by root
/// without `unshare` it would put them over the real folders.
#[cfg(target_os = "linux")]
#[track_caller]
pub(crate) fn own_mounts() {
    let of = |process: &str| std::fs::read_link(format!("/proc/{process}/ns/mnt"));
    apart(of("self"), of("1")).unwrap_or_else(|why| panic!("run inside unshare --user --map-root-user --mount: {why}"));
}

/// Why the mounts of this process, `own`, may be those of the computer, `system`, if they may. A user
/// may not ask for the latter, and may not mount there either.
#[cfg(target_os = "linux")]
fn apart(own: std::io::Result<PathBuf>, system: std::io::Result<PathBuf>) -> Result<(), String> {
    match (own, system) {
        (Ok(_), Err(e)) if e.kind() == std::io::ErrorKind::PermissionDenied => Ok(()),
        (Ok(own), Ok(system)) if own != system => Ok(()),
        (own, system) => Err(format!("its mounts are {own:?}, the computer's {system:?}")),
    }
}

/// Only this computer: names that begin or end as it does are others.
#[test]
fn only_the_server_of_this_computer() {
    for own in LOCAL {
        assert_eq!(host(own), Ok(()));
    }
    for other in ["", "nas.invalid", "localhost.invalid", "127.0.0.1.invalid", "not-localhost", "192.0.2.1", "0.0.0.0"] {
        assert!(host(other).is_err_and(|e| e.1.contains("only to the test container")), "{other:?}");
    }
    assert_eq!(usable("ftp://made-up:made-up@127.0.0.1:2121/x/", false), Ok(()));
    assert_eq!(usable("sftp://made-up@localhost:2222/x/", true), Ok(()));
    assert!(usable("sftp://made-up@localhost:2222/x/", false).is_err_and(|e| e.contains("EYECANSEE_SSH_DIR not set")));
    for url in ["sftp://made-up:s3cret@nas.invalid/", "ftp://made-up:s3cret@nas.invalid/", "ftps://made-up:s3cret@localhost.invalid/", "nas.invalid"] {
        assert!(usable(url, true).is_err_and(|e| !e.contains("s3cret")), "{url}");
    }
}

/// A connection asked for by any test, not only by those that read their address here: refused before
/// the network is asked, on every kind of server.
#[test]
fn no_test_connects_elsewhere() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    for url in ["ftp://made-up:x@server.invalid/", "ftps://made-up:x@server.invalid/", "sftp://made-up:x@server.invalid/"] {
        let refused = rt.block_on(crate::source::open(url).unwrap().op.names("")).unwrap_err();
        assert!(refused.1.contains("only to the test container"), "{url}: {refused:?}");
    }
}

/// The user's SSH folder by its own path, by a link and by a key in it, in a made-up home.
#[test]
fn never_the_users_ssh_folder() {
    let home = crate::test_folders::Scratch::new("eyecansee-made-up-home");
    let (theirs, own) = (home.join(".ssh"), home.join("own"));
    for d in [&theirs, &own] {
        std::fs::create_dir(d).unwrap();
    }
    let asked = |ssh: Option<&Path>, keys: &[PathBuf]| own_keys_of(Some(&home), ssh, keys).map_err(|e| e.1);
    assert_eq!(asked(Some(&own), &[own.join("id_ed25519")]), Ok(()));
    assert_eq!(asked(Some(&home.join("not there")), &[]), Ok(()));
    assert!(asked(None, &[]).is_err_and(|e| e.contains("EYECANSEE_SSH_DIR")));
    assert!(asked(Some(&theirs), &[]).is_err());
    assert!(asked(Some(&own), &[own.join("id_ed25519"), theirs.join("id_rsa")]).is_err_and(|e| e.contains("id_rsa")));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&theirs, home.join("link")).unwrap();
        assert!(asked(Some(&home.join("link")), &[]).is_err(), "through a link");
    }
    assert!(own_keys(Some(&ssh_dir()), &[]).is_ok(), "the folder of the tests");
}

/// A key or a folder not there yet, in the user's SSH folder by any of its paths, whether that folder is
/// there or not (E.49). Made-up homes: "real" with a `.ssh`, "bare" without.
#[test]
fn never_the_users_ssh_folder_for_a_file_not_there() {
    let dir = crate::test_folders::Scratch::new("eyecansee-made-up-homes");
    std::fs::create_dir_all(dir.join("real/.ssh")).unwrap();
    std::fs::create_dir(dir.join("bare")).unwrap();
    let used = |home: &str, file: &str| {
        let (home, file) = (dir.join(home), dir.join(file));
        let asked = |ssh: &Path, keys: &[PathBuf]| own_keys_of(Some(&home), Some(ssh), keys).is_ok();
        asked(&file, &[]) || asked(&dir.join("own"), std::slice::from_ref(&file))
    };
    let mut theirs = vec![("real", "real/.ssh/new"), ("real", "real/.ssh/new/one"), ("bare", "bare/.ssh"), ("bare", "bare/.ssh/new")];
    #[cfg(unix)]
    {
        std::fs::create_dir(dir.join("elsewhere")).unwrap();
        for (to, link) in [("real", "to-real"), ("bare", "to-bare"), ("real/.ssh", "elsewhere/.ssh")] {
            std::os::unix::fs::symlink(dir.join(to), dir.join(link)).unwrap();
        }
        theirs.extend([("to-real", "to-real/.ssh/new"), ("to-real", "real/.ssh/new"), ("real", "to-real/.ssh/new"), ("to-bare", "bare/.ssh/new"), ("bare", "to-bare/.ssh/new"), ("elsewhere", "elsewhere/.ssh/new")]);
    }
    #[cfg(windows)]
    theirs.extend([("real", "real/.SSH/new"), ("REAL", "real/.ssh/new"), ("bare", "bare/.SSH/new"), ("bare", "BARE/.Ssh/new")]);
    theirs.retain(|(home, file)| used(home, file));
    assert!(theirs.is_empty(), "(home, file) let through: {theirs:?}");
    for (home, file) in [("real", "real/new"), ("real", "real/.ssh-other/new"), ("bare", "real/.ssh/new"), ("bare", "bare/own/new")] {
        assert!(used(home, file), "{file} is not in the SSH folder of {home}");
    }
}

#[test]
fn only_the_gvfs_mounts_of_the_tests() {
    for own in ["/run/user/1000/gvfs/mtp:host=made_up_phone/Internal storage", "/run/user/1000/gvfs/sftp:host=127.0.0.1,port=2222,user=made-up/x", "/home/made-up/.gvfs/ftp:host=localhost,user=made-up/x"] {
        assert_eq!(mounted(Path::new(own)), Ok(()), "{own}");
    }
    for other in ["/run/user/1000/gvfs/sftp:host=nas.invalid,user=made-up/x", "/run/user/1000/gvfs/smb-share:server=nas.invalid,share=x/", "/run/user/1000/gvfs/google-drive:user=made-up/", "/run/user/1000/gvfs", "/mnt/nas/x"] {
        assert!(mounted(Path::new(other)).is_err(), "{other}");
    }
}

/// Two files of the same name in the trash, from two folders: only that of the folder asked about; and
/// a folder that is no test's is refused.
#[cfg(target_os = "linux")]
#[test]
fn only_what_the_test_sent_to_the_trash() {
    if crate::audit_family_1::own_folder("test_live::only_what_the_test_sent_to_the_trash") {
        return;
    }
    let dirs = ["one", "another"].map(|d| crate::audit_family_1::guard().join(d));
    for d in &dirs {
        std::fs::create_dir(d).unwrap();
        std::fs::write(d.join("other (2).jpg"), "made up").unwrap();
        ::trash::delete(d.join("other (2).jpg")).unwrap();
    }
    assert_eq!(trashed(&dirs[0]).iter().map(|i| i.original_path()).collect::<Vec<_>>(), [dirs[0].join("other (2).jpg")]);
    for theirs in ["/home/made-up/Pictures", "/home/made-up", "/"] {
        assert!(std::panic::catch_unwind(|| trashed(Path::new(theirs))).is_err(), "{theirs}");
    }
}

/// The items of the trash and the folders of gvfs are asked for here, in every test: `replaced.rs`, the
/// program's own, finds an item by its place and its time.
#[test]
fn asked_for_nowhere_else() {
    fn look(dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                look(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("src/test_live.rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                let asks = |l: &str| l.contains("var(\"EYECANSEE_GVFS_") || (l.contains("os_limited::list(") && !path.ends_with("src/replaced.rs"));
                found.extend(text.lines().zip(1..).filter(|(l, _)| asks(l)).map(|(l, n)| format!("{}:{n}: {}", path.display(), l.trim())));
            }
        }
    }
    let mut found = Vec::new();
    look(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
    assert!(found.is_empty(), "to ask through test_live: {found:#?}");
}

/// A folder of a test goes with what is in it when the test passes and when it fails, whose failure is
/// still the one told; one that was there stays.
#[test]
fn a_folder_made_goes_also_when_the_test_fails() {
    let here = crate::test_folders::Scratch::new("ecs-in-a-folder");
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(here.to_str().unwrap())).unwrap());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let step = |fails: bool| {
        std::fs::write(here.join("made/a.jpg"), "made up").unwrap();
        assert!(!fails, "a made-up failure");
        7
    };
    let way = |own_steps: bool, dir: &str, fails: bool| {
        if own_steps { in_a_folder_of(&rt, &op, dir, || step(fails)) } else { rt.block_on(in_a_folder(&op, dir, async { step(fails) })) }
    };
    for own_steps in [false, true] {
        assert_eq!((way(own_steps, "made/", false), here.join("made").exists()), (7, false), "{own_steps}: passed");
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| way(own_steps, "made/", true))).unwrap_err();
        assert_eq!((failed.downcast_ref::<&str>(), here.join("made").exists()), (Some(&"a made-up failure"), false), "{own_steps}: failed");
        std::fs::create_dir(here.join("there")).unwrap();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| way(own_steps, "there/", false))).is_err(), "{own_steps}: there already");
        std::fs::remove_dir(here.join("there")).expect("the folder that was there");
    }
}

/// The mounts of a process beside those of the computer: the same ones, its own, not to be known.
#[cfg(target_os = "linux")]
#[test]
fn never_the_mounts_of_the_computer() {
    let (one, other) = (|| Ok(PathBuf::from("mnt:[1]")), || Ok(PathBuf::from("mnt:[2]")));
    let error = |kind: std::io::ErrorKind| Err(kind.into());
    assert!(apart(one(), one()).is_err(), "root without unshare");
    assert_eq!(apart(one(), other()), Ok(()));
    assert_eq!(apart(one(), error(std::io::ErrorKind::PermissionDenied)), Ok(()), "a user, inside unshare or not");
    assert!(apart(one(), error(std::io::ErrorKind::NotFound)).is_err());
    assert!(apart(error(std::io::ErrorKind::NotFound), other()).is_err());
}
