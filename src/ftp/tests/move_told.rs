//! MNT (#424) on FTP, against the server of `fake.rs`: a move with Replace checks every item it
//! would write over before anything moves, is deleted or is made; and the original it puts aside
//! for a moment to tell it from the item there (`transfer::originals::not_the_same`) never stays
//! hidden because an answer of the server was lost.

use super::{fake, moved_on_the_server, names_on};
use crate::source::Store;
use crate::transfer::{Choice, Clip, Progress, run};

/// (a) Two files of one folder, the first with its name free, the second over a link to its own
/// folder (`via`, a link to `photos/album`): the first was moved before the second was checked,
/// and the move stopped halfway. Nothing moves now.
#[test]
fn mnt_a_ftp_a_file_moved_before_another_one_stopped() {
    let (seen, gone, r) = moved_on_the_server(&["loop/a.jpg", "photos/album/x.jpg"], "via/");
    assert_eq!(r.map_err(|e| e.0), Err("error-move-same-item"));
    assert!(gone.is_empty(), "moved before the check: {gone:?}");
    assert_eq!(names_on(&seen, "loop"), ["a.jpg", "again"], "a.jpg moved before the check");
    assert_eq!(names_on(&seen, "photos/album"), ["x.jpg"]);
}

/// (a) with the message MNT: the second file cannot be put aside (the server refuses the
/// rename), so the move cannot tell it from the file there and stops: nothing moved before, and
/// the file there not deleted.
#[test]
fn mnt_a_ftp_nothing_moves_before_a_move_not_told() {
    let (seen, gone, r) = moved_on_the_server(&["refuse/free.jpg", "refuse/taken.jpg"], "refuse-to/");
    assert_eq!(r, Err(("error-move-not-told", "taken.jpg".to_string())));
    assert!(gone.is_empty(), "moved before the check: {gone:?}");
    assert_eq!(names_on(&seen, "refuse"), ["free.jpg", "taken.jpg"], "moved before the check");
    assert_eq!(names_on(&seen, "refuse-to"), ["taken.jpg"]);
    assert!(!seen.deleted("refuse-to", "taken.jpg"), "the file there deleted");
}

/// (b) A file with its name free and a folder merged into a link to itself (`desk/album`): the
/// merge is no rename, so it was checked after every rename, and the file had gone already.
#[test]
fn mnt_b_ftp_a_file_moved_before_a_merge_stopped() {
    let (seen, gone, r) = moved_on_the_server(&["loop/a.jpg", "photos/album/"], "desk/");
    assert_eq!(r.map_err(|e| e.0), Err("error-move-same-item"));
    assert!(gone.is_empty(), "moved before the check: {gone:?}");
    assert_eq!(names_on(&seen, "loop"), ["a.jpg", "again"], "a.jpg moved before the check");
    assert_eq!(names_on(&seen, "desk"), ["album"]);
    assert_eq!(names_on(&seen, "photos/album"), ["x.jpg"]);
}

/// (d) The server puts the original aside and closes the connection before its answer: the
/// rename was made. The move goes on, and no original stays under its hidden name.
#[test]
fn mnt_d_ftp_answer_lost_putting_the_original_aside() {
    let (seen, gone, r) = moved_on_the_server(&["hush/a.jpg"], "hush-to/");
    assert_eq!(names_on(&seen, "hush"), Vec::<String>::new(), "left aside (paste: {r:?})");
    assert_eq!((r, gone), (Ok(()), vec!["hush/a.jpg".to_string()]));
    assert!(seen.deleted("hush-to", "a.jpg"), "the file there replaced");
    assert_eq!(names_on(&seen, "hush-to"), ["a.jpg", "b.jpg"]);
}

/// (d) The same on the way back: the server gives the original its name back and closes the
/// connection before its answer.
#[test]
fn mnt_d_ftp_answer_lost_giving_the_name_back() {
    let (seen, gone, r) = moved_on_the_server(&["hush-back/b.jpg"], "hush-to/");
    assert_eq!(names_on(&seen, "hush-back"), Vec::<String>::new(), "left aside (paste: {r:?})");
    assert_eq!((r, gone), (Ok(()), vec!["hush-back/b.jpg".to_string()]));
    assert!(seen.deleted("hush-to", "b.jpg"), "the file there replaced");
}

/// (d) The server refuses to give the original its name back: the move stops, and the next
/// listing of its folder by this process gives the name back at once. It waited 5 minutes, as
/// for an original another computer may have put aside (`Store::recover`), and the file stayed
/// hidden meanwhile.
#[test]
fn mnt_d_ftp_name_not_given_back_is_given_at_the_next_listing() {
    let (target, seen) = fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    let clip = Clip { op: server.clone(), base: "ftp://test-mnt/".into(), paths: vec!["stuck/a.jpg".into()], cut: true, text: String::new() };
    let replace = [("stuck/a.jpg".to_string(), Choice::Replace)].into();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (gone, r) = rt.block_on(run(&clip, &server, "ftp://test-mnt/", "stuck-to/", &replace, &Progress::default()));
    assert!(r.is_err() && gone.is_empty(), "{r:?}, {gone:?}");
    assert!(!seen.deleted("stuck-to", "a.jpg"), "the file there deleted");
    let listed = rt.block_on(server.list("stuck/")).unwrap();
    let names: Vec<String> = listed.files.iter().map(|f| crate::source::name(&f.path).to_string()).collect();
    assert_eq!(names, ["a.jpg"], "still hidden");
    assert_eq!(names_on(&seen, "stuck"), ["a.jpg"]);
}

