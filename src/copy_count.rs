//! The count of the copies in use (#443), only of who says yes: as soon as they say it and then at
//! the start, at most once a day, a copy reads a file of a few bytes from the project's releases on
//! GitHub, one file for each version and kind of copy, and GitHub counts the downloads. Nothing in
//! the request tells one copy from another. Only our own packages are counted (feature `count`): a
//! copy built from the sources, the test copy and the tests have no address, no question and no
//! box. Without the interface.

use std::path::Path;
use std::sync::OnceLock;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::settings::Settings;
use crate::update;

/// The kinds of copy, one file each for every version. Chocolatey installs the installer and Scoop
/// the zip: they count there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Store,
    Installer,
    Zip,
    AppImage,
    Flatpak,
    Fedora,
}

impl Kind {
    /// Its file in the release of this version, `usage-count-<version>`: `0.80.0-installer.txt`.
    /// Every version has its own release (the 0.79.0 kept the release `usage-count`); until it is
    /// there, the copy gets a 404 (`REFUSED`).
    fn file(self) -> &'static str {
        match self {
            Kind::Store => concat!(env!("CARGO_PKG_VERSION"), "-microsoft-store.txt"),
            Kind::Installer => concat!(env!("CARGO_PKG_VERSION"), "-installer.txt"),
            Kind::Zip => concat!(env!("CARGO_PKG_VERSION"), "-zip.txt"),
            Kind::AppImage => concat!(env!("CARGO_PKG_VERSION"), "-appimage.txt"),
            Kind::Flatpak => concat!(env!("CARGO_PKG_VERSION"), "-flatpak.txt"),
            Kind::Fedora => concat!(env!("CARGO_PKG_VERSION"), "-fedora.txt"),
        }
    }
}

/// Where this build reads the files, the release of its version (`usage-count-<version>`); `None`:
/// it counts nothing, and the address is not even in the program (a constant: what is not chosen is
/// not built in).
const BASE: Option<&str> = base(cfg!(feature = "count"), cfg!(feature = "test-copy"), cfg!(feature = "shots"), cfg!(test));

/// `BASE` from what the build has on. The special copy (`TRIAL`) reads from a made-up server on
/// this computer; the pictures of the guide and the tests from nowhere.
const fn base(count: bool, test_copy: bool, shots: bool, tests: bool) -> Option<&'static str> {
    if !count || shots || tests {
        None
    } else if test_copy {
        Some("http://127.0.0.1:48079/")
    } else {
        Some(concat!("https://github.com/IoSonoPiero/eyecansee/releases/download/usage-count-", env!("CARGO_PKG_VERSION"), "/"))
    }
}

/// What tells the kind of this copy, as read from the system (`update`).
#[derive(Clone, Copy, Default)]
struct Seen {
    windows: bool,
    /// Built by the Fedora package (`update::RPM`).
    rpm: bool,
    /// In a package of the system's store: MSIX on Windows, Flatpak on Linux (`update::packaged`).
    packaged: bool,
    /// Running from inside its AppImage (`update::appimage`).
    appimage: bool,
    /// Run from where a build puts it (`desktop_icon::dev_build`): built here, not installed.
    target: bool,
    /// Installed by Scoop (`update::scoop`), which unpacks the zip and updates it.
    scoop: bool,
}

/// The kind of a copy; `None`: not recognised, so not counted. `updates`: how it would update
/// itself, which on Windows tells the installer from the zip.
fn kind_of(seen: Seen, updates: Option<&update::Kind>) -> Option<Kind> {
    if seen.target {
        return None;
    }
    // The Flatpak last: a copy started by a program in a Flatpak inherits what tells it.
    if seen.rpm {
        return Some(Kind::Fedora);
    }
    if seen.appimage {
        return Some(Kind::AppImage);
    }
    if seen.packaged {
        return Some(if seen.windows { Kind::Store } else { Kind::Flatpak });
    }
    // Scoop updates it, so it does not update itself (`updates` is `None`): still a zip.
    if seen.scoop {
        return Some(Kind::Zip);
    }
    match updates? {
        update::Kind::Installer { .. } => Some(Kind::Installer),
        update::Kind::Zip => Some(Kind::Zip),
        _ => None,
    }
}

/// The special copy Piero tries the count with (`--features test-copy,count`): it counts on this
/// computer alone (`base`), and as no package made it, it takes the kind its folder looks like.
const TRIAL: bool = cfg!(feature = "count") && cfg!(feature = "test-copy");

