//! The engine as EyeCanSee starts it, looked at from outside: its fence (`src/fence_linux.rs`) is
//! up in every thread before it says hello, and it does not start without.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const ENGINE: &str = env!("CARGO_BIN_EXE_eyecansee-pdf-engine");
/// `protocol::HELLO`.
const HELLO: &str = "eyecansee-pdf-engine 1\n";
/// A page of 200 × 100 points, red (without a cross-reference table: hayro opens it).
const PDF: &str = "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
    3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>\nendobj\n\
    4 0 obj\n<< /Length 27 >>\nstream\n1 0 0 rg 0 0 200 100 re f  \nendstream\nendobj\n%%EOF\n";

fn pdf(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ecs-pdf-engine-outside-{name}-{}.pdf", std::process::id()));
    std::fs::write(&p, PDF).unwrap();
    p
}

fn ask(to: &mut impl Write, words: &str, path: &Path) {
    let path = path.to_str().unwrap();
    write!(to, "{words} {}\n{path}", path.len()).unwrap();
    to.flush().unwrap();
}

fn start(command: &mut Command) -> (Child, BufReader<std::process::ChildStdout>) {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let out = BufReader::new(child.stdout.take().unwrap());
    (child, out)
}

fn line(out: &mut impl BufRead) -> String {
    let mut l = String::new();
    out.read_line(&mut l).unwrap();
    l
}

/// The page counted and drawn red.
fn answers(child: &mut Child, out: &mut impl BufRead, pdf: &Path) {
    let mut input = child.stdin.take().unwrap();
    ask(&mut input, "pages", pdf);
    assert_eq!(line(out), "pages 1\n");
    ask(&mut input, "render 0 200", pdf);
    assert_eq!(line(out), "image 200 100 hayro\n");
    let mut rgba = vec![0; 200 * 100 * 4];
    out.read_exact(&mut rgba).unwrap();
    assert_eq!(rgba[..4], [255, 0, 0, 255]);
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[test]
fn the_fence_is_up_in_every_thread_at_the_hello() {
    let pdf = pdf("status");
    let inherited = std::fs::File::open(&pdf).unwrap();
    // SAFETY: a copy of a descriptor of our own, without close-on-exec: the engine inherits it.
    assert!(unsafe { libc::dup(std::os::fd::AsRawFd::as_raw_fd(&inherited)) } > 2);
    let (mut child, mut out) = start(&mut Command::new(ENGINE));
    assert_eq!(line(&mut out), HELLO);
    let proc = PathBuf::from(format!("/proc/{}", child.id()));
    let mut open: Vec<_> = std::fs::read_dir(proc.join("fd")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    open.sort();
    assert_eq!(open, ["0", "1", "2"], "what it inherited is closed");
    let threads: Vec<_> = std::fs::read_dir(proc.join("task")).unwrap().map(|t| std::fs::read_to_string(t.unwrap().path().join("status")).unwrap()).collect();
    assert_eq!(threads.len(), 2, "the engine and its watchdog");
    for status in threads {
        for want in ["NoNewPrivs:\t1\n", "Seccomp:\t2\n"] {
            assert!(status.contains(want), "{want:?} not in {status}");
        }
    }
    answers(&mut child, &mut out, &pdf);
    std::fs::remove_file(&pdf).unwrap();
}

/// Writing on a file already open as its output is not writing files.
#[test]
fn the_output_may_be_a_file() {
    let pdf = pdf("file");
    let to = pdf.with_extension("out");
    let mut child = Command::new(ENGINE).stdin(Stdio::piped()).stdout(std::fs::File::create(&to).unwrap()).spawn().unwrap();
    ask(child.stdin.as_mut().unwrap(), "pages", &pdf);
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    assert_eq!(std::fs::read_to_string(&to).unwrap(), format!("{HELLO}pages 1\n"));
    std::fs::remove_file(&to).unwrap();
    std::fs::remove_file(&pdf).unwrap();
}

/// The engine on a system where the system calls from `first` to `last` get `answer`: an error, as
/// on a kernel without them, or the end of the thread, as behind Flatpak's filter.
fn without(first: libc::c_long, last: libc::c_long, answer: u32) -> Command {
    let op = |code: u32, k: u32, jt, jf| libc::sock_filter { code: code as u16, jt, jf, k };
    let filter = [
        op(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, 0, 0, 0),
        op(libc::BPF_JMP | libc::BPF_JGE | libc::BPF_K, first as u32, 0, 2),
        op(libc::BPF_JMP | libc::BPF_JGT | libc::BPF_K, last as u32, 1, 0),
        op(libc::BPF_RET | libc::BPF_K, answer, 0, 0),
        op(libc::BPF_RET | libc::BPF_K, libc::SECCOMP_RET_ALLOW, 0, 0),
    ];
    let mut command = Command::new(ENGINE);
    let put = move || {
        let program = libc::sock_fprog { len: filter.len() as u16, filter: filter.as_ptr().cast_mut() };
        // SAFETY: `program` and the filter it points to live until the calls return.
        let r = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) | libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &raw const program) };
        if r == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
    };
    // SAFETY: only system calls between fork and exec.
    unsafe { command.pre_exec(put) };
    command
}

