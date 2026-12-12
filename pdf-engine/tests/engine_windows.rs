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