/// The kind of this copy, looked for once: the Options ask at every frame.
fn this_copy() -> Option<Kind> {
    static KIND: OnceLock<Option<Kind>> = OnceLock::new();
    *KIND.get_or_init(|| {
        if TRIAL {
            return Some(if cfg!(windows) { Kind::Zip } else { Kind::AppImage });
        }
        let seen = Seen {
            windows: cfg!(windows),
            rpm: update::RPM,
            packaged: update::packaged(),
            appimage: update::appimage().is_some(),
            target: std::env::current_exe().is_ok_and(|exe| crate::desktop_icon::dev_build(&exe)),
            scoop: update::scoop(),
        };
        kind_of(seen, update::Kind::detect().as_ref())
    })
}

/// Whether this copy asks the question and shows the box in the Options: a package of ours, of a
/// kind that is counted; and the build that takes the pictures of the guide (`shots`), which
/// shows them and never counts.
pub(crate) fn offered() -> bool {
    shown(cfg!(feature = "count"), cfg!(feature = "shots"), || this_copy().is_some())
}

fn shown(count: bool, shots: bool, recognised: impl FnOnce() -> bool) -> bool {
    shots || (count && recognised())
}

/// The whole read may take this long, from the address to the last byte: nobody waits for it, and
/// past it the next start tries again.
const LIMIT: Duration = Duration::from_secs(30);

/// Larger than any of the files, which are a few bytes: a page in its place is not one of them.
const MAX_FILE: u64 = 4096;

/// At the start, and as soon as the answer is yes (the first-start window, the box in the Options),
/// once it is saved: the thread that reads asks the file (`due`), so a yes taken back at once, or
/// on a day already counted, reads nothing. Nothing waits for it and nothing is said, whatever
/// happens: one line in the log.
pub(crate) fn read_now(s: &Settings) {
    if let Some(path) = crate::settings::config_path("settings.json") {
        #[cfg(test)]
        if tests::read_here(s, &path) {
            return;
        }
        start(s, BASE, this_copy, &path, LIMIT, crate::tips::today());
    }
}

/// `read_now` reading from `base`, with the settings in `path`: the thread that reads, whose answer
/// is whether it did; `None` when there is nothing to read (the answer is not yes, `base` or the
/// kind is missing).
fn start(s: &Settings, base: Option<&str>, kind: impl FnOnce() -> Option<Kind>, path: &Path, limit: Duration, today: u64) -> Option<JoinHandle<bool>> {
    if s.count_copy != Some(true) {
        return None;
    }
    let url = format!("{}{}", base?, kind()?.file());
    let path = path.to_path_buf();
    Some(crate::logging::spawn_named("copy-count", move || read_today(&path, &url, limit, today)))
}

/// Reads `url` if this copy has not been counted on the day `today` yet, and saves the day once it
/// has read it all, or once the server has given an answer that comes back the same at every start
/// (`Read::Refused`). Each window is a process of its own (#130): one at a time, under a lock of the
/// count alone (the settings' would stop the saves while the network answers), and the answer and
/// the day as the file has them now, maybe from another window. Without the lock (another window is
/// reading, or the folder cannot be written, where the day could not be saved either): nothing.
fn read_today(path: &Path, url: &str, limit: Duration, today: u64) -> bool {
    let Some(_alone) = crate::proc_lock::hold_now(&path.with_extension("count.lock")) else {
        log!("copy count: being read already, maybe by another window, or {path:?} cannot be written: not read");
        return false;
    };
    if !due(path, today) {
        return false;
    }
    match read_file(url, limit) {
        Ok(read) => {
            let saved = crate::settings_merge::write_key(path, "count_day", today.into());
            log!("copy count: {url} {read:?}, day {today} saved: {saved}");
            read == Read::Whole
        }
        Err(e) => {
            log!("copy count: {url} not read ({e}), the next start tries again");
            false
        }
    }
}

/// Whether the settings in `path` now say yes, and another day than `today`: not only an earlier
/// one, or a clock set back would stop the count until its day comes again.
fn due(path: &Path, today: u64) -> bool {
    let now = |key| crate::settings_merge::now(path, key);
    now("count_copy") == Some(true.into()) && now("count_day").and_then(|day| day.as_u64()) != Some(today)
}

/// How a read ended that counts as the read of the day.
#[derive(Debug, PartialEq, Eq)]
enum Read {
    /// The file read whole: GitHub counts it.
    Whole,
    /// An answer that would come back the same at every start (`REFUSED`): asking again at each
    /// one would only add requests, so the next try is the next day (Piero, 15/12).
    Refused(u16),
}

/// Not found (the release of the version or its file missing, also a version whose release is not
/// made yet), forbidden, gone, too many requests.
const REFUSED: [u16; 4] = [404, 403, 410, 429];

