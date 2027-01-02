//! Tests only: EyeCanSee killed in the middle of each thing that writes files (Piero, 24/12). The
//! test starts itself as another process, which does the real work in a folder of its own, and kills
//! it when something has really happened there, never after a time: on Linux as each change is about
//! to be made (`trace`), elsewhere as the folder is seen to change (`watch`). After each kill, and
//! again once EyeCanSee has been "opened" (the start tidied up, every folder listed), what is on the
//! disk is looked at (`Op::look`):
//! 1. nothing is gone from where it was unless it arrived whole;
//! 2. nothing is replaced but by something whole;
//! 3. a file cut short never has a real name;
//! 4. what was left, a file or a folder, is found again, or tidied up, already at the start, with no
//!    folder opened (D16E, NASRIP); but the hidden piece of a copy back of an Undo (Piero, 19/12), and
//!    of files that are nothing without another, whole and being named, which stay;
//! 5. files that are nothing without another (`Op::main`) are not there before that one is whole.
//!
//! With `EYECANSEE_KILLED_SAY` set each kill is said, with what it left: of a test that passes too.
//! The originals of an encryption destroyed halfway: `crypt::tests::unfinished`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::source::Store;

mod crypted;
mod pasted;
#[cfg(target_os = "linux")]
mod restored;
mod saved;
#[cfg(target_os = "linux")]
mod trace;

/// The folder a process started to be killed works in.
const DIR: &str = "EYECANSEE_KILLED_IN";
/// Set, each kill is said with what it left (see the top).
const SAY: &str = "EYECANSEE_KILLED_SAY";
/// The trash of the system in the folder of this run (`own_folder`), and as `Tree` shows it.
const TRASH: &str = "data/Trash/files";
const IN_TRASH: &str = "(trash)/";

/// What a `Moment` seen by `watch` is.
const SEEN: &str = "seen";

/// A change of the folder about to be made, or seen.
#[derive(Clone, Debug, PartialEq)]
struct Moment {
    what: &'static str,
    on: String,
}

/// How a process went: the changes before its end, whether it was killed, or else ended well.
#[derive(Default)]
struct Ran {
    moments: Vec<Moment>,
    killed: bool,
    ok: bool,
}

/// Every file of a folder by its path, with its content; a folder's path ends in "/".
type Tree = BTreeMap<String, Vec<u8>>;

/// Something EyeCanSee does with files.
pub(crate) struct Op {
    /// The whole name of the test.
    test: &'static str,
    /// Makes the files it begins with.
    before: fn(&Path),
    /// Does it, in the process to kill.
    work: fn(&Path),
    /// Whether the content of a new file that is not the same at each run (encrypted) is whole.
    whole: fn(&str, &[u8]) -> bool,
    /// A name of ours that says it is not whole, though not hidden.
    pub(crate) part: fn(&str) -> bool,
    /// How the Options of the EyeCanSee opened again send the original a save left (`save_left`).
    left: Option<crate::save_left::Goes>,
    /// The new file the other new ones are nothing without: they are seen only when it is there, or
    /// whole and about to get its name.
    pub(crate) main: Option<&'static str>,
    /// Set, the notes of what was on its way (`save_lock`) are gone once it is opened again, and the
    /// original may be seen again at this path, and no other (`trash::kept_name`).
    untold: Option<String>,
}

impl Op {
    pub(crate) fn new(test: &'static str, before: fn(&Path), work: fn(&Path)) -> Self {
        Op { test, before, work, whole: |_, _| false, part: |_| false, left: None, main: None, untold: None }
    }

    /// The Options are those the work was done with: the originals of its saves go `how`.
    fn sent(mut self, how: crate::save_left::Goes) -> Self {
        self.left = Some(how);
        self
    }

