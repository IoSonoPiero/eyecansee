//! The engine as EyeCanSee starts it on Windows, looked at from outside: its fence
//! (`src/fence_windows.rs`) is up before it says hello. With `EYECANSEE_PDF_ENGINE` another engine,
//! as the one of an archive of the add-on.
#![cfg(windows)]

use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use windows_sys::Win32::System::Threading::{DETACHED_PROCESS, GetProcessMitigationPolicy, ProcessChildProcessPolicy};

#[path = "../src/fence_windows.rs"]
#[allow(dead_code, reason = "only what looks at a process is used here")]
mod fence;

/// `protocol::HELLO`.
const HELLO: &str = "eyecansee-pdf-engine 1\n";

#[test]
fn the_fence_is_up_at_the_hello() {
    let engine = std::env::var_os("EYECANSEE_PDF_ENGINE").map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_eyecansee-pdf-engine")), PathBuf::from);
    let mut child = Command::new(&engine).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(DETACHED_PROCESS).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    assert_eq!(line, HELLO);
    let process = child.as_raw_handle();
    assert_eq!(fence::integrity(process), Ok(fence::LOW));
    for (policy, bits) in fence::BLOCKS {
        let mut on = 0u32;
        // SAFETY: the engine's handle is open, `on` lives until the call returns, with its size.
        let read = unsafe { GetProcessMitigationPolicy(process, policy, (&raw mut on).cast(), size_of::<u32>()) } != 0;
        eprintln!("block {policy}: {}", if read { format!("{on:#x}") } else { "not read".into() });
        // The last is not promised by the documentation (`BLOCKS`).
        assert!(policy == ProcessChildProcessPolicy || (read && on & bits == bits), "block {policy}");
    }
    // A file it cannot open is an answer, and it ends with its input.
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"pages 8\nnone.pdf").unwrap();
    drop(input);
    line.clear();
    out.read_line(&mut line).unwrap();
    assert!(line.starts_with("error read "), "{line:?}");
    assert!(child.wait().unwrap().success());
}

/// The program with PDFium next to it, behind its fence: a new PDF comes back whole.
#[test]
#[ignore = "needs an engine with pdfium.dll next to it: EYECANSEE_PDF_ENGINE=<its program>"]
fn a_new_file_comes_back() {
    let engine = std::env::var_os("EYECANSEE_PDF_ENGINE").expect("EYECANSEE_PDF_ENGINE");
    let mut child = Command::new(engine).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(DETACHED_PROCESS).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = || {
        let mut l = String::new();
        out.read_line(&mut l).unwrap();
        l
    };
    assert_eq!(line(), HELLO);
    let mut input = child.stdin.take().unwrap();
    // Two pages, 200 × 100 and 100 × 300 points.
    let page = |w: u32, h: u32| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] >>");
    let objects = ["<< /Type /Catalog /Pages 2 0 R >>".to_string(), "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(), page(200, 100), page(100, 300)];
    let (mut pdf, mut table) = ("%PDF-1.4\n".to_string(), "xref\n0 5\n0000000000 65535 f \n".to_string());
    for (i, o) in objects.iter().enumerate() {
        table.push_str(&format!("{:010} 00000 n \n", pdf.len()));
        pdf.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
    }
    let pdf = format!("{pdf}{table}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", pdf.len());
    write!(input, "protocol 2 0\nfile {} 7\ntwo.pdf{pdf}writable 7\ntwo.pdfrebuild 2 5 12\n1 0r1two.pdf", pdf.len()).unwrap();
    input.flush().unwrap();
    assert_eq!([line(), line(), line()], ["protocol 2 1\n".to_string(), format!("given {}\n", pdf.len()), "writable 1 1 0 2\n".to_string()]);
    let said = line();
    let len = said.trim().strip_prefix("pdf 2 ").and_then(|s| s.strip_suffix(" 0")).unwrap_or_else(|| panic!("{said}")).parse().unwrap();
    let mut new = vec![0; len];
    std::io::Read::read_exact(&mut out, &mut new).unwrap();
    assert!(new.starts_with(b"%PDF-"));
    drop(input);
    assert!(child.wait().unwrap().success());
}
