//! EyeCanSee's PDF engine (#396): counts the pages of a PDF, tells their sizes and draws them, for
//! the grid's thumbnails and the viewer; from 1.2 it gives their text, to select, copy and search
//! (`text`). A program of its own, downloaded as an add-on, so that a
//! file that crashes it does not bring EyeCanSee down: EyeCanSee starts it, keeps it open while it
//! shows PDFs and starts it again if it ends. It reads requests on its input and answers on its
//! output (`protocol`); no network, no files written.
//!
//! PDFium (`libpdfium.so`, `pdfium.dll`, next to the program) draws the pages; hayro, inside the
//! program, those PDFium cannot open. A panic is caught and answered as an error; a page that
//! takes longer than `LIMIT` is answered as an error and the engine ends, as it cannot stop the
//! drawing halfway.

mod fold;
mod layers;
mod lex;
mod pages;
mod protocol;
mod text;

use std::io::{BufReader, Write};
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pages::Pages;
use protocol::{Answer, Code, Request};

/// The longest a request may take. EyeCanSee waits a little longer before it ends the engine.
const LIMIT: Duration = Duration::from_secs(20);

fn main() {
    // A panic is answered as an error: nothing on the standard error, which nobody reads.
    std::panic::set_hook(Box::new(|_| {}));
    let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(std::path::Path::to_path_buf));
    let mut pages = Pages::new(dir.as_deref());
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let busy = Arc::new(Mutex::new(None));
    {
        let (out, busy) = (out.clone(), busy.clone());
        std::thread::spawn(move || watchdog(&busy, &out, LIMIT, || std::process::exit(3)));
    }
    let mut input = BufReader::new(std::io::stdin().lock());
    if say(&out, |o| writeln!(o, "{}", protocol::HELLO).and_then(|()| o.flush())).is_err() {
        return;
    }
    while let Some(request) = protocol::read_request(&mut input) {
        *busy.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Instant::now());
        let answer = answer(&mut pages, request);
        let sent = say(&out, |o| {
            // Under the output's lock: the watchdog either has spoken already or will not.
            *busy.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            protocol::write_answer(o, &answer)
        });
        if sent.is_err() {
            return;
        }
    }
}

/// The answer to `request`, also when drawing panics.
fn answer(pages: &mut Pages, request: Result<Request, String>) -> Answer {
    answer_with(pages, request, respond)
}

fn respond(pages: &mut Pages, request: &Request) -> Answer {
    // No text without PDFium: said, so that EyeCanSee does not take every PDF for a scan (PM.1).
    if pages.pdfium.is_none() && matches!(request, Request::Chars { .. } | Request::Text { .. } | Request::Find { .. }) {
        return Answer::Error(Code::Pdfium, "PDFium did not load".into());
    }
    match request {
        Request::Pages(path) => pages.count(path),
        Request::Render { path, page, max_side, hidden } => pages.render(path, *page, *max_side, hidden.as_deref()),
        Request::Layers(path) => pages.layers(path),
        Request::Permissions(path) => pages.permissions(path),
        Request::Unlock { path, password } => pages.unlock(path, password),
        Request::Sizes(path) => pages.sizes(path),
        Request::Chars { path, page } => pages.chars(path, *page),
        Request::Text { path, from, to } => pages.text(path, *from, *to),
        Request::Find { path, first, count, options, query } => pages.find(path, *first, *count, *options, query),
    }
}

/// `answer`, given by `respond` (another in the tests, which panics): a panic is answered as an
/// error, and the files open are forgotten, as one may have been left half done.
fn answer_with(pages: &mut Pages, request: Result<Request, String>, respond: impl FnOnce(&mut Pages, &Request) -> Answer) -> Answer {
    let request = match request {
        Ok(r) => r,
        Err(e) => return Answer::Error(Code::Request, e),
    };
    let answer = std::panic::catch_unwind(AssertUnwindSafe(|| respond(pages, &request)));
    answer.unwrap_or_else(|p| {
        pages.forget();
        let why = p.downcast_ref::<&str>().map(|s| (*s).to_string()).or_else(|| p.downcast_ref::<String>().cloned());
        Answer::Error(Code::Panic, why.unwrap_or_default())
    })
}

fn say<W: Write>(out: &Mutex<W>, f: impl FnOnce(&mut W) -> std::io::Result<()>) -> std::io::Result<()> {
    f(&mut out.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// While a request has been running for longer than `limit`, answers it with a timeout and calls
/// `end` (which ends the engine; in the tests it returns, and so does this function).
fn watchdog<W: Write>(busy: &Mutex<Option<Instant>>, out: &Mutex<W>, limit: Duration, end: impl Fn()) {
    loop {
        std::thread::sleep(Duration::from_millis(100).min(limit / 4));
        let mut o = out.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let since = *busy.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if since.is_some_and(|s| s.elapsed() > limit) {
            let _ = protocol::write_answer(&mut *o, &Answer::Error(Code::Timeout, format!("{} s", limit.as_secs())));
            end();
            return;
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod password_tests;
