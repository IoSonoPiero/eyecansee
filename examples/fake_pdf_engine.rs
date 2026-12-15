//! Tests only: a pretend PDF engine for the tests of `src/pdf_engine/tests.rs`, on Linux and
//! Windows alike (audit 15/12 P.3; it was a shell script, so none of them ran on Windows). Built by
//! `cargo test` with the tests; never in a package. Each test copies it into a folder of its own
//! with a `fake.txt` beside it: the first line is what it says on starting (the engine's hello),
//! the second what it does (a mode below). Every start adds a line to `starts` in that folder. It
//! speaks the engine's protocol (`pdf-engine/src/protocol.rs`): a line `<request> <words> <length>`
//! and then `<length>` bytes, the path (after the password or the query when there is one).

use std::io::{BufRead, Read, Write};
use std::time::Duration;

/// A picture of two pixels, red and blue: the answer to `render`.
const IMAGE: &[u8] = b"image 2 1 fake\n\xff\x00\x00\xff\x00\x00\xff\xff";
/// The sizes of three pages: the answer to `sizes`.
const SIZES: &str = "sizes 3\n595 842\n842 595\n0.5 0\n";
/// The password of the PDF of `locked`, made up for the tests.
const PASSWORD: &str = "pässwörd €";

fn main() {
    // Started with anything: only to see that it runs (a copy just written can be "busy").
    if std::env::args_os().nth(1).is_some() {
        return;
    }
    let me = std::env::current_exe().expect("its own path");
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(me.with_file_name("starts")).and_then(|mut f| f.write_all(b"x\n"));
    let plan = std::fs::read_to_string(me.with_file_name("fake.txt")).expect("fake.txt beside it");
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
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{hello}").and_then(|()| out.flush());
    let mut input = std::io::stdin().lock();
    let mut open = false;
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
        let asked = Asked { request, first: words.get(1).copied().unwrap_or(""), payload: &payload };
        let answer = answer(mode, &asked, &mut open);
        if out.write_all(&answer).and_then(|()| out.flush()).is_err() {
            return;
        }
    }
}

/// One request: its name, its first word after the name, and its bytes.
struct Asked<'a> {
    request: &'a str,
    first: &'a str,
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
        ("good" | "old" | "crash" | "hang" | "nonsense", "pages") => line("pages 3"),
        ("good" | "old", "render") => IMAGE.to_vec(),
        ("good", "sizes") => SIZES.as_bytes().to_vec(),
        ("crash", "render") => std::process::exit(1),
        ("hang", "render") => {
            std::thread::sleep(Duration::from_secs(60));
            std::process::exit(0)
        }
        ("nonsense", "render") => line("image 99999 1 fake"),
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
        ("old" | "locked", _) => unknown(),
        ("good" | "crash" | "hang" | "nonsense", _) => Vec::new(),
        // Says these words to any request, a "\n" in them a new line.
        (said, _) if said.starts_with("say ") => said["say ".len()..].replace("\\n", "\n").into_bytes(),
        (other, _) => panic!("no such mode: {other}"),
    }
}
