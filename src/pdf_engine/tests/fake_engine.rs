//! Tests only: a pretend PDF engine for the tests of `tests.rs`, on Linux and Windows alike (audit
//! 15/12 P.3; it was a shell script, so none of them ran on Windows).
//!
//! The trick, and why. The pretend engine is this test program itself. Each test makes a hard link
//! to it (a copy if the link fails) in a folder of its own beside the test program (`super::fake`),
//! with a `fake.txt` beside the link. `BEFORE_MAIN` runs before libtest's `main`, as the crate `ctor`
//! does (`.init_array` on Linux, `.CRT$XCU` on Windows): a start with a `fake.txt` beside it is the
//! engine and ends there; the test program itself has none and runs its tests. Neither a separate
//! program nor the test program started on one test would do: `Engine::start` starts the engine with
//! no arguments and nothing in its environment, so only its path can say which pretend engine it is;
//! a program of `examples/` is not built by `cargo test <name>`; and libtest writes "running 1 test"
//! on the standard output before any test runs, where the engine's hello must be the first line.
//! If one day `Engine::start` takes arguments from the tests (`#[cfg(test)]`), the plain way is a
//! test that is the engine when a variable says so, started with `--exact`, and that hands its
//! answers on a pipe of its own rather than on the standard output. Never in EyeCanSee itself:
//! all of this is `#[cfg(test)]`.
//!
//! `fake.txt`: the first line is what it says on starting (the engine's hello), the second what it
//! does (a mode of `answer`). Every start adds a line to `starts` in that folder. It speaks the
//! engine's protocol (`pdf-engine/src/protocol.rs`): a line `<request> <words> <length>` and then
//! `<length>` bytes, the path (after the password or the query when there is one). It answers
//! `protocol` as an engine before protocol 2 does, unless its mode is one of `given` (`given`).

use std::io::{BufRead, Read, Write};
use std::time::Duration;

/// Run by the system before `main`, in every start of the test program.
#[used]
#[cfg_attr(target_os = "linux", unsafe(link_section = ".init_array"))]
#[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
static BEFORE_MAIN: extern "C" fn() = before_main;

/// How the pretend engine ends when started with anything (`super::fake` starts it so, to see
/// that it runs): a number of its own, so that a test program that did not turn into the engine
/// (`BEFORE_MAIN` not run) is told apart, rather than running every test once more for each start.
pub(super) const PROBED: i32 = 47;
/// What `super::fake` starts it with: words no test's name has, so that a test program that did
/// not turn into the engine runs no test either.
pub(super) const PROBE: &str = "pretend-pdf-engine-probe-of-no-test";

/// The pretend engine, if this program has a `fake.txt` beside it; otherwise nothing.
extern "C" fn before_main() {
    let Ok(me) = std::env::current_exe() else { return };
    let Ok(plan) = std::fs::read_to_string(me.with_file_name("fake.txt")) else { return };
    // Started with anything: only to see that it runs (a copy just written can be "busy").
    if std::env::args_os().nth(1).is_some() {
        std::process::exit(PROBED);
    }
    let starts = me.with_file_name("starts");
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(&starts).and_then(|mut f| f.write_all(b"x\n"));
    engine(&plan, std::fs::read_to_string(&starts).map_or(0, |s| s.lines().count()));
    std::process::exit(0)
}

/// A picture of two pixels, red and blue: the answer to `render`.
const IMAGE: &[u8] = b"image 2 1 fake\n\xff\x00\x00\xff\x00\x00\xff\xff";
/// The sizes of three pages: the answer to `sizes`.
const SIZES: &str = "sizes 3\n595 842\n842 595\n0.5 0\n";
/// The password of the PDF of `locked`, made up for the tests.
const PASSWORD: &str = "pässwörd €";

