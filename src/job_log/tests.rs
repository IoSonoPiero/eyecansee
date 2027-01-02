//! D16E: the ways the tidying up at the start could take away what it must not, one test each, and that
//! what it is for goes. The names, the contents and the disks are made up. A window is a `Log`: dropped,
//! it is one that is no more. That a program killed halfway leaves nothing is in `killed`.

use super::*;
use crate::test_folders::Scratch;

const HIDDEN: &str = ".a.jpg.eyecansee-paste-0123abcd";

/// A folder on a disk made up, and where the windows have their logs.
struct World {
    dir: Scratch,
    disk: PathBuf,
}

impl World {
    fn new(what: &str) -> World {
        let dir = Scratch::new(&format!("eyecansee-job-log-{what}"));
        let disk = dir.canonicalize().unwrap().join("disk");
        std::fs::create_dir(&disk).unwrap();
        crate::crypt::pretend::connect(&disk, Some("made-up-1"));
        World { dir, disk }
    }

    fn logs(&self) -> PathBuf {
        self.dir.join("left")
    }

    fn window(&self) -> Mutex<Log> {
        Mutex::new(Log::new(self.logs()))
    }

    fn file(&self, name: &str) -> PathBuf {
        self.disk.join(name)
    }

    fn put(&self, name: &str, content: &str) {
        std::fs::write(self.file(name), content).unwrap();
    }

    /// `window` writes down that it makes `hidden`, which is to be `wanted`, and makes it.
    fn making(&self, window: &Mutex<Log>, hidden: &str, wanted: &str) {
        let path = |name: &str| self.file(name).to_str().unwrap().to_string();
        write_down(window, String::new(), path(hidden), path(wanted), Some(4));
        self.put(hidden, "half");
    }

    /// A window that made `a.jpg` and is no more.
    fn killed(&self) {
        let window = self.window();
        self.making(&window, HIDDEN, "a.jpg");
    }

    /// A window that starts.
    fn started(&self) -> Mutex<Log> {
        let window = self.window();
        logs(&self.logs()).iter().for_each(|log| adopt(&window, log));
        window
    }

