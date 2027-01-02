//! DATSRV (2/1/2027): what is copied or moved to a server has the date of its original, where the server
//! takes one: always asked on SFTP, on FTP only where FEAT says so. A date refused changes nothing else.
//! On the servers of the tests, with made-up names and contents.

use std::sync::Arc;

use super::*;
use crate::ftp::tests::fake::Seen;

/// The dates of `DATES` as MFMT writes them.
const WRITTEN: [&str; 2] = ["20250715102030", "20250115102030"];

/// FEAT of a server that takes dates and tells its files apart, as ProFTPD.
const TAKES: &[&str] = &["MDTM", "MFMT", "MLST modify*;perm*;size*;type*;unique*;UNIX.mode*;", "SIZE"];

/// An FTP server with these `features`, its files of `/disk/` those of `dir`.
fn server(features: &'static [&'static str], dir: &Path) -> (Store, Arc<Seen>) {
    let (target, seen) = crate::ftp::tests::fake::start();
    *seen.features.lock().unwrap() = features;
    *seen.disk.lock().unwrap() = Some(dir.to_path_buf());
    seen.disk_dated.store(true, Ordering::SeqCst);
    (Store::Ftp(crate::ftp::Server::shared(target)), seen)
}

/// The dates given to the files sent, sorted by path.
fn dated(seen: &Seen) -> Vec<(String, String)> {
    let mut all: Vec<_> = seen.dated.lock().unwrap().iter().map(|(path, date)| (path.clone(), date.clone())).collect();
    all.sort();
    all
}

/// The FEAT and the MFMT asked.
fn asked(seen: &Seen) -> (usize, usize) {
    let asks = seen.date_asks.lock().unwrap();
    let count = |what: &str| asks.iter().filter(|a| a.starts_with(what)).count();
    (count("FEAT"), count("MFMT"))
}

/// An SFTP server with the files of `FILES` a paste finds there.
async fn up() -> (Store, Arc<crate::sftp::tests::fake::World>) {
    let (server, world) = crate::sftp::tests::fake::start(&[]).await;
    let op = Store::Sftp(server);
    for f in ["old.jpg", "both.jpg"] {
        op.write_chunks(&format!("up/{f}"), 6, crate::replace::whole(b"theirs".to_vec())).await.unwrap();
    }
    (op, world)
}

/// Under a free name, over a file there, beside one, and with its `.xmp`.
#[test]
fn datsrv_to_sftp() {
    for (then, cut) in ways() {
        let d = Places::new(&format!("to-sftp-{then}-{cut}"));
        let a = d.originals("a", then);
        rt().block_on(async {
            let (op, world) = up().await;
            keeps(&local(&a), "", (&op, "up/"), (cut, &FILES), then).await;
            assert_eq!(world.connections.load(Ordering::SeqCst), 1, "connections");
        });
    }
}

/// Where the hidden file is not renamed, and is copied under its name.
#[test]
fn datsrv_to_sftp_without_renames() {
    let d = Places::new("to-sftp-copied");
    let a = d.originals("a", DATES[0]);
    rt().block_on(async {
        let (op, world) = up().await;
        *world.renames.lock().unwrap() = crate::sftp::tests::fake::Renames::Refused;
        keeps(&local(&a), "", (&op, "up/"), (false, &["aa.jpg", "v.mp4"]), DATES[0]).await;
    });
}

/// From a server to itself, and from one to another.
#[test]
fn datsrv_from_a_server_to_a_server() {
    let d = Places::new("server-server");
    let a = d.originals("a", DATES[0]);
    rt().block_on(async {
        let (op, _world) = sftp(DATES[0]).await;
        pasted(&op, vec!["up/both.jpg".into()], false, (&op, "up/")).await;
        assert_eq!(op.stamp("up/both (2).jpg").await.unwrap().modified, DATES[0].to_string(), "on SFTP itself");

        let (ftp, seen) = server(TAKES, &a);
        pasted(&ftp, vec!["disk/v.mp4".into()], false, (&ftp, "loop/")).await;
        assert_eq!(dated(&seen), [("/loop/v.mp4".to_string(), WRITTEN[0].to_string())], "on FTP itself");

        let (op, _world) = up().await;
        pasted(&ftp, vec!["disk/aa.jpg".into()], true, (&op, "up/")).await;
        assert_eq!(op.stamp("up/aa.jpg").await.unwrap().modified, DATES[0].to_string(), "from FTP to SFTP");
    });
}

