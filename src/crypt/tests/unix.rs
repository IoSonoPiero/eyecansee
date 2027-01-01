//! What only Linux can try: links, pipes, permissions, the other programs.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;

use super::*;

/// Links are never followed: not in a folder, not chosen themselves, not written "link/". Pipes are
/// not opened (a read of one waits for ever), names that are not text are told.
#[test]
fn links_and_pipes_left_out() {
    use std::os::unix::ffi::OsStrExt;
    let d = Dir::new("links");
    let src = folder(&d);
    d.put("outside/secret.txt", b"outside");
    std::os::unix::fs::symlink(d.at("outside"), src.join("to a folder")).unwrap();
    std::os::unix::fs::symlink(d.at("outside/secret.txt"), src.join("to a file")).unwrap();
    let pipe = std::ffi::CString::new(src.join("pipe").as_os_str().as_bytes()).unwrap();
    // SAFETY: a path ending in a zero, alive for the call.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    let odd = src.join(std::ffi::OsStr::from_bytes(b"odd \xff name"));
    std::fs::write(&odd, b"odd").unwrap();
    let made = lock(std::slice::from_ref(&src), &d.at("Trip.zip.age")).unwrap();
    let mut skipped = made.skipped;
    skipped.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(skipped, [(odd, Skip::Name), (src.join("pipe"), Skip::NotAFile), (src.join("to a file"), Skip::Link), (src.join("to a folder"), Skip::Link)]);
    assert!(made.checked.unwrap().items.iter().all(|i| !i.path.starts_with(d.at("outside"))));
    std::fs::create_dir(d.at("out")).unwrap();
    unlock(&made.path, &d.at("out")).unwrap();
    assert_eq!(tree(&d.at("out")).len(), 9);

    let link = src.join("to a folder");
    for link in [link.clone(), PathBuf::from(format!("{}/", link.display())), src.join("to a file")] {
        assert!(matches!(lock(&[link], &d.at("no.age")), Err(Error::Nothing)));
    }
    assert!(!d.at("no.age").exists());
}

/// "a\" would come back from a zip as a folder: left out and told; a folder with such a name, or that
/// file alone, not in a zip, are encrypted.
#[test]
fn a_name_that_ends_as_a_folder_of_windows() {
    let d = Dir::new("backslash");
    let (odd, ok) = (d.put("in/a\\", b"odd"), d.put("in/dir\\/b", b"b"));
    let made = lock(&[d.at("in")], &d.at("in.zip.age")).unwrap();
    assert_eq!(made.skipped, [(odd.clone(), Skip::Name)]);
    assert!(made.checked.unwrap().items.iter().any(|i| i.path == ok));
    std::fs::create_dir(d.at("out")).unwrap();
    unlock(&made.path, &d.at("out")).unwrap();
    assert_eq!(tree(&d.at("out")).keys().collect::<Vec<_>>(), ["in", "in/dir\\", "in/dir\\/b"]);
    let alone = lock(&[odd], &d.at("a.age")).unwrap().path;
    assert_eq!(std::fs::read(unlock(&alone, &d.at("out")).unwrap()).unwrap(), b"odd");
}

/// A file that cannot be read is told, and the rest is encrypted; alone, it is an error.
#[test]
fn an_unreadable_file_is_told() {
    crate::test_skip::as_a_user();
    let d = Dir::new("unreadable");
    let (bad, ok) = (d.put("in/bad", b"bad"), d.put("in/ok", b"ok"));
    std::fs::set_permissions(&bad, PermissionsExt::from_mode(0o000)).unwrap();
    let made = lock(&[bad.clone(), ok.clone()], &d.at("in.zip.age")).unwrap();
    assert!(matches!(&made.skipped[..], [(path, Skip::Unreadable(_))] if *path == bad));
    assert_eq!(made.checked.unwrap().items.iter().map(|i| &i.path).collect::<Vec<_>>(), [&ok]);
    assert!(matches!(lock(std::slice::from_ref(&bad), &d.at("bad.age")), Err(Error::Read(path, e)) if path == bad && e.kind() == std::io::ErrorKind::PermissionDenied));
    assert_eq!(tree_names(&d.0), ["in", "in.zip.age"]);
}