/// Without Landlock the engine starts, and works behind seccomp.
#[test]
fn it_starts_without_landlock() {
    let pdf = pdf("no-landlock");
    let (mut child, mut out) = start(&mut without(libc::SYS_landlock_create_ruleset, libc::SYS_landlock_restrict_self, libc::SECCOMP_RET_ERRNO | libc::ENOSYS as u32));
    assert_eq!(line(&mut out), HELLO);
    answers(&mut child, &mut out, &pdf);
    std::fs::remove_file(&pdf).unwrap();
}

/// Without seccomp it ends before its hello, with the number EyeCanSee knows (`UNSAFE`).
#[test]
fn it_does_not_start_without_seccomp() {
    for error in [libc::ENOSYS, libc::EINVAL, libc::EPERM] {
        let (mut child, mut out) = start(&mut without(libc::SYS_seccomp, libc::SYS_seccomp, libc::SECCOMP_RET_ERRNO | error as u32));
        assert_eq!(line(&mut out), "", "no hello");
        assert_eq!(child.wait().unwrap().code(), Some(20));
    }
}

/// Where the system ends a program that asks for the fence, the engine ends at once with SIGSYS,
/// which EyeCanSee takes as `UNSAFE` too: it does not stay there without a word.
#[test]
fn it_ends_at_once_where_the_fence_is_forbidden() {
    for call in [libc::SYS_seccomp, libc::SYS_landlock_create_ruleset] {
        let (mut child, mut out) = start(&mut without(call, call, libc::SECCOMP_RET_KILL_THREAD));
        assert_eq!(line(&mut out), "", "no hello");
        assert_eq!(std::os::unix::process::ExitStatusExt::signal(&child.wait().unwrap()), Some(libc::SIGSYS));
    }
}

/// Protocol 2 (REC, #396), behind the fence: after `protocol 2` the engine reads no file of its own
/// (one on the disk not given is `absent`), and draws the bytes it is given under a path that is
/// not on the disk.
#[test]
fn given_files_are_drawn_and_paths_are_not_read() {
    let pdf = pdf("given");
    let (mut child, mut out) = start(&mut Command::new(ENGINE));
    assert_eq!(line(&mut out), HELLO);
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"protocol 2 0\n").unwrap();
    input.flush().unwrap();
    let protocol = line(&mut out);
    assert!(protocol == "protocol 2 0\n" || protocol == "protocol 2 1\n", "{protocol:?}: with PDFium or without, said");
    ask(&mut input, "pages", &pdf);
    assert_eq!(line(&mut out), "error absent \n", "a path is not read");
    let nowhere = "/nowhere at all/given.pdf";
    write!(input, "file {} {}\n{nowhere}{PDF}", PDF.len(), nowhere.len()).unwrap();
    input.flush().unwrap();
    assert_eq!(line(&mut out), format!("given {}\n", PDF.len()));
    child.stdin = Some(input);
    answers(&mut child, &mut out, Path::new(nowhere));
    std::fs::remove_file(&pdf).unwrap();
}