/// On FTP, under free names and over a file there: one MFMT for each file, FEAT once, and no
/// connection for each.
#[test]
fn datsrv_to_ftp() {
    for (i, cut) in [(0, false), (1, true)] {
        let d = Places::new(&format!("to-ftp-{cut}"));
        let a = d.originals("a", DATES[i]);
        let names = ["aa.jpg", "both.jpg", "old.jpg", "v.mp4", "x.jpg"];
        std::fs::write(a.join("x.jpg"), "ours, x").unwrap();
        crate::source::set_modified(&a.join("x.jpg"), date(DATES[i])).unwrap();
        let (op, seen) = server(TAKES, &a);
        // `x.jpg` is there already; `both.jpg` is not, and keeps its name.
        rt().block_on(pasted(&local(&a), names.map(String::from).to_vec(), cut, (&op, "pad/")));
        let all = ["aa.jpg", "aa.jpg.xmp", "both.jpg", "old.jpg", "v.mp4", "x.jpg"];
        assert_eq!(dated(&seen), all.map(|f| (format!("/pad/{f}"), WRITTEN[i].to_string())), "cut {cut}");
        assert_eq!(asked(&seen), (1, all.len()), "cut {cut}");
        assert!(seen.connections.load(Ordering::SeqCst) <= crate::ftp::POOL, "cut {cut}: connections");
    }
}

/// An FTP server that does not say it takes dates is not asked to; nor one where Duplicates, which there
/// takes files of one date for links to one another, would no longer give the copies.
#[test]
fn datsrv_only_where_ftp_says_so() {
    let d = Places::new("ftp-says");
    let a = d.originals("a", DATES[0]);
    const NOT_APART: &[&str] = &["MFMT", "MLST type*;size*;modify*;"];
    for (features, greeting, takes) in [
        (&[][..], None, false),
        (&["MDTM", "SIZE", "MLST type*;unique*;"], None, false),
        (NOT_APART, None, false),
        (NOT_APART, Some("SFTPGo_2.7.5"), true),
        (TAKES, None, true),
    ] {
        let (op, seen) = server(features, &a);
        *seen.greeting.lock().unwrap() = greeting;
        rt().block_on(pasted(&local(&a), vec!["v.mp4".into(), "old.jpg".into()], false, (&op, "loop/")));
        assert_eq!(asked(&seen), (1, if takes { 2 } else { 0 }), "{features:?} {greeting:?}");
        assert_eq!(dated(&seen).len(), if takes { 2 } else { 0 }, "{features:?} {greeting:?}");
        assert_eq!(seen.stored.lock().unwrap().len(), 2, "{features:?} {greeting:?}: the files");
    }
}

/// A date refused: the file is there whole all the same, nothing is said, and a move goes on to its end.
#[test]
fn datsrv_a_date_refused_changes_nothing_else() {
    let d = Places::new("refused");
    let a = d.originals("a", DATES[0]);
    rt().block_on(async {
        let (sftp, world) = up().await;
        let (ftp, seen) = server(TAKES, &a);
        for (to, dir) in [(&sftp, "up/"), (&ftp, "loop/")] {
            std::fs::write(a.join("no-date.jpg"), "ours").unwrap();
            let p = pasted(&local(&a), vec!["no-date.jpg".into()], true, (to, dir)).await;
            assert_eq!(p.kept.load(Ordering::Relaxed), 0, "{dir}");
            assert!(!a.join("no-date.jpg").exists(), "{dir}: the original of a move");
            assert_eq!(to.read(&format!("{dir}no-date.jpg")).await.as_deref(), Ok(&b"ours"[..]), "{dir}");
        }
        assert!(!world.dates.lock().unwrap().contains_key("/up/no-date.jpg"));
        assert_eq!((dated(&seen).len(), asked(&seen)), (0, (1, 1)));
    });
}

/// A file of this computer copied and moved to a real server, under a free name and over a file there, keeps
/// its date; on FTP where the server takes one, which is printed. In a new folder that is deleted.
async fn to_a_server(var: &str) {
    let d = Places::new(&format!("live-{}", var.to_lowercase()));
    let a = d.originals("a", DATES[0]);
    let (op, home, _) = crate::kept::tests::server(var).await;
    let top = format!("{home}eyecansee-datsrv-{}/", std::process::id());
    crate::test_live::in_a_folder(&op, &top, async {
        op.write_chunks(&format!("{top}old.jpg"), 6, crate::replace::whole(b"theirs".to_vec())).await.unwrap();
        for (file, cut) in [("aa.jpg", false), ("old.jpg", false), ("v.mp4", true)] {
            pasted(&local(&a), vec![file.into()], cut, (&op, &top)).await;
            let now = op.stamp(&format!("{top}{file}")).await.unwrap().modified;
            println!("{file}, cut {cut}: {now:?}");
            // Seconds on SFTP; "20250715102030" or "2025-07-15 10:20:30" on FTP.
            let digits: String = now.chars().filter(char::is_ascii_digit).collect();
            assert!(now == DATES[0].to_string() || digits.starts_with(WRITTEN[0]), "{file}: {now:?}");
        }
    })
    .await;
}

#[test]
#[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
fn datsrv_sftp_live() {
    rt().block_on(to_a_server("EYECANSEE_SFTP"));
}

#[test]
#[ignore = "needs a real FTP server that takes dates (MFMT): EYECANSEE_FTP"]
fn datsrv_ftp_live() {
    rt().block_on(to_a_server("EYECANSEE_FTP"));
}