/// E.52: what an archive holds was open to others, in clear, while it was unpacked. Open to nobody else until it is
/// whole; then each item has its own permissions, and the folder made for them those of any new one.
#[test]
fn an_archive_is_private_while_it_is_unpacked() {
    let d = Dir::new("private");
    let mode = |path: &Path| format!("{:o}", path.metadata().unwrap().permissions().mode() & 0o777);
    let items = [d.put("in/a.bin", &bytes(4 * PIECE)), d.put("in/b.bin", b"b")];
    std::fs::set_permissions(&items[1], PermissionsExt::from_mode(0o640)).unwrap();
    let sealed = lock(&items, &d.at("Two.zip.age")).unwrap().path;
    std::fs::create_dir(d.at("out")).unwrap();
    let (p, hidden) = (Progress::default(), crate::trash::part_name(&d.at("out/Two"), 0));
    let meanwhile = std::thread::scope(|s| {
        // Stopped after its first piece, the first file begun.
        let (reached, go) = p.part_way(Phase::Decrypting);
        let running = s.spawn(|| decrypt(&sealed, &d.at("out"), &good(), &p));
        reached.recv_timeout(crate::test_wait::limit(60)).expect("nothing decrypted");
        let meanwhile = [mode(&hidden), mode(&hidden.join("a.bin"))];
        drop(go);
        running.join().unwrap().unwrap();
        meanwhile
    });
    assert_eq!(meanwhile, ["700", "600"]);
    let now = ["out/Two", "out/Two/a.bin", "out/Two/b.bin"].map(|name| mode(&d.at(name)));
    assert_eq!(now, [mode(&d.at("out")), mode(&items[0]), "640".into()]);
}

/// E.51: a private file encrypted, and decrypted, was open to others, in clear the second time. Each has the permissions
/// and the attributes of the one it is made from, before its first byte; one that is read-only too, once whole.
#[cfg(target_os = "linux")]
#[test]
fn a_file_encrypted_or_decrypted_keeps_its_permissions() {
    use crate::replace::private_tests::linux::{attribute, mode, private};
    let d = Dir::new("kept-private");
    let src = d.at("a.bin");
    let own = private(&src);
    std::fs::write(&src, bytes(4 * PIECE)).unwrap();
    std::fs::create_dir(d.at("out")).unwrap();
    let seen = |path: &Path| (mode(path), attribute(path));
    // Stopped after its first piece, the new file begun.
    let half_way = |phase, hidden: &Path, job: &(dyn Fn(&Progress) -> PathBuf + Sync)| {
        let p = Progress::default();
        std::thread::scope(|s| {
            let (reached, go) = p.part_way(phase);
            let running = s.spawn(|| job(&p));
            reached.recv_timeout(crate::test_wait::limit(60)).expect("nothing written");
            let meanwhile = seen(hidden);
            drop(go);
            (meanwhile, running.join().unwrap())
        })
    };
    for left in [0o600, 0o400] {
        std::fs::set_permissions(&src, PermissionsExt::from_mode(left)).unwrap();
        let sealed = d.at(&format!("{left:o}.age"));
        let whole = (left, own.1.clone());
        let (meanwhile, made) = half_way(Phase::Encrypting, &crate::trash::part_name(&sealed, 0), &|p| encrypt_with(CHEAP, std::slice::from_ref(&src), &sealed, &good(), true, p).unwrap().path);
        assert_eq!((meanwhile, seen(&made)), (own.clone(), whole.clone()), "encrypted, {left:o}");
        let (meanwhile, made) = half_way(Phase::Decrypting, &crate::trash::part_name(&d.at(&format!("out/{left:o}")), 0), &|p| decrypt(&sealed, &d.at("out"), &good(), p).unwrap().path);
        assert_eq!((meanwhile, seen(&made)), (own.clone(), whole), "decrypted, {left:o}");
        assert_eq!(std::fs::read(&made).unwrap(), std::fs::read(&src).unwrap());
    }
}

/// A folder that cannot be written: an error, and nothing left.
#[test]
fn a_folder_read_only() {
    crate::test_skip::as_a_user();
    let d = Dir::new("read-only");
    let src = d.put("in/a", b"a");
    std::fs::set_permissions(d.at("in"), PermissionsExt::from_mode(0o500)).unwrap();
    let r = lock(&[src], &d.at("in/a.age"));
    std::fs::set_permissions(d.at("in"), PermissionsExt::from_mode(0o700)).unwrap();
    assert!(matches!(&r, Err(Error::Write(e)) if e.kind() == std::io::ErrorKind::PermissionDenied), "{:?}", r.err());
}