/// The file at `url`, read whole and thrown away: GitHub counts it.
fn read_file(url: &str, limit: Duration) -> Result<Read, String> {
    let request = update::agent_with(limit).get(url).config().timeout_global(Some(limit)).build();
    let mut answer = match request.call() {
        Err(ureq::Error::StatusCode(status)) if REFUSED.contains(&status) => return Ok(Read::Refused(status)),
        answer => answer.map_err(|e| e.to_string())?,
    };
    let status = answer.status().as_u16();
    if REFUSED.contains(&status) {
        return Ok(Read::Refused(status));
    }
    if status != 200 {
        return Err(format!("status {status}"));
    }
    answer.body_mut().with_config().limit(MAX_FILE).read_to_vec().map(|_| Read::Whole).map_err(|e| e.to_string())
}

impl Settings {
    /// The answer given in another window since this one read the settings: the question, which
    /// here waited for the grid, is asked once (`App::first_start_later`).
    pub(crate) fn read_count(&mut self) {
        if let Some(path) = crate::settings::config_path("settings.json") {
            self.read_count_at(&path);
        }
    }

    /// `read_count` with the settings in `path`.
    fn read_count_at(&mut self, path: &Path) {
        if let Some(answer @ serde_json::Value::Bool(yes)) = crate::settings_merge::now(path, "count_copy") {
            self.count_copy = Some(yes);
            crate::settings_merge::taken(path, "count_copy", answer);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::path::PathBuf;
    use std::sync::mpsc::{Receiver, channel};
    use std::sync::{Arc, Mutex};

    /// Where `read_now` reads from in a test of the whole app, which runs in a process of its own
    /// (`own_folder`), and the threads it started there; not set, it reads nothing (`BASE`).
    static HERE: OnceLock<(String, Mutex<Vec<JoinHandle<bool>>>)> = OnceLock::new();

    /// `read_now` reads from a made-up server that has the file, or (`answers` false) from an
    /// address where nobody answers: the requests it gets.
    pub(crate) fn from_here(answers: bool) -> Arc<Mutex<Vec<String>>> {
        let (base, seen) = if answers { server(good(), None) } else { (nobody(), Arc::default()) };
        assert!(HERE.set((base, Mutex::default())).is_ok(), "set once");
        seen
    }

    /// `read_now` in a test with `from_here`, on the day `TODAY`: false without it.
    pub(super) fn read_here(s: &Settings, path: &Path) -> bool {
        let Some((base, threads)) = HERE.get() else { return false };
        threads.lock().unwrap().extend(start(s, Some(base), || Some(Kind::AppImage), path, LONG, TODAY));
        true
    }

    /// The threads `read_now` started since the last call, each ended: whether it read.
    pub(crate) fn reads() -> Vec<bool> {
        let threads = std::mem::take(&mut *HERE.get().unwrap().1.lock().unwrap());
        threads.into_iter().map(ended).collect()
    }

    /// An address of this computer where nobody answers.
    fn nobody() -> String {
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}/", closed.local_addr().unwrap())
    }

    /// A folder of this test alone, empty.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-count-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Condition g: the six kinds, each from what its copy sees; anything else is not counted.
    #[test]
    fn the_kind_of_each_copy() {
        let (linux, windows) = (Seen::default(), Seen { windows: true, ..Seen::default() });
        let appimage = update::Kind::AppImage("/home/someone/EyeCanSee.AppImage".into());
        let installer = |all_users| update::Kind::Installer { all_users };
        // On Windows `detect` gives the Store's own kind: here `None`, as it is the package that tells.
        assert_eq!(kind_of(Seen { packaged: true, ..windows }, None), Some(Kind::Store));
        assert_eq!(kind_of(windows, Some(&installer(true))), Some(Kind::Installer));
        assert_eq!(kind_of(windows, Some(&installer(false))), Some(Kind::Installer));
        assert_eq!(kind_of(windows, Some(&update::Kind::Zip)), Some(Kind::Zip));
        // SCP1: installed by Scoop, which updates it, so `detect` gives `None`: still the zip.
        assert_eq!(kind_of(Seen { scoop: true, ..windows }, None), Some(Kind::Zip));
        assert_eq!(kind_of(Seen { appimage: true, ..linux }, Some(&appimage)), Some(Kind::AppImage));
        assert_eq!(kind_of(Seen { packaged: true, ..linux }, None), Some(Kind::Flatpak));
        assert_eq!(kind_of(Seen { rpm: true, ..linux }, None), Some(Kind::Fedora));
        // Started by a program in a Flatpak, whose variable it inherits: still what it is.
        assert_eq!(kind_of(Seen { rpm: true, packaged: true, ..linux }, None), Some(Kind::Fedora));
        assert_eq!(kind_of(Seen { appimage: true, packaged: true, ..linux }, None), Some(Kind::AppImage));
        // Not recognised, or built here.
        assert_eq!(kind_of(linux, None), None);
        assert_eq!(kind_of(windows, None), None);
        for seen in [Seen { rpm: true, ..linux }, Seen { packaged: true, ..linux }, Seen { appimage: true, ..linux }, windows] {
            assert_eq!(kind_of(Seen { target: true, ..seen }, Some(&update::Kind::Zip)), None);
        }
        // R18.1: a zip unpacked in a folder that happens to be named "target" is one of our packages; a build is not, nor
        // the test copy, which does not update itself (`test_copy`).
        let at = |exe: &str, updates| kind_of(Seen { target: crate::desktop_icon::dev_build(Path::new(exe)), ..windows }, updates);
        assert_eq!(at("D:/target/EyeCanSee/eyecansee.exe", Some(&update::Kind::Zip)), Some(Kind::Zip));
        assert_eq!(at("D:/target/EyeCanSee-prova/eyecansee.exe", None), None);
        for built in ["target/release", "target/debug", "target/debug/deps", "target/dist", "target/prova", "target/x86_64-pc-windows-msvc/release"] {
            assert_eq!(at(&format!("C:/dev/eyecansee/{built}/eyecansee.exe"), Some(&update::Kind::Zip)), None, "{built}");
        }
    }

    /// Condition e: the question and the box only in a recognised copy of our packages, and in the
    /// build of the guide's pictures, which looks for no kind.
    #[test]
    fn shown_only_in_our_packages() {
        assert!(shown(true, false, || true));
        assert!(!shown(true, false, || false), "not recognised");
        assert!(!shown(false, false, || panic!("no kind to look for")), "built from the sources, the test copy");
        assert!(shown(false, true, || panic!("no kind to look for")), "the pictures of the guide");
        // With the count alone it depends on where the tests are run from.
        if !cfg!(feature = "count") || cfg!(feature = "shots") || TRIAL {
            assert_eq!(offered(), cfg!(feature = "shots") || TRIAL);
        }
    }

    /// Neither asked nor read at first, also for who comes from 0.78.0 (the keys missing), and
    /// every answer is kept.
    #[test]
    fn not_asked_at_first_and_kept() {
        let old: Settings = serde_json::from_str(r#"{"check_updates": false, "welcome_seen": true}"#).unwrap();
        assert_eq!((old.count_copy, old.count_day), (None, None));
        assert_eq!((Settings::default().count_copy, Settings::default().count_day), (None, None));
        for answer in [None, Some(true), Some(false)] {
            let s = Settings { count_copy: answer, count_day: answer.map(|_| 20_000), ..Settings::default() };
            let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            assert_eq!(back, s);
        }
    }

    /// The answer of another window is taken, and not written again by this one: changed there
    /// after it was read here ("no" while the page is open, then "yes"), the last stays.
    #[test]
    fn the_answer_of_another_window() {
        let dir = scratch("answer");
        let path = dir.join("settings.json");
        save(&Settings::default(), &path, Settings::save_to);
        let mut here = Settings::load_from(&path);
        here.read_count_at(&path);
        assert_eq!(here.count_copy, None, "not asked in any window");
        let write = |answer: bool| {
            let mut file: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            file["count_copy"] = answer.into();
            std::fs::write(&path, file.to_string()).unwrap();
        };
        write(false);
        here.read_count_at(&path);
        assert_eq!(here.count_copy, Some(false), "asked in the other window");
        write(true);
        here.wrap_around = true;
        save(&here, &path, Settings::save_at_exit_to);
        let now: Settings = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!((now.count_copy, now.wrap_around), (Some(true), true));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// What a server of these tests answers: the bytes as they are, or nothing.
    #[derive(Clone)]
    struct Answer {
        bytes: Vec<u8>,
        /// The connection stays open after them.
        hold: bool,
    }

    const FILE: &[u8] = b"a made-up file\n";

    fn answer(status: &str, length: usize, body: &[u8]) -> Answer {
        let head = format!("HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Length: {length}\r\n\r\n");
        Answer { bytes: [head.as_bytes(), body].concat(), hold: false }
    }

    fn good() -> Answer {
        answer("200 OK", FILE.len(), FILE)
    }

    /// A made-up GitHub on this computer: every request gets `answer`, once `gate` (if any) says
    /// so or after `LONG`, and is kept as it came. The address ends with `/`, as the real one.
    fn server(answer: Answer, gate: Option<Receiver<()>>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let requests = seen.clone();
        std::thread::spawn(move || {
            let mut open = Vec::new();
            for s in listener.incoming() {
                let mut s = s.unwrap();
                s.set_read_timeout(Some(LONG)).unwrap();
                let mut asked = Vec::new();
                while !asked.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    if s.read(&mut byte).unwrap_or(0) == 0 {
                        break;
                    }
                    asked.push(byte[0]);
                }
                requests.lock().unwrap().push(String::from_utf8(asked).unwrap());
                if let Some(gate) = &gate {
                    let _ = gate.recv_timeout(LONG);
                }
                let _ = s.write_all(&answer.bytes);
                if answer.hold {
                    open.push(s);
                }
            }
        });
        (base, seen)
    }

    /// Until the server has been asked.
    fn wait_asked(seen: &Mutex<Vec<String>>) {
        let wait = crate::test_wait::Wait::new();
        while seen.lock().unwrap().is_empty() {
            wait.check(|| "the server was never asked".into());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// What the thread `t` gives. A thread stuck (a lock it waits for and holds itself, say) fails
    /// the test instead of stopping it.
    fn ended<T>(t: JoinHandle<T>) -> T {
        let wait = crate::test_wait::Wait::new();
        while !t.is_finished() {
            wait.check(|| "the thread's end".into());
            std::thread::sleep(Duration::from_millis(5));
        }
        t.join().unwrap()
    }

    /// The settings of a window saved, within seconds: a save waits for the one before it, and for
    /// the lock of the settings.
    fn save(s: &Settings, path: &Path, how: fn(&Settings, &Path)) {
        let (s, path) = (s.clone(), path.to_path_buf());
        ended(std::thread::spawn(move || how(&s, &path)));
    }

    pub(crate) const TODAY: u64 = 20_000;
    /// Long for a server on this computer, also with the machine busy.
    const LONG: Duration = Duration::from_secs(20);

    /// A settings.json with this answer and this day, and the settings a window reads from it.
    fn saved(dir: &Path, count_copy: Option<bool>, count_day: Option<u64>) -> (PathBuf, Settings) {
        let path = dir.join("settings.json");
        save(&Settings { count_copy, count_day, video_volume: 42, ..Settings::default() }, &path, Settings::save_to);
        let s = Settings::load_from(&path);
        (path, s)
    }

    fn on_disk(path: &Path) -> Settings {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// The start of a window on `TODAY`, until its thread (if any) has ended: whether it read.
    fn started(s: &Settings, path: &Path, base: Option<&str>) -> bool {
        start(s, base, || Some(Kind::AppImage), path, LONG, TODAY).is_some_and(ended)
    }

    /// Condition b: with the box off, or the question not answered yet, nothing is asked, whatever
    /// the day; turned off in another window after this one read the settings, neither; a copy of no
    /// known kind, or without the address, asks nothing even with the box on.
    #[test]
    fn nothing_is_asked_without_a_yes() {
        let dir = scratch("no");
        let (base, seen) = server(good(), None);
        for answer in [None, Some(false)] {
            for day in [None, Some(TODAY - 1), Some(TODAY)] {
                let (path, s) = saved(&dir, answer, day);
                assert!(start(&s, Some(&base), || panic!("no kind to look for"), &path, LONG, TODAY).is_none(), "{answer:?} {day:?}: not even a thread");
                assert!(!read_today(&path, &format!("{base}{}", Kind::AppImage.file()), LONG, TODAY), "{answer:?} {day:?}");
                assert_eq!(on_disk(&path).count_day, day);
            }
        }
        let (path, _) = saved(&dir, Some(false), None);
        let yes = Settings { count_copy: Some(true), ..Settings::default() };
        assert!(!started(&yes, &path, Some(&base)), "turned off in another window");
        let (path, yes) = saved(&dir, Some(true), None);
        assert!(start(&yes, Some(&base), || None, &path, LONG, TODAY).is_none(), "no known kind");
        assert!(start(&yes, None, || Some(Kind::Zip), &path, LONG, TODAY).is_none(), "no address");
        assert_eq!(seen.lock().unwrap().len(), 0);
        // The same server does answer who says yes: it was there all along.
        assert!(started(&yes, &path, Some(&base)));
        assert_eq!(seen.lock().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Condition c: no connection, an error of the server, a file cut short or too long, no answer
    /// in time: nothing is saved, so the next start tries again (the answers that are the read of
    /// the day: `the_read_of_the_day`). No message: `start` is given
    /// nothing to say one with.
    #[test]
    fn a_read_that_fails_saves_nothing() {
        let dir = scratch("fails");
        let held = |a: Answer| Answer { hold: true, ..a };
        let silent = held(Answer { bytes: Vec::new(), hold: true });
        let cases = [
            ("500", answer("500 Internal Server Error", 0, b""), LONG),
            ("204: not the file", answer("204 No Content", 0, b""), LONG),
            ("cut short", answer("200 OK", FILE.len() + 100, FILE), LONG),
            ("too long", answer("200 OK", 100_000, &vec![b'x'; 100_000]), LONG),
            ("not HTTP", Answer { bytes: b"made-up nonsense\r\n\r\n".to_vec(), hold: false }, LONG),
            ("no answer", silent, Duration::from_millis(300)),
            ("stopped half way", held(answer("200 OK", FILE.len() + 100, FILE)), Duration::from_millis(300)),
        ];
        let mut servers = vec![("nobody there", nobody(), LONG, None)];
        for (what, answer, limit) in cases {
            let (base, seen) = server(answer, None);
            servers.push((what, base, limit, Some(seen)));
        }
        for (what, base, limit, seen) in servers {
            let (path, s) = saved(&dir, Some(true), Some(TODAY - 1));
            let before = std::fs::read(&path).unwrap();
            let read = ended(start(&s, Some(&base), || Some(Kind::AppImage), &path, limit, TODAY).expect(what));
            assert!(!read, "{what}");
            assert_eq!(std::fs::read(&path).unwrap(), before, "{what}: the settings as they were");
            assert_eq!(seen.map(|s| s.lock().unwrap().len()), (what != "nobody there").then_some(1), "{what}");
        }
        // The next start, with the server well again.
        let (base, _) = server(good(), None);
        let (path, s) = saved(&dir, Some(true), Some(TODAY - 1));
        assert!(started(&s, &path, Some(&base)));
        assert_eq!(on_disk(&path).count_day, Some(TODAY));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An answer that comes back the same at every start (`status`) is the read of the day: the
    /// day is saved, and nothing else; the other starts of that day, in any window, ask nothing,
    /// and the next day asks again.
    fn the_read_of_the_day(status: &str) {
        let dir = scratch(&format!("day-{}", &status[..3]));
        let (base, seen) = server(answer(status, FILE.len(), FILE), None);
        let (path, s) = saved(&dir, Some(true), Some(TODAY - 1));
        let mut before: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(!started(&s, &path, Some(&base)), "{status}: not read");
        assert_eq!(seen.lock().unwrap().len(), 1, "{status}");
        // The file of this version: a copy whose version has no files there yet gets a 404.
        let asked = seen.lock().unwrap()[0].to_lowercase();
        assert!(asked.starts_with(&format!("get /{VERSION}-appimage.txt http/1.1\r\n")), "{status}: {asked}");
        let after: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        before["count_day"] = TODAY.into();
        assert_eq!(after, before, "{status}: the day saved, and nothing else");
        // The same day: a window that read the settings before, and a later start.
        assert!(!started(&s, &path, Some(&base)), "{status}");
        assert!(!started(&Settings::load_from(&path), &path, Some(&base)), "{status}");
        assert_eq!(seen.lock().unwrap().len(), 1, "{status}: one request on the day");
        // The next day asks again.
        assert!(!ended(start(&s, Some(&base), || Some(Kind::AppImage), &path, LONG, TODAY + 1).unwrap()), "{status}");
        assert_eq!((seen.lock().unwrap().len(), on_disk(&path).count_day), (2, Some(TODAY + 1)), "{status}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The release of the version, or its file, missing: also a version whose release is not made
    /// yet.
    #[test]
    fn a_missing_file_is_the_read_of_the_day() {
        the_read_of_the_day("404 Not Found");
    }

    #[test]
    fn a_forbidden_file_is_the_read_of_the_day() {
        the_read_of_the_day("403 Forbidden");
    }

    #[test]
    fn a_file_gone_is_the_read_of_the_day() {
        the_read_of_the_day("410 Gone");
    }

    /// Asking again at the next start would only add to the requests.
    #[test]
    fn too_many_requests_is_the_read_of_the_day() {
        the_read_of_the_day("429 Too Many Requests");
    }

    /// Condition c: the start goes on while the server thinks about it, and the settings can be
    /// saved meanwhile (the lock of the count is its own), within seconds; so is the day, after.
    #[test]
    fn the_start_does_not_wait() {
        let dir = scratch("slow");
        let (open, gate) = channel();
        let (base, seen) = server(good(), Some(gate));
        let (path, mut s) = saved(&dir, Some(true), None);
        let reading = start(&s, Some(&base), || Some(Kind::AppImage), &path, LONG, TODAY).unwrap();
        wait_asked(&seen);
        assert!(!reading.is_finished(), "asked and not answered, and here the start goes on");
        s.wrap_around = true;
        save(&s, &path, Settings::save_to);
        assert_eq!((on_disk(&path).wrap_around, on_disk(&path).count_day), (true, None));
        open.send(()).unwrap();
        assert!(ended(reading), "read, and the day saved");
        // This window, which never knew of the day, leaves it there when it closes.
        s.video_volume = 7;
        save(&s, &path, Settings::save_at_exit_to);
        let now = on_disk(&path);
        assert_eq!((now.wrap_around, now.video_volume, now.count_day, now.count_copy), (true, 7, Some(TODAY), Some(true)));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Condition d: two windows opened together, and two starts on the same day, read once; the
    /// next day reads again, and so does a clock set back (it would otherwise never read again).
    #[test]
    fn once_a_day_for_all_the_windows() {
        let dir = scratch("once");
        let (open, gate) = channel();
        let (base, seen) = server(good(), Some(gate));
        let (path, s) = saved(&dir, Some(true), None);
        let first = start(&s, Some(&base), || Some(Kind::AppImage), &path, LONG, TODAY).unwrap();
        wait_asked(&seen);
        // The other window, while the first is still reading: it does not wait for it.
        assert!(!started(&s, &path, Some(&base)), "another window is reading");
        assert!(!first.is_finished());
        open.send(()).unwrap();
        assert!(ended(first));
        // A window that read the settings before the first one had finished, and a later start.
        assert!(!started(&s, &path, Some(&base)), "the day as it is on the disk now");
        assert!(!started(&Settings::load_from(&path), &path, Some(&base)), "the same day");
        assert_eq!(seen.lock().unwrap().len(), 1);
        for (n, day) in [(2, TODAY + 1), (3, TODAY - 5)] {
            open.send(()).unwrap();
            assert!(ended(start(&s, Some(&base), || Some(Kind::AppImage), &path, LONG, day).unwrap()), "day {day}");
            assert_eq!((seen.lock().unwrap().len(), on_disk(&path).count_day), (n, Some(day)));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Condition f: a read changes the day and nothing else in the settings, and leaves no file
    /// but the empty ones that keep the windows apart.
    #[test]
    fn only_the_day_is_kept() {
        let dir = scratch("kept");
        let (base, _) = server(good(), None);
        let (path, s) = saved(&dir, Some(true), Some(TODAY - 1));
        let mut before: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(started(&s, &path, Some(&base)));
        let after: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        before["count_day"] = TODAY.into();
        assert_eq!(after, before);
        for file in std::fs::read_dir(&dir).unwrap().flatten() {
            let empty_lock = file.path().extension().is_some_and(|e| e == "lock") && file.metadata().unwrap().len() == 0;
            assert!(file.path() == path || empty_lock, "{file:?}");
        }
        // The keys about the count: these two.
        let keys: Vec<_> = after.as_object().unwrap().keys().filter(|k| k.contains("count")).collect();
        assert_eq!(keys, ["count_copy", "count_day"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Condition h: the request, whole: the file of the kind, and what every request of EyeCanSee
    /// carries. Two copies with different settings send the same bytes.
    #[test]
    fn the_request_tells_no_copy_from_another() {
        let dir = scratch("request");
        let (base, seen) = server(good(), None);
        let host = base.trim_start_matches("http://").trim_end_matches('/');
        for (kind, file) in FILES {
            let (path, s) = saved(&dir, Some(true), None);
            assert!(ended(start(&s, Some(&base), || Some(kind), &path, LONG, TODAY).unwrap()));
            let other = Settings { language: Some("it".into()), last_location: Some("/made-up/folder".into()), count_day: Some(3), ..s };
            save(&other, &path, Settings::save_to);
            assert!(ended(start(&other, Some(&base), || Some(kind), &path, LONG, TODAY + 1).unwrap()));
            let asked = std::mem::take(&mut *seen.lock().unwrap());
            assert_eq!(asked.len(), 2);
            assert_eq!(asked[0], asked[1], "{kind:?}");
            let mut lines: Vec<_> = asked[0].trim_end().split("\r\n").map(str::to_lowercase).collect();
            assert_eq!(lines.remove(0), format!("get /{VERSION}-{file} http/1.1").to_lowercase());
            lines.sort();
            assert_eq!(lines, ["accept: */*".to_owned(), format!("host: {host}"), concat!("user-agent: eyecansee/", env!("CARGO_PKG_VERSION")).to_owned()]);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The version of this program: the files are called after it, so the next one changes no test.
    const VERSION: &str = env!("CARGO_PKG_VERSION");

    /// The kinds of copy and their names, which in the release follow the version.
    const FILES: [(Kind, &str); 6] = [
        (Kind::Store, "microsoft-store.txt"),
        (Kind::Installer, "installer.txt"),
        (Kind::Zip, "zip.txt"),
        (Kind::AppImage, "appimage.txt"),
        (Kind::Flatpak, "flatpak.txt"),
        (Kind::Fedora, "fedora.txt"),
    ];

    /// Condition e: the address only in the packages. None in a copy built from the sources, in the
    /// test copy, in the tests and in the build of the guide's pictures; on this computer in the
    /// special copy Piero tries. And the files as they are called in the release.
    #[test]
    fn the_address_only_in_the_packages() {
        let github = format!("https://github.com/IoSonoPiero/eyecansee/releases/download/usage-count-{VERSION}/");
        let github = github.as_str();
        // count, test-copy, shots, the tests.
        assert_eq!(base(true, false, false, false), Some(github), "our packages");
        assert_eq!(base(true, true, false, false), Some("http://127.0.0.1:48079/"), "the special copy");
        for bits in 0..16u8 {
            let [count, test_copy, shots, tests] = [1, 2, 4, 8].map(|b| bits & b != 0);
            if !count || shots || tests {
                assert_eq!(base(count, test_copy, shots, tests), None, "count {count}, test-copy {test_copy}, shots {shots}, tests {tests}");
            }
        }
        assert_eq!(BASE, None, "these tests");
        for (kind, file) in FILES {
            assert_eq!(kind.file(), format!("{VERSION}-{file}"));
        }
    }

    /// One release for each version from 0.80.0 (Piero, 20/12): `usage-count-<version>`, never the
    /// release `usage-count`, which stays the 0.79.0's.
    #[test]
    fn a_release_for_each_version() {
        let address = base(true, false, false, false).unwrap();
        let release = address.strip_prefix("https://github.com/IoSonoPiero/eyecansee/releases/download/").and_then(|r| r.strip_suffix('/'));
        assert_eq!(release, Some(format!("usage-count-{VERSION}").as_str()), "{address}");
        assert!(!address.ends_with("/usage-count/"), "{address}");
    }

    /// One file for each version and kind of copy: its name is the version of the program, a `-`
    /// and the kind, nothing else (no folder), and no two kinds share one.
    #[test]
    fn the_file_carries_the_version() {
        assert!(!VERSION.is_empty() && VERSION.split('.').count() == 3, "{VERSION}");
        let names: Vec<_> = FILES.map(|(kind, _)| kind.file()).into();
        for (name, (_, file)) in names.iter().zip(FILES) {
            let kind = name.strip_prefix(VERSION).and_then(|rest| rest.strip_prefix('-'));
            assert_eq!(kind, Some(file), "{name}");
            assert!(!name.contains('/') && name.ends_with(".txt"), "{name}");
        }
        let mut apart = names.clone();
        apart.sort();
        apart.dedup();
        assert_eq!(apart.len(), names.len(), "{names:?}");
    }

    /// Condition e: only the builds of the four kinds of package turn the count on. A build from
    /// the sources (the defaults, the instructions), the test copy and the pictures do not.
    #[test]
    fn only_the_packages_count() {
        // The features each command of `text` beginning with `command` names.
        let features = |text: &str, command: &str| -> Vec<Vec<String>> {
            let lines = text.lines().map(str::trim).filter(|l| !l.starts_with('#') && l.contains(command));
            lines.map(|l| l.split("--features ").skip(1).flat_map(|f| f.split([' ', ')']).next().unwrap().split(',')).map(str::to_owned).collect()).collect()
        };
        let counts = |f: &Vec<String>| f.iter().any(|f| f == "count");
        let appimage = include_str!("../tools/build-appimage.sh");
        let packages = [
            ("Windows", include_str!("../.github/workflows/release.yml"), "cargo build"),
            ("Flatpak", include_str!("../flatpak/io.github.IoSonoPiero.EyeCanSee.yml"), "cargo build"),
            ("Fedora", include_str!("../eyecansee.spec"), "cargo build"),
            // Its build takes the features from this line.
            ("AppImage", appimage, "FEATURES=("),
        ];
        for (what, text, command) in packages {
            let builds = features(text, command);
            assert!(!builds.is_empty() && builds.iter().all(counts), "{what}: {builds:?}");
        }
        assert!(appimage.lines().any(|l| l.trim().starts_with("cargo build") && l.contains("\"${FEATURES[@]}\"")), "AppImage: the build takes FEATURES");
        let others = [
            ("the instructions", include_str!("../docs/build.md"), "cargo "),
            ("the pictures", include_str!("../tools/shots.sh"), "cargo "),
            ("the test copy, Linux", include_str!("../tools/test-copy/install-linux.sh"), "cargo "),
            ("the test copy, Windows", include_str!("../tools/test-copy/pack-windows.ps1"), "cargo "),
        ];
        for (what, text, command) in others {
            let builds = features(text, command);
            assert!(!builds.is_empty() && !builds.iter().any(counts), "{what}: {builds:?}");
        }
        let defaults = include_str!("../Cargo.toml").lines().find(|l| l.starts_with("default = ")).unwrap();
        assert!(!defaults.contains("count"), "{defaults}");
    }
}
