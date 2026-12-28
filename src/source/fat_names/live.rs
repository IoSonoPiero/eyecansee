//! What a stick pulled out right after each command would have, on a real FAT32 (D460): the image that
//! is mounted is copied as it is at that moment, and the copy read with `mtools`, never mounted.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::audit_family_1::{guard, own_folder};
use crate::source::{Deletion, Store};
use crate::transfer::{Clip, Progress, run};

/// The size that the image `image` has of `path`, by `mdir`: "a        jpg     95776 2026-12-28  17:00".
fn size(image: &Path, path: &str) -> Option<u64> {
    let (dir, own) = path.rsplit_once('/').unwrap();
    let out = Command::new("mdir").arg("-i").arg(image).arg(format!("::{dir}/")).output().expect("mtools");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    // The long name is last; a short one is told apart in two, "a        jpg".
    let named = |l: &&str| l.ends_with(&format!(" {own}")) || own.split_once('.').is_some_and(|(stem, ext)| l.split_whitespace().take(2).eq([stem, ext]));
    let line: Vec<&str> = text.lines().find(named)?.split_whitespace().collect();
    line.windows(2).find(|w| w[1].len() == 10 && w[1].split('-').count() == 3)?[0].parse().ok()
}

struct Fat {
    image: PathBuf,
    copy: PathBuf,
    /// The top folder of the disk.
    top: PathBuf,
    wrong: Vec<String>,
}

impl Fat {
    /// The disk as it is now must have `file` with `data` in it.
    fn has(&mut self, after: &str, file: &Path, data: &[u8]) {
        std::fs::copy(&self.image, &self.copy).unwrap();
        let path = format!("/{}", file.strip_prefix(&self.top).unwrap().display());
        let seen = size(&self.copy, &path);
        let read = Command::new("mtype").arg("-i").arg(&self.copy).arg(format!("::{path}")).output().expect("mtools").stdout;
        println!("{after}: {path}: {seen:?} bytes of {}, the same content: {}", data.len(), read == data);
        if seen != Some(data.len() as u64) || read != data {
            self.wrong.push(format!("{after}: {path}"));
        }
    }
}

/// Copy, Cut, a move on the disk (a file, a folder), Rename, Save, Delete. `EYECANSEE_FAT_DIR`: a folder
/// of the image mounted, where this user can write; `EYECANSEE_FAT_IMAGE`: the file of the image.
#[test]
#[ignore = "needs a FAT32 image mounted: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE"]
fn names_on_a_real_fat_live() {
    if own_folder("source::fat_names::live::names_on_a_real_fat_live") {
        return;
    }
    let var = |name: &str| PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name} not set"))).canonicalize().unwrap();
    let dir = var("EYECANSEE_FAT_DIR").join("eyecansee-names");
    std::fs::create_dir(&dir).expect("a folder left by another run: delete it");
    assert!(crate::crypt::late_names(&dir), "{dir:?} is not on a FAT disk");
    let pc = guard().join("work");
    std::fs::create_dir_all(&pc).unwrap();
    let mut fat = Fat { image: var("EYECANSEE_FAT_IMAGE"), copy: guard().join("copy.img"), top: crate::devices::mount_of(&dir.to_string_lossy()).unwrap().into(), wrong: Vec::new() };
    // Each file its own content, and its own size.
    crate::stick::pretend::plug(&fat.top);
    let data = |n: u8| (0..90_000 + usize::from(n) * 1000).map(|i| (i % 251) as u8 ^ n).collect::<Vec<u8>>();
    let put = |file: PathBuf, n| {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, data(n)).unwrap();
        std::fs::File::open(&file).unwrap().sync_all().unwrap();
        for d in file.ancestors().skip(1).take_while(|d| d.starts_with(&dir)) {
            crate::source::folder_on_disk(d).unwrap();
        }
    };
    for (file, n) in [("copy.jpg", 1), ("cut.jpg", 2)] {
        put(pc.join(file), n);
    }
    for (file, n) in [("a/move.jpg", 3), ("a/album/in.jpg", 4), ("a/name.jpg", 5), ("a/save.jpg", 6), ("a/saved.jpg", 7), ("a/trash.jpg", 8)] {
        put(dir.join(file), n);
    }
    std::fs::create_dir(dir.join("b")).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root("/")).unwrap());
    let at = |p: &Path| p.to_str().unwrap().trim_start_matches('/').to_string();
    let to = format!("{}/", at(&dir.join("b")));
    let paste = |path: String, cut: bool, same: bool| {
        let clip = Clip { op: op.clone(), base: "made up".into(), paths: vec![path], cut, text: String::new() };
        rt.block_on(run(&clip, &op, if same { "made up" } else { "another" }, &to, &HashMap::new(), &Progress::default())).1.unwrap();
    };

    paste(at(&pc.join("copy.jpg")), false, false);
    fat.has("Copy", &dir.join("b/copy.jpg"), &data(1));
    paste(at(&pc.join("cut.jpg")), true, false);
    fat.has("Cut", &dir.join("b/cut.jpg"), &data(2));
    assert!(!pc.join("cut.jpg").exists());
    paste(at(&dir.join("a/move.jpg")), true, true);
    fat.has("Move on the disk", &dir.join("b/move.jpg"), &data(3));
    paste(format!("{}/", at(&dir.join("a/album"))), true, true);
    fat.has("Move of a folder", &dir.join("b/album/in.jpg"), &data(4));
    rt.block_on(op.rename(&at(&dir.join("a/name.jpg")), "other.jpg")).unwrap();
    fat.has("Rename", &dir.join("a/other.jpg"), &data(5));
    for (own, how, n) in [("save.jpg", Deletion::TrashFolder, 9), ("saved.jpg", Deletion::Permanent, 10)] {
        rt.block_on(crate::replace::replace(&op, &at(&dir.join("a").join(own)), data(n), how)).unwrap();
        fat.has("Save", &dir.join("a").join(own), &data(n));
    }
    fat.has("Save, the original in the trash folder", &dir.join("a").join(crate::source::TRASH_DIR).join("save.jpg"), &data(6));
    rt.block_on(op.delete(&at(&dir.join("a/trash.jpg")), Deletion::SystemTrash)).unwrap();
    let item = ::trash::os_limited::list().unwrap().into_iter().find(|i| i.original_path() == dir.join("a/trash.jpg")).expect("in the trash");
    let note = PathBuf::from(&item.id);
    let held = note.parent().unwrap().with_file_name("files").join(note.file_stem().unwrap());
    fat.has("Delete", &held, &data(8));
    fat.has("Delete, its note", &note, &std::fs::read(&note).unwrap());
    ::trash::os_limited::purge_all([item]).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(fat.wrong.is_empty(), "not whole on the disk: {:#?}", fat.wrong);
}
