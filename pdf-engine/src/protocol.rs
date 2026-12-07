//! What EyeCanSee and the engine say to each other, on the engine's standard input and output.
//!
//! At its start the engine writes `HELLO` and a line end. Then, one at a time, a request and its
//! answer. A request is a line of words, the last being the length in bytes of the file's path,
//! followed by the path itself (raw bytes on Linux, UTF-8 on Windows: a path can hold a line end):
//! - `pages <len>\n<path>`: answered by `pages <n>\n`;
//! - `render <page> <max_side> <len>\n<path>`: page from 0, at most `max_side` pixels on its longer
//!   side; answered by `image <width> <height> <engine>\n` and width × height × 4 bytes of RGBA;
//! - `sizes <len>\n<path>` (from engine 1.1, add-on 8193-2): the size of every page without drawing
//!   it, answered by `sizes <n>\n` and then a line `<width> <height>\n` for each of the n pages, in
//!   points, turned by the page's /Rotate as `render` draws it (`0 0`: a size not known).
//!
//! Any request may be answered by `error <code> <detail>\n` instead, the detail on one line
//! (`Code`). The engine ends when its input ends.
//!
//! Requests are only ever added, and `HELLO` stays the same, so that an older EyeCanSee keeps
//! working with a newer engine (it checks `HELLO` word for word). A newer EyeCanSee knows an older
//! engine by its answer to a request it has not got: `error request unknown request …`, after which
//! the engine goes on (the path, whose length is the last word, has been read).

use std::io::{BufRead, Write};
use std::path::PathBuf;

/// The first line the engine writes: its name and the version of this protocol.
pub const HELLO: &str = "eyecansee-pdf-engine 1";

/// The longest path accepted, in bytes.
const MAX_PATH: usize = 64 * 1024;

#[derive(Debug, PartialEq)]
pub enum Request {
    Pages(PathBuf),
    Render { path: PathBuf, page: u32, max_side: u32 },
    Sizes(PathBuf),
}

/// Why a request was not answered with what it asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// The file could not be read (missing, no permission).
    Read,
    /// Neither PDFium nor hayro could open it: not a PDF, or damaged.
    Open,
    /// It needs a password.
    Password,
    /// The page asked is not in the file.
    Page,
    /// The page or the file is beyond the limits (no size, too large).
    Size,
    /// A page took longer than the time allowed; the engine ends after saying so.
    Timeout,
    /// The engine failed on this file (a panic, caught).
    Panic,
    /// The request itself was not understood.
    Request,
}

impl Code {
    pub fn word(self) -> &'static str {
        match self {
            Code::Read => "read",
            Code::Open => "open",
            Code::Password => "password",
            Code::Page => "page",
            Code::Size => "size",
            Code::Timeout => "timeout",
            Code::Panic => "panic",
            Code::Request => "request",
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Answer {
    Pages(u32),
    Image { width: u32, height: u32, engine: &'static str, rgba: Vec<u8> },
    /// Width and height of each page, in points.
    Sizes(Vec<(f32, f32)>),
    Error(Code, String),
}

/// The next request; `None` when the input has ended. A request that cannot be understood is an
/// `Err` with what was wrong (the engine answers it and goes on when it can).
pub fn read_request(input: &mut impl BufRead) -> Option<Result<Request, String>> {
    let mut line = Vec::new();
    match input.read_until(b'\n', &mut line) {
        Ok(0) | Err(_) => return None,
        Ok(_) => {}
    }
    let line = String::from_utf8_lossy(&line);
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((len, args)) = words.split_last() else { return Some(Err("empty request".into())) };
    let Some(len) = len.parse::<usize>().ok().filter(|l| *l <= MAX_PATH) else {
        return Some(Err(format!("bad path length in {line:?}")));
    };
    let mut raw = vec![0; len];
    // A path cut short is the end of the input: nothing sensible can follow.
    input.read_exact(&mut raw).ok()?;
    let path = match path_from(raw) {
        Ok(p) => p,
        Err(e) => return Some(Err(e)),
    };
    let num = |s: &str| s.parse::<u32>().map_err(|_| format!("bad number {s:?}"));
    Some(match args {
        ["pages"] => Ok(Request::Pages(path)),
        ["sizes"] => Ok(Request::Sizes(path)),
        ["render", page, side] => (|| Ok(Request::Render { path, page: num(page)?, max_side: num(side)? }))(),
        _ => Err(format!("unknown request {line:?}")),
    })
}

#[cfg(unix)]
fn path_from(raw: Vec<u8>) -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStringExt;
    Ok(PathBuf::from(std::ffi::OsString::from_vec(raw)))
}

#[cfg(not(unix))]
fn path_from(raw: Vec<u8>) -> Result<PathBuf, String> {
    String::from_utf8(raw).map(PathBuf::from).map_err(|_| "path not in UTF-8".into())
}

/// Writes `answer` and flushes it.
pub fn write_answer(out: &mut impl Write, answer: &Answer) -> std::io::Result<()> {
    match answer {
        Answer::Pages(n) => writeln!(out, "pages {n}")?,
        Answer::Image { width, height, engine, rgba } => {
            writeln!(out, "image {width} {height} {engine}")?;
            out.write_all(rgba)?;
        }
        Answer::Sizes(sizes) => {
            // Into memory first: one write for thousands of lines.
            let mut text = format!("sizes {}\n", sizes.len());
            for &(w, h) in sizes {
                let known = |v: f32| if v.is_finite() && v > 0.0 { v } else { 0.0 };
                text.push_str(&format!("{} {}\n", known(w), known(h)));
            }
            out.write_all(text.as_bytes())?;
        }
        Answer::Error(code, detail) => writeln!(out, "error {} {}", code.word(), one_line(detail))?,
    }
    out.flush()
}

/// `detail` on one line, not too long.
fn one_line(detail: &str) -> String {
    let flat: String = detail.chars().map(|c| if c.is_control() { ' ' } else { c }).take(400).collect();
    flat.trim().to_string()
}