/// Says `plan`'s hello (in a mode `late <n> <mode>` after n ms; `late-once`, after n ms at its first
/// start and never at the others) and answers as its mode says, until
/// its input ends.
fn engine(plan: &str, starts: usize) {
    let (hello, mode) = plan.split_once('\n').expect("two lines");
    let mode = mode.trim_end_matches(['\r', '\n']);
    // Ends before its hello: with this number, or by this signal.
    if let Some(code) = mode.strip_prefix("end ") {
        std::process::exit(code.parse().expect("a number"));
    }
    #[cfg(unix)]
    if let Some(signal) = mode.strip_prefix("signal ") {
        // SAFETY: raising a signal on this process; its default action ends it.
        unsafe { libc::raise(signal.parse().expect("a number")) };
    }
    let mode = match mode.strip_prefix("late-once ") {
        Some(_) if starts > 1 => never(),
        Some(late) => &format!("late {late}"),
        None => mode,
    };
    let mode = match mode.strip_prefix("late ").and_then(|m| m.split_once(' ')) {
        Some((ms, mode)) => {
            std::thread::sleep(Duration::from_millis(ms.parse().expect("a number")));
            mode
        }
        None => mode,
    };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{hello}").and_then(|()| out.flush());
    let mut input = std::io::stdin().lock();
    let mut open = false;
    let mut files = Files::default();
    let mut line = String::new();
    loop {
        line.clear();
        // Nothing more to read: EyeCanSee or the test has gone.
        if input.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let (Some(&request), Some(len)) = (words.first(), words.last().and_then(|w| w.parse::<usize>().ok())) else { return };
        let mut payload = vec![0; len];
        if input.read_exact(&mut payload).is_err() {
            return;
        }
        let asked = Asked { request, first: words.get(1).copied().unwrap_or(""), second: words.get(2).copied().unwrap_or(""), payload: &payload };
        let answer = match given(mode, &asked, &mut input, &mut files) {
            Some(a) => a,
            None => answer(mode, &asked, &mut open),
        };
        if out.write_all(&answer).and_then(|()| out.flush()).is_err() {
            return;
        }
    }
}

/// The files given (protocol 2), by path: their bytes.
#[derive(Default)]
struct Files(std::collections::HashMap<Vec<u8>, Vec<u8>>);

/// The answer of a pretend engine to `protocol`, and in the modes `given…` (protocol 2) to `file`
/// (whose bytes it reads from `input`) and to `pages`; `None` for the others, which `answer` gives.
/// - `given`: answers `pages <n>`, n the bytes of the file given for the path; `error absent` for a
///   path not given;
/// - `given-forgets`: the same, but it lets go of a file after each `pages` about it;
/// - `given-never`: never has the file;
/// - `given-ends`: ends when it is given a file, without reading its bytes;
/// - `given-deaf`: as `given` for a file of 3 bytes; the bytes of any other it never reads, and it does not end;
/// - `given-nopdfium`: as `given`, but says its PDFium is not loaded;
/// - `given-ocr <n>`: as `given`, and protocol 4: its new PDF is said to have n pages, and its bytes
///   are what was asked, the path and what came after it.
fn given(mode: &str, asked: &Asked, input: &mut impl Read, files: &mut Files) -> Option<Vec<u8>> {
    let line = |s: String| Some(format!("{s}\n").into_bytes());
    let v2 = mode.starts_with("given");
    match asked.request {
        "protocol" if mode == "given-nopdfium" => line("protocol 2 0".into()),
        "protocol" if mode.starts_with("given-ocr") => line(format!("protocol {}", asked.first)),
        "searchable" if mode.starts_with("given-ocr") => {
            let mut body = vec![0; asked.second.parse().ok()?];
            input.read_exact(&mut body).ok()?;
            let bytes = [format!("[{} ", asked.first).as_bytes(), asked.payload, b" ", &body, b"]"].concat();
            Some([format!("pdf {} {} 0\n", mode.trim_start_matches("given-ocr "), bytes.len()).as_bytes(), &bytes].concat())
        }
        "letters" if mode.starts_with("given-ocr") => line(format!("letters 2 {}\n{} 0 100\n7 7 0", mode.trim_start_matches("given-ocr "), asked.first)),
        "protocol" if v2 => line("protocol 2".into()),
        "protocol" => line(format!("error request unknown request \"protocol {} 0\\n\"", asked.first)),
        "file" if mode == "given-ends" => std::process::exit(0),
        "file" if mode == "given-deaf" && asked.first != "3" => never(),
        "file" if v2 => {
            let mut bytes = vec![0; asked.first.parse().ok()?];
            input.read_exact(&mut bytes).ok()?;
            let n = bytes.len();
            files.0.insert(asked.payload.to_vec(), bytes);
            line(format!("given {n}"))
        }
        "pages" if v2 => {
            let kept = if mode == "given-forgets" { files.0.remove(asked.payload) } else { files.0.get(asked.payload).cloned() };
            match kept {
                Some(bytes) if mode != "given-never" => line(format!("pages {}", bytes.len())),
                _ => line("error absent ".into()),
            }
        }
        _ => None,
    }
}

/// One request: its name, its first two words after the name, and its bytes.
struct Asked<'a> {
    request: &'a str,
    first: &'a str,
    second: &'a str,
    payload: &'a [u8],
}

