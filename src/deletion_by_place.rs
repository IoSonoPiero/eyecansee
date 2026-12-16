//! TFC (16/12): what Delete does on each kind of place EyeCanSee opens on Linux, and what its
//! confirmation says (`Store::deletion`, `delete_plan::hows`, `delete_plan::words`). These tests
//! pin what the code does today. Only made-up places: nothing is deleted, no disk, phone, server
//! or network is touched (a phone and the servers connect at their first request, never made).
//!
//! On Linux `recycle_bin::of` always says `Bin::On`: the kind of disk is not looked at, so the
//! system disk, another disk, a USB stick and a share mounted by the kernel (cifs, nfs, sshfs,
//! davfs2) go the same way, to the system trash. A folder of a gvfs mount (the network places of
//! the file manager) goes as a server. EyeCanSee has no WebDAV of its own (`source::open` takes
//! `ftp`, `ftps`, `sftp`, `mtp`): WebDAV is a gvfs mount (`dav:`, `davs:`) or a davfs2 one.

use crate::delete_plan::{Words, hows, words};
use crate::recycle_bin::Check;
use crate::settings::RemoteDelete;
use crate::source::{Deletion, Store};
use Deletion::{Permanent, SystemTrash, TrashFolder};

/// The settings tried, in this order: (Options' "delete the files on this computer for good",
/// Options' deleting on phones and servers).
const SETTINGS: [(bool, RemoteDelete); 4] = [(false, RemoteDelete::TrashFolder), (false, RemoteDelete::Permanent), (true, RemoteDelete::TrashFolder), (true, RemoteDelete::Permanent)];

/// A file of this computer, by the root `local` gives on Linux ("/") and the path under it.
fn local() -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root("/")).unwrap())
}

/// A phone: its serial is made up, and it is never opened.
fn phone() -> Store {
    Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new("FAKE-SERIAL-FOR-THE-TESTS")))
}

/// An SFTP server, made up (`.invalid` is never a real host); never connected.
fn sftp() -> Store {
    let target = crate::sftp::Target { user: "someone".into(), host: "sftp.invalid".into(), port: None, password: None, key: None, saved: false };
    Store::Sftp(crate::sftp::Server::shared(target))
}

/// An FTP or FTPS (`secure`) server, made up; never connected.
fn ftp(secure: bool) -> Store {
    let target = crate::ftp::Target { host: "ftp.invalid".into(), port: 21, user: String::new(), password: String::new(), secure };
    Store::Ftp(crate::ftp::Server::shared(target))
}

/// The places, each with a folder of it (the paths under the store's root; for a phone and a
/// server, from their top), and how a file there goes with each of `SETTINGS`.
fn places() -> Vec<(&'static str, Store, &'static str, [Deletion; 4])> {
    let computer = [SystemTrash, SystemTrash, Permanent, Permanent];
    let remote = [TrashFolder, Permanent, TrashFolder, Permanent];
    vec![
        ("system disk", local(), "home/someone/Pictures/", computer),
        ("another disk", local(), "mnt/fake-data-disk/photos/", computer),
        ("USB stick", local(), "run/media/someone/FAKE-STICK/DCIM/", computer),
        ("share mounted by the kernel (cifs, nfs, sshfs)", local(), "mnt/fake-nas-share/photos/", computer),
        ("WebDAV mounted by davfs2", local(), "mnt/fake-dav/photos/", computer),
        ("gvfs: Samba share", local(), "run/user/1000/gvfs/smb-share:server=nas.invalid,share=photos/", remote),
        ("gvfs: WebDAV", local(), "run/user/1000/gvfs/dav:host=dav.invalid,ssl=true,prefix=%2Ffiles/", remote),
        ("gvfs: SFTP", local(), "run/user/1000/gvfs/sftp:host=sftp.invalid/photos/", remote),
        ("gvfs: FTP", local(), "run/user/1000/gvfs/ftp:host=ftp.invalid/photos/", remote),
        ("gvfs: phone", local(), "run/user/1000/gvfs/mtp:host=Fake_Phone_FAKE/Internal storage/DCIM/", remote),
        ("phone", phone(), "Internal storage/DCIM/Camera/", remote),
        ("SFTP", sftp(), "photos/", remote),
        ("FTP", ftp(false), "photos/", remote),
        ("FTPS", ftp(true), "photos/", remote),
    ]
}

/// A file and a folder of each place, with each of the settings: the way the code picks. Delete
/// and the others (Save's original, a file replaced: `Check::Keep`) the same on Linux, where a
/// Recycle Bin is never switched off.
#[test]
fn each_place_its_way() {
    crate::recycle_bin::test_bin(None);
    for (place, store, dir, ways) in places() {
        for path in [format!("{dir}a.jpg"), format!("{dir}sub/")] {
            for ((local_permanent, remote), way) in SETTINGS.into_iter().zip(ways) {
                for check in [Check::Delete, Check::Keep] {
                    assert_eq!(store.deletion(&path, local_permanent, remote, check), way, "{place}: {path}, {local_permanent} {remote:?} {check:?}");
                }
            }
        }
    }
}

