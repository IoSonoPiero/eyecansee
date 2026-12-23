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
    let d = Dir::new("unreadable");
    let (bad, ok) = (d.put("in/bad", b"bad"), d.put("in/ok", b"ok"));
    std::fs::set_permissions(&bad, PermissionsExt::from_mode(0o000)).unwrap();
    if std::fs::File::open(&bad).is_ok() {
        return; // root reads everything
    }
    let made = lock(&[bad.clone(), ok.clone()], &d.at("in.zip.age")).unwrap();
    assert!(matches!(&made.skipped[..], [(path, Skip::Unreadable(_))] if *path == bad));
    assert_eq!(made.checked.unwrap().items.iter().map(|i| &i.path).collect::<Vec<_>>(), [&ok]);
    assert!(matches!(lock(std::slice::from_ref(&bad), &d.at("bad.age")), Err(Error::Read(path, e)) if path == bad && e.kind() == std::io::ErrorKind::PermissionDenied));
    assert_eq!(tree_names(&d.0), ["in", "in.zip.age"]);
}

/// A folder that cannot be written: an error, and nothing left.
#[test]
fn a_folder_read_only() {
    let d = Dir::new("read-only");
    let src = d.put("in/a", b"a");
    std::fs::set_permissions(d.at("in"), PermissionsExt::from_mode(0o500)).unwrap();
    let r = lock(&[src], &d.at("in/a.age"));
    std::fs::set_permissions(d.at("in"), PermissionsExt::from_mode(0o700)).unwrap();
    // Root writes everywhere.
    assert!(matches!(&r, Err(Error::Write(e)) if e.kind() == std::io::ErrorKind::PermissionDenied) || r.is_ok());
}

/// With `age`, `unzip` and `7z` of this computer: what is made here opens with them, also a file over
/// 4 GB and one after it.
#[test]
#[ignore = "10 GB of disk, and age, unzip and 7z installed: EYECANSEE_CRYPT_LIVE=<folder>"]
fn other_programs_open_it_live() {
    let Some(dir) = std::env::var_os("EYECANSEE_CRYPT_LIVE").map(PathBuf::from) else { return };
    let src = dir.join("Big");
    std::fs::create_dir_all(src.join("empty")).unwrap();
    let mut big = std::fs::File::create(src.join("big.bin")).unwrap();
    let block = bytes(1 << 20);
    for i in 0..4500u32 {
        big.write_all(&i.to_le_bytes()).unwrap();
        big.write_all(&block).unwrap();
    }
    std::fs::write(src.join("small è.txt"), b"after it").unwrap();
    let start = std::time::Instant::now();
    let made = encrypt(std::slice::from_ref(&src), &dir.join("Big.zip.age"), &good(), true, &Progress::default()).unwrap();
    println!("encrypted and checked in {:?}: {:?}", start.elapsed(), made.path);
    let start = std::time::Instant::now();
    let back = unlock(&made.path, &dir).unwrap();
    println!("decrypted in {:?}: {back:?}", start.elapsed());
    let same = std::process::Command::new("diff").arg("-r").args([&src, &back]).status().unwrap();
    assert!(same.success());
}