    fn started_and_looked(&self) -> Mutex<Log> {
        let window = self.started();
        look_here(&window, |_| true, Instant::now());
        window
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.disk).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

/// What is in the log of `window`, by the file held open: on Windows its lock keeps any other from reading it. At its
/// end again after.
fn written(window: &Mutex<Log>) -> Vec<u8> {
    let (log, mut text) = (lock(window), Vec::new());
    let mut file: &File = &log.file.as_ref().unwrap().0;
    file.seek(SeekFrom::Start(0)).unwrap();
    file.read_to_end(&mut text).unwrap();
    text
}

fn waiting(window: &Mutex<Log>) -> usize {
    lock(window).waiting.len()
}

/// What a window that is no more was making goes, and its log; nothing else that is there, not even a
/// hidden file as ours that no line tells of: another computer may be writing it.
#[test]
fn what_a_window_that_is_no_more_left_goes_and_nothing_else() {
    let w = World::new("goes");
    w.killed();
    for other in [".a.jpg.eyecansee-paste-0123abce", ".b.jpg.eyecansee-paste-0123abcd", "b.jpg", ".a.jpg.eyecansee-old"] {
        w.put(other, "theirs");
    }
    let window = w.started_and_looked();
    assert_eq!(w.names(), [".a.jpg.eyecansee-old", ".a.jpg.eyecansee-paste-0123abce", ".b.jpg.eyecansee-paste-0123abcd", "b.jpg"]);
    assert_eq!((waiting(&window), logs(&w.logs()).len()), (0, 1), "its own log only");
}

/// The log of a window that runs is not touched, nor what it is making.
#[test]
fn what_another_window_is_making_stays() {
    let w = World::new("lives");
    let lives = w.window();
    w.making(&lives, HIDDEN, "a.jpg");
    let window = w.started_and_looked();
    assert_eq!((w.names(), waiting(&window)), (vec![HIDDEN.to_string()], 0));
    assert_eq!(logs(&w.logs()).len(), 1, "the log of the other window");
    drop(lives);
    w.started_and_looked();
    assert_eq!(w.names(), [""; 0]);
}

/// A window that can have no log of its own tidies up nothing.
#[test]
fn a_window_with_no_log_touches_nothing() {
    let w = World::new("none");
    w.killed();
    let window = w.window();
    lock(&window).refused = true;
    logs(&w.logs()).iter().for_each(|log| adopt(&window, log));
    look_here(&window, |_| true, Instant::now());
    assert_eq!((w.names(), logs(&w.logs()).len()), (vec![HIDDEN.to_string()], 1));
}

/// A line cut short by a power cut, and one that is none, say nothing; the others do. What is over does
/// not come back.
#[test]
fn a_line_cut_short_is_ignored() {
    let w = World::new("cut");
    let (over, cut) = (".b.jpg.eyecansee-paste-0123abcd", ".c.jpg.eyecansee-paste-0123abcd");
    let window = w.window();
    for (hidden, wanted) in [(over, "b.jpg"), (HIDDEN, "a.jpg"), (cut, "c.jpg")] {
        w.making(&window, hidden, wanted);
    }
    let path = lock(&window).file.as_ref().unwrap().1.clone();
    drop(window);
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    std::fs::write(&path, format!("{}\n\u{0}\u{0}not a line\n{{\"done\":0}}\n{}\n{}", lines[0], lines[1], &lines[2][..lines[2].len() - 9])).unwrap();
    w.started_and_looked();
    assert_eq!(w.names(), [over, cut]);
}

/// A line that says a name that is not ours, a link, a folder, a path that is not whole or one in another
/// folder than its file: nothing is touched.
#[test]
fn what_is_not_ours_stays() {
    let w = World::new("not-ours");
    let (near, folder, link) = (".a.jpg.eyecansee-paste-0123abcx", ".f.eyecansee-paste-0123abcd", ".l.eyecansee-paste-0123abcd");
    let window = w.window();
    for (name, wanted) in [("holiday.jpg", "a.jpg"), (near, "a.jpg"), (".a.jpg.eyecansee-old", "a.jpg"), (HIDDEN, "other/a.jpg")] {
        w.making(&window, name, wanted);
    }
    for (name, wanted) in [(folder, "f"), (link, "l")] {
        w.making(&window, name, wanted);
        std::fs::remove_file(w.file(name)).unwrap();
    }
    std::fs::create_dir(w.file(folder)).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("holiday.jpg", w.file(link)).unwrap();
    let there = w.names();
    write_down(&window, "sftp nobody@made-up.invalid:None".into(), format!("up/{HIDDEN}"), "up/a.jpg".into(), None);
    drop(window);
    let window = w.started_and_looked();
    assert_eq!(w.names(), there);
    assert_eq!(lock(&window).waiting.iter().map(|p| p.place.as_str()).collect::<Vec<_>>(), ["sftp nobody@made-up.invalid:None"], "a server is not this computer");
}

/// Another disk at the same path, or one that does not say which it is, or none: the line waits, through
/// another start too, and the piece goes once its own disk is back.
#[test]
fn on_another_disk_it_waits() {
    let w = World::new("disk");
    w.killed();
    for id in [Some("made-up-2"), None] {
        crate::crypt::pretend::connect(&w.disk, id);
        assert_eq!((waiting(&w.started_and_looked()), w.names()), (1, vec![HIDDEN.to_string()]), "{id:?}");
    }
    crate::crypt::pretend::connect(&w.disk, Some("made-up-1"));
    let away = w.dir.join("away");
    std::fs::rename(&w.disk, &away).unwrap();
    assert_eq!(waiting(&w.started_and_looked()), 1, "not connected");
    std::fs::rename(&away, &w.disk).unwrap();
    assert_eq!((waiting(&w.started_and_looked()), w.names()), (0, Vec::new()));
}

/// The hidden file may be the only one whole: where its name is taken by an empty file of ours first, and
/// where it is copied as it cannot be renamed. It stays; not so next to a whole file.
#[test]
fn next_to_a_shorter_file_with_its_name_it_stays() {
    for (named, left) in [("", vec![HIDDEN, "a.jpg"]), ("hal", vec![HIDDEN, "a.jpg"]), ("half", vec!["a.jpg"]), ("pasted again", vec!["a.jpg"])] {
        let w = World::new(&format!("named-{}", named.len()));
        w.killed();
        w.put("a.jpg", named);
        let window = w.started_and_looked();
        assert_eq!((w.names(), waiting(&window)), (left.into_iter().map(String::from).collect(), 0), "{named:?}");
    }
}

/// An old line is forgotten, and its file stays; one of a clock ahead is not old.
#[test]
fn an_old_line_is_forgotten() {
    for (at, left) in [(now() - MAX_AGE - 60, vec![HIDDEN.to_string()]), (now() + 2 * MAX_AGE, Vec::new())] {
        let w = World::new(&format!("old-{}", left.len()));
        let window = w.window();
        w.making(&window, HIDDEN, "a.jpg");
        let mut piece = lock(&window).live[0].clone();
        piece.at = at;
        // The line as written that day.
        let path = lock(&window).file.as_ref().unwrap().1.clone();
        drop(window);
        std::fs::write(path, serde_json::to_string(&Line::Piece(piece)).unwrap() + "\n").unwrap();
        let window = w.started_and_looked();
        assert_eq!((w.names(), waiting(&window)), (left, 0));
    }
}

/// On a share of the network another computer may have this same log: the piece goes only once it was seen
/// twice, 5 minutes apart, the same; one that grew meanwhile stays.
#[test]
fn on_a_share_it_goes_at_the_second_look() {
    if crate::audit_family_1::own_folder("job_log::tests::on_a_share_it_goes_at_the_second_look") {
        return;
    }
    crate::trash::ON_SHARE.store(true, std::sync::atomic::Ordering::Relaxed);
    let w = World::new("share");
    let window = w.window();
    let grows = ".b.jpg.eyecansee-paste-0123abcd";
    w.making(&window, HIDDEN, "a.jpg");
    w.making(&window, grows, "b.jpg");
    drop(window);
    let (window, start) = (w.started(), Instant::now());
    let look = |after| look_here(&window, |p| p.share, start + after);
    assert!(look(Duration::ZERO), "to be looked at again");
    assert!(look(QUIET - Duration::from_secs(1)));
    assert_eq!(w.names(), [HIDDEN, grows]);
    w.put(grows, "half and more");
    assert!(look(QUIET), "the one that grew, again");
    assert_eq!(w.names(), [grows]);
    assert!(!look(QUIET * 2));
    assert_eq!((w.names(), waiting(&window)), (Vec::new(), 0));
}

/// On an SFTP server, looked at only once it was reached: as on a share; a link, a folder and a longer
/// file under a shorter one's name stay.
#[test]
fn on_a_server_it_goes_at_the_second_look() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = crate::sftp::tests::fake::start(&[]).await;
        let op = Store::Sftp(server.clone());
        let put = async |name: &str, text: &str| op.write_chunks(&format!("up/{name}"), text.len() as u64, crate::replace::whole(text.as_bytes().to_vec())).await.unwrap();
        let w = World::new("server");
        let window = w.window();
        let (grows, whole) = (".b.jpg.eyecansee-paste-0123abcd", ".c.jpg.eyecansee-paste-0123abcd");
        for (hidden, wanted) in [(HIDDEN, "new.jpg"), (grows, "b.jpg"), (whole, "c.jpg")] {
            write_down(&window, server.place(), format!("up/{hidden}"), format!("up/{wanted}"), Some(4));
            put(hidden, "half").await;
        }
        put("c.jpg", "").await;
        drop(window);
        let (window, start) = (w.started(), Instant::now());
        let pieces = || world.up().into_iter().filter(|n| crate::trash::is_paste(n)).collect::<Vec<_>>();
        assert!(!look_here(&window, |_| true, start), "nothing of it on this computer");
        assert!(look_there(&window, &server, start).await);
        assert!(look_there(&window, &server, start + QUIET - Duration::from_secs(1)).await);
        assert_eq!(pieces(), [HIDDEN, grows, whole]);
        put(grows, "half and more").await;
        assert!(look_there(&window, &server, start + QUIET).await);
        assert_eq!((pieces(), waiting(&window)), (vec![grows.to_string(), whole.to_string()], 1));
        assert!(!look_there(&window, &server, start + QUIET * 2).await);
        assert_eq!((pieces(), waiting(&window)), (vec![whole.to_string()], 0));
    });
}

