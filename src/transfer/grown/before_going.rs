//! An original of a server written longer or shorter after its copy was read, before the move deletes
//! it (D330, 24/12): it went, with what had been added. It stays now, named, and the copy that no
//! longer is the file goes (`last_look`). A phone: `mtp::two_phones`.

use super::*;
use crate::replaced::Replaced;
use crate::source::Deletion;

const CHANGED: &str = "error-file-changed";

/// The first file copied, the next one under way.
fn first_there(p: &Progress) -> bool {
    p.files.load(Ordering::Relaxed) >= 1
}

/// `files` made in `/up/` of a fake SFTP server.
async fn sftp(files: &[(&str, &str)]) -> (Store, Arc<fake::World>) {
    let (server, world) = fake::start(&[]).await;
    let op = Store::Sftp(server);
    for (name, data) in files {
        op.write_chunks(&format!("up/{name}"), data.len() as u64, crate::replace::whole(data.as_bytes().to_vec())).await.unwrap();
    }
    world.asked.lock().unwrap().clear();
    (op, world)
}

fn set(world: &fake::World, name: &str, data: &[u8]) {
    *world.written.lock().unwrap().get_mut(&format!("/up/{name}")).unwrap() = data.to_vec();
}

/// `set`, with the date of a file written since.
fn set_dated(world: &fake::World, name: &str, data: &[u8]) {
    set(world, name, data);
    world.dates.lock().unwrap().insert(format!("/up/{name}"), 1_700_000_009);
}

/// Files chosen one by one, their originals going together at the end: the one written longer and
/// the one written shorter stay, named, nothing of them here, the `.xmp` of the first neither; the
/// others go.
#[test]
fn spb_a_file_changed_after_its_copy_stays_on_sftp() {
    for (now, why) in [("photo, more", GREW), ("ph", "error-file-shrank")] {
        let d = Folders::new(&format!("before-{}", now.len()));
        rt().block_on(async {
            let (op, world) = sftp(&[("aa.jpg", "photo"), ("aa.jpg.xmp", "its xmp"), ("bb.jpg", "other"), ("cc.jpg", "third")]).await;
            let paths = ["up/aa.jpg", "up/bb.jpg", "up/cc.jpg"];
            let (gone, r, p) = pasted(op.clone(), &d.store("to"), &paths, true, first_there, || set(&world, "aa.jpg", now.as_bytes())).await;
            assert_eq!((r, not_read(&p)), (Ok(()), vec![("up/aa.jpg".to_string(), why)]));
            assert_eq!((world.wrote("aa.jpg").as_deref(), world.wrote("aa.jpg.xmp").as_deref()), (Some(now.as_bytes()), Some(&b"its xmp"[..])));
            assert_eq!((gone, d.names("to")), (vec!["up/bb.jpg".to_string(), "up/cc.jpg".into()], vec!["bb.jpg".to_string(), "cc.jpg".into()]));
            assert!(world.wrote("bb.jpg").is_none() && world.wrote("cc.jpg").is_none());
            assert_eq!((p.files.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed)), (2, 0));
            assert!(!p.did.lock().unwrap().iter().any(|did| format!("{did:?}").contains("aa.jpg")), "nothing of it to undo");
        });
    }
}

/// A server that does not answer for a file: it stays, and its copy too, counted as not moved.
/// Nobody touched the others: they go, asked once each before; a copy asks nothing more.
#[test]
fn spb_a_file_not_told_stays() {
    let d = Folders::new("untold");
    rt().block_on(async {
        let (op, world) = sftp(&[("aa.jpg", "photo"), ("bb.jpg", "other"), ("cc.jpg", "third")]).await;
        let paths = ["up/aa.jpg", "up/bb.jpg", "up/cc.jpg"];
        let (_, r, _) = pasted(op.clone(), &d.store("to"), &paths, false, first_there, || world.asked.lock().unwrap().clear()).await;
        assert_eq!((r, world.asked.lock().unwrap().len()), (Ok(()), 0), "a copy asks no more");
        std::fs::remove_dir_all(d.0.join("to")).unwrap();
        std::fs::create_dir(d.0.join("to")).unwrap();
        let refuse = || {
            world.asked.lock().unwrap().clear();
            world.untold.lock().unwrap().insert("/up/bb.jpg".into(), russh_sftp::protocol::StatusCode::Failure);
        };
        let (gone, r, p) = pasted(op.clone(), &d.store("to"), &paths, true, first_there, refuse).await;
        assert_eq!((r, not_read(&p), gone), (Ok(()), vec![], vec!["up/aa.jpg".to_string(), "up/cc.jpg".into()]));
        assert_eq!((world.wrote("bb.jpg").as_deref(), p.kept.load(Ordering::Relaxed)), (Some(&b"other"[..]), 1));
        assert_eq!(d.names("to"), ["aa.jpg", "bb.jpg", "cc.jpg"]);
        let asked = world.asked.lock().unwrap().clone();
        assert!(["/up/aa.jpg", "/up/cc.jpg"].iter().all(|f| asked.iter().filter(|a| a == f).count() == 1), "{asked:?}");
    });
}