/// `command` runs to its end without an error; not installed, the test fails.
fn runs(command: &mut std::process::Command) {
    let start = std::time::Instant::now();
    let done = command.env("LC_ALL", "C.UTF-8").output().unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(done.status.success(), "{command:?}: {}\n{}{}", done.status, String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    println!("{:?} in {:.1?}", command.get_program(), start.elapsed());
}

/// `file` decrypted into `to` by the program `age`, which reads a password only from a terminal: one
/// of its own, with the password typed on it.
fn age_decrypts(file: &Path, to: &Path) {
    use std::os::fd::FromRawFd;
    use std::os::unix::process::CommandExt;
    let (mut typed, mut shown) = (-1, -1);
    // SAFETY: the two numbers are alive for the call, the rest may be null; then each is owned once.
    let (mut keyboard, terminal) = unsafe {
        assert_eq!(libc::openpty(&mut typed, &mut shown, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()), 0);
        (std::fs::File::from_raw_fd(typed), std::fs::File::from_raw_fd(shown))
    };
    keyboard.write_all(b"made-up test password\n").unwrap();
    let mut age = std::process::Command::new("age");
    age.args(["-d", "-o"]).args([to, file]).stdin(terminal);
    // SAFETY: only two system calls between the fork and the program: a session of its own, whose
    // terminal is its input.
    unsafe {
        age.pre_exec(|| match libc::setsid() != -1 && libc::ioctl(0, libc::TIOCSCTTY, 0) != -1 {
            true => Ok(()),
            false => Err(std::io::Error::last_os_error()),
        });
    }
    runs(&mut age);
}

/// With `age`, `unzip` and `7z` of this computer: what is made here opens with them, a file alone
/// and a folder, also with a file over 4 GB and one after it. What each gives is as the originals.
#[test]
#[ignore = "20 GB of disk, and age, unzip and 7z installed: EYECANSEE_CRYPT_LIVE=<folder>"]
fn other_programs_open_it_live() {
    use std::process::Command;
    let dir = PathBuf::from(std::env::var_os("EYECANSEE_CRYPT_LIVE").expect("EYECANSEE_CRYPT_LIVE=<folder>")).join("eyecansee-crypt-live");
    let _ = std::fs::remove_dir_all(&dir);
    let block = bytes(1 << 20);
    for blocks in [3, 4500u32] {
        let src = dir.join("Made up");
        std::fs::create_dir_all(src.join("empty")).unwrap();
        let mut big = std::fs::File::create(src.join("big.bin")).unwrap();
        for i in 0..blocks {
            big.write_all(&i.to_le_bytes()).unwrap();
            big.write_all(&block).unwrap();
        }
        std::fs::write(src.join("small è.txt"), b"after it").unwrap();
        println!("--- {blocks} MB");
        let same = |back: &Path| runs(Command::new("diff").arg("-r").args([&src, back]));

        let alone = src.join("big.bin");
        let made = encrypt(std::slice::from_ref(&alone), &dir.join("big.bin.age"), &good(), true, &Progress::default()).unwrap().path;
        age_decrypts(&made, &dir.join("big.bin"));
        runs(Command::new("cmp").args([&alone, &dir.join("big.bin")]));
        std::fs::remove_file(dir.join("big.bin")).unwrap();
        std::fs::remove_file(made).unwrap();

        let made = encrypt(std::slice::from_ref(&src), &dir.join("Made up.zip.age"), &good(), true, &Progress::default()).unwrap().path;
        let back = unlock(&made, &dir).unwrap();
        same(&back);
        std::fs::remove_dir_all(back).unwrap();
        let (zip, out) = (dir.join("Made up.zip"), dir.join("out"));
        age_decrypts(&made, &zip);
        std::fs::remove_file(made).unwrap();
        runs(Command::new("unzip").arg("-q").arg(&zip).arg("-d").arg(&out));
        same(&out.join("Made up"));
        std::fs::remove_dir_all(&out).unwrap();
        runs(Command::new("7z").args(["x", "-y"]).arg(format!("-o{}", out.display())).arg(&zip));
        same(&out.join("Made up"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