    /// The test: the work killed at each of its moments.
    pub(crate) fn killed_at_each_moment(&self) {
        if let Some(dir) = std::env::var_os(DIR) {
            on_a_disk(Path::new(&dir));
            (self.work)(Path::new(&dir));
            crate::process_end::now(0);
        }
        if crate::audit_family_1::own_folder(self.test) {
            return;
        }
        let dir = crate::audit_family_1::guard().join("work");
        // Now, not after a kill: the first time it is asked for, the caches of processes gone go.
        crate::thumbcache::cache_dir();
        on_a_disk(&dir);
        self.begin(&dir);
        let before = tree(&dir);
        let whole = self.run(&dir, None);
        let done = tree(&dir);
        assert!(whole.ok && done != before, "{}: not done, though not killed; it wrote {:?}", self.test, whole.moments);
        assert!(!done.keys().any(|p| hidden(p)), "{}: left hidden, though not killed: {:?}", self.test, done.keys());
        let (stops, mut killed, mut wrong) = (stops(&whole.moments), 0, Vec::new());
        for stop in &stops {
            self.begin(&dir);
            let ran = self.run(&dir, Some(*stop));
            killed += usize::from(ran.killed);
            assert!(ran.killed || ran.ok, "{}: neither killed nor done at {stop}", self.test);
            let left = tree(&dir);
            if self.untold.is_some() {
                let notes = crate::thumbcache::common_dir().unwrap().join("saving");
                std::fs::create_dir_all(&notes).unwrap();
                std::fs::remove_dir_all(notes).unwrap();
            }
            start_again(self.left);
            let started = tree(&dir);
            list_all(&dir);
            let opened = tree(&dir);
            let mut bad = self.look(&before, &done, &left, false);
            bad.extend(self.look(&before, &done, &started, true).into_iter().map(|b| format!("started: {b}")));
            bad.extend(self.look(&before, &done, &opened, true));
            let shown = |t: &Tree| t.iter().map(|(p, c)| format!("{p} ({})", c.len())).collect::<Vec<_>>().join(", ");
            let said = format!("killed before {:?} (moment {stop}):\n  {}\n  there: {}\n  started again: {}\n  opened again: {}", whole.moments.get(*stop), bad.join("\n  "), shown(&left), shown(&started), shown(&opened));
            // Each kill said, also of a test that passes: what was there, and after the start.
            if std::env::var_os(SAY).is_some() {
                println!("{}{said}", if ran.killed { "" } else { "not " });
            }
            if !bad.is_empty() {
                wrong.push(said);
            }
        }
        println!("{}: killed at {killed} of {} moments, {} changes in all", self.test, stops.len(), whole.moments.len());
        // Watched, not traced, a quick work (a few renames) can show one change only: seen again, it may
        // be done by then.
        let one_seen = matches!(&whole.moments[..], [only] if only.what == SEEN);
        assert!(killed > 0 || one_seen, "{}: always done before it was killed", self.test);
        assert!(wrong.is_empty(), "{}: {} of {killed} kills left something wrong\n{}", self.test, wrong.len(), wrong.join("\n"));
    }

    /// `dir` and the trash as before the work.
    fn begin(&self, dir: &Path) {
        for old in [dir.to_path_buf(), dir.with_file_name("data/Trash")] {
            let _ = std::fs::remove_dir_all(old);
        }
        std::fs::create_dir_all(dir).unwrap();
        (self.before)(dir);
    }

    /// The work in a process of its own, killed at its moment `stop`. Its cache is that of this one, as each
    /// EyeCanSee opened has the same: what it wrote down there (`crypt::part`, `save_lock`) is found by the one
    /// opened again, and by the next.
    fn run(&self, dir: &Path, stop: Option<usize>) -> Ran {
        let cache = crate::thumbcache::cache_dir().unwrap().parent().unwrap();
        let log = std::fs::File::create(dir.with_file_name("work.log")).unwrap();
        let new = || {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", self.test, "--include-ignored", "--nocapture", "--test-threads=1"]).env(DIR, dir).env(crate::thumbcache::TEST_CACHE, cache);
            cmd.stdin(Stdio::null()).stdout(log.try_clone().unwrap()).stderr(log.try_clone().unwrap());
            cmd
        };
        #[cfg(target_os = "linux")]
        let traced = if std::env::var_os("EYECANSEE_KILLED_WATCHING").is_some() { None } else { trace::run(&mut new(), dir, stop).ok() };
        #[cfg(not(target_os = "linux"))]
        let traced: Option<Ran> = None;
        let ran = match traced {
            Some(ran) => ran,
            None => watch(&mut new(), dir, stop),
        };
        if !ran.killed && !ran.ok {
            println!("{}", std::fs::read_to_string(dir.with_file_name("work.log")).unwrap_or_default());
        }
        ran
    }

    /// On Windows, where the originals of the work go for good: whether `path` is one of them, whole, in
    /// a trash, and the only one there. Killed between the new file in its place and the note that says
    /// so (`save_lock::over`), its original is in doubt, and goes there (SALEDI).
    fn kept_in_doubt(&self, path: &str, now: &Tree, before: &Tree, opened: bool) -> bool {
        let trashed = |p: &str| !p.ends_with('/') && (p.starts_with(IN_TRASH) || p.contains(crate::source::TRASH_DIR));
        let for_good = matches!(self.left, Some(crate::save_left::Goes::Into(crate::source::Deletion::Permanent)));
        cfg!(windows) && opened && for_good && trashed(path) && now.keys().filter(|p| trashed(p)).count() == 1 && before.values().any(|c| Some(c) == now.get(path))
    }

