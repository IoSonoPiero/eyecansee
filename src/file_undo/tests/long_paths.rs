//! D231: paths past the 260 characters of Windows' old limit in Delete and in the Undo of a paste
//! that replaced a file. Questions more than checks: each case prints one line ("D231: …") and
//! fails only if a file is LOST, neither at its place nor whole in the trash, or if the Undo leaves it
//! in the trash. On Windows they use the real Recycle Bin, so by hand and on a test machine; on Linux the trash of the test's own
//! folder. Every file is made up, with a name of its own (process and case); only those are taken
//! out of the trash at the end. A case is a process: one that hangs or ends badly is seen as such.

use super::*;
use crate::audit_family_1::{folder_of_length, guard, own_folder_phases, phase};
use crate::i18n::I18n;
use trash::{TrashItem, os_limited};

const OLD: &[u8] = b"made up, the old one";
const NEW: &[u8] = b"made up, new";

/// The length of the folder's path in the case `phase`: past the limit in "folder…"; in "file"
/// only the file is past it, by its long name (`own_name`).
fn dir_length(phase: &str) -> usize {
    match phase {
        p if p.starts_with("folder") => 320,
        "file" => 225,
        _ => 180,
    }
}

/// A name no other item of the trash has.
fn own_name(what: &str) -> String {
    let pad = if phase() == "file" { "n".repeat(60) } else { String::new() };
    format!("made-up-{}-{}{what}{pad}", std::process::id(), phase())
}

fn chars(path: &Path) -> usize {
    crate::source::shown_path(&path.to_string_lossy()).encode_utf16().count()
}

/// The items called `name` in the trash, from the folder of this test.
fn in_trash(name: &str) -> Vec<TrashItem> {
    crate::test_live::trashed(&guard()).into_iter().filter(|i| i.name.to_string_lossy() == name).collect()
}

fn holds(file: &Path, content: &[u8]) -> bool {
    std::fs::read(file).is_ok_and(|b| b == content)
}

/// Whether the item `item` of the trash comes back whole into a folder with a short path, where
/// its file (`inside` it, for a folder) must hold `content`. It is no longer in the trash then.
fn whole_elsewhere(item: TrashItem, inside: &Path, content: &[u8]) -> bool {
    let dir = guard().join("back");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let back = dir.join(&item.name).join(inside);
    let r = os_limited::restore_all([TrashItem { original_parent: dir, ..item }]);
    // `join("")` ends the path of a file with a separator.
    let back: PathBuf = back.components().collect();
    r.is_ok() && holds(&back, content)
}

/// What the end of a case says: `whole`, or lost, with what went to the trash in the last minute,
/// should Windows keep the file there under another name.
fn verdict(whole: bool) -> String {
    if whole {
        return "nothing lost".into();
    }
    let recent: Vec<PathBuf> = crate::test_live::trashed(&guard()).into_iter().filter(|i| i.time_deleted > crate::replaced::now() - 60).map(|i| i.original_path()).collect();
    format!("LOST; in the trash since a minute: {recent:?}")
}

/// Out of the trash, what this case left there under `name`.
fn clear(name: &str) {
    let left = in_trash(name);
    if !left.is_empty() {
        println!("D231: taken out of the trash at the end: {} of {name:?}: {:?}", left.len(), os_limited::purge_all(left).map_err(|e| e.to_string()));
    }
}

/// What the app says of a deletion that failed (`App::on_deleted`), on one line.
fn said(name: &str, (id, detail): &crate::source::Error) -> String {
    let i18n = I18n::new("it");
    let text = match crate::fault::gone(detail) {
        true => i18n.fault(crate::fault::Kind::NotFound, Some(name)),
        false => i18n.error(id, detail),
    };
    text.replace('\n', " ")
}

/// Delete to the trash, by the way of the app (`Store::delete`): a file at a short path, one past
/// the limit by its name, one in a folder past it, that folder, and a folder at a short path with
/// a file past the limit inside. Then back from the trash to its place.
#[test]
#[ignore = "the real Recycle Bin on Windows, on a test machine (D231)"]
fn delete_past_260_characters_live() {
    if own_folder_phases("file_undo::tests::long_paths::delete_past_260_characters_live", &[], &["short", "file", "folder", "folder-itself", "deep-inside"]) {
        return;
    }
    let (phase, name) = (phase(), own_name(""));
    let dir = folder_of_length(&guard().join("d"), dir_length(&phase));
    let item = dir.join(&name);
    // The file, inside the item when that is a folder.
    let inside = match phase.as_str() {
        "folder-itself" => PathBuf::from("x.jpg"),
        "deep-inside" => PathBuf::from("g".repeat(100)).join("x.jpg"),
        _ => PathBuf::new(),
    };
    let is_dir = inside != Path::new("");
    let file: PathBuf = item.join(&inside).components().collect();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, OLD).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    let op = store(&dir);
    let path = if is_dir { format!("{name}/") } else { name.clone() };
    let how = op.deletion(&path, false, crate::settings::RemoteDelete::default(), crate::recycle_bin::Check::Delete);
    let r = rt.block_on(op.delete(&path, Deletion::SystemTrash));
    let (stays, there) = (holds(&file, OLD), in_trash(&name));
    let place = there.first().map(|i| i.original_path()).map(|p| if chars(&p) == chars(&item) { "its place kept".to_string() } else { format!("its place kept as {p:?}") });
    println!("\nD231: delete {phase}: {} characters (file {}), the app chooses {how:?}: {r:?}; at its place {stays}; in the trash {} {}", chars(&item), chars(&file), there.len(), place.unwrap_or_default());
    if let Err(e) = &r {
        println!("D231: delete {phase}: the app says: {}", said(&name, e));
    }
    let mut whole = stays;
    if let Some(i) = there.first() {
        let back = os_limited::restore_all([i.clone()]).map_err(|e| e.to_string());
        let returned = holds(&file, OLD);
        whole |= returned;
        println!("D231: delete {phase}: put back from the trash: {back:?}; at its place {returned}; still in the trash {}", in_trash(&name).len());
        if !returned && let Some(i) = in_trash(&name).pop() {
            let elsewhere = whole_elsewhere(i, &inside, OLD);
            whole |= elsewhere;
            println!("D231: delete {phase}: put back into a short folder instead: whole {elsewhere}");
        }
    }
    println!("D231: delete {phase}: {}", verdict(whole));
    clear(&name);
    assert!(whole, "{file:?} is lost");
}