/// A new file written to its end, refused or stopped leaves no line; one whose work ended with its piece
/// still there waits for its place, in the same window. On this computer and on a server.
#[test]
fn a_line_lasts_as_long_as_its_piece() {
    if crate::audit_family_1::own_folder("job_log::tests::a_line_lasts_as_long_as_its_piece") {
        return;
    }
    let w = World::new("lasts");
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(w.disk.to_str().unwrap())).unwrap());
    let told = || {
        let log = lock(&LOG);
        (log.live.len(), log.waiting.len(), log.next)
    };
    let ours = |text: &str| crate::replace::whole(text.as_bytes().to_vec());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let write = async |path: &str, size| crate::replace::write_replacing(&op, path, size, ours("ours"), Some(false), None, None).await.map(drop);
        write("a.jpg", 4).await.unwrap();
        assert_eq!(told(), (0, 0, 1));
        write("a.jpg", 4).await.unwrap_err();
        write("short.jpg", 9).await.unwrap_err();
        assert_eq!(told(), (0, 0, 3), "{:?}", w.names());
        // A program writes it (FFmpeg), a model waits for its name.
        let hidden = crate::replace::hold(&op, "v.mp4").await.unwrap().unwrap();
        assert_eq!(told(), (1, 0, 4));
        crate::replace::give(&op, "v.mp4", &hidden).await.unwrap();
        let hidden = crate::replace::stage(&op, "m.obj", 4, ours("ours")).await.unwrap().unwrap();
        crate::replace::call(&op, "a.jpg", &hidden).await.unwrap_err();
        assert_eq!(told(), (1, 0, 5), "it waits for another name");
        crate::replace::call(&op, "m.obj", &hidden).await.unwrap();
        assert_eq!(told(), (0, 0, 5));
        // Left there: the disk does not let it go.
        piece(&op, "b.jpg", HIDDEN, Some(4)).await;
        w.put(HIDDEN, "half");
        ended(&op, HIDDEN).await;
        assert_eq!(told(), (0, 1, 6));
        reached(op.clone(), String::new(), |_| {}).await;
        assert_eq!((told(), w.names()), ((0, 0, 6), ["a.jpg", "m.obj", "v.mp4"].map(String::from).to_vec()));

        let (server, world) = crate::sftp::tests::fake::start(&[]).await;
        let far = Store::Sftp(server);
        for (path, size) in [("up/new.jpg", 4), ("up/a.jpg", 4)] {
            let _ = crate::replace::write_replacing(&far, path, size, ours("ours"), Some(false), None, None).await;
        }
        assert!(world.wrote("new.jpg").is_some());
        assert_eq!(told().0, 0, "none still being written");
        reached(far, "up/".into(), |_| {}).await;
        assert_eq!(told(), (0, 0, 8), "nothing is there");
    });
}