    /// Whether `content`, hidden, is that of a whole file that is something only with the others (`main`).
    fn being_named(&self, done: &Tree, content: &[u8]) -> bool {
        self.main.is_some() && done.values().any(|c| c == content)
    }

    /// What is wrong in `now`, after a kill; `opened`: once EyeCanSee has been opened again.
    fn look(&self, before: &Tree, done: &Tree, now: &Tree, opened: bool) -> Vec<String> {
        let mut wrong = Vec::new();
        let when = if opened { "opened again: " } else { "" };
        for (path, content) in now.iter().filter(|(p, _)| !p.ends_with('/')) {
            // An original seen again next to the new file that took its name: "x (2).jpg" (D328).
            let second = opened && path.contains(" (2)") && before.get(&path.replace(" (2)", "")) == Some(content);
            let untold = opened && self.untold.as_ref() == Some(path) && before.values().any(|c| c == content);
            let as_known = second || untold || self.kept_in_doubt(path, now, before, opened) || before.get(path) == Some(content) || done.get(path) == Some(content);
            // The trash takes the name with an empty file first, then renames the item onto it. Not that
            // of an original left by a save, sent there once opened again.
            let taking = path.starts_with(IN_TRASH) && content.is_empty() && !path.contains(" (2)");
            // On FAT the two names are exchanged: for a moment the empty file has that of the item, whole in the
            // trash (`trash::system::fat`). Never once opened again.
            let in_trash = |c: &Vec<u8>| !c.is_empty() && now.iter().any(|(p, n)| p.starts_with(IN_TRASH) && n == c);
            let taking = taking || !opened && content.is_empty() && before.get(path).is_some_and(in_trash);
            if !hidden(path) && !taking && !(self.part)(path) && !as_known && !(self.whole)(path, content) {
                wrong.push(format!("{when}{path} is cut short under a real name ({} bytes)", content.len()));
            }
        }
        if let Some(main) = self.main.filter(|m| !now.iter().any(|(p, c)| done.get(*m) == Some(c) && (p == m || hidden(p)))) {
            let alone = now.keys().filter(|p| !p.ends_with('/') && !hidden(p) && !before.contains_key(*p));
            wrong.extend(alone.map(|p| format!("{when}{p} is there without {main}")));
        }
        // A folder too: an empty one left hidden is found again as little as a file.
        let stays = |p: &str, c: &[u8]| piece(p) && self.being_named(done, c) || p.contains(".eyecansee-back");
        for (path, _) in now.iter().filter(|(p, c)| opened && hidden(p) && !stays(p, c)) {
            wrong.push(format!("{when}{path} is left hidden"));
        }
        for (path, content) in before.iter().filter(|(p, _)| !p.ends_with('/')) {
            // Hidden is as good as gone, once EyeCanSee had its chance to show it.
            let there = now.iter().any(|(p, c)| c == content && !(opened && hidden(p)));
            // Only what the work itself deletes for good may be gone, its place taken by something
            // whole, or, with nothing in its place, all that the work makes there.
            let whole = |p: &String, c: &Vec<u8>| now.get(p).is_some_and(|n| n == c || (self.whole)(p, n));
            let made = match done.get(path) {
                Some(new) => whole(path, new),
                None => done.iter().filter(|(p, _)| !before.contains_key(*p)).all(|(p, c)| whole(p, c)),
            };
            if !there && (done.values().any(|c| c == content) || !made) {
                wrong.push(format!("{when}{path} is lost"));
            }
        }
        wrong
    }
}

/// The moments to kill at: each, but of the pieces of a file written one after the other the first,
/// the second, one in the middle and the last.
fn stops(moments: &[Moment]) -> Vec<usize> {
    let mut stops = Vec::new();
    let mut from = 0;
    while from < moments.len() {
        let same = moments[from..].iter().take_while(|m| **m == moments[from]).count();
        let mut some = vec![from, from + 1.min(same - 1), from + same / 2, from + same - 1];
        some.dedup();
        stops.extend(some);
        from += same;
    }
    stops.dedup();
    stops
}

