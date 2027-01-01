//! Tests of the languages' files: made-up ones, a few bytes each, served on 127.0.0.1, in lists
//! signed with a throwaway key.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use super::list::{FIRST_WORD, NAME};
use super::names::{alphabets, filtered, languages, name, name_anywhere};
use super::*;
use crate::i18n::I18n;

// Throwaway keys, made for these tests (their private halves are gone): `minisign -G -E -W`, and the
// signatures with `minisign -S -s <key> -m <list> -t "file:ocr-languages.txt version:<yyyymmdd>"`. The
// lists are those of `signed_list`: SIGNED_1 is of `day_1`, the others but NEXT_FORMAT of `day_2`.
const KEYS: &[&str] = &["RWQhR40ovBmpbMrzASO2CxvfccsAvj2mmYEYbbJfd/7scpAznymbXhQ2"];
pub(crate) const SIGNED_1: &str = "untrusted comment: signature from minisign secret key
RUQhR40ovBmpbA/1+HvF2PN9xIPiSBe4f7eMo/pHldEQUKeTuwWZMggMOUf4iF8Db/d8WOlaY8f++Qn+GnGrpoUURGBrndSpnQU=
trusted comment: file:ocr-languages.txt version:20270101
TzmaNZuIl+1NzSKQ4q8lDi1JqTDU/nSKdor7J+XaplM/ZiQo6aO8PMyAVRsv0EJmHtKxuiL/1IkzVHM+3PAoCA==
";
pub(crate) const SIGNED_2: &str = "untrusted comment: signature from minisign secret key
RUQhR40ovBmpbCdLg8LbXF1R6APJfnxffzip6aNjhyKuq0+ts4y+4FdaLExUJQnOXTsNOtdCeEWXQdMXo2v7SpfBCHb43WtEUwA=
trusted comment: file:ocr-languages.txt version:20270102
YT/0GJqXcEmkieoiodRcebBrLLeuWkQyto7KMhrU4Zhg8Mf3nzpmmkBCOHp5dPf0px29YnisSuMqXlc/89loBg==
";
const OTHER_KEY: &str = "untrusted comment: signature from minisign secret key
RUQcbcHG40Uxf1WT1ubqMCQGFSaNUHxtiNLDyi6oH/U+IVafcv8N5SEQt6FTer8liSI++DU0GvMgtcdTlm/WOmIKYIu08fuLpAc=
trusted comment: file:ocr-languages.txt version:20270102
/bzRI8XhJq929sBDWFENtG5MG+KGqx4/8dfG3rDJWIEFagiCQOhFgeEWwmqa4uAgCkDVCr8Oc1C7lpNKNLrsCQ==
";
const OTHER_FILE: &str = "untrusted comment: signature from minisign secret key
RUQhR40ovBmpbCdLg8LbXF1R6APJfnxffzip6aNjhyKuq0+ts4y+4FdaLExUJQnOXTsNOtdCeEWXQdMXo2v7SpfBCHb43WtEUwA=
trusted comment: file:EyeCanSee-9.9.9-x86_64.AppImage version:20270102
ppgZPOedg20iOvi/3zFUSs0QOMBohSx6Bfb/ljOnTD5Amp4IJ1rTPaAn9sK6sBnLBULhwD4mIPBMQ1LrjKRQBQ==
";
const OTHER_DAY: &str = "untrusted comment: signature from minisign secret key
RUQhR40ovBmpbCdLg8LbXF1R6APJfnxffzip6aNjhyKuq0+ts4y+4FdaLExUJQnOXTsNOtdCeEWXQdMXo2v7SpfBCHb43WtEUwA=
trusted comment: file:ocr-languages.txt version:20270103
OracJOqxHAGtxfdN22ZEhdoLZW+j9q+FeZFiGPe1I9eTBsk+kX/A/lfbjdPNyh0KtkyydRskDLagSVLPAVNiDQ==
";
const NEXT_FORMAT: &str = "untrusted comment: signature from minisign secret key
RUQhR40ovBmpbDs5Pku+bB/amNl5XWuYikGNQfX7Ax/e7X7sI/HgYmEQczvD6wBZAN2PmVmiAD4MMPeC4RZiA7dDjrn2oWAalQM=
trusted comment: file:ocr-languages.txt version:20270103
/65SGBeitOB2DRimRtRLnxSWIjySZ4Bf8BBLpF64wWV2xT1Jf/CairIEvFX4TSgNQrZKQlXmG/kq4thHM1UsAA==
";

/// A made-up file, its `n`th version.
fn body(file: &str, n: u8) -> Vec<u8> {
    format!("made-up {file} {n}\n").into_bytes()
}

fn line(file: &str, n: u8, links: &str) -> String {
    let body = body(file, n);
    let sha: String = ring::digest::digest(&ring::digest::SHA256, &body).as_ref().iter().map(|b| format!("{b:02x}")).collect();
    format!("{sha} {} {file}.traineddata {links}\n", body.len())
}