const OLD: &str = ".a.jpg.eyecansee-old";

/// The folders where something was left aside read, those of this computer or of `op`: whether one is to
/// be read again, and the files said to be as before.
async fn read(window: &Mutex<Log>, op: Option<&Store>, at: Instant) -> (bool, Vec<String>) {
    let mut said = Vec::new();
    (aside::look(window, op, |_| true, at, &mut said).await, said)
}

/// An original a job of a window that is no more left aside is seen again with no folder opened, and a
/// change cut short is told; one of a window that runs, and one no line tells of, are left. On another disk,
/// or one that does not say which it is, its folder is not even read.
#[test]
fn an_original_left_aside_is_seen_again_on_its_disk() {
    let w = World::new("aside");
    let job = |window: &Mutex<Log>, name: &str| aside::write_down(window, "", w.file(name).to_str().unwrap(), true).unwrap();
    let (window, lives) = (w.window(), w.window());
    job(&window, "a.jpg");
    job(&window, "b.jpg");
    std::fs::create_dir(w.file("other")).unwrap();
    job(&lives, "other/c.jpg");
    for (name, content) in [(OLD, "the original"), ("b.jpg", "as before"), (".b.jpg.eyecansee-new", "half"), ("other/.c.jpg.eyecansee-old", "theirs")] {
        w.put(name, content);
    }
    let there = w.names();
    drop(window);
    let rt = tokio::runtime::Runtime::new().unwrap();
    for id in [Some("made-up-2"), None] {
        crate::crypt::pretend::connect(&w.disk, id);
        let window = w.started();
        assert_eq!(rt.block_on(read(&window, None, Instant::now())), (false, Vec::new()));
        assert_eq!((w.names(), lock(&window).asides.len()), (there.clone(), 2), "{id:?}");
    }
    crate::crypt::pretend::connect(&w.disk, Some("made-up-1"));
    let window = w.started();
    assert_eq!(rt.block_on(read(&window, None, Instant::now())), (false, vec!["b.jpg".to_string()]));
    assert_eq!((w.names(), lock(&window).asides.len()), (["a.jpg", "b.jpg", "other"].map(String::from).to_vec(), 0));
    assert_eq!(std::fs::read(w.file("a.jpg")).unwrap(), b"the original");
    assert!(w.file("other/.c.jpg.eyecansee-old").exists(), "of a window that runs");
}