/// The copy had replaced a file: that one is back from the trash. One deleted for good cannot come
/// back: the copy stays, and so does the original, counted as copied and not moved. Written longer
/// since, or as long as before.
#[test]
fn spb_the_file_it_replaced_comes_back() {
    for (trash, now, why) in [(true, "photo, more", GREW), (false, "photo, more", GREW), (true, "PHOTO", CHANGED), (false, "PHOTO", CHANGED)] {
        let d = Folders::new(&format!("back-{trash}-{}", now.len()));
        d.write("to/aa.jpg", b"the old one");
        rt().block_on(async {
            let (op, world) = sftp(&[("aa.jpg", "photo"), ("bb.jpg", "other")]).await;
            let how = if trash { Replaced::Into(Deletion::TrashFolder) } else { Replaced::Deleted };
            let (_, r, p) = pasted_as(op, &d.store("to"), (&["up/aa.jpg", "up/bb.jpg"], true, how), first_there, || set_dated(&world, "aa.jpg", now.as_bytes())).await;
            assert_eq!((r, world.wrote("aa.jpg").as_deref()), (Ok(()), Some(now.as_bytes())));
            let (left, there) = if trash { (vec![("up/aa.jpg".to_string(), why)], "the old one") } else { (vec![], "photo") };
            assert_eq!((not_read(&p), d.text("to/aa.jpg").as_deref()), (left, Some(there)));
            assert_eq!((d.names("to"), p.kept.load(Ordering::Relaxed)), (vec!["aa.jpg".to_string(), "bb.jpg".into()], usize::from(!trash)));
        });
    }
}

/// The copy changed here meanwhile is somebody's work: it stays.
#[test]
fn spb_a_copy_written_in_meanwhile_stays() {
    let d = Folders::new("ours");
    rt().block_on(async {
        let (op, world) = sftp(&[("aa.jpg", "photo"), ("bb.jpg", "other")]).await;
        let both = || {
            set(&world, "aa.jpg", b"photo, more");
            add(&d.0.join("to/aa.jpg"), ", mine");
        };
        let (_, r, p) = pasted(op, &d.store("to"), &["up/aa.jpg", "up/bb.jpg"], true, first_there, both).await;
        assert_eq!((r, not_read(&p), p.kept.load(Ordering::Relaxed)), (Ok(()), vec![], 1));
        assert_eq!((d.text("to/aa.jpg").as_deref(), world.wrote("aa.jpg").as_deref()), (Some("photo, mine"), Some(&b"photo, more"[..])));
    });
}

/// On an FTP server.
#[test]
fn spb_a_file_changed_after_its_copy_stays_on_ftp() {
    let d = Folders::new("before-ftp");
    for name in ["a.jpg", "b.jpg", "c.jpg"] {
        d.write(&format!("from/{name}"), b"photo");
    }
    let (target, seen) = crate::ftp::tests::fake::start();
    *seen.disk.lock().unwrap() = Some(d.0.join("from"));
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let paths = ["disk/a.jpg", "disk/b.jpg", "disk/c.jpg"];
    let (gone, r, p) = rt().block_on(pasted(op, &d.store("to"), &paths, true, first_there, || add(&d.0.join("from/a.jpg"), ", more")));
    assert_eq!((r, not_read(&p)), (Ok(()), vec![("disk/a.jpg".to_string(), GREW)]));
    assert_eq!((gone.len(), d.names("to"), d.names("from")), (2, vec!["b.jpg".to_string(), "c.jpg".into()], vec!["a.jpg".to_string(), "f".into()]));
}

/// A server without SIZE says the sizes in its listings: a folder is moved as before.
#[test]
fn spb_a_server_without_size_is_asked_its_listing() {
    let d = Folders::new("no-size");
    let (target, seen) = crate::ftp::tests::fake::start();
    seen.tells.store(true, Ordering::SeqCst);
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let (_, r, _) = rt().block_on(pasted(op, &d.store("to"), &["nosize/"], true, listed, || {}));
    assert_eq!(r, Ok(()));
    assert!(d.read("to/nosize/b.jpg").is_some() && seen.deleted("nosize", "b.jpg"));
}