/// A list of five files; `eng` (best) and `ita` (fast) in their version `n`. `ben` and `mal` load `eng`.
fn signed_list(date: u32, n: u8) -> String {
    format!("{FIRST_WORD}1 {date}\n") + &line("eng.best", n, "-") + &line("ben.best", 1, "eng") + &line("mal.best", 1, "eng") + &line("ita.fast", n, "-") + &line("script-Latin.fast", 1, "-")
}

pub(crate) fn day_1() -> String {
    signed_list(20270101, 1)
}

pub(crate) fn day_2() -> String {
    signed_list(20270102, 2)
}

/// A file served, and how many of its bytes are sent before the connection is closed.
type Served = (Vec<u8>, usize);

/// The release, on 127.0.0.1: the files by their names, and the names asked so far.
#[derive(Clone, Default)]
pub(crate) struct Release {
    files: Arc<Mutex<HashMap<String, Served>>>,
    pub(crate) asked: Arc<Mutex<Vec<String>>>,
    /// The files that stop after three bytes, the connection open.
    silent: Arc<Mutex<Vec<String>>>,
}

impl Release {
    fn put(&self, name: &str, bytes: impl Into<Vec<u8>>) {
        self.files.lock().unwrap().insert(name.to_string(), (bytes.into(), usize::MAX));
    }

    /// The list `text` and its signature, and the files of its version `n`.
    pub(crate) fn publish(&self, text: &str, minisig: &str, n: u8) {
        self.put(NAME, text);
        self.put(&format!("{NAME}.minisig"), minisig);
        for (file, n) in [("eng.best", n), ("ben.best", 1), ("mal.best", 1), ("ita.fast", n), ("script-Latin.fast", 1)] {
            self.put(&format!("{file}.traineddata"), body(file, n));
        }
    }

    /// From now on `names` stop half way, the connection open.
    pub(crate) fn silence(&self, names: &[&str]) {
        *self.silent.lock().unwrap() = names.iter().map(|n| n.to_string()).collect();
    }

    /// The files of languages asked since last time, without the list.
    fn asked(&self) -> Vec<String> {
        let mut asked = std::mem::take(&mut *self.asked.lock().unwrap());
        asked.retain(|n| !n.starts_with(NAME));
        asked
    }

    /// Its address, served until the tests end.
    fn serve(&self) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let release = self.clone();
        // One thread each: a silent one does not hold back the others.
        std::thread::spawn(move || {
            listener.incoming().flatten().for_each(|s| {
                let release = release.clone();
                std::thread::spawn(move || release.answer(s));
            })
        });
        address
    }

    fn answer(&self, mut s: std::net::TcpStream) {
        let mut request = [0; 4096];
        let n = s.read(&mut request).unwrap_or(0);
        let request = String::from_utf8_lossy(&request[..n]).into_owned();
        let name = request.split(' ').nth(1).unwrap_or_default().trim_start_matches('/').to_string();
        let mut found = self.files.lock().unwrap().get(&name).cloned();
        let silent = self.silent.lock().unwrap().contains(&name);
        if let (Some(f), true) = (&mut found, silent) {
            f.1 = 3;
        }
        self.asked.lock().unwrap().push(name);
        let (code, (body, sent)) = found.map_or(("404 Not Found", Default::default()), |f| ("200 OK", f));
        let head = format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        // The client may close first, at an error found early.
        let _ = s.write_all(head.as_bytes()).and_then(|()| s.write_all(&body[..sent.min(body.len())]));
        if silent {
            // Until the other end closes.
            let _ = s.read(&mut [0]);
        }
    }
}

impl Languages {
    /// With the list of the first day in the program.
    pub(crate) fn including_day_1(mut self) -> Languages {
        self.included = day_1().leak();
        self
    }

    /// Without the release: nobody answers.
    pub(crate) fn without_network(mut self) -> Languages {
        self.release = RELEASE.into();
        self
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }
}