/// SRVNAS: an FTP server whose listings leave out the names that begin with a dot is asked for the hidden
/// names of the job itself; on an SFTP server the listing shows them.
#[test]
fn an_original_left_on_a_server_is_seen_again_after_a_start() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (ftp, _seen) = crate::ftp::tests::names_told::server(crate::ftp::tests::names_told::VSFTPD);
        let (sftp, _world) = crate::sftp::tests::fake::start(&[]).await;
        for (what, op, path) in [("ftp", Store::Ftp(ftp), "hname-undo/a.jpg"), ("sftp", Store::Sftp(sftp), "up/made-up.jpg")] {
            let w = World::new(&format!("aside-{what}"));
            let old = crate::trash::save_names(path).1;
            if what == "sftp" {
                op.write_chunks(&old, 4, crate::replace::whole(b"ours".to_vec())).await.unwrap();
            } else {
                assert_eq!(crate::replace::aside(&op, path, &old).await, Ok(true));
            }
            let window = w.window();
            aside::write_down(&window, &crate::save_lock::key(&op, path).0, path, true).unwrap();
            drop(window);
            let window = w.started();
            assert_eq!(read(&window, None, Instant::now()).await, (false, Vec::new()), "{what}: no server is this computer");
            assert_eq!(lock(&window).asides.len(), 1, "{what}");
            assert_eq!(read(&window, Some(&op), Instant::now()).await, (false, Vec::new()), "{what}");
            assert!(op.exists(path).await && !op.exists(&old).await, "{what}: still hidden");
            assert_eq!(lock(&window).asides.len(), 0, "{what}");
        }
    });
}