/// What the confirmation of Delete says on each place with the settings of a new install: the
/// system trash on the disks, the `.EyeCanSee-trash` of the folder elsewhere; the button "Move to
/// trash" on all.
#[test]
fn the_confirmation_of_each_place() {
    crate::recycle_bin::test_bin(None);
    let ask = |store: &Store, paths: &[String], permanent: bool| {
        let (local_permanent, remote) = (false, RemoteDelete::default());
        let hows = hows(paths, permanent, |p| store.deletion(p, local_permanent, remote, Check::Delete));
        words(paths, &hows)
    };
    let said = |title, question: &str, button| Words { title, question: question.to_string(), button };
    for (place, store, dir, ways) in places() {
        let (file, folder) = (format!("{dir}a.jpg"), format!("{dir}sub/"));
        let two = [file.clone(), format!("{dir}b.jpg")];
        let (one, dirs, many) = match ways[0] {
            SystemTrash => ("delete-confirm-trash", "delete-confirm-dir-trash", "delete-confirm-many-trash"),
            _ => ("delete-confirm-folder", "delete-confirm-dir-folder", "delete-confirm-many-folder"),
        };
        assert_eq!(ask(&store, std::slice::from_ref(&file), false), said("delete-title-trash", one, "delete-move-to-trash"), "{place}");
        assert_eq!(ask(&store, std::slice::from_ref(&folder), false), said("delete-title-trash", dirs, "delete-move-to-trash"), "{place}");
        assert_eq!(ask(&store, &two, false), said("delete-title-trash", many, "delete-move-to-trash"), "{place}");
        // Shift + Delete, or File > Delete for good…: for good everywhere, said so.
        assert_eq!(ask(&store, std::slice::from_ref(&file), true), said("delete-title-permanent", "delete-confirm-permanent", "delete-yes"), "{place}");
        assert_eq!(ask(&store, std::slice::from_ref(&folder), true), said("delete-title-permanent", "delete-confirm-dir-permanent", "delete-yes"), "{place}");
        assert_eq!(ask(&store, &two, true), said("delete-title-permanent", "delete-confirm-many-permanent", "delete-yes"), "{place}");
        // In a trash folder there is no trash: a file in it for good, the trash itself emptied.
        let trash = format!("{dir}{}/", crate::source::TRASH_DIR);
        let inside = format!("{trash}a.jpg");
        assert_eq!(ask(&store, std::slice::from_ref(&inside), false), said("delete-title-permanent", "delete-confirm-permanent", "delete-yes"), "{place}");
        assert_eq!(ask(&store, std::slice::from_ref(&trash), false), said("delete-title-empty", "delete-confirm-empty-trash", "delete-yes"), "{place}");
    }
}

/// The settings that delete for good say so on the places they cover: "for good" of this
/// computer on the disks only, that of phones and servers on the others only.
#[test]
fn the_confirmation_with_the_options_for_good() {
    crate::recycle_bin::test_bin(None);
    for (place, store, dir, ways) in places() {
        let file = [format!("{dir}a.jpg")];
        for ((local_permanent, remote), way) in SETTINGS.into_iter().zip(ways) {
            let hows = hows(&file, false, |p| store.deletion(p, local_permanent, remote, Check::Delete));
            let w = words(&file, &hows);
            let expected = match way {
                SystemTrash => ("delete-title-trash", "delete-confirm-trash", "delete-move-to-trash"),
                TrashFolder => ("delete-title-trash", "delete-confirm-folder", "delete-move-to-trash"),
                Permanent => ("delete-title-permanent", "delete-confirm-permanent", "delete-yes"),
            };
            assert_eq!((w.title, w.question.as_str(), w.button), expected, "{place}: {local_permanent} {remote:?}");
        }
    }
}

/// The words, in English and Italian, as the user reads them: where it goes, and the button.
#[test]
fn the_words_read() {
    let name = [("name", "a.jpg"), ("size", "1 MB"), ("n", "2"), ("k", "0"), ("folders", "")];
    let cases = [
        ("en", "delete-confirm-trash", "to the trash", "delete-move-to-trash", "Move to trash"),
        ("en", "delete-confirm-folder", ".EyeCanSee-trash", "delete-move-to-trash", "Move to trash"),
        ("en", "delete-confirm-permanent", "for good", "delete-yes", "Delete"),
        ("it", "delete-confirm-trash", "nel cestino", "delete-move-to-trash", "Sposta nel cestino"),
        ("it", "delete-confirm-folder", ".EyeCanSee-trash", "delete-move-to-trash", "Sposta nel cestino"),
        ("it", "delete-confirm-permanent", "definitivamente", "delete-yes", "Elimina"),
    ];
    for (lang, question, says, button, reads) in cases {
        let i18n = crate::i18n::I18n::new(lang);
        let text = i18n.t_args(question, &name);
        assert!(text.contains(says), "{lang} {question}: {text}");
        assert_eq!(i18n.t(button), reads, "{lang} {button}");
    }
}
