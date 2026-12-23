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

/// A PDF of two pages, 200 × 100 and 100 × 300 points, with its table (PDFium opens it).
fn two_pages() -> Vec<u8> {
    let page = |w: u32, h: u32| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] >>");
    let objects = ["<< /Type /Catalog /Pages 2 0 R >>".to_string(), "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(), page(200, 100), page(100, 300)];
    let (mut pdf, mut table) = ("%PDF-1.4\n".to_string(), "xref\n0 5\n0000000000 65535 f \n".to_string());
    for (i, o) in objects.iter().enumerate() {
        table.push_str(&format!("{:010} 00000 n \n", pdf.len()));
        pdf.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
    }
    let at = pdf.len();
    format!("{pdf}{table}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n").into_bytes()
}

/// Gives `pdf` as `name` to an engine just started, which speaks protocol 2 from then on.
fn given(input: &mut impl Write, out: &mut impl BufRead, name: &str, pdf: &[u8]) {
    write!(input, "protocol 2 0\nfile {} {}\n{name}", pdf.len(), name.len()).unwrap();
    input.write_all(pdf).unwrap();
    input.flush().unwrap();
    assert!(line(out).starts_with("protocol 2 "));
    assert_eq!(line(out), format!("given {}\n", pdf.len()));
}

/// Without PDFium next to it, the engine says a file cannot be written anew, and goes on.
#[test]
fn a_new_file_needs_pdfium() {
    let (mut child, mut out) = start(&mut Command::new(ENGINE));
    assert_eq!(line(&mut out), HELLO);
    let mut input = child.stdin.take().unwrap();
    let name = "/nowhere at all/two.pdf";
    given(&mut input, &mut out, name, &two_pages());
    ask(&mut input, "writable", Path::new(name));
    assert_eq!(line(&mut out), "writable 0 1 0 2\n");
    ask(&mut input, "rebuild 2 1", Path::new(&format!("1{name}")));
    assert!(line(&mut out).starts_with("error write "));
    ask(&mut input, "rebuild 2 1", Path::new(&format!("x{name}")));
    assert!(line(&mut out).starts_with("error request bad plan"));
    ask(&mut input, "pages", Path::new(name));
    assert_eq!(line(&mut out), "pages 2\n");
}

/// The program with PDFium next to it, as the add-on has them: a new PDF comes back whole, on the
/// output alone.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_new_file_comes_back() {
    let lib = PathBuf::from(std::env::var_os("EYECANSEE_PDFIUM_DIR").expect("EYECANSEE_PDFIUM_DIR"));
    let dir = std::env::temp_dir().join(format!("ecs-pdf-engine-new-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(ENGINE, dir.join("engine")).unwrap();
    std::fs::copy(lib.join("libpdfium.so"), dir.join("libpdfium.so")).unwrap();
    let (mut child, mut out) = start(&mut Command::new(dir.join("engine")));
    assert_eq!(line(&mut out), HELLO);
    let mut input = child.stdin.take().unwrap();
    given(&mut input, &mut out, "two.pdf", &two_pages());
    ask(&mut input, "writable", Path::new("two.pdf"));
    assert_eq!(line(&mut out), "writable 1 1 0 2\n");
    ask(&mut input, "rebuild 2 5", Path::new("1 0r1two.pdf"));
    let said = line(&mut out);
    let len = said.trim().strip_prefix("pdf 2 ").and_then(|s| s.strip_suffix(" 0")).unwrap_or_else(|| panic!("{said}")).parse().unwrap();
    let mut new = vec![0; len];
    std::io::Read::read_exact(&mut out, &mut new).unwrap();
    assert!(new.starts_with(b"%PDF-") && new.trim_ascii_end().ends_with(b"%%EOF"));
    write!(input, "file {} 7\nnew.pdf", new.len()).unwrap();
    input.write_all(&new).unwrap();
    assert_eq!(line(&mut out), format!("given {}\n", new.len()));
    ask(&mut input, "sizes", Path::new("new.pdf"));
    assert_eq!([line(&mut out), line(&mut out), line(&mut out)], ["sizes 2\n", "100 300\n", "100 200\n"]);
    drop(input);
    assert!(child.wait().unwrap().success());
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["engine", "libpdfium.so"], "nothing written next to it");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An engine before 1.5 does not know the two requests, says so and goes on: how EyeCanSee knows it.
#[test]
#[ignore = "needs an engine before 1.5: EYECANSEE_PDF_ENGINE_OLD=<its program>"]
fn an_older_engine_does_not_know_a_new_file() {
    let (mut child, mut out) = start(&mut Command::new(std::env::var_os("EYECANSEE_PDF_ENGINE_OLD").expect("EYECANSEE_PDF_ENGINE_OLD")));
    assert_eq!(line(&mut out), HELLO);
    let mut input = child.stdin.take().unwrap();
    let pdf = std::env::temp_dir().join(format!("ecs-pdf-engine-old-{}.pdf", std::process::id()));
    std::fs::write(&pdf, two_pages()).unwrap();
    ask(&mut input, "writable", &pdf);
    assert!(line(&mut out).starts_with("error request unknown request"));
    ask(&mut input, "rebuild 2 5", Path::new(&format!("1 0r1{}", pdf.display())));
    assert!(line(&mut out).starts_with("error request unknown request"));
    ask(&mut input, "pages", &pdf);
    assert_eq!(line(&mut out), "pages 2\n");
    std::fs::remove_file(&pdf).unwrap();
}