/// SRVNAS on a real FTP server that leaves out of its listings the names that begin with a dot (vsftpd as
/// it comes): the original of a job cut short gets its name back once the server is opened, no folder read.
#[test]
#[ignore = "needs an FTP server that hides the names with a dot"]
fn an_original_hidden_by_a_real_server_live() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let op = Store::Ftp(crate::ftp::Server::shared(crate::test_live::ftp_target()));
        let (path, w) = ("left-aside/a.jpg", World::new("aside-live"));
        let old = crate::trash::save_names(path).1;
        op.create_dir("left-aside/").await.unwrap();
        op.write_chunks(path, 4, crate::replace::whole(b"ours".to_vec())).await.unwrap();
        assert_eq!(crate::replace::aside(&op, path, &old).await, Ok(true));
        let listed = op.list("left-aside/").await.unwrap();
        assert!(listed.files.is_empty(), "this server shows the names with a dot: it proves nothing");
        let window = w.window();
        aside::write_down(&window, &crate::save_lock::key(&op, path).0, path, true).unwrap();
        drop(window);
        let window = w.started();
        assert_eq!(read(&window, Some(&op), Instant::now()).await, (false, Vec::new()));
        assert_eq!(op.read(path).await.unwrap(), b"ours");
        assert!(!op.exists(&old).await && lock(&window).asides.is_empty());
    });
}

/// A line only says where to look: the hidden original next to its photo, which another computer may be
/// saving, waits its 5 minutes as if the user had opened the folder.
#[test]
fn a_line_does_not_shorten_the_wait_for_another_computer() {
    // Where the originals go is told to the whole program.
    if crate::audit_family_1::own_folder("job_log::tests::a_line_does_not_shorten_the_wait_for_another_computer") {
        return;
    }
    crate::save_left::set(crate::save_left::Goes::Into(crate::source::Deletion::TrashFolder));
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, seen) = crate::ftp::tests::names_told::server(crate::ftp::tests::names_told::VSFTPD);
        let op = Store::Ftp(server);
        let w = World::new("aside-waits");
        let window = w.window();
        aside::write_down(&window, &crate::save_lock::key(&op, "").0, "hname-save/a.jpg", true).unwrap();
        drop(window);
        let (window, start) = (w.started(), Instant::now());
        assert_eq!(read(&window, Some(&op), start).await, (true, Vec::new()), "to be read again");
        assert!(!seen.deleted("hname-save", OLD), "taken from under its name");
        assert_eq!(read(&window, Some(&op), start + QUIET - Duration::from_secs(1)).await, (false, Vec::new()), "not before");
        assert_eq!(lock(&window).asides.len(), 1);
    });
}

/// A job that ends leaves no line; one let go of halfway as EyeCanSee closes ("Close anyway") leaves its own,
/// for the next start. So does an original that could not have its name back.
#[test]
fn a_job_let_go_of_as_the_window_closes_keeps_its_line() {
    if crate::audit_family_1::own_folder("job_log::tests::a_job_let_go_of_as_the_window_closes_keeps_its_line") {
        return;
    }
    let w = World::new("closing");
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(w.disk.to_str().unwrap())).unwrap());
    // As a window that starts would read it: what is not over.
    let lines = || written(&LOG).split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).map(|l| if let Line::Done(_) = l { -1 } else { 1 }).sum::<i32>();
    let save = || crate::save_lock::saving(&op, vec!["a.jpg".into()]);
    let first = save();
    assert_eq!(lines(), 1);
    drop(first);
    assert_eq!(lines(), 0);
    op.left_aside(OLD);
    op.left_aside(OLD);
    assert_eq!(lines(), 1, "once");
    let second = save();
    crate::save_lock::closing();
    drop(second);
    assert_eq!(lines(), 2);
}

/// REGCRESCE: a long log begins anew, also while something waits, which it still tells after a start.
#[test]
fn a_long_log_begins_anew() {
    let w = World::new("long");
    let window = w.window();
    let path = |name: &str| w.file(name).to_str().unwrap().to_string();
    w.making(&window, HIDDEN, "a.jpg");
    aside::write_down(&window, "", &path("b.jpg"), true).unwrap();
    let mut written = 0;
    while written < 4 * LONG {
        let before = lock(&window).len;
        write_down(&window, String::new(), path(".c.jpg.eyecansee-paste-0123abcd"), path("c.jpg"), Some(4));
        written += lock(&window).len - before;
        let n = lock(&window).live[1].n;
        lock(&window).done(n);
    }
    let log = lock(&window).file.as_ref().unwrap().1.clone();
    let len = log.metadata().unwrap().len();
    assert!(len < 2 * LONG, "{len} bytes");
    assert_eq!(len, lock(&window).len);
    drop(window);
    let window = w.started();
    assert_eq!((waiting(&window), lock(&window).asides.len()), (1, 1));
    look_here(&window, |_| true, Instant::now());
    assert_eq!(w.names(), [""; 0]);
}

