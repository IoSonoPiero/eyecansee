//! What the PDF engine says, read on its output as `pdf-engine/src/protocol.rs` writes it: the
//! hello, then the answers, passed on to the request waiting for them (`super::Engine`).

use std::io::{BufRead, Read};

use super::{Answer, HELLO, MAX_LINE, MAX_PAGES, MAX_SIDE, PageSize, Said};

/// The most characters kept of what the engine says of an error.
const MAX_WORDS: usize = 400;

/// A line the engine says, added to `line`: at most `MAX_LINE` bytes, one longer is an error once
/// that much is read (C.1, audit 15/12). As `BufRead::read_line`, 0 at the end.
pub(crate) fn read_line(output: &mut impl BufRead, line: &mut String) -> std::io::Result<usize> {
    let n = Read::take(&mut *output, MAX_LINE).read_line(line)?;
    if n as u64 == MAX_LINE && !line.ends_with('\n') {
        return Err(std::io::Error::other(format!("a line longer than {MAX_LINE} bytes")));
    }
    Ok(n)
}

/// Reads what the engine says and passes it on with `pass` (false: nobody is there any more), until
/// it ends or says something wrong. Nothing more is read until `pass` returns.
pub(super) fn listen(mut output: impl BufRead, pass: impl Fn(Said) -> bool) {
    let mut line = String::new();
    let hello = read_line(&mut output, &mut line).is_ok_and(|_| line.trim_end() == HELLO);
    let said = if hello { Said::Ready } else { Said::Gone(short(&format!("not the PDF engine this EyeCanSee knows: {:?}", line.trim_end()))) };
    if !pass(said) || !hello {
        return;
    }
    loop {
        let said = match next(&mut output) {
            Said::Error(code, detail) => Said::Error(short(&code), short(&detail)),
            Said::Gone(why) => Said::Gone(short(&why)),
            answer => answer,
        };
        let gone = matches!(said, Said::Gone(_));
        if !pass(said) || gone {
            return;
        }
    }
}

/// What the engine says of an error, which may be words of the file: on one line, its control
/// characters as spaces, and not past `MAX_WORDS` characters (M30.d7, audit 30/12).
fn short(s: &str) -> String {
    s.chars().take(MAX_WORDS).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// Whether `a` is what the request `words` asks: an answer of its kind, a picture no larger than the
/// side asked but for a pixel of rounding (M30.1, M30.3, audit 30/12).
pub(super) fn as_asked(words: &str, a: &Answer) -> bool {
    let mut words = words.split(' ');
    match (words.next().unwrap_or_default(), a) {
        (_, Answer::Unknown)
        | ("pages" | "unlock", Answer::Pages(_))
        | ("sizes", Answer::Sizes(_))
        | ("chars", Answer::Chars(_))
        | ("text", Answer::Text(_))
        | ("find", Answer::Found(_))
        | ("layers", Answer::Layers(_))
        | ("permissions", Answer::Permissions { .. })
        | ("writable", Answer::Writable(_))
        | ("rebuild" | "searchable", Answer::Pdf { .. })
        | ("letters", Answer::Letters(_)) => true,
        // `render <page> <side> …`.
        ("render", Answer::Image(i)) => {
            let side = words.nth(1).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0).clamp(1, MAX_SIDE);
            i.width().max(i.height()) <= side + 1
        }
        _ => false,
    }
}

/// The next thing the engine says.
fn next(output: &mut impl BufRead) -> Said {
    let mut line = String::new();
    match read_line(output, &mut line) {
        Ok(0) => return Said::Gone("the engine ended".into()),
        Err(e) => return Said::Gone(e.to_string()),
        Ok(_) => {}
    }
    let line = line.trim_end_matches('\n');
    let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
    let mut words = rest.split(' ');
    let mut num = || words.next().and_then(|w| w.parse::<u32>().ok());
    match kind {
        "pages" => match num() {
            Some(n @ 0..=MAX_PAGES) => Said::Answer(Answer::Pages(n)),
            _ => Said::Gone(format!("bad answer {line:?}")),
        },
        "image" => match (num(), num()) {
            (Some(w @ 1..=MAX_SIDE), Some(h @ 1..=MAX_SIDE)) => {
                let mut rgba = vec![0; w as usize * h as usize * 4];
                match output.read_exact(&mut rgba) {
                    Ok(()) => Said::Answer(Answer::Image(image::RgbaImage::from_raw(w, h, rgba).expect("sized"))),
                    Err(e) => Said::Gone(format!("image cut short: {e}")),
                }
            }
            _ => Said::Gone(format!("bad image size {line:?}")),
        },
        // Not past `MAX_PAGES`: its lines are not read (C.1, audit 15/12).
        "sizes" => match num() {
            Some(n @ 0..=MAX_PAGES) => sizes(output, n),
            _ => Said::Gone(format!("bad answer {line:?}")),
        },
        "chars" | "text" | "found" => super::text::answer(kind, rest, output).map_or_else(Said::Gone, Said::Answer),
        "writable" | "pdf" => super::write::answer(kind, rest, output).map_or_else(Said::Gone, Said::Answer),
        "letters" => super::ocr::answer(rest, output).map_or_else(Said::Gone, Said::Answer),
        "layers" => crate::pdf_layers::answer(rest, output).map_or_else(Said::Gone, |l| Said::Answer(Answer::Layers(l))),
        "permissions" => match (num(), num()) {
            (Some(p @ 0..=1), Some(0..=1)) => Said::Answer(Answer::Permissions { print: p == 1 }),
            _ => Said::Gone(format!("bad answer {line:?}")),
        },
        "protocol" => match num() {
            Some(n) => Said::Answer(Answer::Protocol(n, num().map(|p| p == 1))),
            None => Said::Gone(format!("bad answer {line:?}")),
        },
        "given" => match rest.parse::<u64>() {
            Ok(n) => Said::Answer(Answer::Given(n)),
            Err(_) => Said::Gone(format!("bad answer {line:?}")),
        },
        "error" => {
            let (code, detail) = rest.split_once(' ').unwrap_or((rest, ""));
            Said::Error(code.to_string(), detail.to_string())
        }
        _ => Said::Gone(format!("bad answer {line:?}")),
    }
}

/// The `n` lines `<width> <height>` after `sizes <n>`.
fn sizes(output: &mut impl BufRead, n: u32) -> Said {
    // Not `n` at once: a wrong `n` ends with the input, not with the memory.
    let mut sizes = Vec::with_capacity(n.min(4096) as usize);
    let mut line = String::new();
    for _ in 0..n {
        line.clear();
        match read_line(output, &mut line) {
            Ok(0) => return Said::Gone("sizes cut short".into()),
            Err(e) => return Said::Gone(e.to_string()),
            Ok(_) => {}
        }
        let size = |v: Option<&str>| v.and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite() && *v >= 0.0);
        let mut words = line.trim_end_matches('\n').split(' ');
        match (size(words.next()), size(words.next()), words.next()) {
            (Some(width), Some(height), None) => sizes.push(PageSize { width, height }),
            _ => return Said::Gone(format!("bad page size {line:?}")),
        }
    }
    Said::Answer(Answer::Sizes(sizes))
}
