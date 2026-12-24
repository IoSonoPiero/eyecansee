//! Encrypt and Decrypt killed halfway.

use std::path::Path;

use age::secrecy::SecretString;

use super::{BIG, Op, put, made_up};

const FILES: &[(&str, u8, usize)] = &[("p/a.jpg", 1, BIG), ("p/f/b.jpg", 2, 300_000), ("p/f/c.txt", 3, 60)];

/// Made up, for the tests.
fn password() -> SecretString {
    SecretString::from("made up for a test".to_string())
}

fn encrypt(dir: &Path, item: &str, to: &str) {
    crate::crypt::encrypt(&[dir.join(item)], &dir.join(to), &password(), true, &Default::default()).unwrap();
}

fn decrypt(dir: &Path, file: &str) {
    crate::crypt::decrypt(&dir.join(file), &dir.join("out"), &password(), &Default::default()).unwrap();
}

/// Whether the encrypted file `bytes`, never the same twice, opens with all of its files.
fn opens(path: &str, bytes: &[u8]) -> bool {
    if !path.ends_with(".age") {
        return false;
    }
    let dir = crate::audit_family_1::guard().join("opened");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("it.age"), bytes).unwrap();
    let Ok(made) = crate::crypt::decrypt(&dir.join("it.age"), &dir, &password(), &Default::default()) else { return false };
    match made.path.is_dir() {
        true => [("b.jpg", 2, 300_000), ("c.txt", 3, 60)].iter().all(|(n, seed, len)| std::fs::read(made.path.join(n)).is_ok_and(|b| b == made_up(*seed, *len))),
        false => std::fs::read(made.path).is_ok_and(|b| b == made_up(1, BIG)),
    }
}

#[test]
fn encrypt_a_file() {
    let mut op = Op::new("killed::crypted::encrypt_a_file", |dir| put(dir, FILES), |dir| encrypt(dir, "p/a.jpg", "p/a.jpg.age"));
    op.whole = opens;
    op.killed_at_each_moment();
}

#[test]
fn encrypt_a_folder() {
    let mut op = Op::new("killed::crypted::encrypt_a_folder", |dir| put(dir, FILES), |dir| encrypt(dir, "p/f", "p/f.zip.age"));
    op.whole = opens;
    op.killed_at_each_moment();
}

/// The encrypted file must be the same at each run: made once.
fn encrypted(dir: &Path, item: &str, name: &str) {
    let kept = dir.with_file_name(format!("kept-{name}"));
    std::fs::create_dir_all(dir.join("out")).unwrap();
    if !kept.exists() {
        put(dir, FILES);
        encrypt(dir, item, &format!("out/{name}"));
        std::fs::rename(dir.join(format!("out/{name}")), &kept).unwrap();
        std::fs::remove_dir_all(dir.join("p")).unwrap();
    }
    std::fs::copy(kept, dir.join(format!("out/{name}"))).unwrap();
}

#[test]
fn decrypt_a_file() {
    Op::new("killed::crypted::decrypt_a_file", |dir| encrypted(dir, "p/a.jpg", "a.jpg.age"), |dir| decrypt(dir, "out/a.jpg.age")).killed_at_each_moment();
}

#[test]
fn decrypt_a_folder() {
    Op::new("killed::crypted::decrypt_a_folder", |dir| encrypted(dir, "p/f", "f.zip.age"), |dir| decrypt(dir, "out/f.zip.age")).killed_at_each_moment();
}