/// Written in after its copy and as long as before, as an `.xmp` whose stars went from 3 to 4: its
/// date tells it (D334), in a folder and chosen alone, and it stays, named, with its photo.
#[test]
fn spd_a_file_of_the_same_size_changed_stays_on_sftp() {
    for whole in [true, false] {
        let d = Folders::new(&format!("date-{whole}"));
        rt().block_on(async {
            let (op, world) = sftp(&[("aa.jpg", "photo"), ("aa.jpg.xmp", "stars 3"), ("bb.jpg", "other")]).await;
            let first = world.names("up").iter().filter(|n| ["a.jpg", "full-b.jpg"].contains(&n.as_str())).count();
            let change = || set_dated(&world, "aa.jpg.xmp", b"stars 4");
            let paths: &[&str] = if whole { &["up/"] } else { &["up/aa.jpg", "up/bb.jpg"] };
            // In the folder the sidecar is copied before the second photo counted.
            let begun = |p: &Progress| p.files.load(Ordering::Relaxed) >= if whole { first + 3 } else { 1 };
            let (_, r, p) = pasted(op, &d.store("to"), paths, true, begun, change).await;
            assert_eq!((r, not_read(&p)), (Ok(()), vec![("up/aa.jpg.xmp".to_string(), CHANGED)]));
            assert_eq!(world.wrote("aa.jpg.xmp").as_deref(), Some(&b"stars 4"[..]));
            let there = d.names(if whole { "to/up" } else { "to" });
            assert!(there.contains(&"aa.jpg".to_string()) && !there.contains(&"aa.jpg.xmp".to_string()), "{there:?}");
            // Its photo stays with it, copied (R06.1: the `.xmp` was left there alone).
            assert_eq!((world.wrote("aa.jpg").as_deref(), p.kept.load(Ordering::Relaxed)), (Some(&b"photo"[..]), 1));
            assert!(world.wrote("bb.jpg").is_none());
        });
    }
}

/// A server that dates its files in one way in a listing and in another when asked: nobody touched
/// them, and a folder goes, all of it.
#[test]
fn spd_a_server_with_two_dates_for_a_file_is_told_by_the_sizes() {
    let d = Folders::new("two-dates");
    rt().block_on(async {
        let (op, world) = sftp(&[("aa.jpg", "photo"), ("bb.jpg", "other")]).await;
        world.first_dates.store(true, Ordering::SeqCst);
        world.dates.lock().unwrap().extend(world.names("up").into_iter().map(|n| (format!("/up/{n}"), 1_700_000_009)));
        let (gone, r, p) = pasted(op, &d.store("to"), &["up/"], true, first_there, || {}).await;
        assert_eq!((r, not_read(&p), gone), (Ok(()), vec![], vec!["up/".to_string()]));
        assert!(world.wrote("aa.jpg").is_none() && world.wrote("bb.jpg").is_none());
        assert_eq!((d.text("to/up/aa.jpg").as_deref(), p.kept.load(Ordering::Relaxed)), (Some("photo"), 0));
    });
}

/// On an FTP server: with MLST, a folder and files chosen one by one, so small that they may be
/// links and larger; without MLST only the size tells, and it goes (D336).
#[test]
fn spd_a_file_of_the_same_size_changed_stays_on_ftp() {
    for (whole, long, dated) in [(true, 5, true), (false, 5, true), (true, 5000, true), (false, 5000, true), (false, 5, false), (false, 5000, false)] {
        let d = Folders::new(&format!("date-ftp-{whole}-{long}-{dated}"));
        std::fs::create_dir(d.0.join("disk")).unwrap();
        let date = |s: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + s);
        for name in ["a.jpg", "b.jpg", "c.jpg"] {
            d.write(&format!("disk/{name}"), &vec![b'p'; long]);
            crate::source::set_modified(&d.0.join("disk").join(name), date(1)).unwrap();
        }
        let (target, seen) = crate::ftp::tests::fake::start();
        *seen.disk.lock().unwrap() = Some(d.0.join("disk"));
        [&seen.disk_dated, &seen.tells].iter().for_each(|on| on.store(dated, Ordering::SeqCst));
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let change = || {
            d.write("disk/a.jpg", &vec![b'P'; long]);
            crate::source::set_modified(&d.0.join("disk/a.jpg"), date(9)).unwrap();
        };
        let paths: &[&str] = if whole { &["disk/"] } else { &["disk/a.jpg", "disk/b.jpg", "disk/c.jpg"] };
        let (_, r, p) = rt().block_on(pasted(op, &d.store("to"), paths, true, first_there, change));
        let a = dated.then(|| "a.jpg".to_string());
        assert_eq!((r, not_read(&p)), (Ok(()), a.iter().map(|a| (format!("disk/{a}"), CHANGED)).collect()));
        let there: Vec<String> = ["a.jpg", "b.jpg", "c.jpg"].iter().filter(|n| Some(n.to_string()) != a).map(|n| n.to_string()).collect();
        assert_eq!((d.names("disk"), d.names(if whole { "to/disk" } else { "to" })), (Vec::from_iter(a), there));
    }
}