/// `cmd` run to its end, or killed at the `stop`th time (from 0) the names or the lengths of the
/// files in `dir` are seen to change: where a program cannot be traced. Which moments are seen
/// depends on the computer; what must be true after a kill does not.
fn watch(cmd: &mut Command, dir: &Path, stop: Option<usize>) -> Ran {
    let mut child = cmd.spawn().unwrap();
    let (mut ran, mut last) = (Ran::default(), lengths(dir));
    let wait = crate::test_wait::Wait::new();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            ran.ok = status.success();
            return ran;
        }
        let now = lengths(dir);
        if now != last {
            if stop == Some(ran.moments.len()) {
                child.kill().unwrap();
                ran.killed = !child.wait().unwrap().success();
                ran.ok = !ran.killed;
                return ran;
            }
            let on = now.iter().filter(|n| !last.contains(n)).map(|(p, _)| p.clone()).collect::<Vec<_>>().join(", ");
            ran.moments.push(Moment { what: SEEN, on });
            last = now;
        }
        wait.check(|| "the end of the work".into());
        std::thread::yield_now();
    }
}

/// The paths and the lengths of the files in `dir`; one gone meanwhile is left out.
fn lengths(dir: &Path) -> Vec<(String, u64)> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(meta) = entry.path().symlink_metadata() else { continue };
        all.push((entry.path().display().to_string(), meta.len()));
        if meta.is_dir() {
            all.extend(lengths(&entry.path()));
        }
    }
    all.sort();
    all
}

/// What is in `dir`, and in the trash of the system.
fn tree(dir: &Path) -> Tree {
    fn read(dir: &Path, at: &str, into: &mut Tree) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = format!("{at}{}", entry.file_name().to_string_lossy());
            if entry.file_type().unwrap().is_dir() {
                read(&entry.path(), &format!("{path}/"), into);
                into.insert(format!("{path}/"), Vec::new());
            } else {
                into.insert(path, std::fs::read(entry.path()).unwrap());
            }
        }
    }
    let mut all = Tree::new();
    read(dir, "", &mut all);
    read(&dir.with_file_name(TRASH), IN_TRASH, &mut all);
    all
}

/// Whether `path` is not shown: a name with a dot, but the trash folder and what is in it.
fn hidden(path: &str) -> bool {
    path.split('/').any(|n| n.starts_with('.') && n != crate::source::TRASH_DIR)
}

/// Whether `path` is the hidden piece of a new file.
fn piece(path: &str) -> bool {
    crate::trash::is_paste(crate::source::name(path))
}

/// `dir` is on a disk that says which one it is, made up: that of a runner, or in memory, may not.
/// With `EYECANSEE_KILLED_REAL` set, what the disk really says (a stick in `TMPDIR`).
fn on_a_disk(dir: &Path) {
    if std::env::var_os("EYECANSEE_KILLED_REAL").is_none() {
        crate::crypt::pretend::connect(dir, Some("made-up"));
    }
}

/// EyeCanSee opened again, no folder yet: what a job cut short left tidied up as at the start.
fn start_again(left: Option<crate::save_left::Goes>) {
    if let Some(how) = left {
        crate::save_left::set(how);
    }
    crate::crypt::tidy();
    if let Some(work) = crate::crypt::tidying() {
        work.join().unwrap();
    }
    if let Some(work) = crate::job_log::at_start(|_| {}) {
        work.join().unwrap();
    }
}

/// Each folder opened.
fn list_all(dir: &Path) {
    let op = store(dir);
    let mut folders = vec![String::new()];
    folders.extend(tree(dir).into_keys().filter(|p| p.ends_with('/') && !hidden(p) && !p.starts_with(IN_TRASH)));
    let rt = tokio::runtime::Runtime::new().unwrap();
    folders.iter().for_each(|f| _ = rt.block_on(op.list(f)).unwrap());
}

fn store(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap())
}

/// `len` bytes made up from `seed`, no two pieces alike: a part of a file is never taken for a whole.
pub(crate) fn made_up(seed: u8, len: usize) -> Vec<u8> {
    (0..len as u64 / 8 + 1).flat_map(|i| (i.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(seed)).to_le_bytes()).take(len).collect()
}

/// The files `(path, seed, length)` made in `dir`, with their folders.
pub(crate) fn put(dir: &Path, files: &[(&str, u8, usize)]) {
    for (path, seed, len) in files {
        let file: PathBuf = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, made_up(*seed, *len)).unwrap();
    }
}

/// More than two of the pieces a file is copied in.
pub(crate) const BIG: usize = 2_600_000;