/// A paste (a copy, then a move) that replaces a file, as the app does it, then its Undo: the file
/// replaced must be at its place again (LUNANN). In "straight…" the last step alone:
/// a file that went to the trash from a short path put back at a long one, also for when Windows
/// takes no long path into the trash and the paste stops before.
#[test]
#[ignore = "the real Recycle Bin on Windows, on a test machine (D231)"]
fn undo_of_a_replace_past_260_characters_live() {
    if own_folder_phases("file_undo::tests::long_paths::undo_of_a_replace_past_260_characters_live", &[], &["short", "file", "folder", "straight", "straight-long"]) {
        return;
    }
    let phase = phase();
    if phase.starts_with("straight") {
        return straight(&phase);
    }
    let lost: Vec<&str> = [("copy", false), ("move", true)].into_iter().filter(|(what, cut)| !replaced_and_undone(&phase, what, *cut)).map(|(what, _)| what).collect();
    assert!(lost.is_empty(), "the file replaced is not at its place: {lost:?}");
}

/// One paste over a file and its Undo; whether the file replaced is at its place again.
fn replaced_and_undone(phase: &str, what: &str, cut: bool) -> bool {
    let name = own_name(&format!("-{what}"));
    let dir = folder_of_length(&guard().join(what), dir_length(phase));
    let (new, old) = (dir.join("a").join(&name), dir.join("b").join(&name));
    for (file, content) in [(&new, NEW), (&old, OLD)] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    let op = store(&dir);
    let from = format!("a/{name}");
    let clip = Clip { op: op.clone(), base: "/".into(), paths: vec![from.clone()], cut, text: String::new() };
    let p = Progress { replaced: Replaced::Trash, ..Default::default() };
    let r = rt.block_on(async {
        let (_, r) = crate::transfer::run(&clip, &op, "/", "b/", &replace(&[&from]), &p).await;
        seal(&clip, &op, "/", &p).await;
        r
    });
    let refused = p.not_replaced.lock().unwrap().clone();
    let at_place = || if holds(&old, OLD) { "the old file" } else if holds(&old, NEW) { "the new file" } else { "NOTHING" };
    println!("\nD231: replace {phase}, {what}: {} characters: {r:?}; at its place {}; in the trash {}", chars(&old), at_place(), in_trash(&name).len());
    for (_, _, (id, detail)) in &refused {
        println!("D231: replace {phase}, {what}: refused: {detail:?}; the app says: {}", I18n::new("it").error(id, detail).replace('\n', " "));
    }
    if let Some(Last::Local(rec)) = p.undo.get().cloned() {
        // As the app: the copy undone goes as Delete sends it.
        let report = rt.block_on(undo(rec, None, Arc::new(Undoing::default())));
        println!("D231: undo {phase}, {what}: done {}, left {:?}; at its place {}; the pasted one still where it came from {}; in the trash {}", report.done, report.left.iter().map(|(_, why)| why).collect::<Vec<_>>(), at_place(), holds(&new, NEW), in_trash(&name).len());
    } else {
        println!("D231: undo {phase}, {what}: nothing to undo");
    }
    // In the trash there may be the copy undone too, under the same name.
    let whole = holds(&old, OLD) || in_trash(&name).into_iter().any(|i| whole_elsewhere(i, Path::new(""), OLD));
    println!("D231: undo {phase}, {what}: {}", verdict(whole));
    // LUNANN: whole in the trash was not enough, with nothing at its place.
    let back = whole && holds(&old, OLD);
    clear(&name);
    back
}

/// A file sent to the trash from a short path, put back at a place past the limit by the call the
/// Undo makes (`replaced::bring_back`); "straight": at a short one.
fn straight(phase: &str) {
    let name = own_name("");
    let file = folder_of_length(&guard().join("s"), 180).join(&name);
    let to = folder_of_length(&guard().join("t"), if phase == "straight" { 180 } else { 320 });
    std::fs::write(&file, OLD).unwrap();
    trash::delete(&file).unwrap();
    let item = in_trash(&name).pop().expect("not in the trash from a short path");
    let place = to.join(&name);
    let r = os_limited::restore_all([TrashItem { original_parent: to, ..item }]).map_err(|e| e.to_string());
    let returned = holds(&place, OLD);
    println!("\nD231: {phase}: from the trash to {} characters: {r:?}; at its place {returned}; still in the trash {}", chars(&place), in_trash(&name).len());
    let whole = returned || in_trash(&name).pop().is_some_and(|i| whole_elsewhere(i, Path::new(""), OLD));
    println!("D231: {phase}: {}", verdict(whole));
    clear(&name);
    assert!(whole, "{place:?} is lost");
}