/// A folder of its own for the test `name`, and a release with the list of the first day.
pub(crate) fn made_up(name: &str) -> (Languages, Release) {
    let dir = std::env::temp_dir().join(format!("eyecansee-ocr-langs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let release = Release::default();
    release.publish(&day_1(), SIGNED_1, 1);
    let agent = crate::update::agent_with(crate::test_wait::limit(60));
    (Languages { dir, release: release.serve(), keys: KEYS, agent, included: "" }, release)
}

fn install(l: &Languages, quality: Quality, code: &str) -> Result<u64, String> {
    let on = Download::default();
    l.install(quality, code, &on).map(|()| on.done.load(Ordering::Relaxed))
}

/// What is under the folder, sorted, with `/`; not the locks nor the list, which stay.
fn files(l: &Languages) -> Vec<String> {
    let (mut found, mut folders) = (Vec::new(), vec![l.dir.clone()]);
    while let Some(f) = folders.pop() {
        for p in std::fs::read_dir(f).into_iter().flatten().map(|e| e.unwrap().path()) {
            if p.is_dir() && !p.file_name().unwrap().to_string_lossy().starts_with(".part-") {
                folders.push(p);
            } else {
                found.push(p.strip_prefix(&l.dir).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found.retain(|f| !f.starts_with(".lock-") && f != "tessdata/list.txt");
    found.sort();
    found
}

/// The words the user reads for an error.
fn said_it(e: &str) -> String {
    crate::update::error_detail(&I18n::new("it"), e)
}

const TRY_LATER: &str = "riprova più tardi.";
const DAMAGED: &str = "il file è arrivato rovinato.";

/// A list is taken only with its own signature, by one of the keys: not with another key's, nor with
/// one that is good but for another file or another day, nor changed by a letter.
#[test]
fn the_list_only_with_its_own_signature() {
    let open = |text: &str, minisig: &str| List::open(text.as_bytes(), minisig, KEYS).map(|l| l.date).map_err(|e| said_it(&e));
    assert_eq!(open(&day_1(), SIGNED_1), Ok(20270101));
    assert_eq!(open(&day_2(), SIGNED_2), Ok(20270102));
    let (not_good, not_ours) = ("la firma di ocr-languages.txt non è valida", "ocr-languages.txt non è firmato con una chiave di EyeCanSee");
    let other = "la firma di ocr-languages.txt è di un altro file o di un'altra versione";
    for (text, minisig, why) in [
        (day_2(), SIGNED_1, not_good),
        (day_1().replace("eng\n", "-\n"), SIGNED_1, not_good),
        (day_1(), "", not_good),
        (day_2(), OTHER_KEY, not_ours),
        (day_2(), OTHER_FILE, other),
        (day_2(), OTHER_DAY, other),
        // Signed by us, in a format this version does not know.
        (format!("{FIRST_WORD}2 20270103\n"), NEXT_FORMAT, TRY_LATER),
    ] {
        assert_eq!(open(&text, minisig), Err(why.to_string()), "{text}{minisig}");
    }
    // The key of the program is not the one of the tests.
    assert!(List::open(day_1().as_bytes(), SIGNED_1, crate::update::PUBLIC_KEYS).is_err());
}

/// The names of a list become files: none that leaves the folder, nor one Windows keeps for itself;
/// one line not as it should be, and the whole list is refused.
#[test]
fn a_list_with_hostile_lines_refused() {
    let first = format!("{FIRST_WORD}1 20270101\n");
    let sha = "0".repeat(64);
    let good = |name: &str| List::parse(&format!("{first}{sha} 5 {name} -\n")).is_ok();
    for name in ["ita", "ita_old", "script-Latin", "script-Canadian_Aboriginal"] {
        assert!(good(&format!("{name}.fast.traineddata")), "{name}");
    }
    let long = "a".repeat(49);
    for name in ["", ".", "..", "../ita", "a/b", "a\\b", "C:ita", "/ita", "ita.x", "-l", "_ita", "script-", "script-../x", "script--x", "nul", "COM1", "script-aux", "perché", "a\0b", &long] {
        assert!(!good(&format!("{name}.fast.traineddata")), "{name:?}");
    }
    for name in ["ita", "ita.traineddata", "ita.fast", "ita.fast.traineddata.exe", "ita.other.traineddata"] {
        assert!(!good(name), "{name:?}");
    }
    let ita = format!("{sha} 5 ita.fast.traineddata -\n");
    assert!(List::parse(&format!("{first}{ita}")).is_ok());
    for (text, what) in [
        (String::new(), "empty"),
        (first.clone(), "no files"),
        (format!("{FIRST_WORD}1 2027011\n{ita}"), "not a day"),
        (format!("{FIRST_WORD}1 20271301\n{ita}"), "no such month"),
        (format!("{FIRST_WORD}1 +2027011\n{ita}"), "a sign"),
        (format!("{first}{ita}\n"), "an empty line"),
        (format!("{first}{ita}{ita}"), "a name twice"),
        (format!("{first}{ita}{}", ita.replace("ita", "ITA")), "the same name on Windows"),
        (format!("{first}{}", ita.replace(" 5 ", " 0 ")), "no bytes"),
        (format!("{first}{}", ita.replace(" 5 ", " 99999999999 ")), "too large"),
        (format!("{first}{}", ita.replace(" 5 ", " -5 ")), "less than nothing"),
        (format!("{first}{}", ita.replacen('0', "G", 1)), "not a SHA-256"),
        (format!("{first}{}", ita.replacen('0', "", 1)), "a short SHA-256"),
        (format!("{first}{}", ita.replace(" -\n", "\n")), "three parts"),
        (format!("{first}{}", ita.replace(" -\n", " - -\n")), "five parts"),
        (format!("{first}{}", ita.replace(" -\n", " ../eng\n")), "a link outside"),
        (format!("{first}{}", ita.replace(" -\n", " eng\n")), "a link not in the list"),
        (format!("{first}{}", ita.repeat(2001)), "too many"),
    ] {
        assert!(List::parse(&text).is_err(), "{what}");
    }
}

/// A list older than the last one accepted is refused, and the last one stays: it would bring back
/// the files replaced since. The one kept is checked again when it is read.
#[test]
fn an_older_list_refused() {
    let (l, release) = made_up("older-list");
    assert_eq!(l.saved(), None);
    assert_eq!(l.refresh(&Download::default()).unwrap().date, 20270101);
    release.publish(&day_2(), SIGNED_2, 2);
    assert_eq!(l.refresh(&Download::default()).unwrap().date, 20270102);
    // The same again is good.
    assert_eq!(l.refresh(&Download::default()).unwrap().date, 20270102);
    release.publish(&day_1(), SIGNED_1, 1);
    assert_eq!(l.refresh(&Download::default()).map(|l| l.date).map_err(|e| said_it(&e)), Err(TRY_LATER.into()));
    assert_eq!(l.saved().unwrap().date, 20270102);
    assert!(install(&l, Quality::Fast, "ita").is_err(), "installed from an older list");
    release.publish(&day_2(), OTHER_KEY, 2);
    assert!(l.refresh(&Download::default()).is_err());
    assert_eq!(l.saved().unwrap().date, 20270102);
    // One too long is not read whole.
    release.publish(&day_2(), &"x".repeat(5000), 2);
    assert_eq!(l.refresh(&Download::default()).map(|l| l.date).map_err(|e| said_it(&e)), Err(DAMAGED.into()));
    let kept = std::fs::read_to_string(l.saved_file()).unwrap();
    std::fs::write(l.saved_file(), kept.replace("eng\n", "-\n")).unwrap();
    assert_eq!(l.saved(), None, "a list changed on the disk");
    assert_eq!(files(&l), [""; 0]);
    let _ = std::fs::remove_dir_all(&l.dir);
}

/// A language goes where Tesseract looks for it, an alphabet too; one replaced in the release is said
/// older, and downloaded again; removed, nothing of it is left.
#[test]
fn a_language_downloaded_updated_removed() {
    let (l, release) = made_up("one");
    let list = l.refresh(&Download::default()).unwrap();
    assert_eq!(l.state(Some(&list), Quality::Fast, "ita"), State::Missing);
    let size = body("ita.fast", 1).len() as u64;
    assert_eq!(l.to_download(&list, Quality::Fast, "ita"), size);
    assert_eq!(install(&l, Quality::Fast, "ita"), Ok(size));
    install(&l, Quality::Fast, "script-Latin").unwrap();
    assert_eq!(files(&l), ["tessdata/fast/ita.traineddata", "tessdata/fast/ita.txt", "tessdata/fast/script/Latin.traineddata", "tessdata/fast/script/Latin.txt"]);
    assert_eq!(std::fs::read(l.folder(Quality::Fast).join("ita.traineddata")).unwrap(), body("ita.fast", 1));
    assert_eq!((tesseract_name("ita"), tesseract_name("script-Latin")), ("ita".into(), "script/Latin".into()));
    assert_eq!(l.state(Some(&list), Quality::Fast, "ita"), State::Ready);
    assert_eq!(l.state(Some(&list), Quality::Best, "ita"), State::Missing);
    // There already: nothing more is asked but the list.
    release.asked();
    assert_eq!((install(&l, Quality::Fast, "ita"), release.asked()), (Ok(0), vec![]));

    release.publish(&day_2(), SIGNED_2, 2);
    let list = l.refresh(&Download::default()).unwrap();
    assert_eq!((l.state(Some(&list), Quality::Fast, "ita"), l.state(None, Quality::Fast, "ita")), (State::Older, State::Ready));
    assert_eq!(l.state(Some(&list), Quality::Fast, "script-Latin"), State::Ready);
    install(&l, Quality::Fast, "ita").unwrap();
    assert_eq!(std::fs::read(l.folder(Quality::Fast).join("ita.traineddata")).unwrap(), body("ita.fast", 2));
    assert_eq!(l.state(Some(&list), Quality::Fast, "ita"), State::Ready);
    // A file whose line is lost is there, and said older.
    std::fs::remove_file(l.folder(Quality::Fast).join("ita.txt")).unwrap();
    assert_eq!(l.state(Some(&list), Quality::Fast, "ita"), State::Older);

    for code in ["ita", "script-Latin", "script-Latin"] {
        assert_eq!(l.remove(Quality::Fast, code), Ok(Removal::Done), "{code}");
    }
    assert_eq!(files(&l), [""; 0]);
    assert!(install(&l, Quality::Fast, "xyz").is_err(), "not in the list");
    let _ = std::fs::remove_dir_all(&l.dir);
}

/// A language that loads another brings it along, before itself; the other stays as long as one that
/// loads it is there.
#[test]
fn a_language_with_the_one_it_loads() {
    let (l, release) = made_up("links");
    let list = l.refresh(&Download::default()).unwrap();
    let size = |f: &str| body(f, 1).len() as u64;
    assert_eq!(l.to_download(&list, Quality::Best, "ben"), size("eng.best") + size("ben.best"));
    release.asked();
    install(&l, Quality::Best, "ben").unwrap();
    assert_eq!(release.asked(), ["eng.best.traineddata", "ben.best.traineddata"]);
    assert_eq!(l.to_download(&list, Quality::Best, "mal"), size("mal.best"));
    install(&l, Quality::Best, "mal").unwrap();
    assert_eq!(release.asked(), ["mal.best.traineddata"]);
    assert_eq!(l.needed_by(Quality::Best, "eng"), ["ben", "mal"]);
    assert_eq!(l.needed_by(Quality::Fast, "eng"), [""; 0]);
    assert_eq!(l.remove(Quality::Best, "eng"), Ok(Removal::Needed(vec!["ben".into(), "mal".into()])));
    assert_eq!(l.state(Some(&list), Quality::Best, "eng"), State::Ready);
    assert_eq!(l.remove(Quality::Best, "ben"), Ok(Removal::Done));
    assert_eq!(l.remove(Quality::Best, "eng"), Ok(Removal::Needed(vec!["mal".into()])));
    // The other one gone by hand: what loads it is no longer whole, and a download mends it.
    std::fs::remove_file(l.folder(Quality::Best).join("eng.traineddata")).unwrap();
    assert_eq!(l.state(Some(&list), Quality::Best, "mal"), State::Older);
    install(&l, Quality::Best, "mal").unwrap();
    assert_eq!(release.asked(), ["eng.best.traineddata"]);
    assert_eq!(l.state(Some(&list), Quality::Best, "mal"), State::Ready);
    for code in ["mal", "eng"] {
        assert_eq!(l.remove(Quality::Best, code), Ok(Removal::Done));
    }
    assert_eq!(files(&l), [""; 0]);
    let _ = std::fs::remove_dir_all(&l.dir);

    // Two that load each other, and one that loads a third through another: each once.
    let text = format!("{FIRST_WORD}1 20270101\n") + &line("aa.best", 1, "bb") + &line("bb.best", 1, "aa,cc") + &line("cc.best", 1, "-");
    let list = List::parse(&text).unwrap();
    assert_eq!(list.with_links(Quality::Best, "aa").iter().map(|e| e.code.as_str()).collect::<Vec<_>>(), ["cc", "bb", "aa"]);
}

/// A file that is not the one of the list, shorter, longer, or other bytes as many, and a download cut
/// half way: an error, nothing in place, and what was there before stays as it was. Of a language that
/// loads another, neither goes in place alone.
#[test]
fn a_download_not_whole_leaves_nothing() {
    let (l, release) = made_up("not-whole");
    let (file, good) = ("ben.best.traineddata", body("ben.best", 1));
    let mut other = good.clone();
    other[0] ^= 1;
    for (bytes, why) in [(good[1..].to_vec(), DAMAGED), ([&good[..], b"x"].concat(), DAMAGED), (other, DAMAGED)] {
        release.put(file, bytes);
        assert_eq!(install(&l, Quality::Best, "ben").map_err(|e| said_it(&e)), Err(why.into()));
        assert_eq!(files(&l), [""; 0]);
    }
    release.files.lock().unwrap().insert(file.into(), (good.clone(), good.len() / 2));
    assert!(install(&l, Quality::Best, "ben").is_err());
    assert_eq!(files(&l), [""; 0]);
    release.files.lock().unwrap().remove(file);
    assert_eq!(install(&l, Quality::Best, "ben").map_err(|e| said_it(&e)), Err(TRY_LATER.into()));
    assert_eq!(files(&l), [""; 0]);

    install(&l, Quality::Fast, "ita").unwrap();
    release.publish(&day_2(), SIGNED_2, 2);
    release.put("ita.fast.traineddata", body("ita.fast", 1));
    assert!(install(&l, Quality::Fast, "ita").is_err());
    assert_eq!(std::fs::read(l.folder(Quality::Fast).join("ita.traineddata")).unwrap(), body("ita.fast", 1));
    assert_eq!(l.state(l.saved().as_ref(), Quality::Fast, "ita"), State::Older);

    // The program closed half way: what it left is not a language, and is out of the way of the next.
    let aside = component::staging(&l.dir, KIND);
    std::fs::create_dir_all(&aside).unwrap();
    std::fs::write(aside.join(file), &good[..3]).unwrap();
    assert_eq!(l.state(None, Quality::Best, "ben"), State::Missing);
    release.publish(&day_2(), SIGNED_2, 2);
    install(&l, Quality::Best, "ben").unwrap();
    assert!(!aside.exists());
    assert_eq!(std::fs::read(l.folder(Quality::Best).join("ben.traineddata")).unwrap(), good);
    let _ = std::fs::remove_dir_all(&l.dir);
}

/// While a download is under way, in this window or in another, nothing is removed, and the window
/// does not wait for it.
#[test]
fn nothing_removed_during_a_download() {
    let (l, _release) = made_up("busy");
    install(&l, Quality::Fast, "ita").unwrap();
    let held = crate::proc_lock::hold(&component::lock(&l.dir, KIND)).unwrap();
    assert_eq!(l.remove(Quality::Fast, "ita"), Ok(Removal::Busy));
    drop(held);
    assert_eq!(l.remove(Quality::Fast, "ita"), Ok(Removal::Done));
    let _ = std::fs::remove_dir_all(&l.dir);
}

/// Cancel half way: nothing of the download is left, and the older file is as it was, byte for byte, with
/// its line; it is where the engine is told to look (`ocr_engine::Languages`), so it goes on working, and it
/// can be removed. The other language one brings along stops with it, unless it was asked for by itself.
#[test]
fn a_cancelled_download_leaves_all_as_it_was() {
    let wait = crate::test_wait::Wait::new();
    let (l, release) = made_up("cancelled");
    let l = Arc::new(l);
    install(&l, Quality::Fast, "ita").unwrap();
    let on_disk = |l: &Languages| ["ita.traineddata", "ita.txt"].map(|f| std::fs::read(l.folder(Quality::Fast).join(f)).unwrap());
    let before = on_disk(&l);
    release.publish(&day_2(), SIGNED_2, 2);
    release.silence(&["ita.fast.traineddata", "ben.best.traineddata"]);
    let half_way = |code: &str, quality, bytes: u64| {
        let d = start(l.clone(), quality, code, || {});
        wait.until("the first bytes", || d.done.load(Ordering::Relaxed) == bytes);
        d
    };
    let ended = |d: &Download| d.result.lock().unwrap().clone();
    let d = half_way("ita", Quality::Fast, 3);
    assert!(component::staging(&l.dir, KIND).exists(), "nothing aside half way");
    assert!(d.cancel());
    wait.until("the end of the update", || ended(&d).is_some());
    assert!(ended(&d).unwrap().is_err());
    assert_eq!(files(&l), ["tessdata/fast/ita.traineddata", "tessdata/fast/ita.txt"]);
    assert_eq!(on_disk(&l), before);
    assert_eq!(l.state(l.known().as_ref(), Quality::Fast, "ita"), State::Older);
    let engine = crate::ocr_engine::Languages { folder: &l.folder(Quality::Fast), names: &[tesseract_name("ita")] };
    assert_eq!(std::fs::read(engine.folder.join(format!("{}.traineddata", engine.names[0]))).unwrap(), body("ita.fast", 1));
    assert_eq!(l.remove(Quality::Fast, "ita"), Ok(Removal::Done));

    // `ben` brings `eng` along: whole already, it is not kept.
    let eng = body("eng.best", 2).len() as u64;
    let d = half_way("ben", Quality::Best, eng + 3);
    assert!(d.cancel());
    wait.until("the end of the download", || ended(&d).is_some());
    assert_eq!(files(&l), [""; 0]);
    // Asked for by itself too, it arrives.
    let d = half_way("ben", Quality::Best, eng + 3);
    let other = start(l.clone(), Quality::Best, "eng", || {});
    assert!(d.cancel());
    wait.until("the end of the two", || ended(&d).is_some() && ended(&other).is_some());
    assert_eq!(ended(&other), Some(Ok(())));
    assert_eq!(files(&l), ["tessdata/best/eng.traineddata", "tessdata/best/eng.txt"]);
    let _ = std::fs::remove_dir_all(&l.dir);
}

/// The downloads in a thread of their own end and say why they failed (the tests reach no network).
#[test]
fn started_downloads_end() {
    let wait = crate::test_wait::Wait::new();
    let (mut l, _) = made_up("started");
    l.release = RELEASE.into();
    let l = Arc::new(l);
    let d = start(l.clone(), Quality::Fast, "script-Latin", || {});
    wait.until("the end of the download", || d.result.lock().unwrap().is_some());
    let said = d.result.lock().unwrap().clone().unwrap().map_err(|e| said_it(&e));
    assert_eq!(said, Err("controlla la connessione a internet.".into()));
    let _ = std::fs::remove_dir_all(&l.dir);
}

/// A component's update deletes what starts with its `kind` in the same folder (`remove_old`), and
/// what a stopped download left goes at start by its `.part-`: the languages are the second, not the first.
#[test]
fn the_folder_is_not_one_of_a_component() {
    for kind in component::addons().iter().map(|a| a.component.kind).chain(["ocr", "tesseract"]) {
        assert!(!KIND.starts_with(kind), "{kind}");
    }
    let aside = component::staging(Path::new("components"), KIND);
    assert!(aside.file_name().unwrap().to_string_lossy().starts_with(".part-"));
}

/// Every file of the release "ocr" (their names, 1/1/2027) has its language or alphabet here, but for
/// `osd` and `equ`, with a name in English and in Italian, unique in its list, and among all with the
/// one alphabets have outside their list.
#[test]
fn every_language_has_its_name() {
    let mut codes: Vec<&str> = include_str!("codes.txt").lines().filter(|c| !["osd", "equ"].contains(c)).collect();
    codes.sort_unstable();
    // All of them, `osd` and `equ` too, are good names for a list, in the two qualities.
    let names = include_str!("codes.txt").lines().flat_map(|c| ["fast", "best"].map(|q| line(&format!("{c}.{q}"), 1, "-")));
    assert!(List::parse(&(format!("{FIRST_WORD}1 20270101\n") + &names.collect::<String>())).is_ok());
    for lang in ["en", "it"] {
        let i18n = I18n::new(lang);
        let (languages, alphabets) = (languages(&i18n), alphabets(&i18n));
        assert_eq!((languages.len(), alphabets.len()), (123, 37));
        let mut here: Vec<&str> = languages.iter().chain(&alphabets).map(|n| n.code).collect();
        here.sort_unstable();
        assert_eq!(here, codes);
        for list in [&languages, &alphabets] {
            let unique: std::collections::HashSet<_> = list.iter().map(|n| crate::name_match::fold(&n.name)).collect();
            assert_eq!(unique.len(), list.len(), "{lang}: two with the same name in {list:?}");
        }
        let anywhere: std::collections::HashSet<_> = codes.iter().map(|c| name_anywhere(&i18n, c)).collect();
        assert_eq!(anywhere.len(), codes.len(), "{lang}");
        for n in languages.iter().chain(&alphabets) {
            // A message that is missing gives its id.
            assert!(n.name.starts_with(char::is_uppercase) && !n.name.contains("ocr-"), "{lang}: {n:?}");
        }
        // A language missing in one of the two would be in English: the ids are the same (`languages_in_sync`).
        assert_eq!(name(&i18n, "xyz"), "xyz");
    }
    let it = I18n::new("it");
    let names: Vec<String> = ["ita_old", "jpn_vert", "script-Greek"].iter().map(|c| name(&it, c)).collect();
    assert_eq!(names, ["Italiano (antico)", "Giapponese (verticale)", "Greco"]);
    assert_eq!((name_anywhere(&it, "script-Greek"), name_anywhere(&it, "ell")), ("Alfabeto: Greco".into(), "Greco".into()));
}

/// In alphabetical order in the program's language, the variant after its language.
#[test]
fn languages_in_order() {
    let codes = |lang: &str| languages(&I18n::new(lang)).iter().map(|n| n.code).collect::<Vec<_>>();
    let (en, it) = (codes("en"), codes("it"));
    assert_eq!((en[0], it[0], en[122], it[122]), ("afr", "afr", "yor", "yor"));
    let after = |list: &[&'static str], code: &str| list[list.iter().position(|c| *c == code).unwrap() + 1];
    assert_eq!((after(&it, "ita"), after(&en, "ita"), after(&it, "ell")), ("ita_old", "ita_old", "grc"));
    // "German" and "Tedesco" are not in the same place.
    assert!(en.iter().position(|c| *c == "deu") < it.iter().position(|c| *c == "deu"));
}

/// The filter: in the name in the program's language, without capitals and accents, or by the code.
#[test]
fn languages_filtered() {
    let (en, it) = (languages(&I18n::new("en")), languages(&I18n::new("it")));
    let found = |names: &[names::Named], text: &str| filtered(names, text).iter().map(|n| n.code).collect::<Vec<_>>();
    assert_eq!(found(&it, "ITALIÀNO"), ["ita", "ita_old"]);
    assert_eq!(found(&it, " antico "), ["kat_old", "grc", "ita_old", "spa_old"]);
    assert_eq!(found(&it, "deu"), ["deu", "deu_latf"]);
    assert_eq!(found(&en, "maori"), ["mri"]);
    assert_eq!(found(&it, "german"), [""; 0]);
    assert_eq!((found(&it, "").len(), found(&it, "zzz").len()), (123, 0));
    assert_eq!(found(&alphabets(&I18n::new("it")), "latin"), ["script-Latin"]);
    assert_eq!(found(&alphabets(&I18n::new("it")), "cyr"), ["script-Cyrillic"]);
}

/// The names Piero chose for the Italian list (1/1/2027), each found also by the words it had before.
#[test]
fn renamed_languages_found_by_their_old_words() {
    let it = I18n::new("it");
    let (languages, alphabets) = (languages(&it), alphabets(&it));
    let found = |names: &[names::Named], text: &str| filtered(names, text).iter().map(|n| n.name.clone()).collect::<Vec<_>>();
    for word in ["medio", "Medievale", "mediev"] {
        assert_eq!(found(&languages, word), ["Francese (1400-1600)", "Inglese (1100-1500)"], "{word}");
    }
    let chinese = ["Cinese (semplificato)", "Cinese (semplificato, verticale)", "Cinese (tradizionale)", "Cinese (tradizionale, verticale)"];
    assert_eq!(found(&alphabets, "cinese"), chinese);
    assert_eq!(found(&alphabets, "Han"), [&chinese[..], &["Hangul", "Hangul (verticale)"]].concat());
    for (word, name) in [("gotico", "Gotico"), ("Fraktur", "Gotico"), ("odia", "Odia"), ("Oriya", "Odia")] {
        assert_eq!(found(&alphabets, word), [name], "{word}");
    }
    let en = I18n::new("en");
    assert_eq!((name(&en, "enm"), name(&en, "frm")), ("Middle English".into(), "Middle French".into()));
    // The same in English, in the place of its new name, between Cherokee and Cyrillic.
    let alphabets = names::alphabets(&en);
    let chinese = ["Chinese (Simplified)", "Chinese (Simplified, Vertical)", "Chinese (Traditional)", "Chinese (Traditional, Vertical)"];
    assert_eq!(found(&alphabets, "chinese"), chinese);
    assert_eq!(found(&alphabets, "Han"), [&chinese[..], &["Hangul", "Hangul (Vertical)"]].concat());
    let at = alphabets.iter().position(|n| n.code == "script-HanS").unwrap();
    assert_eq!((&*alphabets[at - 1].name, &*alphabets[at + 4].name), ("Cherokee", "Cyrillic"));
    assert_eq!(name_anywhere(&en, "script-HanS"), "Alphabet: Chinese (Simplified)");
}

/// The list in the program can be read, and has every language and alphabet of this version in the two
/// qualities.
#[test]
fn the_list_in_the_program_is_whole() {
    let list = List::parse(INCLUDED).unwrap();
    for code in include_str!("codes.txt").lines() {
        for quality in [Quality::Fast, Quality::Best] {
            assert!(list.get(quality, code).is_some(), "{code} {quality:?}");
        }
    }
}

/// The newest list counts, the one in the program or the one last accepted (of two of one day, the
/// second); one older than that in the program is refused, as an old one sent again is.
#[test]
fn the_newest_list_counts() {
    let (mut l, release) = made_up("newest");
    assert_eq!(l.known(), None);
    let of = |date| &*signed_list(date, 1).leak();
    l.included = of(20261231);
    assert_eq!(l.known().unwrap().date, 20261231);
    assert!(release.asked.lock().unwrap().is_empty(), "the network asked for what is in the program");
    l.refresh(&Download::default()).unwrap();
    assert_eq!(l.known().unwrap().date, 20270101);
    l.included = of(20270102);
    assert_eq!(l.known().unwrap().date, 20270102);
    assert_eq!(l.refresh(&Download::default()).map_err(|e| said_it(&e)), Err(TRY_LATER.into()), "a list older than the one in the program");
    release.publish(&day_2(), SIGNED_2, 2);
    l.refresh(&Download::default()).unwrap();
    assert_eq!(l.known(), List::parse(&day_2()).ok());
    let _ = std::fs::remove_dir_all(&l.dir);
}

/// The list signed for the release `ocr`, before it is uploaded: taken with the program's own key, not
/// older than the one in the program, and refused once a letter of it changes.
#[test]
#[ignore = "needs the signed list: EYECANSEE_OCR_LIST=<the folder of ocr-languages.txt and its .minisig>"]
fn ocr_list_signed_live() {
    let folder = std::path::PathBuf::from(crate::test_skip::needed("EYECANSEE_OCR_LIST"));
    let text = std::fs::read(folder.join(NAME)).unwrap();
    let minisig = std::fs::read_to_string(folder.join(format!("{NAME}.minisig"))).unwrap();
    let list = List::open(&text, &minisig, crate::update::PUBLIC_KEYS).unwrap();
    assert!(list.date >= List::parse(INCLUDED).unwrap().date, "older than the list in the program: {}", list.date);
    let mut changed = text;
    *changed.last_mut().unwrap() = b' ';
    assert!(List::open(&changed, &minisig, crate::update::PUBLIC_KEYS).is_err());
}