/// REGDISCO: the line of a file that has its name cannot be told over (the disk of the log writes no more),
/// and the originals are about to go. After a power cut that lost the name too, the hidden file is the only
/// copy: no line may be left to take it away.
#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_written_goes_before_the_originals() {
    let w = World::new("not-written");
    let window = w.window();
    w.making(&window, HIDDEN, "a.jpg");
    // Open to be read alone from now on: each write is refused.
    let path = lock(&window).file.take().unwrap().1;
    let held = crate::proc_lock::take(File::open(&path).unwrap()).unwrap().unwrap();
    lock(&window).file = Some((held, path));
    lock(&window).done(0);
    true_on_disk(&window);
    drop(window);
    w.started_and_looked();
    assert_eq!(w.names(), [HIDDEN], "the only copy taken away");
}

/// REGDISCO: the disk of the log refuses once to write it: it is asked again, and the log goes on. Always:
/// the log goes, and this window writes none any more.
#[cfg(target_os = "linux")]
#[test]
fn a_log_the_disk_refuses_goes_before_the_originals() {
    for (always, left) in [(false, 1), (true, 0)] {
        let w = World::new(&format!("refused-{always}"));
        let window = w.window();
        w.making(&window, HIDDEN, "a.jpg");
        source::fat_names::steps::fail(&w.logs(), 0, always);
        true_on_disk(&window);
        assert_eq!(logs(&w.logs()).len(), left, "always {always}");
        assert!(!lock(&window).unsynced, "always {always}");
        drop(window);
        w.started_and_looked();
        assert_eq!(w.names().len(), 1 - left, "always {always}");
    }
}

/// Closed by force as it begins anew, the old lines not cut off yet: what was over does not come back, and what
/// waits is still told, once.
#[test]
fn a_log_begun_anew_halfway_tells_the_same() {
    let w = World::new("halfway");
    let window = w.window();
    let over = ".b.jpg.eyecansee-paste-0123abcd";
    w.making(&window, over, "b.jpg");
    w.making(&window, HIDDEN, "a.jpg");
    lock(&window).done(0);
    let path = lock(&window).file.as_ref().unwrap().1.clone();
    let before = written(&window);
    assert!(lock(&window).anew());
    let after = written(&window);
    assert!(!after.is_empty() && after.len() < before.len());
    drop(window);
    std::fs::write(&path, [&after[..], &before[after.len()..]].concat()).unwrap();
    let window = w.started();
    assert_eq!(waiting(&window), 1);
    look_here(&window, |_| true, Instant::now());
    assert_eq!(w.names(), [over]);
}

/// DUENOMIWIN: on a FAT or exFAT disk Windows does not say whether two names are of the same bytes, as a disk
/// pulled out within a rename has them: the hidden one stays, whatever has its name. It goes on NTFS.
#[test]
fn on_windows_the_piece_stays_on_a_disk_that_may_have_two_names() {
    for (kind, named, stays) in [("exfat", true, true), ("fat32", true, true), ("exfat", false, true), ("ntfs", true, false), ("ntfs", false, false)] {
        let w = World::new(&format!("windows-{kind}-{named}"));
        crate::crypt::pretend::mount(&w.disk, kind);
        source::fat_names::AS_WINDOWS.lock().unwrap().push(w.disk.clone());
        w.killed();
        if named {
            w.put("a.jpg", "half");
            // Of another date, for `fat_names::shared` of Linux.
            let date = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
            File::options().write(true).open(w.file("a.jpg")).unwrap().set_modified(date).unwrap();
        }
        let window = w.started_and_looked();
        assert_eq!((w.file(HIDDEN).exists(), waiting(&window)), (stays, 0), "{kind}, its name there: {named}");
    }
}