/// (d) An original remembered as left aside (`Store::left_aside`: its first rename answered an
/// error and its folder could not be read), whose rename was in fact not made: a listing of its
/// folder shows no hidden name, so it is forgotten. Remembered for ever, an original of that name
/// put aside later by another computer's move would have been given its name back at once,
/// halfway through that move, instead of after 5 minutes.
#[test]
fn mnt_d_ftp_left_aside_forgotten_once_a_listing_shows_it_is_not() {
    let (target, _seen) = fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    let hidden = crate::trash::moving_name("loop/a.jpg");
    server.left_aside(&hidden);
    assert!(server.left_aside_remembered(&hidden), "remembered");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let listed = rt.block_on(server.list("loop/")).unwrap();
    assert!(listed.leftovers.is_empty(), "no hidden name in loop/");
    assert!(!server.left_aside_remembered(&hidden), "still remembered after a listing without it");
}

/// The server goes while the original is put aside: the rename is not made, the connection closes
/// and no new one answers, so its folder cannot be read. Where the original is cannot be told:
/// the move stops with the error of the connection, not with `error-move-not-told`, which says
/// it stayed where it was. Nothing moved, the file there not deleted.
#[test]
fn mnt_d_ftp_server_gone_while_telling_says_so() {
    let (seen, gone, r) = moved_on_the_server(&["down/a.jpg"], "down-to/");
    let (id, _) = r.expect_err("the move must stop");
    assert_ne!(id, "error-move-not-told", "said to have stayed, where it cannot be told");
    assert!(gone.is_empty(), "{gone:?}");
    assert_eq!(names_on(&seen, "down"), ["a.jpg"]);
    assert!(!seen.deleted("down-to", "a.jpg"), "the file there deleted");
}

/// D14 of 16/12: (d) where LIST leaves out the names that begin with a dot (vsftpd, with
/// `force_dot_files` off by default). The server puts the original aside and closes the connection
/// before its answer; the names of the folder, read again, show neither the old name nor the
/// hidden one. The move stopped saying the original had stayed where it was, and it stayed hidden
/// on the server, out of sight. The original asked itself (SIZE): the move goes on.
#[test]
fn d14_ftp_answer_lost_where_hidden_names_are_not_listed() {
    let (seen, gone, r) = moved_on_the_server(&["dotless/a.jpg"], "dotless-to/");
    assert_eq!(names_on(&seen, "dotless"), Vec::<String>::new(), "left aside (paste: {r:?})");
    assert_eq!((r, gone), (Ok(()), vec!["dotless/a.jpg".to_string()]));
    assert!(seen.deleted("dotless-to", "a.jpg"), "the file there replaced");
    assert_eq!(names_on(&seen, "dotless-to"), ["a.jpg"]);
}

/// D14 of 16/12: the server refuses to give the original its name back, where LIST leaves out the
/// names that begin with a dot. The move stops; the next listing of its folder did not show the
/// original under its hidden name, so it was forgotten and stayed hidden for good. It is asked
/// itself, and gets its name back.
#[test]
fn d14_ftp_name_not_given_back_where_hidden_names_are_not_listed() {
    let (target, seen) = fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    let clip = Clip { op: server.clone(), base: "ftp://test-d14/".into(), paths: vec!["dotless-stuck/a.jpg".into()], cut: true, text: String::new() };
    let replace = [("dotless-stuck/a.jpg".to_string(), Choice::Replace)].into();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (gone, r) = rt.block_on(run(&clip, &server, "ftp://test-d14/", "dotless-stuck-to/", &replace, &Progress::default()));
    assert!(r.is_err() && gone.is_empty(), "{r:?}, {gone:?}");
    assert!(!seen.deleted("dotless-stuck-to", "a.jpg"), "the file there deleted");
    let listed = rt.block_on(server.list("dotless-stuck/")).unwrap();
    let names: Vec<String> = listed.files.iter().map(|f| crate::source::name(&f.path).to_string()).collect();
    assert_eq!(names, ["a.jpg"], "still hidden");
    assert_eq!(names_on(&seen, "dotless-stuck"), ["a.jpg"]);
}

/// D14 of 16/12, a folder: an original folder this process left aside (`Store::left_aside`),
/// where LIST leaves out the names that begin with a dot. The next listing of its folder did not
/// show it, so it was forgotten and stayed hidden for good. It is asked itself (CWD), and gets
/// its name back, with what is in it.
#[test]
fn d14_ftp_folder_left_aside_where_hidden_names_are_not_listed() {
    let (target, seen) = fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    server.left_aside("dotless-dir/.album.eyecansee-moving/");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let listed = rt.block_on(server.list("dotless-dir/")).unwrap();
    assert_eq!(listed.dirs, ["dotless-dir/album/"], "still hidden");
    assert_eq!(names_on(&seen, "dotless-dir"), ["album"]);
    assert_eq!(names_on(&seen, "dotless-dir/album"), ["b.jpg"]);
}