/// What `mode` answers to `asked` (nothing, for a request it ignores); `open`: whether the PDF of
/// `locked` was given its password.
fn answer(mode: &str, asked: &Asked, open: &mut bool) -> Vec<u8> {
    let request = asked.request;
    let unknown = || format!("error request unknown request \"{request} {}\\n\"\n", asked.first).into_bytes();
    let line = |s: &str| format!("{s}\n").into_bytes();
    match (mode, request) {
        ("slow", _) => {
            std::thread::sleep(Duration::from_millis(20));
            answer("good", asked, open)
        }
        // Ends after its first answer.
        ("once", _) => {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(&answer("good", asked, open)).and_then(|()| out.flush());
            std::process::exit(0)
        }
        // Answers, then says ten pictures nobody asked (1 MB each, more than a pipe holds): a line in
        // `flooded`, beside it, for each one taken from it.
        ("flood", _) => {
            let mut out = std::io::stdout().lock();
            let mut picture = b"image 512 512 x\n".to_vec();
            picture.resize(picture.len() + 512 * 512 * 4, 0);
            let mut taken = std::fs::File::create(std::env::current_exe().expect("its path").with_file_name("flooded")).expect("written");
            let _ = out.write_all(b"pages 3\n").and_then(|()| out.flush());
            for _ in 0..10 {
                if out.write_all(&picture).and_then(|()| out.flush()).and_then(|()| taken.write_all(b"x\n")).is_err() {
                    std::process::exit(0)
                }
            }
            Vec::new()
        }
        ("good" | "old" | "crash" | "hang" | "nonsense", "pages") => line("pages 3"),
        ("good" | "old", "render") => IMAGE.to_vec(),
        ("good", "sizes") => SIZES.as_bytes().to_vec(),
        ("crash", "render") => std::process::exit(1),
        ("hang", "render") => never(),
        ("nonsense", "render") => line("image 99999 1 fake"),
        // Tries to start a program (itself, which ends at once): what the job of Windows forbids.
        ("spawn", _) => line(if started_a_program() { "error read started" } else { "error read refused" }),
        ("query", _) => [format!("error read [{request} {} ", asked.first).as_bytes(), asked.payload, b"]\n"].concat(),
        ("path", _) => [b"error read [", asked.payload, b"]\n"].concat(),
        // The error whose code is the name of the file, as `/x/<code>.pdf`.
        ("errors", _) => {
            let path = String::from_utf8_lossy(asked.payload);
            let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
            line(&format!("error {} why", name.strip_suffix(".pdf").unwrap_or(name)))
        }
        ("locked", "unlock") => {
            let typed = asked.payload.get(..asked.first.parse().unwrap_or(usize::MAX));
            *open |= typed == Some(PASSWORD.as_bytes());
            if typed == Some(PASSWORD.as_bytes()) { line("pages 2") } else { line("error password ") }
        }
        ("locked", "pages") => line(if *open { "pages 2" } else { "error password " }),
        ("locked", "rebuild") if !*open => line("error password "),
        ("locked", "rebuild") if asked.payload.starts_with(b"0r3 ") => {
            never()
        }
        ("locked", "rebuild") => new_pdf("1", asked),
        ("old" | "locked", _) => unknown(),
        ("good" | "crash" | "hang" | "nonsense", _) => Vec::new(),
        // Engine 1.5: a new PDF of n pages, `write <n>`; `write-late <ms> <n>`: it after ms, and no
        // answer to anything else.
        (write, "rebuild") if write.starts_with("write-late ") => {
            let (ms, n) = write["write-late ".len()..].split_once(' ').expect("two numbers");
            std::thread::sleep(Duration::from_millis(ms.parse().expect("a number")));
            answer(&format!("write {n}"), asked, open)
        }
        (write, _) if write.starts_with("write-late ") => never(),
        (write, "writable") if write.starts_with("write ") => line("writable 1 1 0 201"),
        (write, "rebuild") if write.starts_with("write ") => new_pdf(&write["write ".len()..], asked),
        // Says these words to any request, a "\n" in them a new line.
        (said, _) if said.starts_with("say ") => said["say ".len()..].replace("\\n", "\n").into_bytes(),
        (other, _) => panic!("no such mode: {other}"),
    }
}

/// No answer: ten minutes, longer than any test waits, so that the engine is seen to be given up
/// however late the test looks.
fn never() -> ! {
    std::thread::sleep(Duration::from_secs(600));
    std::process::exit(0)
}

/// The answer to `rebuild`: a "PDF" said to have `pages` pages, whose bytes are what was asked, with
/// fields that stay when the plan begins with page 0 alone.
fn new_pdf(pages: &str, asked: &Asked) -> Vec<u8> {
    let bytes = [format!("[{} {} ", asked.first, asked.second).as_bytes(), asked.payload, b"]"].concat();
    [format!("pdf {pages} {} {}\n", bytes.len(), u8::from(asked.payload.starts_with(b"0 "))).as_bytes(), &bytes].concat()
}

/// Whether this engine can start a program: itself, which ends at once (`PROBED`); on Windows
/// without a console, as the engine is started (`DETACHED_PROCESS`).
fn started_a_program() -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    let mut program = std::process::Command::new(me);
    program.arg(PROBE).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut program, 0x0000_0008);
    program.status().is_ok()
}
